//! Run via scripts/provider_gym.sh with local services and synthetic credentials.
#![cfg(feature = "providers")]
use std::{
    convert::Infallible,
    future::Future,
    pin::Pin,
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
use veil_vault::{
    Denied, ProviderError, Secret, SecretSource, Vault,
    providers::{AwsSecret, BaoSecret, GcpSecret, VaultKv2Secret},
};
use veil_worker::{Decision, Goal, Judge, Outcome, Worker, WorkerError};

// Prevent an ad-hoc ignored test run from reading a developer's configured provider.
fn require_fixture() {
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

struct CountReads<S> {
    source: S,
    count: Arc<AtomicUsize>,
}

impl<S: SecretSource> SecretSource for CountReads<S> {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        self.count.fetch_add(1, Ordering::Relaxed);
        self.source.read()
    }
}

async fn check_fill(source: impl SecretSource + 'static) {
    check_delivery(source, Ok("fixture-password-v1")).await;
}

async fn check_delivery(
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

fn vault_password() -> VaultKv2Secret {
    VaultKv2Secret {
        mount: "secret".into(),
        path: "veil".into(),
        field: "password".into(),
        version: None,
    }
}

#[tokio::test]
#[ignore = "requires isolated services from provider_gym.sh"]
async fn hashicorp_vault_versions_to_browser() {
    require_fixture();
    let mut source = vault_password();
    assert_eq!(source.read().await.unwrap().expose(), "fixture-password-v2");
    source.version = std::num::NonZeroU64::new(1);
    check_fill(source).await;
}

#[tokio::test]
#[ignore = "requires isolated services from provider_gym.sh"]
async fn hashicorp_vault_failed_reads_leave_field_empty() {
    for field in ["missing", "counter"] {
        let source = VaultKv2Secret {
            field: field.into(),
            ..vault_password()
        };
        check_delivery(source, Err(ProviderError::InvalidValue)).await;
    }
    let denied = VaultKv2Secret {
        path: "restricted".into(),
        ..vault_password()
    };
    check_delivery(denied, Err(ProviderError::Unavailable)).await;
}

#[tokio::test]
#[ignore = "requires isolated services from provider_gym.sh"]
async fn openbao_pinned_version_to_browser() {
    check_fill(BaoSecret {
        mount: "secret".into(),
        path: "veil".into(),
        field: "password".into(),
        version: std::num::NonZeroU64::new(1),
    })
    .await;
}

#[tokio::test]
#[ignore = "requires isolated services from provider_gym.sh"]
async fn aws_pinned_version_to_browser() {
    check_fill(AwsSecret {
        id: "veil-fixture".into(),
        version_id: Some("00000000-0000-4000-8000-000000000001".into()),
    })
    .await;
}

#[tokio::test]
#[ignore = "requires isolated services from provider_gym.sh"]
async fn latest_and_missing_values_follow_the_provider_contracts() {
    require_fixture();
    let mut bao = BaoSecret {
        mount: "secret".into(),
        path: "veil".into(),
        field: "password".into(),
        version: None,
    };
    assert_eq!(bao.read().await.unwrap().expose(), "fixture-password-v2");
    bao.field = "missing".into();
    assert_eq!(
        bao.read().await.unwrap_err(),
        veil_vault::ProviderError::InvalidValue
    );
    let mut aws = AwsSecret {
        id: "veil-fixture".into(),
        version_id: None,
    };
    assert_eq!(aws.read().await.unwrap().expose(), "fixture-password-v2");
    aws.id = "missing-fixture".into();
    assert_eq!(
        aws.read().await.unwrap_err(),
        veil_vault::ProviderError::Unavailable
    );
}

#[tokio::test]
#[ignore = "requires isolated services from provider_gym.sh"]
async fn google_versions_to_browser() {
    require_fixture();
    let mut source = GcpSecret {
        project: "veil-gym".into(),
        id: "veil-fixture".into(),
        version: None,
        location: None,
    };
    assert_eq!(source.read().await.unwrap().expose(), "fixture-password-v2");
    source.version = std::num::NonZeroU64::new(99);
    assert_eq!(
        source.read().await.unwrap_err(),
        veil_vault::ProviderError::Unavailable
    );
    source.version = std::num::NonZeroU64::new(1);
    check_fill(source).await;
}

#[tokio::test]
#[ignore = "requires isolated services from provider_gym.sh"]
async fn google_preserves_text_and_refuses_non_utf8_payloads() {
    require_fixture();
    let mut source = GcpSecret {
        project: "veil-gym".into(),
        id: "veil-encoding".into(),
        version: None,
        location: None,
    };
    assert_eq!(
        source.read().await.unwrap_err(),
        veil_vault::ProviderError::InvalidValue
    );
    source.version = std::num::NonZeroU64::new(1);
    assert_eq!(source.read().await.unwrap().expose(), "café🌐\n");
}
