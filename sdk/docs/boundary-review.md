---
search_title: "Review grant boundaries and paired privacy runs | VEIL SDK"
description: "Compare model requests under different synthetic secrets. Interrupt an invoice lookup at a known boundary and verify the ledger, billing receipts, and retry result."
---

# Run the boundary review harness

A gateway can spend a grant and still deliver zero requests. A browser can hide a secret’s literal text while revealing something about it elsewhere in a model request. The review harness tests these two promises through independent observations.

## Reproduce a review

From a Linux checkout, use Docker, uv, Rust/Cargo, and Chromium. The gateway trial builds the pinned protocol gym image and provisions disposable Vault and billing services. The browser trial launches Chromium with a temporary profile. Set `VEIL_CHROME` to the executable on your machine.

```sh
report=$(mktemp)
VEIL_CHROME=/usr/bin/google-chrome uv run --locked --script sdk/scripts/review_gym.py > "$report"
jq '{commit, modified_checkout, browser_pairs, gateway_boundaries}' "$report"
```

In **SDK CI and release**, open **Boundary review harness** and download **boundary-review**. The JSON records effects, verdicts, and the source revision. Private values and request bodies stay out of the report. A failed check exits nonzero and blocks the tagged release attestation. [CI runs](https://github.com/copyleftdev/veil-sdk/actions/workflows/sdk.yml)

## What changes when the secret changes?

Each schedule runs twice through the real browser worker, using different synthetic values of different lengths. A reusable fixture grant keeps the public handle identical. Between trials the harness resets the field, form change, write counter, and recording judge. It compares the full serialized requests byte for byte and compares the typed refusal events. A separate browser connection checks the final field value and separately counts assignments to that input and the input events it receives. The fixture provider counts reads.

| Form schedule | Reads per trial | Field writes per trial | What the observer must see |
| --- | ---: | ---: | --- |
| Approved form stays stable | 1 | 1 | The field receives that trial’s exact value. The next judge request shows `[filled]`. |
| Form changes before the first check | 0 | 0 | The field stays empty. The refusal callback reports `BeforeRead` and `StalePage`. |
| Form changes during the provider read | 1 | 0 | The field stays empty. The callback reports `AfterRead` and `StalePage`. |

All six trials require two judge requests. The successful pair guards against a system that hides every secret by refusing every fill. The comparison also checks that JSON log records and PNG/SVG diagnostic snapshots match across the pair and distinguish acknowledgment from refusal. [Export these artifacts](private-outputs.md) Application logging, screenshots, and timing side channels need their own observers. [Browser trial source](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/review_privacy.rs)

## What survives process interruption?

The harness issues a fresh single-use grant for each row. At a selected function boundary it exits a disposable gateway child immediately. A separate process reads the committed SQLite row and billing receipts, then retries the same handle over MCP through a fresh gateway. Each receipt must match the approved route, account, and bearer.

| First invocation ends | Spent before retry | Billing receipts before retry | Retry returns | Total receipts |
| --- | --- | ---: | --- | ---: |
| Ordinary success | Yes | 1 | `lease_consumed` | 1 |
| After Vault returns, before the transaction commits | No | 0 | `paid` | 1 |
| After commit, before the HTTP send | Yes | 0 | `lease_consumed` | 0 |
| After billing replies, before the caller receives the result | Yes | 1 | `lease_consumed` | 1 |

Only the second row requires another Vault read. The third row shows the limit of the single-use guarantee. An operation can be undelivered even when a retry correctly observes a spent grant. These checks cover process exit with the same local SQLite ledger. Disk loss, backup restoration, and replicated storage have different failure semantics. [Gateway trial source](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/scripts/protocol_gym/review_gateway.py) · [Protocol gym scenarios](run-the-protocol-gym.md)

## Add a review case

Write down what may change, what must stay public and identical, and which effects an independent observer should count. Include one successful control and a precise expected refusal or interruption outcome. For a new named schedule, update the review runner’s coverage list so a missing trial fails CI.
