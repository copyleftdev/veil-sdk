---
search_title: "Fill a password from Google Secret Manager | VEIL SDK"
description: "Bind a Google Secret Manager version to a browser field, session, and approved destination. Verify the fill with the local provider gym."
---

# Fill a password field from Google Secret Manager

Give a VEIL worker permission to fill one password field with one version of a secret. Your application supplies the authenticated session, the approved destination, and a provider reference. VEIL gives the judge a handle and reads the secret when the worker is ready to fill the field.

## Enable the provider

In a native Rust application, enable `provider-cli` on the workspace's `veil` crate. This dependency path assumes your application directory and `sdk/` share a parent directory. Adjust it for your checkout.

```toml
[dependencies]
veil = { path = "../sdk/crates/veil", features = ["provider-cli"] }
```

The worker process needs `gcloud` on its `PATH`, an identity with permission to access the chosen secret version, and a Tokio runtime with timers enabled. To try the flow with synthetic credentials and the local emulator, use the provider gym described below.

## Bind the source to the approved destination

The example uses version 1 of the synthetic `veil-fixture` secret. The application has approved a form on `https://portal.example` that submits by POST to the same origin. Supply the digest captured when approving that page and the authenticated session subject. Its `tenant` field identifies the tenant and its `member` field identifies the subject within that tenant. Keep the expected origin and method in application configuration so a page cannot choose its own authorization criteria.

```rust
use std::num::NonZeroU64;
use veil::vault::providers::GcpSecret;
use veil::{
    Adapter, Digest, Goal, Judge, Lease, Method, Outcome, Projection, Sink, Subject,
    Vault, Worker, WorkerError,
};

pub async fn fill_password<A: Adapter, J: Judge>(
    adapter: A,
    judge: J,
    projection: Projection,
    subject: Subject,
    approved_page: Digest,
) -> Result<Outcome, WorkerError<A::Error, J::Error>> {
    let source = GcpSecret {
        project: "veil-gym".into(),
        id: "veil-fixture".into(),
        version: NonZeroU64::new(1),
        location: None,
    };

    let mut vault = Vault::new();
    let handle = vault.register_source(
        "PASSWORD",
        subject.clone(),
        source,
        Sink {
            origin: "https://portal.example".into(),
            field: "Password".into(),
            method: Method::Post,
            action_origin: "https://portal.example".into(),
        },
        approved_page,
        Lease { expires_at: 20, single_use: true },
    );

    let mut worker = Worker::new(adapter, judge, vault, projection, subject, Goal::FillForm)
        .filling("Password", handle);
    worker.run(3).await
}
```

`register_source` creates an opaque handle without contacting Google. `filling` maps the judge's field choice to that handle. The spelling of `Password` must match the field the adapter measures. The lease deadline uses worker steps. Here, a release at step 20 or later is refused, and the run has a separate budget of three steps.

## Verify a fill and a replay

Prepare the host with Chrome and the other [provider gym prerequisites](run-the-provider-gym.md#prepare-the-host). From `sdk/`, run the local gym. It starts the emulator and the installed browser, writes two synthetic versions, and exercises the shipped adapter against them.

```sh
scripts/provider_gym.sh
```

Look for `google_versions_to_browser ... ok`. That test first reads the latest version, confirms a missing version fails, then uses a grant pinned to version 1. It checks the browser field's actual value and confirms that a second fill with the same handle returns `Denied::AlreadySpent`. For your own integration, check the destination's observable state as well as the worker outcome. `Outcome::Done` records the judge's completion decision. The test lives at `sdk/crates/veil-gym/tests/providers.rs`.

## Interpret a refused release

| Result | What to check |
|---|---|
| `WorkerError::Denied` | Compare the session, field, origin, method, submit destination, page digest, and lease with the approved grant. A single-use grant is spent at release, before the adapter executes the fill. |
| `WorkerError::Provider` | Check the CLI configuration, read permissions, and selected project, secret, and version. A failed read leaves this grant available for another authorized attempt. |
| `WorkerError::Adapter` | Identify whether measurement or action execution failed. The worker measures the sink before reading from the provider and again before releasing the value. A failed second measurement leaves the grant available. |

Use the same registration path for other supported source types. The [provider reference](provider-reference.md) lists their runtimes, version selectors, and return values.
