---
search_title: "VEIL architecture | How grants authorize a protected operation"
description: "Follow a handle, a grant, and a protected value from request to delivery. Compare the browser SDK and the MCP-to-HTTP protocol gym at each boundary."
---

# How a grant authorizes a protected operation

<span id="inside-a-protected-fill"></span>

A model can ask to use an account ID without seeing the ID itself. It works with a **handle**, a reference to the protected value. The application supplies a **grant** that binds that handle to a subject, a destination, and a lease. Before releasing the value, trusted code checks the requested operation against the grant.

The browser SDK uses this contract to fill a field. The MCP gateway uses the same Rust grant kernel to look up an invoice through a contract-defined HTTP service. Follow the six steps below or [compare the two implementations](#how-the-adapters-map-to-a-grant).

<nav class="provider-strip" aria-label="Vault adapter evidence" markdown="1">

[![](assets/trust/aws-secrets-manager.svg) AWS Secrets Manager](#aws-secrets-manager)
[![](assets/trust/google-secret-manager.svg) Google Cloud Secret Manager](#google-cloud-secret-manager)
[![](assets/trust/hashicorp-vault.svg) HashiCorp Vault KV v2](#hashicorp-vault-kv-v2)
[![](assets/trust/openbao.svg) OpenBao KV v2](#openbao-kv-v2)
[![](assets/trust/cloudflare-secrets-store.svg) Cloudflare secrets](#cloudflare-secrets)

</nav>

<div class="walk" markdown="1">
<figure class="signal" markdown="1">

![The host prepares context for the caller, checks the requested operation against a grant, then delivers the protected value to the approved destination.](assets/sequence.svg)

<figcaption><span data-counter>Protected operation</span><strong data-title>Follow the decision and the value</strong></figcaption>
<nav class="signal-controls" hidden aria-label="Walkthrough chapters">
<button type="button" data-back aria-label="Previous chapter">←</button>
<div class="step-links"></div>
<button type="button" data-forward aria-label="Next chapter">→</button>
</nav>
</figure>
<div class="chapters" markdown="1">

<section class="chapter" markdown="1">

<span id="observe-the-page"></span>

## Describe the operation

What is the caller trying to do, for whom, and where would the value go? The host collects the facts it will need to answer those questions. A browser adapter can measure a form’s effective destination. The invoice tool knows its HTTP method, account field, and billing origin from the operator-approved tool contract. In both cases the application defines the approved subject and destination before the request.

[Inspect browser measurement](architecture/browser.md) · [Follow the invoice lookup](run-the-protocol-gym.md#follow-one-invoice-lookup)

</section>

<section class="chapter" markdown="1">

<span id="project-the-model-request"></span>

## Expose the handle

The caller needs enough context to choose an operation. In the browser SDK, projection replaces known protected values with handles and filters text according to the application’s policy. In the protocol gym, the MCP tool accepts one argument, an invoice handle. Vault holds the account ID and bearer token until the gateway authorizes a read.

[Trace browser projection](architecture/projection.md) · [Inspect the MCP tool signature](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/gateway/veil_gateway.py)

<div class="check-link" markdown="1">

[![](assets/trust/projection.svg) Gym check · Credential redaction](run-the-provider-gym.md#credential-redaction)

</div>

</section>

<section class="chapter" markdown="1">

<span id="choose-the-field"></span>

## Request an action

The browser judge names a field and selects an element by index. The worker resolves the field name to a vault handle. In the MCP example the client calls `invoice_status` with an issued handle. In either case, choosing an action starts an authorization check. Possessing the handle alone gives the caller no access to the value.

[Inspect browser decisions](architecture/worker.md#interpret-the-decision) · [Inspect the MCP exchange](run-the-protocol-gym.md)

</section>

<section class="chapter" markdown="1">

<span id="check-the-destination"></span>

## Check the grant

The host submits the grant and the current facts to the Rust kernel. The kernel compares the handle, session subject, destination, method, and context, then checks the lease deadline and spent state. It returns either a refusal or permission to release to the specified destination. The host supplies those facts and owns the mutable lease state.

The browser binds the context to a page digest. The gateway uses a digest of the entire tool contract in that slot, so changing the path, secret reference, or allowed response invalidates a grant.

[Inspect the exact checks and refusal order](architecture/grant.md)

</section>

<section class="chapter" markdown="1">

<span id="read-and-recheck"></span>

## Obtain the value

The source determines what can change before release. When the browser vault must wait for an external provider, the worker measures the destination again after the read. If the destination has changed, the vault withholds the value and the lease remains available. A locally held value needs no provider round trip. The gateway reads a scoped Vault record, rechecks the grant and expiry, and commits single-use consumption to SQLite before sending the HTTP request.

[Follow an external read through the vault](architecture/vault.md#when-a-grant-is-spent)

<div class="check-link" markdown="1">

[![](assets/trust/recheck.svg) Vault check · Destination rechecked](run-the-provider-gym.md#destination-recheck)

</div>

</section>

<section class="chapter" markdown="1">

<span id="fill-the-field"></span>

## Deliver and verify

The browser adapter writes the value to the approved field. The invoice tool sends the account in the HTTP body and the token in a header. It returns only a recognized invoice status on success. A lost acknowledgment can leave the caller uncertain even after the destination received the value. Both gyms inspect the destination independently and check that replaying a spent grant cannot deliver the value a second time.

[Inspect browser dispatch](architecture/browser.md#execute-the-chosen-action) · [Inspect protocol receipts and replay](run-the-protocol-gym.md#replayed-invariants)

<div class="check-link" markdown="1">

[![](assets/trust/replay.svg) Gym check · Replay refused](run-the-provider-gym.md#single-use-replay)

</div>

</section>

</div>
</div>

## How the adapters map to a grant

| Contract | Browser SDK | MCP gateway |
| --- | --- | --- |
| Caller’s request | Select a field for a protected fill. The worker resolves its handle. | Call `invoice_status` with an invoice handle over MCP stdio. |
| Approved destination | The field, its origin, the effective submit method and action origin, and the page digest. | The billing origin, POST method, account field, and digest of the complete tool contract. |
| Who enforces single use? | The vault records consumption when it releases the value to the worker. | The gateway commits consumption in a shared local SQLite ledger before dispatch. |
| Evidence of delivery | A separate browser connection inspects the field. | The billing fixture records exact receipt. The driver checks both MCP streams and tool stderr for the canaries. |

The browser adapter ships with the SDK. The source-distributed [MCP gateway](mcp-gateway.md) serves an operator-defined tool. Its ledger preserves spent grants across process restarts. [Browser adapter internals](architecture/browser.md) · [Protocol gym source and runbook](run-the-protocol-gym.md)

## Vault adapter evidence

The provider identity determines which secret the adapter can read. The grant controls the destination to which the host may release that value. The gym exercises these contracts with synthetic secrets.

<div class="run-receipt" markdown="1">

Each local adapter contract checks the first authorized use and a second attempt with the spent grant. The CI report identifies the fixture, observer, and tested commit. [Inspect the provider replay evidence](replay-evidence.md)

</div>

<div class="adapter-evidence" markdown="1">
<section markdown="1" data-provider="AWS Secrets Manager">

### AWS Secrets Manager

**Authority.** The CLI identity needs permission to call `secretsmanager:GetSecretValue` for the selected secret.

**Gym evidence.** The AWS CLI reads through Moto. After rotation, a grant pinned to the first version fills Chrome with that version. A second fill returns `AlreadySpent`. [Inspect the adapter](architecture/providers.md#aws-adapter) · [AWS read contract](https://docs.aws.amazon.com/secretsmanager/latest/apireference/API_GetSecretValue.html)

</section>
<section markdown="1" data-provider="Google Cloud Secret Manager">

### Google Cloud Secret Manager

**Authority.** The CLI identity needs `secretmanager.versions.access` on the selected secret version.

**Gym evidence.** The Google Cloud CLI reads from a local emulator. Chrome receives the pinned version. Separate assertions check UTF-8 with a trailing newline and rejection of a binary payload. [Inspect the adapter](architecture/providers.md#google-adapter) · [Google version access](https://cloud.google.com/secret-manager/docs/access-secret-version)

</section>
<section markdown="1" data-provider="HashiCorp Vault KV v2">

### HashiCorp Vault KV v2

**Authority.** The worker’s Vault CLI identity needs read access to the KV v2 record. The grant separately controls where the selected field can go.

**Gym evidence.** Vault 2.2.2 serves two revisions. A pinned grant delivers the first revision to Chrome after rotation. A second attempt makes zero additional source reads. A scoped token cannot deliver a value from a different record. [Inspect the adapter](architecture/providers.md#hashicorp-vault-adapter) · [Vault KV v2 read contract](https://developer.hashicorp.com/vault/api-docs/secret/kv/kv-v2#read-secret-version)

</section>
<section markdown="1" data-provider="OpenBao KV v2">

### OpenBao KV v2

**Authority.** A scoped OpenBao token grants read access to the KV record. VEIL selects the configured field from that record.

**Gym evidence.** A disposable OpenBao server holds two revisions. The scoped token reads the record, Chrome receives the first revision, and requesting a missing field returns an error. [Inspect the adapter](architecture/providers.md#openbao-adapter) · [OpenBao KV read contract](https://openbao.org/docs/commands/kv/get/)

</section>
<section markdown="1" data-provider="1Password Connect">

### 1Password Connect

**Authority.** The Connect token grants access to a vault. The adapter checks the vault and item IDs and selects the configured field by ID.

**Gym evidence.** The local TLS simulator serves two item versions. A second browser connection checks the portal receipt after each fill, and the gym compares the model requests across rotation. [Inspect the adapter](architecture/providers.md#1password-connect)

</section>
<section markdown="1" data-provider="Cloudflare">

### Cloudflare secrets

**Authority.** The Worker receives a deployment secret or a Secrets Store binding in its environment. The adapter reads the configured binding name.

**Gym evidence.** The compiled vault runs in Miniflare/workerd. It reads a deployment binding, observes a Secrets Store update, and refuses release for an unverified destination or a spent grant. [Inspect the adapter](architecture/providers.md#cloudflare-bindings) · [Cloudflare binding contract](https://developers.cloudflare.com/secrets-store/integrations/workers/)

</section>
</div>

Production IAM, KMS policies, regional endpoints, and account bindings require verification in the target environment. [Compare adapter configuration](provider-reference.md)

## Find the implementation

<figure class="map" markdown="1">
<figcaption>System map · Grant and value handoff</figcaption>
<div class="route" markdown="1">

**Decision path**

[Operation context](#describe-the-operation) → [Caller-visible context](#expose-the-handle) → [Requested action](#request-an-action) → [Grant decision](#check-the-grant)

</div>
<div class="route custody" markdown="1">

**Value path**

[Value source](#obtain-the-value) → [Trusted host](#obtain-the-value) → [Approved destination](#deliver-and-verify)

</div>
</figure>

| Component | Follow the implementation |
| --- | --- |
| [Browser adapter and CDP transport](architecture/browser.md) | How does a DOM control acquire an index, and how is its destination measured? |
| [Downstream authentication](authentication-gym.md#read-a-verified-run) | After the gateway spends a grant, what does billing return if the issuer is unavailable or the bearer has been revoked? |
| [MCP tool and HTTP service](run-the-protocol-gym.md) | How does an invoice handle become an authorized HTTP request, and which results reach the client? |
| [Projection](architecture/projection.md) | Which fields, values, and echoes reach the judge? |
| [Sensitivity policy and cohorts](architecture/policy.md) | Which rule wins, and how are combinations of attributes counted? |
| [Worker and judge](architecture/worker.md) | How does a decision become an action or a terminal outcome? |
| [Grant kernel](architecture/grant.md) | Which mismatch is reported first, and when does the lease expire? |
| [Vault custody](architecture/vault.md) | What happens to a single-use grant on each failure path? |
| [Secret providers](architecture/providers.md) | How do AWS, Google Cloud, HashiCorp Vault, OpenBao, and Cloudflare resolve and decode values? |
| [SDK facade, C ABI, and Python](architecture/integration.md) | Who owns the session, the secret, and the memory returned to a binding? |
| [Gym and experiments](architecture/evidence.md) | Which observation supports each claim, and where does the evidence stop? |

## Compare three release outcomes

Suppose the application grants one use of an account identifier. Select a case to see when the caller can retry.

<details class="case" name="release-case" open markdown="1">
<summary>The HTTP service receives the approved request</summary>

The invoice tool checks the grant and sends the request. Billing records one delivery and the caller receives the invoice status.

</details>
<details class="case" name="release-case" markdown="1">
<summary>The submit destination changes during the read</summary>

**Read → recheck → refuse.** The provider returned the ID, but the second observation shows a different action origin. The vault withholds the ID from the adapter and leaves the grant available for a later authorized attempt.

</details>
<details class="case" name="release-case" markdown="1">
<summary>The caller retries after the response is lost</summary>

The invoice tool reports `unavailable` after billing receives the request and closes the connection. The second call returns `lease_consumed`. Billing still has exactly one receipt.

</details>

## What the boundary depends on

**The adapter supplies the facts.** The grant checks the measurement it receives. An adapter that misreports the effective destination undermines that check. The authorized recipient can read the value once it arrives, whether the recipient is a page or an HTTP service.

**Allowed context can still be identifying.** In one dental fixture, payer and procedure history together distinguished all 60 synthetic members. [Medical fixture coverage and PHI limits](medical-phi.md)

Caller-approved free text can also contain an opaque credential that lacks enough context for discovery. Review what each task admits to the judge.

**Check each claim at its own boundary.** The quickstart records the judge’s requests and the adapter’s actions. The provider gym adds a live browser, disposable services, and replay checks. The protocol gym adds a tool transcript and an independent HTTP receipt. Hosted identities and permissions need verification in their target environment. [Run the example](quickstart.md) · [Inspect the gym](run-the-provider-gym.md)
