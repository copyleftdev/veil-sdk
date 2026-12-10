---
search_title: "How a vault secret reaches a browser field | VEIL SDK"
description: "Follow a single-use grant through provider access, destination checks, and browser fill. See when the worker can retry and when the grant is spent."
---

# How a release works

A provider permission answers **“May this process read this secret?”** A VEIL grant answers **“May this session put the value in this field on this page?”** An application using an external provider needs both decisions to succeed.

Consider a sign-in page with a password field. Your application approves the subject, field, page origin, submit method, action origin, page digest, and lease. It registers a provider reference and receives a random handle. Registration performs no provider read.

| When | Who acts | What happens |
| --- | --- | --- |
| The page is observed | Projection and judge | The judge receives selected fields and chooses an operation. For a fill, the decision identifies the target. |
| The judge chooses the password field | Worker and vault | The worker maps the field to its registered handle and measures the live sink. The vault checks that observation against the grant. A refusal ends the attempt before the external read. |
| The first check passes | Provider adapter | The adapter asks the provider for the configured value. Its identity or Worker binding determines what it can read. |
| The read returns | Worker and vault | The worker measures the sink again. If the form’s destination changed during the read, the vault can refuse the release. |
| The second check passes | Vault and browser adapter | The vault spends a single-use grant and releases the value. The adapter then attempts the fill. |

**The retry boundary is release.** A provider failure or a failed second check leaves a single-use grant available for another authorized attempt. If the adapter fails after release, the grant is already spent. To confirm sign-in, check the site’s response after the fill.

## What the judge can see

The worker builds its request from the judge protocol’s allowed fields. Unknown adapter metadata is dropped. A recognized credential in the selected data is redacted, together with its literal echoes in the same request. Use `Goal::FillForm` for a form backed by vault handles. `Goal::OpenPublicReference` and `Goal::FreeText` explicitly admit caller-supplied content. An opaque token in admitted prose can reach the judge when the request provides no context identifying it as a secret.

## Which evidence applies

The [provider gym](run-the-provider-gym.md) exercises the native worker, provider reads, and a live browser with synthetic fixtures. Its Cloudflare suite runs the vault inside a local Workers isolate. To validate a deployment, check its provider identity, binding configuration, endpoint, and allowed destination in that environment. The [provider reference](provider-reference.md) describes the settings each runtime uses.
