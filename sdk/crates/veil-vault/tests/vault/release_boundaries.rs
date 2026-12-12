use super::{lease, obs, sink, subject};
use std::cell::Cell;
use std::convert::Infallible;
use std::future::{Future, pending, ready};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::task::{Context, Waker};
use veil_grant::{Digest, Method, Observation, Refusal};
use veil_vault::{Denied, ProviderError, ReleaseError, Secret, SecretSource, Vault};

struct CountingSource {
    reads: Arc<AtomicUsize>,
    pause_first_read: bool,
}

impl SecretSource for CountingSource {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(async {
            let read = self.reads.fetch_add(1, SeqCst) + 1;
            if self.pause_first_read && read == 1 {
                pending::<()>().await;
            }
            Ok(Secret::new(format!("fixture-version-{read}")))
        })
    }
}

fn fixture(pause_first_read: bool) -> (Vault, String, Arc<AtomicUsize>) {
    let mut vault = Vault::new();
    let reads = Arc::new(AtomicUsize::new(0));
    let handle = vault.register_source(
        "MEMBER",
        subject(),
        CountingSource {
            reads: Arc::clone(&reads),
            pause_first_read,
        },
        sink(),
        Digest("page-1".into()),
        lease(),
    );
    (vault, handle, reads)
}

struct Change(&'static str, fn(&mut Observation), Refusal);

#[tokio::test]
async fn every_binding_is_checked_before_and_after_provider_access() {
    let changes = [
        Change("handle", |o| o.handle.push('X'), Refusal::UnknownHandle),
        Change(
            "tenant",
            |o| o.session_subject.tenant.push('X'),
            Refusal::WrongSubject,
        ),
        Change(
            "member",
            |o| o.session_subject.member.push('X'),
            Refusal::WrongSubject,
        ),
        Change("field", |o| o.chosen_field.push('X'), Refusal::WrongField),
        Change(
            "page origin",
            |o| o.page_origin = "https://other.example".into(),
            Refusal::WrongOrigin,
        ),
        Change(
            "field origin",
            |o| o.field_origin = "https://other.example".into(),
            Refusal::WrongOrigin,
        ),
        Change(
            "method",
            |o| o.form_method = Method::Get,
            Refusal::WrongMethod,
        ),
        Change(
            "verification",
            |o| o.sink_verified = false,
            Refusal::UnverifiableSink,
        ),
        Change(
            "submission origin",
            |o| o.form_action_origin = "https://other.example".into(),
            Refusal::RetargetedAction,
        ),
        Change("digest", |o| o.page_digest.0.push('X'), Refusal::StalePage),
        Change(
            "deadline",
            |o| o.now = lease().expires_at,
            Refusal::LeaseExpired,
        ),
        Change("consumption", |o| o.consumed = true, Refusal::LeaseConsumed),
    ];
    for Change(name, change, refusal) in changes {
        for change_after_read in [false, true] {
            let (mut vault, handle, reads) = fixture(false);
            let good = obs(&handle);
            let mut first = good.clone();
            let mut second = good.clone();
            change(if change_after_read {
                &mut second
            } else {
                &mut first
            });
            let rechecks = Cell::new(0);
            let result = vault
                .release_for_fill(&handle, &first, || {
                    rechecks.set(rechecks.get() + 1);
                    ready(Ok::<_, Infallible>(second))
                })
                .await;
            let expected_reads = usize::from(change_after_read);
            assert!(
                matches!(result, Err(ReleaseError::Denied(Denied::Refused(r))) if r == refusal),
                "{name}, after read = {change_after_read}"
            );
            assert_eq!(reads.load(SeqCst), expected_reads, "{name}: reads");
            assert_eq!(rechecks.get(), expected_reads, "{name}: rechecks");

            // The known-good observation distinguishes a spent grant from an unspent
            // external entry; synchronous release cannot read that entry.
            assert_eq!(
                vault.release(&handle, &good).unwrap_err(),
                Denied::ExternalSource,
                "{name}: unspent"
            );
        }
    }
}

#[tokio::test]
async fn cancellation_at_either_await_leaves_one_authorized_retry() {
    for cancel_in_provider in [true, false] {
        let (mut vault, handle, reads) = fixture(cancel_in_provider);
        let good = obs(&handle);
        let recheck_started = Cell::new(false);
        {
            let mut attempt = Box::pin(vault.release_for_fill(&handle, &good, || {
                recheck_started.set(true);
                pending::<Result<Observation, Infallible>>()
            }));
            assert!(
                attempt
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            assert_eq!(reads.load(SeqCst), 1);
            assert_eq!(recheck_started.get(), !cancel_in_provider);
        } // Dropping this pending future cancels the attempt at the observed boundary.
        let retry = || ready(Ok::<_, Infallible>(good.clone()));
        assert_eq!(
            vault
                .release_for_fill(&handle, &good, retry)
                .await
                .unwrap()
                .expose(),
            "fixture-version-2"
        );
        assert!(matches!(
            vault.release_for_fill(&handle, &good, retry).await,
            Err(ReleaseError::Denied(Denied::AlreadySpent))
        ));
        assert_eq!(reads.load(SeqCst), 2);
    }
}

#[tokio::test]
async fn two_valid_handles_with_identical_bindings_keep_separate_authority() {
    let (mut vault, first, reads) = fixture(false);
    let second = super::register(&mut vault, "local-fixture");
    let first_obs = obs(&first);
    let second_obs = obs(&second);
    let swapped = || ready(Ok::<_, Infallible>(second_obs.clone()));
    assert!(matches!(
        vault.release_for_fill(&first, &second_obs, swapped).await,
        Err(ReleaseError::Denied(Denied::Refused(
            Refusal::UnknownHandle
        )))
    ));
    assert_eq!(reads.load(SeqCst), 0);
    assert!(matches!(
        vault.release_for_fill(&first, &first_obs, swapped).await,
        Err(ReleaseError::Denied(Denied::Refused(
            Refusal::UnknownHandle
        )))
    ));
    assert_eq!(reads.load(SeqCst), 1);

    assert_eq!(
        vault.release(&second, &second_obs).unwrap().expose(),
        "local-fixture"
    );
    let fresh = || ready(Ok::<_, Infallible>(first_obs.clone()));
    assert_eq!(
        vault
            .release_for_fill(&first, &first_obs, fresh)
            .await
            .unwrap()
            .expose(),
        "fixture-version-2"
    );
    assert_eq!(reads.load(SeqCst), 2);
    assert_eq!(
        vault.release(&second, &second_obs).unwrap_err(),
        Denied::AlreadySpent
    );
    assert_eq!(
        vault.release(&first, &first_obs).unwrap_err(),
        Denied::AlreadySpent
    );
}
