# VEIL SDK design

The SDK realizes VEIL's design as a Rust library. The core is pure and sync; the worker is async;
the adapter is the one trust-critical, pluggable seam.

## The loop

```
             observe            project            decide           gate              act
 Adapter ───────────▶ state ──▶ Projection ──▶ Judge(request) ──▶ Vault.release ──▶ Adapter.execute
 (browser)                      (what the model sees)   (choice)   (grant check)    (fill resolved value)
```

The worker owns the privacy boundary (projection) and custody (vault); the judge owns the decision;
the adapter owns the browser and, critically, the measurement (E08). A value reaches a field only
after its grant authorizes the live measurement, so a prompt-injected choice on the wrong field, a
retargeted submit, or an unverifiable sink is refused before any plaintext moves.

## Why the types are shaped this way

- **The `Adapter::measure_sink` output is `SinkMeasurement`, the E08 contract.** An adapter cannot
  satisfy the trait without reporting the effective submit destination and `sink_verified`. The
  check cannot be bypassed by a lazy adapter; it can only be fed an honest or a withheld fact.
- **The vault mints the handle; the projection tokenizes to that same handle (`with_tokens`).** E02
  requires a session-random, kind-labeled handle and E04 requires the grant to key on it; the
  projection and the vault agree on the exact handle so the model sees what the grant guards.
- **`Secret` is zeroized and redacted.** Plaintext lives only transiently in the worker between
  release and fill.
- **Owned data, stable enums, no public lifetimes or generics in the facade.** FFI bindings
  (C/WASM/Python) are a thin later layer.

## Status

Phase 0 (core, lifted and judge-decoupled) and Phase 1 (vault, adapter trait, worker, facade, mock
adapter, end-to-end tests) are complete and gated. Phase 2 () is done: the adapter logic sits behind a mockable  trait (gated
at 0 survivors against a mock), carries the hardened E08 measurement JS, and ships a real
WebSocket transport + Chrome launcher behind the off-by-default  feature, exercised by an
ignored live test (the transport is not gated, as E06/E08 set out for a production adapter).

Phase 3 (`veil-ffi`) is done: a tiny C ABI over the pure core (project, grant-authorize,
policy-classify, k-anon), JSON in and JSON out, panic-safe at the boundary, with a hand-written
`include/veil.h`. It is the seam for C, WASM and Python bindings; the vault (plaintext custody) and
the worker/adapter (async, browser) stay in Rust, so a binding holds its own secrets and calls the
core to sanitize state and check actions. unsafe is confined to this crate. See `scripts/gate.sh` for the quality bar.

## The gym

`veil-gym` is a gamified adversarial bench: a ten-floor tower where each floor is a harder attack
on the privacy or handoff boundary (leak surfaces, field swap, retargeted and intercepted submits,
cross-origin frames, wrong tenant, and two residual bosses: input-exfil and the procedure-set
fingerprint). The SDK climbs by keeping the secret out of the model's view, refusing any release
toward an unauthorized sink, and reaching the goal when the floor is honest. `cargo run -p
veil-gym --bin veil-climb` prints the tower; `tests/climb.rs` makes it a regression bench (no floor
may fall). It is an instrument over the gated crates, so it is held to fmt/clippy/tests, not to a
mutation sweep, as the experiment harnesses were.
