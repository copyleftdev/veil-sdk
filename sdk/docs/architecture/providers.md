---
search_title: "Secret provider implementations | VEIL architecture"
description: "Inspect native CLI adapters, the 1Password Connect HTTPS client and Cloudflare Worker bindings. Trace how the vault requests a selected secret version and handles provider errors."
---

# Secret providers

A provider implements `SecretSource::read` and returns a `Secret` or `ProviderError`. The vault invokes it after the first authorization and owns the subsequent destination check. A custom source needs to implement the read contract. Grant state stays with the vault.

## Native execution

The CLI adapters construct a Tokio command and pass arguments directly to their CLI. The shared `read_json` helper closes stdin, discards stderr, and applies a 30-second timeout. Process launch and unsuccessful exit map to `Unavailable`. A timeout maps to `Timeout`. Invalid JSON maps to `InvalidValue`. A successful process can still return an unusable value.

| Adapter | Selection and decoding | What to inspect on a successful exit with a bad value |
| --- | --- | --- |
| <span id="aws-adapter"></span>`AwsSecret` | Requests the JSON representation of `SecretString`. Supplies a version ID when configured. | The selected response must be a string. A JSON document stored inside that string remains a document string. |
| <span id="hashicorp-vault-adapter"></span>`VaultKv2Secret` | Invokes `vault kv get` with a KV v2 mount, record path, and optional revision. Shares field selection with the OpenBao adapter. | The named field under `data.data` must exist and contain a string. |
| <span id="openbao-adapter"></span>`BaoSecret` | Reads a KV v2 record by mount and path, optionally passing a positive revision. Takes the configured field under `data.data`. | Missing field or non-string value yields `InvalidValue`. |
| <span id="google-adapter"></span>`GcpSecret` | Selects the numeric version or `latest`, with optional region. Reads `payload.data`, tries URL-safe then standard base64, and decodes UTF-8. | Absent or malformed payload, invalid base64, or non-UTF-8 bytes yields `InvalidValue`. |

## 1Password Connect

`OnePasswordConnectSecret` uses an HTTPS client to request the configured vault and item. It checks both returned IDs and requires exactly one matching field with a string value. A missing or ambiguous field fails the read. The Connect simulator exercises the same adapter with synthetic values. [Configuration and scope](../provider-reference.md#1password-connect)

## Cloudflare bindings

`CloudflareSecret::read` looks up the named property on the owning Worker environment. A string resolves directly. For an object binding it calls `get()` and awaits the promise. Failed lookup, missing binding, and rejected calls return `Unavailable`. A fulfilled promise with a non-string value returns `InvalidValue`. This path runs in the Worker isolate and has its own failure semantics.

## Check the implementation

From the repository root, run `./sdk/scripts/provider_gym.sh` on a prepared host. The native tests read back the field in Chrome. The Worker contract checks binding reads and rotation inside workerd. [Fixture setup and result interpretation](../run-the-provider-gym.md) · [Provider configuration and permissions](../provider-reference.md)

## Read the source

<details id="native-cli-reads" class="source-file" data-symbols="fn read_json|fn read_kv2|impl SecretSource for VaultKv2Secret|impl SecretSource for AwsSecret|impl SecretSource for BaoSecret|impl SecretSource for GcpSecret" markdown="1">
<summary>Native CLI reads · <code>providers.rs</code></summary>

[Open sdk/crates/veil-vault/src/providers.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-vault/src/providers.rs)

````rust
--8<-- "sdk/crates/veil-vault/src/providers.rs"
````

</details>

<details id="worker-binding-reads" class="source-file" data-symbols="struct CloudflareSecret|impl SecretSource for CloudflareSecret" markdown="1">
<summary>Worker binding reads · <code>cloudflare.rs</code></summary>

[Open sdk/crates/veil-vault/src/cloudflare.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-vault/src/cloudflare.rs)

````rust
--8<-- "sdk/crates/veil-vault/src/cloudflare.rs"
````

</details>

<details id="connect-reads" class="source-file" data-symbols="struct OnePasswordConnectSecret|async fn fetch|impl SecretSource for OnePasswordConnectSecret" markdown="1">
<summary>Connect item and field selection · <code>onepassword.rs</code></summary>

[Open sdk/crates/veil-vault/src/onepassword.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-vault/src/onepassword.rs)

````rust
--8<-- "sdk/crates/veil-vault/src/onepassword.rs"
````

</details>
