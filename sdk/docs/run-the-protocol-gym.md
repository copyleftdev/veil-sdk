---
search_title: "MCP and HTTP protocol gym | VEIL SDK"
description: "Run an isolated MCP invoice lookup, check HTTP delivery against the model-visible transcript, and replay deterministic response and lease faults."
---

# Run the protocol gym

A billing service records an invoice lookup and drops the connection before replying. Can the agent try again? In this gym the first call returns `unavailable`, the retry returns `lease_consumed`, and the billing service records exactly one delivery. Separate observers check the agent’s view and the receiving service’s view.

## Reproduce a run

From the repository root, with Docker running and `uv` installed, run:

```sh
uv run --script sdk/scripts/protocol_gym.py > protocol-replay.json
```

The first build downloads pinned container images, the Rust workspace dependencies, and Python wheels. Testcontainers starts HashiCorp Vault 2.2.2, a billing fixture, and a driver in a shared loopback namespace with no external network or published ports. Each run seeds two revisions of a synthetic account and bearer token into Vault. The invoice contract pins revision 1. Each case issues a fresh grant and starts the source-distributed gateway with a private SQLite ledger. The runner removes its containers and temporary image tag on exit. Docker can reuse the build cache on the next run.

A successful command exits zero and writes one JSON row per case under `cases`. Each row records the tool result, the billing and redirect receipt counts, the count of Vault CLI reads, and the canary scan result. A failed invariant exits nonzero. In GitHub Actions, open **MCP and HTTP protocol contracts** in the SDK workflow and download **protocol-replay** from the run’s artifacts.

## Follow one invoice lookup

1. An MCP client initializes a stdio session, lists the tools, and calls `invoice_status` with an opaque handle. Both peers use the [official MCP Python SDK](https://github.com/modelcontextprotocol/python-sdk).
2. The trusted launcher supplies the tenant and member. The gateway checks the issued grant against those values, its expiry, and the complete tool contract using the compiled Rust kernel. A changed endpoint, Vault reference, or response policy invalidates the approval.
3. The gateway reads both strings from the scoped Vault record, rechecks the grant, and spends it in SQLite before dispatch. Billing checks the exact header and JSON body. The client receives one allowed status.
4. The driver scans both MCP streams and gateway stderr for the account ID, API token, and Vault access token. It counts CLI reads and queries an independent billing receipt. A second HTTP origin records redirect deliveries. [Run the gateway with your own contract](mcp-gateway.md)

## Replayed invariants

| Schedule or input | Required observation |
| --- | --- |
| Approved lookup with private fields in the response | The client receives `paid`. Billing receives the exact account and token once. |
| Unknown handle, changed tenant, changed contract, or expired grant | The kernel returns the matching refusal. Billing receives zero requests and the gateway makes zero Vault reads. |
| Two gateway processes issue calls concurrently on one lease | One call returns `paid`, one returns `lease_consumed`, and billing records one request. |
| HTTP 307 redirect | Billing receives one request. The redirect origin receives zero. The client receives `unavailable`. |
| HTTP 503 with private diagnostics, malformed JSON, or a private value in the status field | The client receives `unavailable`. Neither canary appears on the MCP wire or in tool stderr. |
| Connection closed after delivery | The next call returns `lease_consumed`. Billing still has one receipt. |

Every case that reaches billing retries the handle after restarting the gateway. A TLS fixture accepts a request with its trusted certificate and records zero requests when the certificate is untrusted. The suite also tests expiry during a delayed Vault read, verifies recovery from a failed Vault read and runs a second tool contract against a different HTTP path and result field. The evidence covers local stdio, HTTP and HTTPS loopback services, and the checked-out gateway code.


## Simulate a UiPath Remote MCP connector

Run `uv run --script sdk/scripts/protocol_gym.py --remote-lookup` to check the direct HTTP gateway and the simulated Orchestrator proxy. Inspect `orchestrator_proxy.lost_reply_receipts` for the independently observed delivery count and `replay_after_gateway_restart` for the retry outcome. The report labels the local simulation separately from tenant qualification. [Fixture behavior and UiPath setup](mcp-gateway.md#verify-a-database-backed-lookup-locally)
