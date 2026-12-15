//! Run via scripts/provider_gym.sh with local services and synthetic credentials.
#![cfg(feature = "providers")]
#[path = "support/provider_delivery.rs"]
mod provider_delivery;
use provider_delivery::{check_delivery, require_fixture};
use veil_vault::{
    ProviderError, SecretSource,
    providers::{AwsSecret, BaoSecret, GcpSecret, VaultKv2Secret},
};

async fn check_fill(source: impl SecretSource + 'static) {
    check_delivery(source, Ok("fixture-password-v1")).await;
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
