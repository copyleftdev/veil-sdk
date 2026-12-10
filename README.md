<div align="center">

# VEIL

[![Tip my tokens](https://tokentip.to/badge/copyleftdev.svg?logo=1)](https://tokentip.to/@copyleftdev)

**Let a model choose a browser field while your application controls which values can reach it.**

</div>

A support agent needs a case reference to look up a ticket. A warehouse agent needs a shipment reference to check a delivery. In either workflow, the model can choose the search field from the projected page. Your application holds the actual reference and authorizes the destination.

VEIL is a Rust SDK for this handoff. Your application declares which field labels and value formats are sensitive. The worker projects the page for the model, checks the selected field and form destination against a grant, and fills the field if the checks pass. The [policy guide](sdk/docs/sensitivity-policy.md) shows how to write a rule and inspect what the model receives.

## The SDK

The product build lives in [`sdk/`](sdk/README.md): the proven core lifted into clean,
FFI-friendly library crates, plus the vault, the adapter trait, the worker, a real CDP browser
adapter, a C ABI, and a dependency-free Python binding. One crate — [`veil`](sdk/crates/veil) — is
all a consumer depends on.

Trace a model decision and the separate path of a case reference in the [architecture walkthrough](sdk/docs/architecture.md), or [run a synthetic fill locally](sdk/docs/quickstart.md). The [VEIL overview](sdk/docs/index.md) introduces the SDK and its privacy boundary. Maintainers can [rehearse and ship an SDK release](sdk/docs/sdk-releases.md).

- **Examples** — from `sdk/`, five runnable programs walk the API from the pure core to the full loop:
  `cargo run -p veil --example 01_classify` (then `02_kanon`, `03_project`, `04_grant`,
  `05_worker`). See [`sdk/crates/veil/examples`](sdk/crates/veil/examples).
- **The Tower** — [`veil-gym`](sdk/crates/veil-gym) is a gamified adversarial bench: fifteen
  seeded floors, each a harder attack on the privacy or handoff boundary. The SDK climbs by keeping
  the secret, refusing bad sinks, and reaching the goal. `cargo run -p veil-gym --bin veil-climb`
  prints it; `--sweep N` runs every floor across N reproducible portals. Eleven floors clear, four
  bosses survive with a named residual, and no floor falls across the sweep.

<div align="center">

![veil-climb printing the VEIL Tower: fifteen floors, eleven cleared and four residual bosses](docs/assets/veil-climb.svg)

</div>

Every SDK crate is gated: fmt, clippy (`-D warnings`), tests, and a bounded mutation sweep at zero
survivors (the gym is the bench over them, held to fmt/clippy/tests).

[Open the documentation site](https://copyleftdev.github.io/veil-sdk/), [browse the Markdown documentation](docs/README.md) or [configure a workflow policy](sdk/docs/sensitivity-policy.md).
