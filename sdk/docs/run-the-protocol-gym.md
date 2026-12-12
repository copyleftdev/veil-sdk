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

The first build downloads pinned container images, the Rust workspace dependencies, and Python wheels. Testcontainers starts a billing fixture and a driver in a shared loopback namespace with no external network or published ports. Each case starts a fresh MCP tool process, grant, synthetic account ID, and bearer token. The runner removes its containers and temporary image tag on exit. Docker can reuse the build cache on the next run.

A successful command exits zero and writes one JSON row per case under `cases`. Each row records the tool result, the billing and redirect receipt counts, and the canary scan result. A failed invariant exits nonzero. In GitHub Actions, open **MCP and HTTP protocol contracts** in the SDK workflow and download **protocol-replay** from the run’s artifacts.

## Follow one invoice lookup

1. An MCP client initializes a stdio session, lists the tools, and calls `invoice_status` with an opaque handle. Both peers use the [official MCP Python SDK](https://github.com/modelcontextprotocol/python-sdk).
2. The gym tool calls VEIL’s compiled Rust grant kernel through the Python binding. It maps the HTTP origin, POST method, account field, trusted session subject, endpoint path, and fixture time into the existing grant contract. The path occupies the digest slot. A process-local lock protects the check and single-use lease consumption.
3. The approved tool sends the synthetic bearer token in an HTTP header and the account in a JSON body. The billing fixture independently checks both exact values, the method, and the path. The tool admits only `open` or `paid` from a successful response.
4. The driver scans both directions of the MCP wire and the tool’s stderr for both canaries. It checks the billing receipts through a separate control port. A second HTTP origin counts redirect deliveries. A positive control verifies this counter before the first scenario.

## Replayed invariants

| Schedule or input | Required observation |
| --- | --- |
| Approved lookup with private fields in the response | The client receives `paid`. Billing receives the exact account and token once. |
| Unknown handle, changed tenant, changed endpoint path, or clock at expiry | The kernel returns the matching refusal. Billing receives zero requests. |
| Two calls issued concurrently on one lease | One call returns `paid`, one returns `lease_consumed`, and billing records one request. |
| HTTP 307 redirect | Billing receives one request. The redirect origin receives zero. The client receives `unavailable`. |
| HTTP 503 with private diagnostics, malformed JSON, or a private value in the status field | The client receives `unavailable`. Neither canary appears on the MCP wire or in tool stderr. |
| Connection closed after delivery | The next call returns `lease_consumed`. Billing still has one receipt. |

Every case that reaches billing also attempts a replay. The gym uses a fixed clock and explicit fault schedules so a failing case can be reproduced by name. Its scope is one read-only tool, MCP over stdio, and plaintext loopback HTTP. The adapter and lease storage are test fixtures. TLS, remote MCP transports, persistent grants across process restarts, and other protocol families have separate coverage requirements.
