---
search_title: "How a vault secret reaches a browser field | VEIL SDK"
description: "Follow a single-use grant through provider access, destination checks, and browser fill. See when the worker can retry and when the grant is spent."
---

# How a release works

A provider permission answers **“May this process read this secret?”** A VEIL grant answers **“May this session put the value in this field on this page?”** An application using an external provider needs both decisions to succeed.

Consider a sign-in page with a password field. Your application approves the subject, field, page origin, submit method, action origin, page digest, and lease. It registers a provider reference and receives a random handle. Registration performs no provider read.

| When | Who acts | What happens |
| --- | --- | --- |
| The page is observed | Projection and judge | The judge receives selected fields and chooses an operation. For a fill, the decision identifies the target. |
| The judge chooses the password field | Worker and vault | The worker maps the field to its registered handle and measures the live sink. The vault checks that observation against the grant. A refusal ends the attempt before the external read. |
| The first check passes | Provider adapter | The adapter asks the provider for the configured value. Its identity or Worker binding determines what it can read. |
| The read returns | Worker and vault | The worker measures the sink again. If the form’s destination changed during the read, the vault can refuse the release. |
| The second check passes | Vault and browser adapter | The vault spends a single-use grant and releases the value. The adapter then attempts the fill. |

**The retry boundary is release.** A provider failure or a failed second check leaves a single-use grant available for another authorized attempt. If the adapter fails after release, the grant is already spent. To confirm sign-in, check the site’s response after the fill.

## Diagnose a refused fill

From the Rust source checkout, use `Worker::run_with_refusal_observer` to distinguish the first check from the recheck after an external read. The callback receives two enums. It exposes no origin, field label, tenant, handle, digest, credential, or adapter error message. The host chooses whether to count or log the event.

```rust
let outcome = worker.run_with_refusal_observer(10, |stage, reason| {
    eprintln!("fill refused {stage:?} {reason:?}");
}).await?;
```

For example, adding a hidden input changes the measured page digest. The browser gym observes `BeforeRead` with `Grant(Refused(StalePage))` when the form changes before the provider read and `AfterRead` with the same reason when it changes during the read. The provider sees zero reads in the first case and one in the second. In both cases the field stays empty and the grant remains available. If the adapter cannot measure the chosen field, the callback reports `MeasurementFailed` at the corresponding stage.

The ordinary worker error is still available to the host and can contain the field label or adapter details. Use the callback arguments for shared telemetry. Provider failures and errors executing an already authorized fill follow the ordinary error path.

## Test a change at the release boundary

The Chrome gym changes a synthetic form at specific points in the worker's call sequence.
A fixture provider counts reads, the adapter counts handoffs of the synthetic value, and
a separate browser observer counts assignments to the original, replacement, and search
inputs. The observer keeps counting assignments to the original input after removal.
Each run checks the model requests for its synthetic marker and inspects the final grant state.

| Fixture event | Provider reads | Releases to the adapter | Password writes | Single-use grant |
| --- | ---: | ---: | ---: | --- |
| Original field stays in place, including a timestamp update | 1 | 1 | 1 on the original input | Spent |
| Field replaced after observation and before the first measurement | 0 | 0 | 0 | Available |
| Field replaced during the provider read | 1 | 0 | 0 | Available |
| Field replaced after release and before execution | 1 | 1 | 0 | Spent |
| Browser writes the value, acknowledgment is lost, and the worker retries | 1 total | 1 total | 1 total | Spent |

For the last case, the **fixture** can confirm the write independently. The worker receives a
timeout and cannot infer delivery from that error. The application must reconcile the outcome
before deciding whether to authorize another release.

From `sdk/`, run the named schedules and generated combinations in headless Chrome.

```sh
cargo test --locked -p veil-gym --features browser --test browser field_identity
```

To exercise a reproducible generated run, set the seed. The generator runs 16 cases per invocation.
Proptest shrinks a failing schedule and saves the regression seed to
`crates/veil-gym/tests/browser/release-schedules.regressions` under `sdk/`.
Commit that seed alongside a fix so the default browser job replays it.

```sh
PROPTEST_RNG_SEED=42 cargo test --locked -p veil-gym --features browser --test browser generated_release_schedules
```

## What the judge can see

The worker builds its request from the judge protocol’s allowed fields. Unknown adapter metadata is dropped. A recognized credential in the selected data is redacted, together with its literal echoes in the same request. Use `Goal::FillForm` for a form backed by vault handles. `Goal::OpenPublicReference` and `Goal::FreeText` explicitly admit caller-supplied content. An opaque token in admitted prose can reach the judge when the request provides no context identifying it as a secret.

## Which evidence applies

The [provider gym](run-the-provider-gym.md) exercises the native worker, provider reads, and a live browser with synthetic fixtures. Its Cloudflare suite runs the vault inside a local Workers isolate. To validate a deployment, check its provider identity, binding configuration, endpoint, and allowed destination in that environment. The [provider reference](provider-reference.md) describes the settings each runtime uses.
