---
search_title: "VEIL SDK | Keep vault secrets out of LLM prompts"
description: "Keep passwords and private identifiers out of LLM prompts. Authorize a browser fill or an MCP lookup and check what the recipient received."
---

<section class="hero" markdown="1">
<div class="intro" markdown="1">

# Keep vault secrets out of LLM prompts.

An agent can sign in to a portal or look up an invoice without putting the password or billing token in its prompt. For a browser fill, the model selects a field and VEIL checks where the form will send it. For an MCP lookup, the model supplies a handle and the gateway sends the credential to the approved service.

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

## What happens after a session is revoked?

A VEIL grant authorizes the gateway to call billing. Billing still checks the bearer token. In the auth gym, an invoice lookup returned `paid` while the session was active. After revocation, a fresh grant reached billing, billing returned HTTP 401, and the agent received `unavailable`. [Inspect the authentication gym results](authentication-gym.md#read-a-verified-run)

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
