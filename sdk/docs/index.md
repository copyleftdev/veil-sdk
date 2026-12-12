---
search_title: "VEIL SDK | Keep vault secrets out of LLM prompts"
description: "Keep passwords and private identifiers out of LLM prompts. Let a Rust browser worker verify the destination and fill the approved field from your vault."
---

<section class="hero" markdown="1">
<div class="intro" markdown="1">

# Keep vault secrets out of LLM prompts.

A browser agent needs a password to sign in. The LLM can choose the field using a filtered view of the page. VEIL checks the form’s destination and fills the approved field from your vault. The same handoff works for a case reference or shipment ID.

[Explore the architecture](architecture.md) [Run a local fill](quickstart.md)

</div>
<figure class="plate" markdown="1">

![Three layers of a fill. The model sees a field, the worker checks its grant, and the approved browser field receives the value.](assets/handoff.svg)

<figcaption><span>Protected fill</span><strong data-phase>Value released to the field</strong></figcaption>
<div class="film-controls" hidden>
<button type="button" data-replay>Replay</button>
<label for="fill-progress">Scrub the fill</label>
<input id="fill-progress" type="range" min="0" max="100" value="100">
</div>
</figure>
</section>

<section class="proof" markdown="1">
<div markdown="1">

## What crossed the boundary?

In the SDK example, a scripted judge selects the Case reference field in a support portal. The example records every request shown to the judge and every action passed to an in-memory browser adapter. You can inspect both sides of the handoff in a single run.

[Reproduce this result](quickstart.md#try-one-fill-locally)

</div>
<div class="terminal" markdown="1">

**05_worker** · local example

```text
outcome                     : Ok(Done)
the model ever saw the secret: false
the value reached the field  : true
```

</div>
</section>

## How we test a protected fill

If a browser writes a password and then loses the acknowledgment, the worker sees a timeout. Our gym checks the field through a separate browser connection and retries with the same grant. Across both attempts, the provider should be read once and the password written once.

VEIL runs its checks on GitHub Actions. GitHub’s CodeQL scans the code, Google’s OSV-Scanner checks dependencies, and the zizmor project’s action audits our workflows. For the Cloudflare adapter, we use Cloudflare’s Miniflare to rotate a synthetic secret and verify that the next read returns its new value. The live badges link to our run logs.

[Read our testing philosophy](testing-philosophy.md) · [View security checks](testing-philosophy.md#security-checks)

## What does your agent need to do?

For an HTTP lookup, the [MCP gateway](mcp-gateway.md) lets an agent call a tool by handle while the gateway reads the account and bearer credential from Vault.

| Workflow | How to use VEIL |
| --- | --- |
| Look up a support case | Register the case reference and approve the search form. Check that the adapter received the reference and the judge never saw it. [Run the case lookup](quickstart.md#try-one-fill-locally) |
| Read dispatch notes | Withhold a private lot number wherever it appears in the projected request. Check that a similar public product code stays readable. [Define a value pattern](sensitivity-policy.md#choose-how-to-recognize-a-value) |
| Work with research records | Mark the participant alias field as sensitive. Inspect the judge’s instructions for copies of its value. [Test a field rule](sensitivity-policy.md#verify-a-custom-rule-with-the-python-binding) |
| Sign in to a supplier portal | Register a reference to a password in a vault and authorize a fill into the approved sign-in form. [Connect a secret provider](register-a-provider.md) |

For healthcare integrations, the [PHI case study](medical-phi.md) shows which synthetic identifiers the tests cover and what a combination of displayed fields can reveal.

Use the Rust SDK to run the worker, or call the privacy core from Python or C. [Use VEIL in your application](quickstart.md#use-veil-in-your-application) · [Run the provider gym](run-the-provider-gym.md)
