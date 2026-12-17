---
search_title: "VEIL SDK capabilities | Browser fills, MCP tools, diagnostics and documents"
description: "Choose a VEIL integration for a browser fill, private API lookup, fill diagnostic, or local document export. Find its runtime, output, and verification guide."
---

# SDK capabilities

What should the agent be able to do, and what may it learn? A browser worker can use a password to sign in. A billing tool can use a private account ID to answer a question. A document reader can share just the approved values in a spreadsheet.

## Which models can use the projected view?

VEIL runs in your application before it calls a model. For a frontier chat model, build the provider’s message from the projected view. For TypeSafe AI’s Jev, use that view as the state for a typed decision. Your application owns the provider call. Adding raw page text, screenshots, or tool output to that call gives the model another source of data.

For browser integrations, send the projected observation on every turn, including the first one after a successful fill. The Chromium gym tests a page that immediately copies the filled value into visible text and a preview field. A separate login trial follows the submission to a server-rendered error page and checks that the model can still see how to retry. The trial then changes the password in a button’s accessibility description and in rendered pixels while comparing every structured request the judge receives. It also checks a sample host that renders its own screenshot and accessible controls from the projected view. [Inspect the next model request](testing-philosophy.md#delayed-browser-echoes) · [See the post-submit evidence](testing-philosophy.md#a-validation-error-after-submission)

The portal walk checks the projected view at seven checkpoints. The Python binding also tests token replacement in a Jev-shaped request. Both checks run locally. [Watch the portal walk](testing-philosophy.md#ascent-walkthrough) · [Inspect the Python fixture](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/bindings/python/tests/test_veil.py) · [TypeSafe AI’s introduction to Jev](https://typesafe.ai/blog/introducing-system-one-models-and-jev)

## Classify inbound email

Give a classifier a plaintext subject and body with payment language preserved and configured private values withheld. The Rust core, C ABI and Python binding accept the same message fields. A host can inspect rule counts before sending the projected text. Build the binding from source for this feature. [Project a plaintext email](sensitivity-policy.md#project-a-plaintext-email)

## Document exports and fill diagnostics

Both tools are available in the SDK source on `main`. The v0.1.3 release predates them. [Get the source with both tools](https://github.com/copyleftdev/veil-sdk/tree/23772a3d717d3efe88d1edaa11356fbba35673b3) · [Check published releases](https://github.com/copyleftdev/veil-sdk/releases)

### Give a model a view of a local file

Use the Python CLI or binding with a **DOCX, TXT, CSV, or XLSX** file and a trusted list of public values. For example, a billing analyst can approve the heading `Status` and the value `paid`. In the exported JSON, a row containing `paid` and a private account ID becomes:

```json
["paid", "[withheld]"]
```

Approval applies to the whole line, paragraph, or cell. A paragraph containing both public and private text is withheld in full. The original file stays local. The JSON still reveals the order and shape of the exported data. [Run the document exporter](private-outputs.md#read-local-documents-with-an-exact-value-policy)

### Share a fill outcome with support

A Rust worker can report that an adapter acknowledged a field write or that a check refused the fill. The same event can produce a JSON log record and a fixed PNG or SVG status image. For an acknowledgment, the entire log record is:

```json
{"schema":1,"event":"fill_acknowledged"}
```

The image is drawn from that event alone. The renderer never needs page pixels, and the log contains no field value or URL. If the adapter loses its acknowledgment, the write can be uncertain. [Export a diagnostic](private-outputs.md#record-a-browser-fill-outcome) · [Inspect the paired Chromium trials](boundary-review.md#what-changes-when-the-secret-changes)

## Give an agent access to a protected operation

| What you need | What VEIL does | Start here |
| --- | --- | --- |
| Fill a browser field | The Rust worker checks the live form against the grant before delivering the value. The model can see `[filled]` on its next turn. | [Run a browser fill](quickstart.md#try-one-fill-locally) |
| Call an HTTP service through MCP | The gateway accepts a handle, reads the approved account and credential from HashiCorp Vault, and returns an allowed result such as `paid`. | [Run the MCP gateway](mcp-gateway.md) · [UiPath Remote MCP setup and local database test](mcp-gateway.md#connect-a-uipath-remote-mcp-server) |
| Connect an existing secret store | Native Rust adapters support 1Password Connect, AWS Secrets Manager, Google Secret Manager, HashiCorp Vault KV v2, and OpenBao KV v2. A Cloudflare Worker can use deployment secrets or a Secrets Store binding. | [Compare adapters and runtimes](provider-reference.md) |
| Define what your application treats as private | Configure field rules, registered values, and recognizable patterns. Rust, Python, and C integrations can use the privacy core to classify data, project a request, check a grant, or evaluate cohort anonymity. | [Define a sensitivity policy](sensitivity-policy.md) · [Choose a binding](quickstart.md#use-veil-in-your-application) |

## Verify an integration

Follow a protected operation through the [architecture walkthrough](architecture.md). To reproduce its behavior, use the [provider gym](run-the-provider-gym.md) for rotation and replay, the [protocol gym](run-the-protocol-gym.md) for MCP calls and HTTP receipts, or the [authentication gym](authentication-gym.md) for revocation and issuer outages. The [testing philosophy](testing-philosophy.md) explains what each observer measures and which guarantees the symbolic models cover.
