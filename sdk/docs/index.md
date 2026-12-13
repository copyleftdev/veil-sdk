---
search_title: "VEIL SDK | Keep vault secrets out of LLM prompts"
description: "Let an agent use a vault secret through a handle and a scoped grant. Explore browser fills, MCP lookups, fill diagnostics, and local document views."
---

<section class="trace-intro" markdown="1">
<div markdown="1">

# Keep vault secrets out of LLM prompts.

</div>
<div markdown="1">

An agent can use a secret through VEIL without seeing its value. The model works with a handle. A grant tells trusted code who may use the value, for which operation, and where to deliver it.

The SDK can also produce a fill log or status image and export approved text from local documents.

[Explore SDK capabilities](capabilities.md) · [See what the model sees](#what-does-the-model-see) · [Try a local run](quickstart.md)

</div>
</section>

<section class="execution-trace" id="gateway-execution" aria-labelledby="trace-heading">
<div class="trace-stage">
<header class="trace-header">
<h2 id="trace-heading">Two callers. One grant.</h2>
<a href="#compare-runs">Skip trace ↓</a>
</header>
<p class="trace-lead">Two gateway processes try the same invoice handle. Scroll to see which one reaches billing.</p>
<figure class="trace-map">
<img src="assets/gateway-trace.svg" width="1300" height="244" alt="Two calls reach one SQLite writer. The first checks the grant, reads Vault, commits and reaches billing. The other sees the spent grant.">
</figure>
<dl class="trace-registers" hidden>
<div><dt>Process <b class="marker-a">A</b></dt><dd data-a></dd></div>
<div><dt>Process <b class="marker-b">B</b></dt><dd data-b></dd></div>
<div><dt>Grant row</dt><dd><code>spent</code> = <span data-bit></span></dd></div>
</dl>
<nav class="trace-controls" aria-label="Execution trace steps" hidden></nav>
<ol class="trace-steps">
<li data-a="request" data-b="request"><h3>Two processes present the same handle</h3><p>A and B call <code>invoice_status</code> for the same tenant and member. Their handle points to one grant row. The account ID and bearer stay in Vault. In this run, A reaches SQLite first.</p></li>
<li data-a="owns writer" data-b="waiting"><h3>A takes the writer lock. B waits.</h3><p>A runs <code>BEGIN IMMEDIATE</code>. SQLite admits one writer at a time for this file, so B waits at the same instruction. A reads the grant row and finds <code>spent = 0</code>.</p></li>
<li data-a="reading Vault" data-b="waiting"><h3>Check on both sides of the Vault read</h3><p>A holds the writer while Rust’s <code>authorize</code> checks the subject, destination, contract digest, and lease. A reads the pinned Vault record and checks again. The lease could have expired during the read.</p></li>
<li data-a="committed" data-b="can acquire"><h3>Commit the bit and release the writer</h3><p>A sets <code>spent = 1</code>. Committing makes that bit visible to B and releases the writer. The grant is already spent even if billing has received nothing.</p></li>
<li data-a="paid" data-b="lease_consumed"><h3>One HTTP request reaches billing</h3><p>A sends the account in the POST body and the bearer in the authorization header. The gateway returns the allowed status <code>paid</code>. B sees <code>lease_consumed</code> before it can read Vault. After commit, B’s refusal and A’s HTTP response can arrive in either order.</p></li>
</ol>
</div>
</section>

<section class="hero" id="compare-runs" markdown="1">
<div class="intro" markdown="1">

## Compare protected operations

The invoice and shipment tools use the gateway transaction above with different HTTP contracts. The browser worker checks the measured form before it fills an approved field. Follow each run to see what reaches the destination.

[Run the MCP gateway](mcp-gateway.md) [Try a browser fill](quickstart.md)

</div>
<figure class="plate" markdown="1">
<fieldset class="run-picker" hidden>
<legend>Choose a run</legend>
<label><input type="radio" name="handoff-run" value="invoice" checked>Invoice lookup</label>
<label><input type="radio" name="handoff-run" value="shipment">Shipment lookup</label>
<label><input type="radio" name="handoff-run" value="browser">Browser fill</label>
</fieldset>

![Three planes of a protected operation. The caller sees a handle, trusted code checks the grant, and the approved destination receives the private value.](assets/handoff.svg)

<figcaption><span data-run-title>Protected operation</span><strong data-phase>The approved destination receives the value</strong></figcaption>
<div class="film-controls" hidden>
<button type="button" data-replay>Replay</button>
<label for="run-progress">Run progress</label>
<input id="run-progress" type="range" min="0" max="100" value="100">
</div>
</figure>
</section>

<section class="proof" aria-labelledby="what-does-the-model-see" markdown="1">

<span id="what-crossed-the-boundary"></span>

## What does the model see?

On VEIL’s protected path, the raw secret stays out of the model request and tool result. Here’s what observers on each side record in two successful runs.

<div class="proof-example" markdown="1">

### Browser fill

<dl>
<div><dt>Model view</dt><dd>The model selects a field and a handle. On the next turn, the field value reads <code>[filled]</code>.</dd></div>
<div><dt>Approved field</dt><dd>The field receives the exact synthetic secret. An independent Chromium connection verifies its value and counts one write.</dd></div>
</dl>

The harness repeats the fill with a secret of a different length. The field contents change. The complete requests sent to the model match byte for byte. [Inspect the paired runs](boundary-review.md#what-changes-when-the-secret-changes)

</div>
<div class="proof-example" markdown="1">

### MCP invoice lookup

<dl>
<div><dt>Model view</dt><dd>The tool call carries an invoice handle. Its result is the allowed status <code>paid</code>.</dd></div>
<div><dt>Billing service</dt><dd>Billing receives the private account ID in the request body and the bearer credential in the authorization header.</dd></div>
</dl>

The gym checks the MCP transcript for the synthetic secrets and verifies the receipt at billing. The approved run records one Vault read and one billing request. [Inspect the invoice run](run-the-protocol-gym.md#follow-one-invoice-lookup)

</div>

**Where this guarantee ends.** The approved destination receives the value. For a fill log or status image, export the worker’s bounded event. Raw screenshots and application logs still have their own path. [Export diagnostics and local document views](private-outputs.md)

</section>

## What happens after a session is revoked?

A VEIL grant authorizes the gateway to call billing. Billing still checks the bearer token. In the auth gym, an invoice lookup returned `paid` while the session was active. After revocation, a fresh grant reached billing, billing returned HTTP 401, and the agent received `unavailable`. [Inspect the authentication gym results](authentication-gym.md#read-a-verified-run)

<span id="how-we-test-a-protected-fill"></span>

## How we test delivery

If billing receives a lookup and the reply is lost, the protocol gym retries the handle and checks that billing recorded exactly one delivery. If a browser writes a password and then loses the acknowledgment, the worker sees a timeout. Our gym checks the field through a separate browser connection and retries with the same grant. Across both attempts, the provider should be read once and the password written once.

VEIL runs its checks on GitHub Actions. GitHub’s CodeQL scans the code, Google’s OSV-Scanner checks dependencies, and the zizmor project’s action audits our workflows. For the Cloudflare adapter, we use Cloudflare’s Miniflare to rotate a synthetic secret and verify that the next read returns its new value. The live badges link to our run logs.

[Read our testing philosophy](testing-philosophy.md) · [View security checks](testing-philosophy.md#security-checks)

## What does your agent need to do?

For an HTTP lookup, the [MCP gateway](mcp-gateway.md) lets an agent call a tool by handle while the gateway reads the account and bearer credential from Vault.

| Workflow | How to use VEIL |
| --- | --- |
| Look up a shipment | Bind a grant to the shipping endpoint, the private customer field, and the allowed result `shipped`. [Inspect the shipment contract](https://github.com/copyleftdev/veil-sdk/blob/35adcd3c59fe85411ed18f43f8c3a4a01747bb43/sdk/scripts/protocol_gym/scenarios.py#L100-L101) |
| Look up a support case | Register the case reference and approve the search form. Check that the adapter received the reference and the judge never saw it. [Run the case lookup](quickstart.md#try-one-fill-locally) |
| Read dispatch notes | Withhold a private lot number wherever it appears in the projected request. Check that a similar public product code stays readable. [Define a value pattern](sensitivity-policy.md#choose-how-to-recognize-a-value) |
| Work with research records | Mark the participant alias field as sensitive. Inspect the judge’s instructions for copies of its value. [Test a field rule](sensitivity-policy.md#verify-a-custom-rule-with-the-python-binding) |
| Sign in to a supplier portal | Register a reference to a password in a vault and authorize a fill into the approved sign-in form. [Connect a secret provider](register-a-provider.md) |

For healthcare integrations, the [PHI case study](medical-phi.md) shows which synthetic identifiers the tests cover and what a combination of displayed fields can reveal.

Use the Rust SDK to run the worker, or call the privacy core from Python or C. [Use VEIL in your application](quickstart.md#use-veil-in-your-application) · [Run the provider gym](run-the-provider-gym.md)
