---
search_title: "Testing philosophy | VEIL SDK"
description: "See how VEIL tests who saw a secret, where it went, and whether a grant can be reused. Reproduce the evidence and inspect the limits of each check."
---

<header class="testing-intro" markdown="1">

# Testing philosophy

What observation would prove our privacy claim wrong? The gym records what the provider released, what the destination received, and what the model could see.

</header>

Scroll through three browser fills and three gateway decisions. Each trial starts fresh. The diagram shows what happened on the first attempt.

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

## Challenge our own assumptions

Suppose an authorized fill succeeds and the next model request contains no password. It is tempting to call the case closed. But the page might echo the value three clicks later. A filter that hides the entire page could also earn a passing result while making the agent useless.

We write down what would disprove the claim before running the trial. In the delayed-echo case, the approved field must receive the exact synthetic secret once. A separate browser connection must confirm that the page echoed it. The judge must still see the ordinary queue rows. We repeat the same sequence with a different secret and compare every model request. A difference in any later request counts as a failure, even if a search for the literal secret finds nothing. [Delayed browser echoes](#delayed-browser-echoes)

We challenge the test itself, too. During development we deliberately marked one synthetic secret as public. The browser test failed on the first request that carried the echo. That tells us the observer was looking in the right place. The CI browser canary applies the same principle to planted changes and checks which assertion failed. [How we test the tests](#check-whether-the-tests-notice-a-regression)

A two-node case makes a failure easy to explain. A 100,000-node cascade gives a late replay room to hide. A fresh seed explores another arrangement within the rules we wrote. When a claim extends to screenshots or service logs, it needs an observer there, too. When a run finds a counterexample, keep the seed and revision, then turn the smallest case that still fails into a regression test. [Seeded cascades and replay](#seeded-cascades)

## Security checks

VEIL runs the following checks in its own GitHub Actions workflows. The tool icons identify the projects we use. The live badges below report the outcomes of VEIL’s runs.

<div class="audit-tools" markdown="1">

- [<span class="audit-symbol codescan" aria-hidden="true"></span>CodeQL](https://github.com/github/codeql-action)<br>
  GitHub’s action scans VEIL’s Rust, Python, JavaScript, and GitHub Actions code for security flaws.
- [![](assets/security/osv-scanner.svg) OSV-Scanner](https://github.com/google/osv-scanner-action)<br>
  Google’s reusable workflow checks locked dependencies against published advisories on pull requests, on `main`, and weekly.
- [![zizmor](assets/security/zizmor.svg)](https://github.com/zizmorcore/zizmor-action)<br>
  The zizmor project’s action audits workflow permissions, action references, and the handling of untrusted inputs.
- [![OpenSSF Scorecard for VEIL SDK](https://api.scorecard.dev/projects/github.com/copyleftdev/veil-sdk/badge)](https://scorecard.dev/viewer/?uri=github.com/copyleftdev/veil-sdk)<br>
  On pushes to `main` and weekly, Scorecard assesses repository practices such as dependency pinning and code review. Maintainers can review individual findings in GitHub code scanning. The aggregate score is advisory. [Inspect the workflow runs](https://github.com/copyleftdev/veil-sdk/actions/workflows/scorecard.yml)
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

### Fuzzing the sensitivity policy

ClusterFuzzLite exercises the Rust policy parser and classifier with synthetic field names and rules. For each valid policy, a sensitive match must withhold the value. Changing the fallback to `default withhold` must preserve matched decisions and withhold unmatched fields. The corpus includes an exact sensitive field, an unmatched field and a field covered by both an exact rule and a glob. CI runs a one-minute fuzzing campaign on changes to the target and weekly on the default branch. [Policy fuzz target](https://github.com/copyleftdev/veil-sdk/blob/main/fuzz/fuzz_targets/policy.rs) · [Fuzzing runs](https://github.com/copyleftdev/veil-sdk/actions/workflows/policy-fuzzing.yml)

## Observe both sides of a handoff

Start with a working case. Give the worker a synthetic secret, authorize one field, and let the judge choose it from a filtered page. Check that the model’s requests omit the secret **and** that the approved field receives the exact value. A worker that refuses every fill would satisfy the first assertion alone. For projection, we also include ordinary instructions or a public reference that the judge needs to complete its task. [Run a protected fill](quickstart.md#try-one-fill-locally)

Then change one fact and predict which side effects should survive. Three cases from the live Chrome suite show why the timing of a change belongs in the test.

| What happens | What the fixture must observe | What happens on retry |
| --- | --- | --- |
| The field is replaced while the vault reads the provider. | One provider read, zero handoffs to the adapter, zero field writes. | The grant is available for a later authorized attempt. |
| The field is replaced after the vault releases the value but before the adapter executes. | One read, one handoff, zero field writes. | The grant is spent. |
| The approved field receives the value and its acknowledgment is lost. | A separate browser observer counts exactly one write across the original attempt and retry. | The spent grant blocks another release. |

The worker’s error alone cannot distinguish the last two rows. The browser fixture can, because it observes assignments independently of the adapter’s acknowledgment. In a deployed application, the caller must reconcile an uncertain outcome before issuing another grant. [Inspect the schedules and replay commands](release-model.md#test-a-change-at-the-release-boundary)

### Check outgoing requests after an approved fill

What happens after the worker writes a private reference into an approved form? The egress gym arms the Chromium adapter’s page gate with a synthetic reference and one allowed origin. It checks three POSTs against receipts collected by two local HTTP servers.

| Browser action | Expected receiver evidence |
| --- | --- |
| Submit the filled form via `fetch` to its approved action | The first server receives exactly one POST containing the reference. |
| Send the same synthetic marker to the second origin | The browser reports a block and the second server records zero POSTs. |
| Send a public value to the same route on the second origin | The second server receives exactly that public value. This confirms the route was reachable. |

The gym repeats the trial with a fresh value and compares both model requests and the full egress diagnostic across runs. The diagnostic records origin, method, and whether the request carried the marker. A separate list identifies blocked attempts. An attempted request in the diagnostic alone cannot establish delivery.

This test covers an explicitly armed, document-local gate and literal markers in `fetch` POSTs. Browser-wide network policy, HTTP redirect chains, and credential expiry require separate evidence. Run the case from `sdk/` with Chromium available.

```sh
cargo test --locked -p veil-gym --features browser --test browser post_fill_egress
```

### Delayed browser echoes

An approved form receives a synthetic secret once. The gym exercises both password and ordinary text fields. On the input event, the fixture immediately copies the filled value into a visible queue row and a read-only preview field. Before the worker observes the page again, a separate Chromium connection checks both raw field values and the rendered page text. On the very next judge request, the row must read `[withheld]`, the preview must read `[filled]`, and the other 95 rows must remain readable.

The first click clears both echoes. Several clicks later, the page echoes the same value among 96 public queue rows, moves it into the page title, clears it for one observation, then replays the cached value as a field label. Fixed schedules cover the first, middle, and last rows. Each run adds a seeded row and delay and generates a fresh pair of synthetic values for every schedule.

The scripted judge records every request the worker hands it. For each schedule, a second run uses a different synthetic secret. The complete request sequences must match, including the turns when the echo disappears and returns. This checks the worker’s structured observations. Applications that attach raw DOM captures, screenshots, or external logs to a model request introduce separate inputs.

In the CI artifact `cascade-histories`, `browser.json` records the field type, row, delay, request and receipt counts, and whether the paired transcripts matched. `browser-parameters.json` records the seed and revision. To reproduce a schedule set, check out that revision, set `VEIL_CASCADE_SEED` to the recorded seed, and run the command below. Both reports use browser generator version 2. [Candidate evidence checks](sdk-releases.md#mutation-and-candidate-evidence)

Run the case from `sdk/` with the browser gym’s Chromium installation:

```sh
cargo test --locked -p veil-gym --features browser --test browser delayed_canary
```

### A validation error after submission

A login page can echo a password after the original form is gone. In this Chromium trial the worker fills a synthetic password and clicks Submit. A loopback server receives the native POST and returns HTTP 422 with the submitted value in a visible error banner. A separate browser connection waits for the response page to render and checks its HTTP status and banner text before the worker takes its next turn.

| Observer | Required result |
| --- | --- |
| Form destination | Exactly one POST contains the password chosen for that run. |
| Browser witness | The alert displays `Validation failed` followed by that same password. |
| Scripted judge | The next request shows `Validation failed`, `[withheld]`, and a visible `Retry` control. No request contains the canary. |

After the judge clicks Retry, a review screen shows the same public instructions and Next button for six turns. The page first clears the echo, then writes it only to the button’s accessibility description, only to canvas pixels, and then to both. It clears both again and restores them from the original receipt.

| Channel | What the gym checks |
| --- | --- |
| Chromium accessibility tree | A separate DevTools connection reads the Next button’s computed description. The exact canary must appear on the designated turns and be absent from the entire tree on the others. |
| Screenshot | Chromium captures the canvas region. The gym decodes the PNG and compares every pixel with a separately drawn reference for the expected password or blank region. |
| Worker and diagnostics | Every judge request still exposes the public instructions and control for its turn. Changing the password must leave all nine serialized requests, the acknowledgment log, and its PNG and SVG status images identical. |

Three fresh browser sessions use the original synthetic password, a same-length variant with one changed glyph, and a different-length password. The painted pixels must change for each variant. Two planted fixture faults separately suppress the accessibility description and the drawn text. Each must fail its own witness assertion, even though the judge transcript stays clean. A third fault changes only the Next button’s focus for the one-glyph variant. The full request comparison must catch that difference even though no password appears in the request.

The test also exercises a sample host that needs image and accessibility attachments. A second Chromium process draws a small view using only the projected page text and button label. For each of the seven turns from the validation banner onward, the host captures a PNG and exports accessible text and button names. Moving from the error to the review screen must change the PNG and expose the new instructions and control. Changing the password must preserve the exact PNG bytes and accessibility records on every corresponding turn. [Inspect the sample host and capture witnesses](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/browser/capture_witness.rs)

The original page’s raw tree and screenshot serve as local witnesses. CI publishes the seed, revision, phases, counts and transcript verdict. A host that attaches its own full-page pixels or accessibility tree to a model request has an additional output path to test.

From `sdk/`, run the following command. To reproduce a CI run, check out its revision and use the `seed` from `cascade-histories/post-submit.json` as `VEIL_CASCADE_SEED`.

```sh
cargo test --locked -p veil-gym --features browser --test browser post_submit
```

### Seeded cascades

The projection gym runs a two-node case, a 100,000-node chain, and a randomly sized graph between those limits. In the long chain, every node receives its predecessor’s value. Only a randomly placed row and the final row echo the secret. In the variable graph, a node can forward its predecessor’s value, clear it, or replay an older receipt. The last node replays the original receipt.

Every node passes through the SDK projection in batches of up to 128 rows. The gym checks the public text, the withheld values, and equality across the two trials. These are in-memory nodes. The Chromium case above covers actual browser actions.

Each test starts with a 256-bit operating-system seed and uses ChaCha20 to generate its cases. To see the seed on a successful run, use `--nocapture`. To replay, set `VEIL_CASCADE_SEED` to the printed 64 hexadecimal digits and rerun the same command on the same revision. Set `VEIL_CASCADE_NODES` to choose the variable graph size.

```sh
cargo test --locked --release -p veil-gym --test cascade -- --nocapture
```

### Walk an existing synthetic portal

A component test can isolate one handoff. A portal walk can tell us whether a value reappears several pages later. The optional Ascent walk uses the intent engine’s own portal image and server-side grader. Testcontainers starts a fresh instance for each walk, waits for its health endpoint, and removes it afterward.

On floor one, seed `0x5`, a trusted driver signs in, chooses an area, completes a request, and confirms it. At seven checkpoints it passes the live Chrome observation through VEIL’s production projection. The browser must see the synthetic member ID again on the review page. The projected request must preserve the public review heading and omit the private fixture values. Independently, the portal ledger must record all four scenes as cleared. The grader supplies synthetic inputs to the driver and stays outside the model-visible request.

<figure id="ascent-walkthrough" class="ascent-walkthrough">
  <video controls playsinline preload="none" width="1280" height="680" poster="assets/walks/ascent.webp" aria-label="Compare the Chromium portal and VEIL’s projected request from sign-in to confirmation" aria-describedby="ascent-caption">
    <source src="assets/walks/ascent.mp4" type="video/mp4">
    <track kind="captions" src="assets/walks/ascent.vtt" srclang="en" label="English">
    <a href="assets/walks/ascent.mp4">Watch the Ascent walkthrough</a>
  </video>
  <figcaption id="ascent-caption">Follow the same request from sign-in to confirmation. On the left, Chromium shows the synthetic portal. On the right, each of seven checkpoints shows an excerpt from the latest projected request. Watch the member ID move from a form field to plain text on the review page. Its projection changes from <code>[filled]</code> to <code>[withheld]</code>. <a href="assets/walks/ascent.mp4">Open the video</a> · <a href="assets/walks/ascent.gif" download>Download the GIF</a> · <a href="assets/walks/ascent.webp">Inspect the review snapshot</a></figcaption>
</figure>

With Docker, Chromium, uv, and a local Ascent image that serves port 8080, run from `sdk/`:

```sh
cargo build --locked --release -p veil-ffi
VEIL_CHROME=/path/to/chrome uv run scripts/ascent_walk.py --image veil-ascent:local
```

To regenerate the walkthrough from a passing run, install FFmpeg and add `--media-dir docs/assets/walks` to the command.

Set `VEIL_FFI_LIB` to the library from that build if it is outside the Python binding’s search path. This walk exercises projection. The browser handoff tests above exercise the worker’s grant and vault checks. For another portal, choose a replayable starting state, a later page where private data actually reappears, and a destination receipt that the scripted driver cannot award itself.

## Choose evidence that fits the claim

| Question | Evidence we use |
| --- | --- |
| Did private text reach the model? | Search the recorded model requests for a synthetic marker. Check that useful public text survived the same projection. [Projection checks](run-the-provider-gym.md#credential-redaction) |
| Did a refusal prevent access to the secret? | Count provider calls and exercise the grant again. The vault suite varies 12 authorization properties on each side of the read, including tenant, field origin, and expiry. [Credential handoff threat model](architecture/evidence.md#threat-model-for-credential-handoff) |
| Did a tool change the approved record? | Inspect a local ticket service’s received requests and stored notes. The approved call changes exactly one ticket. Changing the tenant, ticket, or note must produce zero provider reads and zero service requests. [Ticket service assertions](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/ticket_note.rs) |
| Where does the expected answer come from? | NIST and IETF cryptographic vectors supply both inputs and expected outputs. Published AWS and IETF credential examples supply fixture values. VEIL defines the expected handling of those values. [Golden fixtures and their sources](run-the-provider-gym.md#verify-the-golden-fixtures) |
| Will a vault adapter honor its contract? | Use disposable services and synthetic versions. For native adapters, inspect the value in Chrome. For Cloudflare, exercise the binding in a local Worker. Hosted identities, permissions, and deployment settings still need checks in the target account. [Provider environments and assertions](run-the-provider-gym.md#read-the-result) |

## Read the evidence for a release

Use the provider replay report for the commit or release you are assessing. Each row identifies its fixture, the observer that checked delivery and the replay outcome. Browser cases use a separate Chromium connection. The Cloudflare case checks the value inside the Worker. [Current contracts and archived release evidence](replay-evidence.md)

## Test what an email classifier can still decide

A projector that hides an entire payment request can pass a secret scan. The email gym checks both sides of that failure. It scans the complete binding result for planted private values and runs the same offline classifier on raw and projected mail. Nine held-out synthetic messages cover payment requests and routine mail. Both verdicts must agree with the fixture, and the absolute change in payment probability must stay within 0.05. This is a regression threshold for this classifier. A deployment needs its own evaluation on representative mail.

A second check generates 48 pairs per seed. Only the private value changes within a pair. Both members must produce the same expected subject, body, optional sender and rule counts. The generator exercises labels, credential assignments, registered handles, format patterns, dictionary exclusions and email addresses. It swaps the discovery field, repeats echoes, and checks that a discovered credential or labeled value does not persist into a fresh request. Three controls deliberately expose a synthetic word, suppress public text, or remove a rule count. Each must trigger its designated failure.

From the repository root, build the Linux binding and run a campaign. Add `--seed` with the 64-digit hex string from an earlier run to reproduce its pairs.

```sh
cargo build --locked --release --manifest-path sdk/Cargo.toml -p veil-ffi --target-dir sdk/target
PYTHONPATH=sdk/bindings/python VEIL_FFI_LIB="$PWD/sdk/target/release/libveil_ffi.so" \
  python3 sdk/bindings/python/tests/test_email_projection.py --report /tmp/veil-email.json
python3 sdk/scripts/test_assurance_manifest.py --email-only /tmp/veil-email.json "$(git rev-parse HEAD)"
```

Pull requests run the campaign through the C ABI and check its report against the required cases. The extracted SDK bundle repeats the pairs with a fixed seed. The release verifier requires evidence from the candidate commit, including both probabilities for each fixture, the pair counts, seed and detected controls. [Email projection contract](sensitivity-policy.md#project-a-plaintext-email) · [Mutation campaign](sdk-releases.md)

### What survives an email cascade?

A reply can quote a projected email, a forward can quote it again, and a delayed replay can bring an older copy back after the working message has been cleared. The email cascade gym sends the same nine classifier fixtures through the Python binding at every hop. A reply and a chain of forwards both start from the received message. The host joins their projected bodies, archives the result, projects a blank working message, then replays the archive with a newly labeled echo of the original private word.

Each fixture runs twice with different synthetic private words. At each hop the gym scans the complete binding result for canaries. Public markers identify both branches and their order. At each nonempty hop the projected verdict must match the expected class, with a probability change of at most 0.05 against the corresponding raw history. The two runs must also produce identical sequences of model requests and host reports. Three planted faults challenge those checks by dropping one branch at the join, leaking a word on replay, or erasing the replay’s decision language.

Pull requests use one to five forwards per thread. Weekly runs and full release rehearsals use sixteen to forty. The seed controls forward depth, join order and the private words. With the Linux binding built as above, reproduce a run from the repository root using the seed and tier recorded in its CI artifact. Omit `--seed` to explore a fresh history.

```sh
PYTHONPATH=sdk/bindings/python VEIL_FFI_LIB="$PWD/sdk/target/release/libveil_ffi.so" \
  python3 sdk/bindings/python/tests/test_email_cascade.py --tier deep --report /tmp/email-cascade.json
python3 sdk/scripts/test_assurance_manifest.py --email-cascade /tmp/email-cascade.json "$(git rev-parse HEAD)" deep
```

The report records the revision, seed, hop counts, paired transcript comparison, control outcomes and largest probability change per fixture. Message bodies and private words stay out of the artifact.

## Check whether the tests notice a regression

The CI browser canary runs the clean browser suite, then plants one change at a time in a temporary copy of the SDK. For example, one change drops the acknowledgment **before** the write. The retry test must now fail because the receiver recorded zero writes where it expected one. If the changed code passes, or a different assertion fails, the canary reports failure. With the browser gym prerequisites installed, run `python3 sdk/scripts/browser_canary.py` from the repository root to check those assertions. [Browser canary and its designated assertions](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/scripts/browser_canary.py)

The scripted gym also repeats each scenario across deterministic seeds. A seed varies the portal and fixture values and lets another developer replay the same case. The suite distinguishes a satisfied expectation (`Cleared`), a broken expectation (`Fell`), and a known limit (`Residual`). For example, a site that has legitimately received a value can forward it. The gym records that limit even when every regression check passes. [Scenario scoring and assertions](architecture/evidence.md#score-a-scenario)

## Contribute a case

Describe one authorized outcome and one change that should alter it. Name the synthetic value, who may receive it, and which observer can distinguish success from refusal. Write down the expected reads, writes, or model-visible values before running the case. For a timing failure, keep the smallest failing schedule or seed with the fix so the next run exercises it again.

From the repository root, run the scripted scenarios and the ticket-service cases with Rust and Cargo. The first suite includes the seed sweep. The second starts its own loopback service.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-gym --test climb --test ticket_note
```

The release workflow also runs the live browser and provider suites, builds the documentation, and tests the SDK distribution. The tagged build creates its release draft after those jobs pass. [Release gates](sdk-releases.md) · [Run the provider gym locally](run-the-provider-gym.md)

## Turn an integration finding into a portable test

The form gym uses a synthetic dispatch form on loopback. Changing a session parameter leaves the approved submission route intact. Changing only the destination’s queue parameter makes the same saved grant refuse. The gym also changes a hidden routing field on a native GET form and changes the page URL under a JavaScript submit handler. Both changes invalidate their respective fingerprints. A second browser connection checks which input received the value when labels reference other controls or become ambiguous.

The projection tests pair ordinary interaction state with private synthetic values. They check that the model can still choose a dropdown, see a required field, and read its instructions while private values stay withheld. From `sdk/`, run both suites with Chromium installed.

```sh
cargo test --locked -p veil-gym --test credential_discovery
cargo test --locked -p veil-gym --features browser --test browser form_contract
```

### A browser-external destination policy for loopback deployments

The optional Linux profile starts a browser runner in a fresh network namespace with only loopback. Before any browser starts, the trusted launcher installs an nftables output policy with two approved IPv4 TCP destinations. Port 18101 hosts the application that may receive the authorized form value. Port 18102 hosts explicitly permitted public traffic. The policy then starts the runner as the invoking user with no capabilities. Setup failure stops the launch. This works at the IP layer outside the document and survives page navigation and browser restarts within that namespace. [Linux network namespace reference](https://man7.org/linux/man-pages/man7/network_namespaces.7.html)

The CI fixture uses a different listening port as an independent witness for refused requests. Across two fresh Chromium sessions it checks the exact form body at the application, successful public fetches from a page and a service worker, a redirect from the approved application to the refused port, direct navigation, and an independent UDP receiver. The evidence contains counts and outcomes. Review the [launcher and kernel policy](https://github.com/copyleftdev/veil-sdk/tree/main/sdk/deployment/loopback-egress) and the [profile workflow](https://github.com/copyleftdev/veil-sdk/blob/main/.github/workflows/external-egress.yml) for the executable contract.

This profile trusts the host kernel, launcher, runner and listeners. Only trusted services may bind the permitted ports. The public endpoint is an allowed recipient of traffic and must enforce its own data policy. The kernel rule has no knowledge of HTTP paths or request contents. The SDK's grant check still controls the initial handoff. A legitimate recipient can retain plaintext. Files, screenshots, logs, filesystem Unix sockets, inherited external connections and host-side agents are outside this IP policy. Launch without inherited network descriptors or external debugging connections. Remote DNS, internet HTTPS and arbitrary cloud endpoints require a separately qualified deployment.

### Replaying paired histories

The projection history campaign compares every model-visible request across two runs with different synthetic values, lengths and Unicode representations. Histories join up to two parents, feed up to three later nodes, clear an observation, replay past values and switch the session's tenant vocabulary. Public queue labels must remain visible. Two deliberately damaged outputs check that the oracle detects a leaked value and a lost public label. This bounded synthetic campaign complements the 100,000-node Rust cascade.

Every PR exercises a fixed case, two saved seeds and a newly generated pair of histories. The weekly job adds sixteen 512-node histories. Its JSON records the source revision, generator version, seed, topology, size and outcome per case. Before evaluating a case the runner saves its exact history. On an oracle failure it removes groups of nodes, then single nodes, retaining a smaller history that triggers the same finding. Replay the retained artifact against the recorded revision:

```sh
cargo build --locked --release --manifest-path sdk/Cargo.toml -p veil-ffi
VEIL_FFI_LIB="$PWD/sdk/target/release/libveil_ffi.so" python3 sdk/scripts/cascade_histories.py --replay projection.json --report replay.json
```

Chromium runs four bounded schedules in pairs across fresh browser processes. The browser report counts judge requests and field receipts. A raw DOM witness independently checks the delayed row, title and label echoes. The protocol pair uses two pinned Vault versions, opens a fresh MCP process with the same ledger and checks HTTP destination receipts. It compares the full parsed MCP messages with only the issued random handle canonicalized in tool-call arguments. The projection graph size counts synthetic nodes. Browser observations, MCP messages and HTTP receipts are reported in their own units.
