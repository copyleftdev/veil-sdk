<div align="center">

# VEIL

[![Tip my tokens](https://tokentip.to/badge/copyleftdev.svg?logo=1)](https://tokentip.to/@copyleftdev)

[![VEIL SDK. Keep secrets out of the prompt. The agent gets a handle and the approved destination receives the private value.](sdk/docs/assets/social/repository.png)](https://copyleftdev.github.io/veil-sdk/)

</div>

A browser agent needs a password to sign in. If the application puts that password in the prompt, the model receives it before the browser ever opens the form. A private account or shipment reference can also reach the model later if the portal repeats it in a search result.

VEIL keeps the value in your application or secret store. The LLM chooses a field from a filtered view of the page. The Rust worker checks the live field and form destination against the grant, then fills the approved field. You can register private references and define field labels or patterns so VEIL also filters recognized values when they reappear in a model request.

Your application can pass the projected view to a frontier chat model or use it as the state for a typed decision with TypeSafe AI’s Jev. [Model compatibility and test coverage](sdk/docs/capabilities.md#which-models-can-use-the-projected-view)

[Run a protected fill](sdk/docs/quickstart.md) · [Inspect the model request](sdk/docs/sensitivity-policy.md)

## The SDK

The product build lives in [`sdk/`](sdk/README.md): the proven core lifted into clean,
FFI-friendly library crates, plus the vault, the adapter trait, the worker, a real CDP browser
adapter, a C ABI, and a dependency-free Python binding. One crate — [`veil`](sdk/crates/veil) — is
all a consumer depends on.

Trace a model decision and the separate path of a case reference in the [architecture walkthrough](sdk/docs/architecture.md), or [run a synthetic fill locally](sdk/docs/quickstart.md). The [VEIL overview](sdk/docs/index.md) introduces the SDK and its privacy boundary. Maintainers can [rehearse and ship an SDK release](sdk/docs/sdk-releases.md).

- **Examples** — from `sdk/`, five runnable programs walk the API from the pure core to the full loop:
  `cargo run -p veil --example 01_classify` (then `02_kanon`, `03_project`, `04_grant`,
  `05_worker`). See [`sdk/crates/veil/examples`](sdk/crates/veil/examples).

For MCP clients, the [Vault-backed gateway](sdk/docs/mcp-gateway.md) exposes a contract-defined lookup over stdio. The client receives an approved status while Vault supplies the private request fields.

For suspected vulnerabilities, follow the [private reporting policy](SECURITY.md).

## Testing philosophy

[![Security audits on main](https://github.com/copyleftdev/veil-sdk/actions/workflows/security.yml/badge.svg?branch=main)](https://github.com/copyleftdev/veil-sdk/actions/workflows/security.yml?query=branch%3Amain)
[![ProVerif models on main](https://img.shields.io/github/check-runs/copyleftdev/veil-sdk/main?nameFilter=ProVerif%20models&label=ProVerif%20models)](https://github.com/copyleftdev/veil-sdk/actions/workflows/sdk.yml?query=branch%3Amain)
[![SDK and provider tests on main](https://github.com/copyleftdev/veil-sdk/actions/workflows/sdk.yml/badge.svg?branch=main&event=push)](https://github.com/copyleftdev/veil-sdk/actions/workflows/sdk.yml?query=branch%3Amain+event%3Apush)
[![Public release download verification](https://github.com/copyleftdev/veil-sdk/actions/workflows/verify-release.yml/badge.svg?event=release)](https://github.com/copyleftdev/veil-sdk/actions/workflows/verify-release.yml?query=event%3Arelease)

GitHub Actions reports the results of VEIL’s workflows in the badges above. For security audits, we run GitHub’s CodeQL action, Google’s OSV-Scanner workflow, and the zizmor project’s action. For provider tests, our gym runs the Cloudflare adapter locally with Cloudflare’s Miniflare and checks that the adapter reads the new value after a secret rotates. Select a badge to inspect the runs and logs.

[![OpenSSF Scorecard for VEIL SDK](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fapi.scorecard.dev%2Fprojects%2Fgithub.com%2Fcopyleftdev%2Fveil-sdk%3Fformat%3Djson&query=%24.score&label=OpenSSF+Scorecard&color=blue)](https://scorecard.dev/viewer/?uri=github.com/copyleftdev/veil-sdk)

OpenSSF Scorecard rates the repository’s supply-chain practices. Select the score to see the assessed commit and individual findings.

ProVerif checks whether the modeled gateway can dispatch twice on one grant or reveal a private account or bearer to its caller. The protocol gym tests the corresponding implementation. [Model assumptions, verdicts, and local command](https://copyleftdev.github.io/veil-sdk/testing-philosophy/#verify-the-gateway-grant-model)

Releases starting with v0.1.3 include attestations for the Linux archive and provider replay report. [Security checks and verification](https://copyleftdev.github.io/veil-sdk/testing-philosophy/#security-checks)

The authentication chaos gym exercises browser sign-in, SSO, virtual passkeys, and workload tokens. All 15 cases passed at `5797ce0`. With a revoked session, billing refused a fresh gateway request with HTTP 401. During an issuer outage, billing returned HTTP 503. The MCP caller saw `unavailable` in both cases. [Read the results and reproduce the run](https://copyleftdev.github.io/veil-sdk/authentication-gym/#read-a-verified-run)

A protected fill has two observable outcomes. The model can choose the field without seeing the secret, and the approved field receives the exact value. The browser gym checks both, then has the page copy the filled value into a visible row and a preview field. It records the next model request and repeats the walk with a different secret. Both runs must produce the same model requests and preserve the public rows. [Reproduce the post-fill test](sdk/docs/testing-philosophy.md#delayed-browser-echoes)

A separate trial checks the next model turn after a server rejects a login and echoes the submitted password in an error banner. The judge must still see the error and the Retry control. The gym then checks a raw Chromium accessibility tree and a screenshot region while the page clears and restores the value. A one-glyph password change must change the painted pixels and leave every serialized judge request identical. [Reproduce the validation error](sdk/docs/testing-philosophy.md#a-validation-error-after-submission)

The gym also replaces fields during a provider read and drops browser acknowledgments to test when a single-use grant can be retried.

The scripted Tower repeats 21 scenarios across 200 seeds and records known limits separately from regressions. From `sdk/`, run `cargo test --locked -p veil-gym --test climb` to reproduce the sweep. [Read the testing philosophy](https://copyleftdev.github.io/veil-sdk/testing-philosophy/) · [Inspect the harness](sdk/crates/veil-gym/tests/climb.rs)

<details>
<summary>See an earlier 15-scenario Tower run</summary>

![An earlier veil-climb run with eleven cleared scenarios and four named residuals](docs/assets/veil-climb.svg)

</details>

Every SDK crate is gated: fmt, clippy (`-D warnings`), tests, and a bounded mutation sweep at zero
survivors (the gym is the bench over them, held to fmt/clippy/tests).

[Open the documentation site](https://copyleftdev.github.io/veil-sdk/), [browse the Markdown documentation](docs/README.md) or [configure a workflow policy](sdk/docs/sensitivity-policy.md).
