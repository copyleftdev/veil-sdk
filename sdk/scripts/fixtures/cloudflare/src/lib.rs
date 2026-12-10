//! Executed in workerd with synthetic fixtures. Only a pass/fail result crosses the isolate.
use veil_grant::{Digest, Lease, Method, Observation, Sink, Subject};
use veil_vault::{Denied, ReleaseError, SecretSource, Vault, cloudflare::CloudflareSecret};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub async fn check(env: JsValue, binding: String, expected: Option<String>) -> bool {
    let source = CloudflareSecret::new(env, binding);
    let Some(expected) = expected else {
        return source.read().await.is_err();
    };
    let subject = Subject {
        tenant: "gym".into(),
        member: "fixture".into(),
    };
    let sink = Sink {
        origin: "https://gym.example".into(),
        action_origin: "https://gym.example".into(),
        field: "Password".into(),
        method: Method::Post,
    };
    let digest = Digest("fixture-page".into());
    let mut vault = Vault::new();
    let handle = vault.register_source(
        "PASSWORD",
        subject.clone(),
        source,
        sink.clone(),
        digest.clone(),
        Lease {
            expires_at: 2,
            single_use: true,
        },
    );
    let obs = Observation {
        session_subject: subject,
        handle: handle.clone(),
        chosen_field: sink.field,
        field_origin: sink.origin.clone(),
        page_origin: sink.origin,
        form_method: sink.method,
        form_action_origin: sink.action_origin,
        page_digest: digest,
        now: 1,
        consumed: false,
        sink_verified: true,
    };
    let recheck = || std::future::ready(Ok::<_, ()>(obs.clone()));
    let mut denied = obs.clone();
    denied.sink_verified = false;
    matches!(
        vault.release_for_fill(&handle, &denied, recheck).await,
        Err(ReleaseError::Denied(Denied::Refused(_)))
    ) && vault
        .release_for_fill(&handle, &obs, recheck)
        .await
        .is_ok_and(|s| s.expose() == expected)
        && matches!(
            vault.release_for_fill(&handle, &obs, recheck).await,
            Err(ReleaseError::Denied(Denied::AlreadySpent))
        )
}
