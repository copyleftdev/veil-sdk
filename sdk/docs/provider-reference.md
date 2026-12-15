---
search_title: "Secret provider adapters | VEIL SDK reference"
description: "Compare AWS Secrets Manager, Google Secret Manager, HashiCorp Vault KV v2, OpenBao, 1Password Connect, and Cloudflare adapters by runtime, version selection, credentials, and failure behavior."
---

# Secret provider reference

Choose the adapter for the process that will release the secret. A native VEIL worker can read from AWS Secrets Manager, HashiCorp Vault KV v2, OpenBao KV v2, or Google Cloud Secret Manager through a local CLI. The native 1Password adapter reads a Connect server over HTTPS with system TLS trust. A WebAssembly Worker on Cloudflare reads a binding in its own isolate.

| Provider | Type in the `veil` crate | Cargo feature | Runtime dependency |
| --- | --- | --- | --- |
| AWS Secrets Manager | `veil::vault::providers::AwsSecret` | `provider-cli` | `aws` on `PATH` |
| HashiCorp Vault KV v2 | `veil::vault::providers::VaultKv2Secret` | `provider-cli` | `vault` on `PATH` |
| OpenBao KV v2 | `veil::vault::providers::BaoSecret` | `provider-cli` | `bao` on `PATH` |
| Google Cloud Secret Manager | `veil::vault::providers::GcpSecret` | `provider-cli` | `gcloud` on `PATH` |
| 1Password Connect | `veil::vault::onepassword::OnePasswordConnectSecret` | `onepassword-connect` | Connect server and a vault-scoped read token |
| Cloudflare deployment secrets and Secrets Store | `veil::vault::cloudflare::CloudflareSecret` | `cloudflare-workers` | `wasm32` target and a bound Worker environment |

## Source configuration

**AWS.** Set `id` to the secret name or ARN. Set `version_id` to `Some(String)` to pin an AWS version ID, or `None` to read the version labelled `AWSCURRENT`. The adapter returns the entire `SecretString`, including the surrounding JSON if that string contains a JSON document. The CLI identity needs `secretsmanager:GetSecretValue` and, for a customer-managed encryption key, permission to use `kms:Decrypt`. [AWS GetSecretValue](https://docs.aws.amazon.com/cli/latest/reference/secretsmanager/get-secret-value.html)

**OpenBao.** Supply the KV v2 `mount`, the `path` relative to that mount, and the name of a string `field`. For example, `mount = "secret"`, `path = "billing"`, and `field = "password"` select the password from the record at `secret/data/billing`. The CLI needs read access to that record. VEIL selects the field after the CLI returns the record, so the OpenBao permission applies to the whole record. Set `version` to `Some(NonZeroU64)` for a specific revision, or `None` for the latest. [OpenBao KV get](https://openbao.org/docs/commands/kv/get/)

**Google Cloud.** Supply `project` and the secret `id`. Set `version` to `Some(NonZeroU64)` for a numeric version or `None` for `latest`. Set `location` to `Some(region)` for a regional secret. VEIL decodes the payload from base64 and accepts UTF-8 text, preserving whitespace and trailing newlines. The CLI identity needs permission to access the secret version. [Google Cloud version access](https://docs.cloud.google.com/sdk/gcloud/reference/secrets/versions/access)

**Cloudflare.** Construct `CloudflareSecret::new(env, binding_name)` with the trusted Worker environment as a `wasm_bindgen::JsValue`. At release time the adapter reads the named property. A deployment secret supplies a string directly. An account Secrets Store binding supplies its current string through `get()`. Selection follows the binding configured for that Worker. [Deployment secrets](https://developers.cloudflare.com/workers/configuration/secrets/) · [Secrets Store bindings](https://developers.cloudflare.com/secrets-store/integrations/workers/)

### 1Password Connect

Enable the native Rust feature `onepassword-connect`. The application supplies the Connect origin, bearer token, vault ID, item ID, and field ID. Use an HTTPS origin for every deployment. The gym generates a temporary TLS certificate for its local server. On Linux, building this feature requires the OpenSSL development libraries.

```rust
use veil::{Secret, vault::onepassword::OnePasswordConnectSecret};

let source = OnePasswordConnectSecret::new(
    "https://connect.example.org",
    Secret::new(connect_token),
    &vault_id,
    &item_id,
    "password",
)?;
```

Register the source with `Vault::register_source`. Each authorized read requests the current item visible to Connect. The adapter checks the returned vault and item IDs and selects exactly one string field with the configured ID. The server grants access at the vault level and returns the whole item to the trusted worker. Other fields stay out of the fill. Synchronization with the upstream account can take time after rotation.

A missing, duplicate, or non-string field, a mismatched item, or a response over 8 MiB returns `InvalidValue`. Non-200 responses return `Unavailable`. A read that exceeds 30 seconds returns `Timeout`. The client disables redirects and automatic retries. [1Password Connect API](https://www.1password.dev/connect/api-reference) · [Exercise the adapter](run-the-provider-gym.md#exercise-1password-connect)

### HashiCorp Vault KV v2

Enable the native Rust `provider-cli` feature and configure the Vault CLI identity, `VAULT_ADDR`, and TLS trust for the worker process. This adapter is available in source after v0.1.3. Pass the reference to `Vault::register_source` with the approved subject, destination, digest, and lease.

```rust
use std::num::NonZeroU64;
use veil::vault::providers::VaultKv2Secret;

let source = VaultKv2Secret {
    mount: "secret".into(),
    path: "billing".into(),
    field: "password".into(),
    version: NonZeroU64::new(1),
};
```

This example pins revision 1. Set `version: None` to read the latest revision. The identity needs the `read` capability on `secret/data/billing`. Vault authorizes the whole record. VEIL selects the named string field locally. A missing or non-string field returns `InvalidValue`. A denied CLI read returns `Unavailable`. The provider gym exercises the official Vault 2.2.2 CLI and server with a token scoped to one record. [Vault KV v2 read contract](https://developer.hashicorp.com/vault/api-docs/secret/kv/kv-v2#read-secret-version) · [Vault CLI version selection](https://developer.hashicorp.com/vault/docs/commands/kv/get) · [Gym assertions](run-the-provider-gym.md#read-the-result)

## Who authorizes the read and the fill

The application supplies the source and registers it with `Vault::register_source`. Registration returns a handle without contacting the provider. On a fill, the worker checks the VEIL grant against the live field and destination. Only then does it ask the provider to read using the CLI identity or Worker binding. After the read, it measures the destination again. Both checks must pass before the worker receives the plaintext for the fill. [How a release works](release-model.md)

A failed read or second check leaves a single-use grant available for retry. A successful release spends it **before** the adapter executes the fill. If the browser action subsequently fails, another attempt requires a fresh grant.

## Errors

| Result | What to check |
| --- | --- |
| `WorkerError::Denied` | Inspect the refusal reason. A spent handle, a tenant mismatch, or a changed destination can prevent release. |
| `ProviderError::Unavailable` | For a CLI, check the executable, configured identity, resource name, version, and endpoint. Failed CLI commands share this result. For Cloudflare, check the binding name and whether the lookup succeeded. |
| `ProviderError::InvalidValue` | Check the value format. Examples include a missing OpenBao field, a Google payload containing invalid UTF-8, or a Secrets Store binding that resolves to a non-string. |
| `ProviderError::Timeout` | A native CLI read exceeded VEIL's 30-second deadline. Check connectivity and provider availability. |
| `WorkerError::Adapter` | Check whether the browser adapter failed while measuring the sink or executing the action. Grant consumption depends on which stage failed. |

The provider gym exercises real HashiCorp Vault and OpenBao, emulated AWS and Google endpoints, and a local Cloudflare Workers runtime. Production IAM, KMS policies, Cloudflare account permissions, and regional Google endpoints require verification in the target environment. [Run the provider gym](run-the-provider-gym.md)
