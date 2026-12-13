---
search_title: "Use a Vault-backed MCP gateway | VEIL SDK"
description: "Expose an approved HTTP lookup as an MCP tool. Bind the tool to a tenant, Vault record, endpoint, allowed response, and durable single-use grant."
---

# Expose a private lookup as an MCP tool

A billing agent needs to know whether an invoice is paid. Give it an opaque handle. The VEIL gateway reads the corresponding account ID and bearer credential from HashiCorp Vault, makes the approved HTTP request, and returns the permitted status. The agent calls `invoice_status(handle)` over MCP stdio.

## Run the demonstration

From a source checkout, with Docker and uv installed, run:

```sh
uv run --script sdk/scripts/protocol_gym.py > protocol-replay.json
jq '.cases[] | select(.case == "approved" or .case == "tenant-changed" or .case == "lost-response")' protocol-replay.json
```

| Scenario | Caller receives | Vault CLI reads | Billing requests |
| --- | --- | --- | --- |
| Approved lookup | `paid` | 1 | 1 |
| Handle issued for a different tenant | `wrong_subject` | 0 | 0 |
| Billing receives the request, then drops its reply | `unavailable`, followed by `lease_consumed` on retry | 1 | 1 |

The driver starts a new gateway process for the retry. It reads billing receipts independently and checks the MCP wire and gateway stderr for the account ID, API bearer credential, and Vault token. The demo also runs a shipping-status tool from a second contract with a different endpoint, input field, and public result. [Protocol gym and evidence](run-the-protocol-gym.md)

A fresh handle can authorize delivery even after the issuer revokes the session. If your MCP client receives `unavailable`, that result alone cannot distinguish a revoked bearer from an issuer outage. The authentication gym observes billing’s HTTP response in both cases. [Compare gateway results and billing receipts](authentication-gym.md#read-a-verified-run)

The [ProVerif grant model](testing-philosophy.md#verify-the-gateway-grant-model) checks how concurrent calls share one grant and which responses can reach the caller. Its single-use assumption corresponds to the gateway committing the spent flag before dispatch.

## Configure an operation

Copy the invoice contract and set the URL and Vault reference for your application. Each gateway process serves one operator-approved contract. The example implements a read-only lookup through a POST request.

```json
--8<-- "sdk/gateway/invoice.json"
```

The trusted launcher supplies the authenticated tenant and member for `launcher_session`. Only the handle is a tool argument. The gateway reads both strings from one KV v2 record, puts the account under `body_field` in a JSON object, and sends the credential in an HTTP Bearer header. Use an identity with read access to the selected record. Set `vault.version` to a positive revision. Pinning the record keeps an existing approval bound to the same account and credential after rotation. To authorize a newer revision, update the contract and issue a fresh grant.

Use HTTPS for a remote service. Plain HTTP is supported on numeric loopback addresses for local testing. The gateway issues one request to the fixed URL and follows zero redirects. A 200 response can expose the string at `response_field` only if it appears in `allowed_values`. Other values, oversized bodies, failed responses, and transport errors return `unavailable`. The grant binds the complete contract, including the secret reference and response policy. After loading an edited contract, the gateway requires a grant issued for that version.

## Connect an MCP client

For a native Linux source checkout, build the Rust privacy core once. Install uv and the Vault CLI, and configure the CLI address, TLS trust, and scoped identity for the gateway process. The launcher loads the Python binding from the checkout and uses pinned Python dependencies.

```sh
export CARGO_TARGET_DIR="$PWD/sdk/target"
cargo build --locked --release --manifest-path sdk/Cargo.toml -p veil-ffi
export VEIL_FFI_LIB="$CARGO_TARGET_DIR/release/libveil_ffi.so"
gateway="$PWD/sdk/gateway/veil-gateway"
state=$(mktemp -d)
contract="$state/invoice.json"
cp sdk/gateway/invoice.json "$contract"
# Edit the copy to point to your billing API and its Vault record.
ledger="$state/grants.db"
"$gateway" issue --contract "$contract" --ledger "$ledger" \
  --tenant demo --member billing-reader --ttl 300
```

The final command prints the handle. For a persistent deployment, put the ledger on a local disk in a directory controlled by the trusted host. All gateways serving those grants must share that ledger. Configure your MCP client’s stdio command to use the absolute gateway path and the arguments `serve --contract <absolute contract path> --ledger <absolute ledger path>`. The launcher must set `VEIL_FFI_LIB`, the Vault CLI environment, `VEIL_SESSION_TENANT`, and `VEIL_SESSION_MEMBER` for the child. In this example the session is `demo` / `billing-reader`. List the tools and call `invoice_status` with `{"handle":"<issued handle>"}`.

## When a retry is safe

The host issues grants outside MCP. A SQLite write transaction checks the grant, reads Vault, checks the deadline again, and commits consumption before HTTP dispatch. A failed Vault read leaves the grant available. After commit, the handle stays spent across crashes, concurrent calls, and gateway restarts, even if the caller never receives the response. An application that needs another attempt must reconcile the destination’s state before issuing another grant.

The host authenticates the session and controls the contract file, ledger, Vault identity, executable search path, and system clock. Treat the ledger as authorization state. Restoring an old copy can revive spent grants. This source distribution supports one fixed POST, a flat JSON request, a bearer credential, and an enumerated result. Distributed grant storage and remote MCP transports are outside its verified scope.
