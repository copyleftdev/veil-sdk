---
search_title: "VEIL architecture | How a protected browser fill works"
description: "Trace a case reference from vault registration to a verified browser field. Follow the model request separately and inspect each component in the Rust SDK."
---

# Inside a protected fill

Follow a case reference through a support portal. The application holds the reference, the model selects the search field, and the worker checks whether the live form may receive that value. Two paths meet at that decision. Select a component in the diagram to inspect its code, or [browse all components](#find-the-implementation).

<nav class="provider-strip" aria-label="Vault adapter evidence" markdown="1">

[![](assets/trust/aws-secrets-manager.svg) AWS Secrets Manager](#aws-secrets-manager)
[![](assets/trust/google-secret-manager.svg) Google Cloud Secret Manager](#google-cloud-secret-manager)
[![](assets/trust/openbao.svg) OpenBao KV v2](#openbao-kv-v2)
[![](assets/trust/cloudflare-secrets-store.svg) Cloudflare secrets](#cloudflare-secrets)

</nav>

<div class="walk" markdown="1">
<figure class="signal" markdown="1">

![The browser sends an observation to the worker. The judge chooses a field through the decision path. The provider and vault supply the value through the custody path.](assets/sequence.svg)

<figcaption><span data-counter>Protected fill</span><strong data-title>Follow the decision and the value</strong></figcaption>
<nav class="signal-controls" hidden aria-label="Walkthrough chapters">
<button type="button" data-back aria-label="Previous chapter">←</button>
<div class="step-links"></div>
<button type="button" data-forward aria-label="Next chapter">→</button>
</nav>
</figure>
<div class="chapters" markdown="1">

<section class="chapter" markdown="1">

## Observe the page

The browser adapter reads the current page and returns a structured observation to the worker. The application has already registered the case reference or a provider reference with the vault. Registration returns a random, kind-labelled handle. The application maps the field name to that handle with `Worker::filling`. Registering a provider reference performs no remote read.

[Inspect the adapter and DOM measurement](architecture/browser.md)

</section>

<section class="chapter" markdown="1">

## Project the model request

The worker combines the observation with the task. Projection selects supported fields, replaces known protected values with their handles, and filters page text using the configured vocabulary. The application can declare private field labels and value patterns for its workflow. Discovery protects recognized values and their literal echoes within the request. With `Goal::FillForm`, the judge receives a form instruction that can name the registered handles. The raw browser observation stays on the worker side.

[Trace schema selection and redaction](architecture/projection.md)

<div class="check-link" markdown="1">

[![](assets/trust/projection.svg) Gym check · Credential redaction](run-the-provider-gym.md#credential-redaction)

</div>

</section>

<section class="chapter" markdown="1">

## Choose the field

The judge returns a typed decision. A fill identifies the browser element by index and names the field. The worker uses the field name to look up its vault handle. These identifiers serve different purposes. The browser index identifies where the adapter should act. The vault handle identifies which grant the worker must check.

[Inspect the judge protocol and decision branches](architecture/worker.md#interpret-the-decision)

</section>

<section class="chapter" markdown="1">

## Check the destination

The worker asks the adapter to measure the live field. The grant checks the session subject, field and page origins, field name, effective submit method and action origin, page digest, lease, and whether the adapter could verify the destination. A refusal here ends the attempt before the provider receives a read request.

[Inspect the ordered grant checks](architecture/grant.md)

</section>

<section class="chapter" markdown="1">

## Read and recheck

For an external source, the vault now reads with the provider’s configured identity. While it waits, the form can change. The worker measures the destination again and the vault authorizes that new observation before releasing the value. A locally stored value uses the initial check and skips the network read. [Compare provider contracts](provider-reference.md)

[Follow a provider read through the vault](architecture/vault.md#when-a-grant-is-spent)

<div class="check-link" markdown="1">

[![](assets/trust/recheck.svg) Vault check · Destination rechecked](run-the-provider-gym.md#destination-recheck)

</div>

</section>

<section class="chapter" markdown="1">

## Fill the field

The vault spends a single-use grant at release. The worker gives the plaintext to the browser adapter in a fill action. Read failures and refused second checks leave the grant available. An adapter error after release requires a fresh grant to try again. A successful sign-in or benefits lookup still needs its own application-level check. [See the release model](release-model.md)

[Inspect the action dispatched to the browser](architecture/browser.md#execute-the-chosen-action)

<div class="check-link" markdown="1">

[![](assets/trust/replay.svg) Gym check · Replay refused](run-the-provider-gym.md#single-use-replay)

</div>

</section>

</div>
</div>

## Vault adapter evidence

The provider identity determines which secret the adapter can read. VEIL separately checks which browser field may receive it. The gym exercises these contracts with synthetic secrets.

<div class="run-receipt" markdown="1">

**Local gym run · 10 December 2026**  
Five native provider tests passed inside the first pytest suite. The second suite passed the Cloudflare Worker contract. [Reproduce this run](run-the-provider-gym.md#run-both-suites)

</div>

<div class="adapter-evidence" markdown="1">
<section markdown="1">

### AWS Secrets Manager

**Authority.** The CLI identity needs permission to call `secretsmanager:GetSecretValue` for the selected secret.

**Gym evidence.** The AWS CLI reads through Moto. After rotation, a grant pinned to the first version fills Chrome with that version. A second fill returns `AlreadySpent`. [Inspect the adapter](architecture/providers.md#aws-adapter) · [AWS read contract](https://docs.aws.amazon.com/secretsmanager/latest/apireference/API_GetSecretValue.html)

</section>
<section markdown="1">

### Google Cloud Secret Manager

**Authority.** The CLI identity needs `secretmanager.versions.access` on the selected secret version.

**Gym evidence.** The Google Cloud CLI reads from a local emulator. Chrome receives the pinned version. Separate assertions check UTF-8 with a trailing newline and rejection of a binary payload. [Inspect the adapter](architecture/providers.md#google-adapter) · [Google version access](https://cloud.google.com/secret-manager/docs/access-secret-version)

</section>
<section markdown="1">

### OpenBao KV v2

**Authority.** A scoped OpenBao token grants read access to the KV record. VEIL selects the configured field from that record.

**Gym evidence.** A disposable OpenBao server holds two revisions. The scoped token reads the record, Chrome receives the first revision, and requesting a missing field returns an error. [Inspect the adapter](architecture/providers.md#openbao-adapter) · [OpenBao KV read contract](https://openbao.org/docs/commands/kv/get/)

</section>
<section markdown="1">

### Cloudflare secrets

**Authority.** The Worker receives a deployment secret or a Secrets Store binding in its environment. The adapter reads the configured binding name.

**Gym evidence.** The compiled vault runs in Miniflare/workerd. It reads a deployment binding, observes a Secrets Store update, and refuses release for an unverified destination or a spent grant. [Inspect the adapter](architecture/providers.md#cloudflare-bindings) · [Cloudflare binding contract](https://developers.cloudflare.com/secrets-store/integrations/workers/)

</section>
</div>

Production IAM, KMS policies, regional endpoints, and account bindings require verification in the target environment. [Compare adapter configuration](provider-reference.md)

## Find the implementation

<figure class="map" markdown="1">
<figcaption>System map · External-provider fill</figcaption>
<div class="route" markdown="1">

**Decision path**

[Browser observation](#observe-the-page) → [Projection](#project-the-model-request) → [Judge](#choose-the-field) → [Worker](#check-the-destination)

</div>
<div class="route custody" markdown="1">

**Value path**

[Secret provider](#read-and-recheck) → [Vault](#read-and-recheck) → [Worker](#fill-the-field) → [Browser field](#fill-the-field)

</div>
</figure>

| Component | Follow the implementation |
| --- | --- |
| [Browser adapter and CDP transport](architecture/browser.md) | How does a DOM control acquire an index, and how is its destination measured? |
| [Projection](architecture/projection.md) | Which fields, values, and echoes reach the judge? |
| [Sensitivity policy and cohorts](architecture/policy.md) | Which rule wins, and how are combinations of attributes counted? |
| [Worker and judge](architecture/worker.md) | How does a decision become an action or a terminal outcome? |
| [Grant kernel](architecture/grant.md) | Which mismatch is reported first, and when does the lease expire? |
| [Vault custody](architecture/vault.md) | What happens to a single-use grant on each failure path? |
| [Secret providers](architecture/providers.md) | How do AWS, Google Cloud, OpenBao, and Cloudflare resolve and decode values? |
| [SDK facade, C ABI, and Python](architecture/integration.md) | Who owns the session, the secret, and the memory returned to a binding? |
| [Gym and experiments](architecture/evidence.md) | Which observation supports each claim, and where does the evidence stop? |

## Compare three release outcomes

Suppose the application authorizes one POST to the support portal. Select a case to see which step can complete.

<details class="case" name="release-case" open markdown="1">
<summary>The approved form stays in place</summary>

**Read → recheck → release → fill.** Both observations match. The vault spends the grant, and the browser adapter receives the ID for the fill.

</details>
<details class="case" name="release-case" markdown="1">
<summary>The submit destination changes during the read</summary>

**Read → recheck → refuse.** The provider returned the ID, but the second observation shows a different action origin. The vault withholds the ID from the adapter and leaves the grant available for a later authorized attempt.

</details>
<details class="case" name="release-case" markdown="1">
<summary>The model requests another fill after release</summary>

**Check → refuse.** The vault finds a spent single-use grant and returns `Denied::AlreadySpent`. The provider receives no second read request.

</details>

## What the boundary depends on

**The adapter supplies the facts.** The grant checks the measurement it receives. An adapter that misreports the effective destination undermines that check. Once the authorized page receives a value, code on that page can read it.

**Allowed context can still be identifying.** In one dental fixture, payer and procedure history together distinguished all 60 synthetic members. [Medical fixture coverage and PHI limits](medical-phi.md)

Caller-approved free text can also contain an opaque credential that lacks enough context for discovery. Review what each task admits to the judge.

**Check each claim at its own boundary.** The quickstart records the judge’s requests and the adapter’s actions. The provider gym adds a live browser, disposable services, and replay checks. Hosted identities and permissions need verification in their target environment. [Run the example](quickstart.md) · [Inspect the gym](run-the-provider-gym.md)
