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

## Lease clocks and recovery

The grant kernel compares the caller's `now` to an exclusive `expires_at`. Equality refuses the operation. The units depend on the caller.

| Caller | Clock and scope | During a provider read |
| --- | --- | --- |
| Rust worker | One logical tick at the start of each decision step, continuing across runs of the same worker. A new worker starts its own clock. | Both authorization checks use the same step. Waiting on I/O consumes no additional ticks. |
| SQLite HTTP gateway | The issuer stores a Unix deadline in whole seconds. Each invocation anchors its clock to the host's wall time and samples elapsed monotonic time. Each check uses the later of the sampled wall time and its previous sample advanced by elapsed time. | The gateway samples again after the read. Reaching the deadline discards the result and leaves the grant unspent. A backward wall adjustment during the call cannot extend it. |

The gateway requires a trustworthy host clock across calls and restarts. A backward adjustment between processes can make an unspent grant appear valid longer. A suspended host also depends on its operating system's clock semantics. Restrict issuance and invocation if the host clock is unreliable.

### Single-use state model

Track three facts separately for each handle: its durable spent flag, a receiver receipt, and the caller's acknowledgment. Begin with all three absent. An authorized read leaves the flag clear. A successful second check under SQLite's writer lock permits one commit that sets the flag. Only that invocation may send. Receipt and acknowledgment can then arrive in that order. Reopening the ledger preserves the flag, including when the receiver has no receipt. Two callers using the same ledger can produce at most one send. A timeout at the caller leaves the delivery outcome unknown.

| Invariant | Implementation evidence |
| --- | --- |
| Expiry at either check prevents release | The boundary review runs `just-before-expiry`, `at-expiry`, `past-expiry`, `expires-during-read`, and wall-clock adjustments with injected clocks, a real Vault read counter and an independent HTTP receiver. |
| Cancellation before spending permits one authorized retry | The vault test `cancellation_at_either_await_leaves_one_authorized_retry` drops a pending future. The gateway review exits the child after its read and retries from a fresh process. |
| A commit survives process exit even when delivery or acknowledgment is missing | The `after-commit-before-send` and `after-http-return` schedules observe the same spent flag and different receipt counts before restarting the gateway. |
| Concurrent attempts serialize | `concurrent-before-expiry` starts two callers at the same virtual second. Separate SQLite connections compete for one handle. The harness checks both decisions, one read and one independent receipt. |

Recovery covers processes reopening the **same local SQLite database** with an intact journal and filesystem locking. The tests exercise ordinary commits and process exits. They do not qualify power loss, restoring an older backup, independent replicas, shared network filesystems, or concurrent gateway copies using different ledgers. A restored pre-commit copy can authorize a second send. Retire outstanding grants before resuming from that copy. Applications that need delivery reconciliation require a service-owned transaction identifier and a receipt lookup.
