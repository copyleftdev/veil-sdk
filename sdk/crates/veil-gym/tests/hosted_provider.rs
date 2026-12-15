//! Opt-in reads of an ephemeral, named test resource provisioned by hosted_cloud.py.
#![cfg(feature = "providers")]
#[path = "support/provider_delivery.rs"]
mod provider_delivery;
use provider_delivery::check_delivery;
use veil_vault::{
    ProviderError,
    providers::{AwsSecret, GcpSecret},
};

#[tokio::test]
#[ignore = "requires an explicitly provisioned cloud canary"]
async fn qualified_version_reaches_the_approved_field_once() {
    let env = |name| std::env::var(name).expect("missing hosted fixture configuration");
    let id = env("VEIL_QUALIFY_ID");
    assert!(id.starts_with("veil-gym-"));
    let version = env("VEIL_QUALIFY_VERSION");
    let expected = env("VEIL_QUALIFY_EXPECT");
    let outcome = if expected.is_empty() {
        Err(ProviderError::Unavailable)
    } else {
        Ok(expected.as_str())
    };
    match env("VEIL_QUALIFY_PROVIDER").as_str() {
        "aws" => {
            check_delivery(
                AwsSecret {
                    id,
                    version_id: Some(version).filter(|v| !v.is_empty()),
                },
                outcome,
            )
            .await;
        }
        "gcp" => {
            check_delivery(
                GcpSecret {
                    project: env("VEIL_QUALIFY_PROJECT"),
                    id,
                    version: if version.is_empty() {
                        None
                    } else {
                        Some(version.parse().unwrap())
                    },
                    location: None,
                },
                outcome,
            )
            .await;
        }
        _ => panic!("unknown provider"),
    }
}
