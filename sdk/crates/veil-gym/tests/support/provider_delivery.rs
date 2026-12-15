use std::{
    convert::Infallible,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use veil_adapter::Adapter;
use veil_adapter_cdp::{
    Cdp, CdpAdapter,
    ws::{Chrome, WsCdp},
};
use veil_grant::{Lease, Method, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::{Denied, ProviderError, SecretSource, Vault};
use veil_worker::{Decision, Goal, Judge, Outcome, Worker, WorkerError};

#[path = "count_reads.rs"]
mod count_reads;
use count_reads::CountReads;

// Prevent an ad-hoc ignored test run from reading a developer's configured provider.
pub(super) fn require_fixture() {
    assert_eq!(
        std::env::var("VEIL_PROVIDER_GYM").as_deref(),
        Ok("1"),
        "run scripts/provider_gym.sh to provision isolated fixtures"
    );
}

struct FillThenFinish(bool);
impl Judge for FillThenFinish {
    type Error = Infallible;
    async fn decide(&mut self, request: &Json) -> Result<Decision, Infallible> {
        assert!(
            !serde_json::to_string(request)
                .unwrap()
                .contains("fixture-password")
        );
        self.0 = !self.0;
        if self.0 {
            Ok(Decision::Fill {
                handle: 0,
                field: "Password".into(),
            })
        } else {
            Ok(Decision::Done)
        }
    }
}

pub(super) async fn check_delivery(
    source: impl SecretSource + 'static,
    expected: Result<&str, ProviderError>,
) {
    require_fixture();
    let browser = Chrome::launch(0).unwrap();
    let mut observer = WsCdp::connect(&browser.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&browser.ws_url).await.unwrap())
        .await
        .unwrap();
    adapter
        .goto("data:text/html,<form method=post><input type=password aria-label=Password></form>")
        .await
        .unwrap();
    let measured = adapter.measure_sink("Password").await.unwrap();
    assert!(measured.sink_verified);
    let subject = Subject {
        tenant: "fixture".into(),
        member: "gym".into(),
    };
    let mut vault = Vault::new();
    let reads = Arc::new(AtomicUsize::new(0));
    let handle = vault.register_source(
        "PASSWORD",
        subject.clone(),
        CountReads {
            source,
            count: reads.clone(),
        },
        Sink {
            field: "Password".into(),
            origin: measured.page_origin,
            action_origin: measured.form_action_origin,
            method: Method::Post,
        },
        measured.page_digest,
        Lease {
            expires_at: 20,
            single_use: true,
        },
    );
    let projection =
        Projection::with_tokens("gym", vec![], None, false, Vocabulary::default().into());
    let mut worker = Worker::new(
        adapter,
        FillThenFinish(false),
        vault,
        projection,
        subject,
        Goal::FillForm,
    )
    .filling("Password", handle);
    assert_eq!(reads.load(Ordering::Relaxed), 0);
    let result = worker.run(3).await;
    assert_eq!(reads.load(Ordering::Relaxed), 1);
    let field = observer
        .eval("document.querySelector('input').value".into())
        .await
        .unwrap();
    match expected {
        Ok(value) => {
            assert_eq!(result.unwrap(), Outcome::Done);
            assert_eq!(field, value);
        }
        Err(error) => {
            assert!(matches!(result, Err(WorkerError::Provider(actual)) if actual == error));
            assert_eq!(field, "");
            return;
        }
    }
    assert!(matches!(
        worker.run(1).await,
        Err(WorkerError::Denied {
            denied: Denied::AlreadySpent,
            ..
        })
    ));
    assert_eq!(reads.load(Ordering::Relaxed), 1);
}
