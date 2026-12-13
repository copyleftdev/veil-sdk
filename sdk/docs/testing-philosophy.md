---
search_title: "Testing philosophy | VEIL SDK"
description: "See how VEIL tests who saw a secret, where it went, and whether a grant can be reused. Reproduce the evidence and inspect the limits of each check."
---

# Testing philosophy

A browser worker times out while filling a password. Should it try again? From the worker’s perspective, a field that never received the password and a field that received it just before the acknowledgment disappeared can look the same. For the person issuing the credential, the difference matters.

We design the gym around questions like this. Each test names a promise, gives the system a chance to break it, and checks the outcome where someone could observe the harm. For a protected fill, that means inspecting what the model saw, what the vault released, and what the receiving field actually got.

For a tool call, we can observe the same handoff on the wire. The [protocol gym](run-the-protocol-gym.md) compares what an MCP client saw with what an HTTP service received, including when the service lost its reply.

A caller can receive `unavailable` for two different reasons. In the authentication gym we check the status emitted by billing itself. HTTP 503 shows that billing could not reach the issuer. HTTP 401 after revocation shows that billing checked and refused the credential. A test that watched only the caller would miss that difference. [Compare the observed responses](authentication-gym.md#read-a-verified-run)

The Chromium gym also follows a password into the next model turn. An independent browser connection confirms the approved field holds the synthetic password and toggles it to plain text. The judge checks that the same control arrives as a textbox with `[filled]` and that the complete request omits the password. The [refusal diagnostics](release-model.md#diagnose-a-refused-fill) cover the other outcome, when a form change stops the fill.

To test whether a different private value changes what the judge sees, the review harness compares complete requests across paired runs. It also checks what survives when a gateway process stops between committing a grant and sending an invoice lookup. [Run the boundary review harness](boundary-review.md)

## Security checks

VEIL runs the following checks in its own GitHub Actions workflows. The tool icons identify the projects we use. The live badges below report the outcomes of VEIL’s runs.

<div class="audit-tools" markdown="1">

- [<span class="audit-symbol codescan" aria-hidden="true"></span>CodeQL](https://github.com/github/codeql-action)<br>
  GitHub’s action scans VEIL’s Rust, Python, JavaScript, and GitHub Actions code for security flaws.
- [![](assets/security/osv-scanner.svg) OSV-Scanner](https://github.com/google/osv-scanner-action)<br>
  Google’s reusable workflow checks locked dependencies against published advisories on pull requests, on `main`, and weekly.
- [![zizmor](assets/security/zizmor.svg)](https://github.com/zizmorcore/zizmor-action)<br>
  The zizmor project’s action audits workflow permissions, action references, and the handling of untrusted inputs.
- [ProVerif](#verify-the-gateway-grant-model)<br>
  VEIL runs a symbolic model of the MCP gateway to check credential secrecy and single-use grant dispatch.
- [<span class="audit-symbol provenance" aria-hidden="true"></span>Artifact attestations](sdk-releases.md#verify-release-provenance)<br>
  Starting with v0.1.3, VEIL uses GitHub artifact attestations to verify the SDK archive and provider replay report against the release tag, commit, and signing workflow.

</div>

### Verify the gateway grant model

Can two calls with the same handle both reach billing? In the model, any number of callers can submit concurrent requests, learn public handles, and vary the subject and contract presented for comparison. For each dispatch, ProVerif checks that a distinct grant was issued earlier for that handle, subject, and contract. It also checks that the public caller cannot learn the private account or bearer, even when the fixture echoes one in its reply. A fourth query requires a witness for a successful lookup so that a gateway which refuses every call fails the check. [Gateway grant model](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/models/gateway-grant.pv)

The model represents the SQLite commit with a private channel that accepts one dispatch per grant. It assumes a trusted launcher, gateway, secret store and billing service, a private transport to billing, and an allowlisted public status. It abstracts the contract digest as an identifier and omits clocks, token validation, crash recovery, and HTTP details. The protocol gym exercises the SQLite and transport implementation. The authentication gym observes what billing accepts during revocation and issuer outages. [Protocol gym](run-the-protocol-gym.md) · [Authentication gym](authentication-gym.md#read-a-verified-run)

With ProVerif 2.05 on your path, run the following from the repository root. The first three verdicts must be true. The last reads `not event(completed) is false` because the verifier found a successful lookup. Missing, unexpected, and inconclusive results fail the check. The **ProVerif gateway grant model** job runs in **Security audits** on pull requests, pushes to main, scheduled runs, and manual runs. CI builds the upstream source using the SHA-256 published in opam. [ProVerif project](https://bblanche.gitlabpages.inria.fr/proverif/) · [Version and source checksum](https://opam.ocaml.org/packages/proverif/proverif.2.05/)

```sh
python3 sdk/scripts/check_proverif.py
```

### Live workflow results

A passing badge means the corresponding VEIL workflow completed successfully. **Security audits** and **SDK CI and release** track `main`. **Verify public release downloads** tracks published releases and checks the downloaded files on a fresh runner. Select a badge to inspect its run history.

<div class="audit-status" markdown="1">

[![Security audits on main](https://github.com/copyleftdev/veil-sdk/actions/workflows/security.yml/badge.svg?branch=main)](https://github.com/copyleftdev/veil-sdk/actions/workflows/security.yml?query=branch%3Amain)
[![SDK and provider tests on main](https://github.com/copyleftdev/veil-sdk/actions/workflows/sdk.yml/badge.svg?branch=main&event=push)](https://github.com/copyleftdev/veil-sdk/actions/workflows/sdk.yml?query=branch%3Amain+event%3Apush)
[![Public release download verification](https://github.com/copyleftdev/veil-sdk/actions/workflows/verify-release.yml/badge.svg?event=release)](https://github.com/copyleftdev/veil-sdk/actions/workflows/verify-release.yml?query=event%3Arelease)

</div>

The SDK workflow includes the Cloudflare adapter test. Cloudflare publishes Miniflare, which runs Workers locally. VEIL’s provider gym uses it to check a deployment binding, rotate a synthetic Secrets Store value, and verify that deleting it makes the value unavailable. [Cloudflare’s Miniflare documentation](https://developers.cloudflare.com/workers/testing/miniflare/) · [VEIL’s Cloudflare test](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/scripts/fixtures/cloudflare/contract.mjs)

## Observe both sides of a handoff

Start with a working case. Give the worker a synthetic secret, authorize one field, and let the judge choose it from a filtered page. Check that the model’s requests omit the secret **and** that the approved field receives the exact value. A worker that refuses every fill would satisfy the first assertion alone. For projection, we also include ordinary instructions or a public reference that the judge needs to complete its task. [Run a protected fill](quickstart.md#try-one-fill-locally)

Then change one fact and predict which side effects should survive. Three cases from the live Chrome suite show why the timing of a change belongs in the test.

| What happens | What the fixture must observe | What happens on retry |
| --- | --- | --- |
| The field is replaced while the vault reads the provider. | One provider read, zero handoffs to the adapter, zero field writes. | The grant is available for a later authorized attempt. |
| The field is replaced after the vault releases the value but before the adapter executes. | One read, one handoff, zero field writes. | The grant is spent. |
| The approved field receives the value and its acknowledgment is lost. | A separate browser observer counts exactly one write across the original attempt and retry. | The spent grant blocks another release. |

The worker’s error alone cannot distinguish the last two rows. The browser fixture can, because it observes assignments independently of the adapter’s acknowledgment. In a deployed application, the caller must reconcile an uncertain outcome before issuing another grant. [Inspect the schedules and replay commands](release-model.md#test-a-change-at-the-release-boundary)

## Choose evidence that fits the claim

| Question | Evidence we use |
| --- | --- |
| Did private text reach the model? | Search the recorded model requests for a synthetic marker. Check that useful public text survived the same projection. [Projection checks](run-the-provider-gym.md#credential-redaction) |
| Did a refusal prevent access to the secret? | Count provider calls and exercise the grant again. The vault suite varies 12 authorization properties on each side of the read, including tenant, field origin, and expiry. [Credential handoff threat model](architecture/evidence.md#threat-model-for-credential-handoff) |
| Did a tool change the approved record? | Inspect a local ticket service’s received requests and stored notes. The approved call changes exactly one ticket. Changing the tenant, ticket, or note must produce zero provider reads and zero service requests. [Ticket service assertions](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/ticket_note.rs) |
| Where does the expected answer come from? | NIST and IETF cryptographic vectors supply both inputs and expected outputs. Published AWS and IETF credential examples supply fixture values. VEIL defines the expected handling of those values. [Golden fixtures and their sources](run-the-provider-gym.md#verify-the-golden-fixtures) |
| Will a vault adapter honor its contract? | Use disposable services and synthetic versions. For native adapters, inspect the value in Chrome. For Cloudflare, exercise the binding in a local Worker. Hosted identities, permissions, and deployment settings still need checks in the target account. [Provider environments and assertions](run-the-provider-gym.md#read-the-result) |

## Read the evidence for a release

Choose your adapter in the [v0.1.1 replay report](replay-evidence.md). Each row links to the tested revision and names the observer that confirmed the first use. For Cloudflare that observer runs inside the Worker. For the three native adapters it reads the password field through a separate Chrome connection. Both paths then try to spend the same grant a second time.

## Check whether the tests notice a regression

The opt-in browser canary runs the clean browser suite, then plants one change at a time in a temporary copy of the SDK. For example, one change drops the acknowledgment **before** the write. The retry test must now fail because the receiver recorded zero writes where it expected one. If the changed code passes, or a different assertion fails, the canary reports failure. With the browser gym prerequisites installed, run `python3 sdk/scripts/browser_canary.py` from the repository root to check those assertions. [Browser canary and its designated assertions](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/scripts/browser_canary.py)

The scripted gym also repeats each scenario across deterministic seeds. A seed varies the portal and fixture values and lets another developer replay the same case. The suite distinguishes a satisfied expectation (`Cleared`), a broken expectation (`Fell`), and a known limit (`Residual`). For example, a site that has legitimately received a value can forward it. The gym records that limit even when every regression check passes. [Scenario scoring and assertions](architecture/evidence.md#score-a-scenario)

## Contribute a case

Describe one authorized outcome and one change that should alter it. Name the synthetic value, who may receive it, and which observer can distinguish success from refusal. Write down the expected reads, writes, or model-visible values before running the case. For a timing failure, keep the smallest failing schedule or seed with the fix so the next run exercises it again.

From the repository root, run the scripted scenarios and the ticket-service cases with Rust and Cargo. The first suite includes the seed sweep. The second starts its own loopback service.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-gym --test climb --test ticket_note
```

The release workflow also runs the live browser and provider suites, builds the documentation, and tests the SDK distribution. The tagged build creates its release draft after those jobs pass. [Release gates](sdk-releases.md) · [Run the provider gym locally](run-the-provider-gym.md)
