use veil_grant::{Digest, Lease, Method, Observation, Refusal, Sink, Subject};
use veil_vault::{Denied, Secret, Vault, mint_handle};

const ORIGIN: &str = "https://portal.example";

fn subject() -> Subject {
    Subject {
        tenant: "acme".into(),
        member: "M-1".into(),
    }
}
fn sink() -> Sink {
    Sink {
        origin: ORIGIN.into(),
        field: "member_id".into(),
        method: Method::Post,
        action_origin: ORIGIN.into(),
    }
}
fn lease() -> Lease {
    Lease {
        expires_at: 1000,
        single_use: true,
    }
}
fn register(v: &mut Vault, value: &str) -> String {
    v.register(
        "MEMBER",
        subject(),
        value.into(),
        sink(),
        Digest("page-1".into()),
        lease(),
    )
}
fn obs(handle: &str) -> Observation {
    Observation {
        session_subject: subject(),
        handle: handle.into(),
        chosen_field: "member_id".into(),
        field_origin: ORIGIN.into(),
        form_method: Method::Post,
        form_action_origin: ORIGIN.into(),
        page_origin: ORIGIN.into(),
        page_digest: Digest("page-1".into()),
        now: 1,
        consumed: false,
        sink_verified: true,
    }
}

#[test]
fn a_registered_value_releases_against_an_authorizing_observation() {
    let mut v = Vault::new();
    let h = register(&mut v, "SECRET");
    assert!(v.knows(&h));
    assert_eq!(v.release(&h, &obs(&h)).unwrap().expose(), "SECRET");
}

#[test]
fn an_unknown_handle_is_denied() {
    let mut v = Vault::new();
    assert_eq!(
        v.release("MEMBER-NOPE", &obs("MEMBER-NOPE")).unwrap_err(),
        Denied::UnknownHandle
    );
    assert!(!v.knows("MEMBER-NOPE"));
}

#[test]
fn a_single_use_handle_is_spent_after_one_release() {
    let mut v = Vault::new();
    let h = register(&mut v, "SECRET");
    assert!(v.release(&h, &obs(&h)).is_ok());
    assert_eq!(v.release(&h, &obs(&h)).unwrap_err(), Denied::AlreadySpent);
}

#[test]
fn a_refused_observation_does_not_spend_the_handle_and_names_the_refusal() {
    let mut v = Vault::new();
    let h = register(&mut v, "SECRET");
    let mut bad = obs(&h);
    bad.form_action_origin = "https://evil.example".into();
    assert_eq!(
        v.release(&h, &bad).unwrap_err(),
        Denied::Refused(Refusal::RetargetedAction)
    );
    // not spent: a correct observation still works afterwards
    assert_eq!(v.release(&h, &obs(&h)).unwrap().expose(), "SECRET");
}

#[test]
fn an_unverifiable_sink_is_refused() {
    let mut v = Vault::new();
    let h = register(&mut v, "SECRET");
    let mut bad = obs(&h);
    bad.sink_verified = false;
    assert_eq!(
        v.release(&h, &bad).unwrap_err(),
        Denied::Refused(Refusal::UnverifiableSink)
    );
}

#[test]
fn a_non_single_use_grant_releases_repeatedly() {
    let mut v = Vault::new();
    let h = v.register(
        "MEMBER",
        subject(),
        "S".into(),
        sink(),
        Digest("page-1".into()),
        Lease {
            expires_at: 1000,
            single_use: false,
        },
    );
    assert!(v.release(&h, &obs(&h)).is_ok());
    assert!(
        v.release(&h, &obs(&h)).is_ok(),
        "a non-single-use grant is not spent"
    );
}

#[test]
fn secret_exposes_its_value_and_redacts_in_debug() {
    let s = Secret::new("hunter2".into());
    assert_eq!(s.expose(), "hunter2");
    assert_eq!(format!("{s:?}"), "Secret(<redacted>)");
}

#[test]
fn a_minted_handle_carries_its_kind_and_is_distinct() {
    let a = mint_handle("MEMBER");
    let b = mint_handle("MEMBER");
    assert!(a.starts_with("MEMBER-") && a.len() == "MEMBER-".len() + 8);
    assert_ne!(a, b, "handles are session-random");
    assert!(mint_handle("CLAIM").starts_with("CLAIM-"));
    // the alphabet excludes confusable glyphs
    assert!(!a["MEMBER-".len()..].contains(['0', 'O', '1', 'I', 'L', '5', 'S']));
}

#[test]
fn minting_uses_the_whole_alphabet_not_a_biased_slice() {
    // 300 handles should exercise characters beyond the first few of the alphabet; a biased index
    // (e.g. integer-dividing instead of mod) would collapse to a small prefix of it.
    let mut chars = std::collections::HashSet::new();
    for _ in 0..300 {
        for c in mint_handle("MEMBER")["MEMBER-".len()..].chars() {
            chars.insert(c);
        }
    }
    assert!(
        chars.len() >= 20,
        "the mint should span most of the 29-char alphabet, saw {}",
        chars.len()
    );
}

#[tokio::test]
async fn external_release_authorizes_on_both_sides_of_the_read() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use veil_vault::{ProviderError, ReleaseError, SecretSource};

    struct Provider(Arc<AtomicUsize>);
    impl SecretSource for Provider {
        fn read(
            &self,
        ) -> std::pin::Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>>
        {
            Box::pin(async {
                if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                    Err(ProviderError::Unavailable)
                } else {
                    Ok(Secret::new("fixture".into()))
                }
            })
        }
    }
    let reads = Arc::new(AtomicUsize::new(0));
    let mut vault = Vault::new();
    let handle = vault.register_source(
        "SECRET",
        subject(),
        Provider(reads.clone()),
        sink(),
        Digest("page-1".into()),
        lease(),
    );
    let good = obs(&handle);
    let mut changed = good.clone();
    changed.sink_verified = false;
    let remeasure = || std::future::ready(Ok::<_, ()>(good.clone()));
    assert!(matches!(
        vault.release_for_fill(&handle, &changed, remeasure).await,
        Err(ReleaseError::Denied(Denied::Refused(
            Refusal::UnverifiableSink
        )))
    ));
    assert_eq!(reads.load(Ordering::SeqCst), 0);
    assert!(matches!(
        vault.release_for_fill(&handle, &good, remeasure).await,
        Err(ReleaseError::Provider(ProviderError::Unavailable))
    ));
    assert!(matches!(
        vault
            .release_for_fill(&handle, &good, || std::future::ready(Ok::<_, ()>(changed)))
            .await,
        Err(ReleaseError::Denied(Denied::Refused(
            Refusal::UnverifiableSink
        )))
    ));
    assert_eq!(
        vault
            .release_for_fill(&handle, &good, remeasure)
            .await
            .unwrap()
            .expose(),
        "fixture"
    );
    assert!(matches!(
        vault.release_for_fill(&handle, &good, remeasure).await,
        Err(ReleaseError::Denied(Denied::AlreadySpent))
    ));
    assert_eq!(reads.load(Ordering::SeqCst), 3);
}

#[path = "vault/release_boundaries.rs"]
mod release_boundaries;

#[test]
fn custody_debug_is_redacted_and_explicit_transfer_preserves_the_value() {
    let value = "fixture-value-with-spaces 🔑";
    let mut vault = Vault::new();
    register(&mut vault, value);
    let diagnostic = format!("{vault:?}");
    assert!(diagnostic.contains("Stored(<redacted>)"));
    assert!(!diagnostic.contains(value));
    assert_eq!(Secret::new(value.into()).into_plaintext(), value);
}
