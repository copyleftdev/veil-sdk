---
search_title: "Testing philosophy | VEIL SDK"
description: "See how VEIL tests who saw a secret, where it went, and whether a grant can be reused. Reproduce the evidence and inspect the limits of each check."
---

# Testing philosophy

If a worker loses its reply, is it safe to retry? Count what happened at each end of the handoff. The gym watches the provider, the grant, and the destination independently.

Scroll through three trials of the same browser fill, then three places a gateway can stop during an invoice lookup. Each chapter starts with a fresh trial. The diagram shows what the observers recorded on the first attempt.

<div class="walk review-walk" markdown="1">
<figure class="signal" markdown="1">

![In the first browser trial the form changes before the read. The provider records zero reads, the grant check refuses the fill, and the field records zero writes.](assets/test-states.svg)

<figcaption><span data-counter>Browser fill</span><strong data-title>Refuse before the read</strong></figcaption>
<nav class="signal-controls" hidden aria-label="Test walkthrough chapters">
<button type="button" data-back aria-label="Previous chapter">←</button>
<div class="step-links"></div>
<button type="button" data-forward aria-label="Next chapter">→</button>
</nav>
</figure>
<div class="chapters" markdown="1">

<section class="chapter" markdown="1">

## Refuse before the read

A grant approves a particular form. Change the form before the worker checks it and the worker reports `StalePage` at `BeforeRead`. The provider records **zero reads**. An independent Chromium connection confirms that the field stayed empty and received **zero writes**.

</section>
<section class="chapter" markdown="1">

## Recheck after the read

Now change the form while the provider is returning the value. The first check passed, so the provider records **one read**. The second check catches the change before assignment. The refusal moves to `AfterRead` and the field still records **zero writes**.

</section>
<section class="chapter" markdown="1">

## Release to the field

Keep the approved form stable. Both checks pass. The provider records **one read** and the field records **one write** of the exact synthetic value. On the next turn the model sees `[filled]`.

The harness repeats each browser trial with a different secret of a different length. It checks that the complete model requests match byte for byte across the pair. [Inspect the paired trials](boundary-review.md#what-changes-when-the-secret-changes)

</section>
<section class="chapter" markdown="1">

## Stop before the commit

Switch to a gateway with a single-use grant. Stop the process after Vault returns the credential and before SQLite commits. The ledger still shows the grant as **available**, and billing has **zero receipts**. A fresh gateway can retry the same handle. That retry reads Vault again, returns `paid`, and leaves one receipt.

</section>
<section class="chapter" markdown="1">

## Spend before sending

Stop the gateway one transition later, after SQLite commits and before the HTTP send. The ledger shows **spent**. Billing still has **zero receipts**. Retrying the same handle returns `lease_consumed` without another Vault read. The invoice lookup never reaches billing.

</section>
<section class="chapter" markdown="1">

## Lose the reply after delivery

This time billing receives the lookup and replies before the gateway stops. The ledger again shows **spent** and the retry again returns `lease_consumed`. Billing now has **one receipt** for the approved route, account, and bearer. That receipt distinguishes this outcome from the previous trial. [Reproduce the gateway interruptions](boundary-review.md#what-survives-process-interruption)

</section>
</div>
</div>

The [protocol gym](run-the-protocol-gym.md) also compares the MCP client’s view with what an HTTP service received. In the [authentication gym](authentication-gym.md#read-a-verified-run), the same public `unavailable` result can accompany a billing HTTP 503 during an issuer outage or HTTP 401 after revocation. In Chromium, the gym toggles a filled password to plain text and checks the next model request still omits it. [Inspect the browser’s refusal diagnostics](release-model.md#diagnose-a-refused-fill)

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

With ProVerif 2.05 on your path, run the following from the repository root. In the gateway model the first three verdicts must be true. Its fourth reads `not event(completed) is false` because the verifier found a successful lookup. Missing, unexpected, and inconclusive results fail the check. The **ProVerif models** job runs in **SDK CI and release** on pull requests, pushes to main, protected release tags and manual runs. Security audits repeat the checks on their weekly schedule. CI builds the upstream source using the SHA-256 published in opam. [ProVerif project](https://bblanche.gitlabpages.inria.fr/proverif/) · [Version and source checksum](https://opam.ocaml.org/packages/proverif/proverif.2.05/)

```sh
python3 sdk/scripts/check_proverif.py
```

The second model checks observational equivalence. For a fixed public document shape and fill outcome, substituting one unapproved cell value for another must leave the public outputs indistinguishable. The observer can select the public or withheld path and either diagnostic event. The model represents logs and images as symbols. The package tests and Chromium harness exercise the file parsers and the actual diagnostic bytes. [Private outputs model](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/models/private-outputs.pv)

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
