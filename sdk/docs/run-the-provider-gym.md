---
search_title: "Test browser and vault provider contracts | VEIL SDK"
description: "Run disposable HashiCorp Vault, OpenBao, AWS, Google Cloud, Cloudflare, and 1Password Connect fixtures. Check version pinning, single-use replay, and what reaches the model."
---

# Run the provider gym

Core CI exercises all six vault adapters locally. It requires no vault subscription, cloud project, or provider credentials. Synthetic secrets pass through the SDK to a disposable browser or Worker. The fixtures check the authorized destination and then try the spent grant again. The 1Password Connect simulator also compares what the model sees before and after rotation.

## Prepare the host

Use a Bash shell with access to a running Docker daemon, the Docker CLI, uv, Rust, Cargo, and a headless Chrome or Chromium executable. The SDK workspace declares Rust 1.90 as its minimum. uv provisions the Python test dependencies. The first run needs access to package and container registries to populate its caches.

The Cloudflare fixture compiles Rust to WebAssembly. Install the target and the CLI version pinned by the fixture if either is missing.

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.108
```

<a id="run-both-suites"></a>

## Run all local contracts

From the repository root, run the following command. Set `VEIL_CHROME` to the executable on your machine. The launcher can also discover Chromium in the Linux Playwright cache when the variable is unset.

```sh
VEIL_CHROME=/usr/bin/google-chrome ./sdk/scripts/provider_gym.sh
```

The runner starts disposable services, seeds two versions, and supplies isolated clients to the Rust tests. HashiCorp Vault 2.2.2 and OpenBao run in separate containers with scoped read tokens. AWS and Google clients call local emulators. The Cloudflare suite runs the compiled vault inside Miniflare/workerd. The 1Password Connect simulator serves a vendor-schema fixture over local TLS and runs two browser walks. The gym supplies all six adapters with local endpoints or bindings. The fixture is defined in `sdk/scripts/provider_gym.py`.

## Generate a replay report

From the repository root, run `python3 sdk/scripts/replay_report.py` with the same prerequisites. Set `VEIL_CHROME` to record the browser version. The command runs the existing provider gym once and writes `provider-replay.md` and `provider-replay.json` under `sdk/target/replay-evidence/`. Each row identifies the fixture, its named test, the first-use observation, and the replay outcome. Use the commit in the report to reproduce its assertions.

A native row requires a passing result from its named Rust test and the enclosing Python suite. Cloudflare requires the Worker contract to pass. The 1Password row requires both portal walks and the simulator fault cases to finish. A skipped or unobserved case leaves the run incomplete and the reporter exits nonzero. In CI, the browser and provider job shows the report in its summary. Successful runs also retain both files in the **provider-replay** artifact.

## Read the result

Look for a Cargo summary with **seven passed** and a final pytest summary with **three passed**. The three pytest tests cover native providers, the Connect simulator, and the Cloudflare Worker.

| Provider | What a passing run establishes |
| --- | --- |
| HashiCorp Vault KV v2 | Latest reads return revision 2. A pinned fill delivers revision 1 exactly, and replay makes no second source read. A missing field, a non-string field, and a token denied access to a seeded record all leave the browser field empty. |
| OpenBao and AWS | After version 2 exists, a grant pinned to version 1 fills the password field with version 1. The judge’s requests omit the fixture password, and the worker refuses a second fill. Latest and missing-value reads also have explicit assertions. |
| Google Cloud | The same pinned-version fill and replay checks pass. The adapter reads the latest version, handles a missing version, preserves UTF-8 and a trailing newline, and rejects a binary payload. |
| 1Password Connect | The schema-validated simulator supplies two versions of an item. An independent browser connection checks delivery before and after rotation. The projected requests stay equal, and a spent grant is refused. |
| Cloudflare | The compiled vault reads a deployment binding and observes a Secrets Store update. Deleted and missing bindings fail. An unverified sink and an attempted replay are refused. The Worker returns a status and an empty body. |

These checks cover local runtime and adapter behavior. Production IAM, KMS configuration, regional Google endpoints, and Cloudflare account permissions require validation in the target account. The browser assertions live in `sdk/crates/veil-gym/tests/providers.rs`. The Worker assertions live under `sdk/scripts/fixtures/cloudflare/`.

## Inspect the harness checks

### Credential redaction

`published_credentials_and_their_unlabelled_echoes_are_redacted` projects five published credential examples. For each one, the test checks the full projected request for the fixture value and checks that ordinary instructions survive. Run this test from the repository root.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-gym --test credential_discovery published_credentials_and_their_unlabelled_echoes_are_redacted
```

The same gym exercises application-defined labels and value formats. To compare two policies on the same request and check that built-in credential protection still applies, run the following from the repository root. [Define a sensitivity policy](sensitivity-policy.md)

```sh
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-gym --test credential_discovery application_
```

### Destination recheck

`external_release_authorizes_on_both_sides_of_the_read` counts reads from a test provider. An unverifiable initial observation produces zero reads. When the second observation becomes unverifiable, the vault refuses release and a later authorized attempt can still succeed.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-vault --test vault external_release_authorizes_on_both_sides_of_the_read
```

### Single-use replay

The CLI adapter browser cases call `check_fill` in `sdk/crates/veil-gym/tests/providers.rs`. Each reads the filled field through a second Chrome connection and checks that another worker step with the same grant returns `Denied::AlreadySpent`. The Cloudflare fixture checks replay inside the isolate after release. [Run all local contracts](#run-all-local-contracts)

## Recover from a failed run

The fixture tears down its service containers, client wrappers, and temporary directories when setup or a test raises an error. Chrome uses a fresh profile and a browser-assigned port. Run the same command again after correcting the reported failure.

- **A client failed its readiness check.** Run `docker info` to confirm daemon access, then check the runner output for the service name or image-pull error.
- **Chrome could not be found.** Set `VEIL_CHROME` to the full executable path and rerun.
- **The Wasm target is missing or the bindgen versions differ.** Check `rustup target list --installed` and `wasm-bindgen --version` against the prerequisites above.
- **Cargo reports ignored provider tests.** Use the shell runner. It provisions the fixtures and invokes the ignored Rust tests with their required environment.

## Verify the golden fixtures

The provider gym creates disposable secrets to check version selection. Two other suites use published fixtures to answer different questions. Run them from the repository root.

| Fixture | Source of truth | What a passing test establishes |
| --- | --- | --- |
| Credential examples in `sdk/crates/veil-gym/tests/fixtures/published_secrets.json` | AWS documentation and IETF RFCs supply the example values. Each record includes a source URL and a location in the publication. | VEIL’s gym defines the expected handling. It checks an authorized fill, a page echo, a tenant mismatch, and replay for each example. The discovery tests also check which data reaches the judge. |
| Cryptographic vectors in `sdk/crates/veil-gym/tests/fixtures/known_answers.tsv` | NIST SHA-256 examples and RFC 4231 supply both the inputs and the expected digests. | The gym’s SHA-256 and HMAC-SHA-256 checks produce the published outputs for those inputs. |

```sh
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-gym
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-gym --test crypto_vectors
```

## Exercise 1Password Connect

With Docker, Chromium, Rust and uv installed, run from the repository root. Each PR runs the same simulator in the browser and provider job.

```sh
VEIL_CHROME=/path/to/chrome uv run --locked --python 3.13 sdk/scripts/onepassword_gym.py
```

The gym validates its synthetic item against the checksum-pinned 1Password Connect OpenAPI schema. Two fields share a label and hold different private values. A wrong-subject grant produces zero reads. An approved grant reads once, and an independent Chromium connection checks the exact value written to the portal, its echo on the review page, and the final confirmation. The gym repeats the walk after rotation and compares all five model requests. Fault cases exercise missing and ambiguous fields, malformed values, mismatched item and vault identities, access denial, an unavailable server and a timeout. [Pinned vendor schema](https://github.com/1Password/connect/blob/420a61d55b8744b3732afa65f340ab5629526190/docs/openapi/spec.yaml)

### Verify account synchronization

For an account-backed run, create a dedicated test vault, a read-only Connect token, and a separate service account that can create, edit, and delete test items in that vault. Set `VEIL_OP_TEST_VAULT` to its ID, `VEIL_OP_CREDENTIALS_FILE` to the Connect credentials file, and supply `OP_CONNECT_TOKEN` and `OP_SERVICE_ACCOUNT_TOKEN` through your secret manager. Add `--live` to the command above. [1Password setup](https://www.1password.dev/connect/get-started)

The live gym starts the official API and sync containers with a temporary shared volume. It creates one synthetic login upstream, waits for Connect to serve it, rotates its password, and compares the two browser walks. It reports the observed synchronization time, deletes the item it created, and removes the containers, network and volume. Only a successful account-backed run verifies this path against 1Password.

To run it in GitHub Actions, configure a protected environment named `onepassword-gym` with the vault ID as variable `VEIL_OP_TEST_VAULT` and secrets `VEIL_OP_CREDENTIALS_JSON`, `OP_CONNECT_TOKEN`, and `OP_SERVICE_ACCOUNT_TOKEN`. Select **Live 1Password Connect gym** on `main` and run it manually.

### Provider evidence by environment

| Adapter | Checked in core CI | Hosted deployment qualification |
| --- | --- | --- |
| HashiCorp Vault KV v2 and OpenBao KV v2 | Disposable servers, real CLI reads, grant replay and an independent Chromium receipt | Customer-operated deployments require their own identity, policy and transport checks. |
| AWS Secrets Manager | CLI against a local Secrets Manager emulator, including pinned versions and browser delivery | Unverified on a hosted account. A dedicated account, region, cost limit and short-lived identity must be approved before a live run. |
| Google Cloud Secret Manager | CLI against an emulator, version selection, failed reads and browser delivery | Unverified on a hosted project. Approve the project, location, billing limit and scoped identity before a live run. |
| Cloudflare Workers | Miniflare/workerd runs the deployment secret and Secrets Store binding contracts | Unverified on hosted Workers. Deployment secrets and account-level Secrets Store bindings require separate qualification. |
| 1Password Connect | Vendor-schema simulator, two portal walks and fault fixtures | Unverified until the manual workflow emits a passing account-backed report for the revision being deployed. |

The protected `onepassword-gym` environment is restricted to the main branch. A reviewer authorizes each deployment. The workflow serializes runs, limits each to 20 minutes, and uses one synthetic item in a dedicated test vault. Its separate service-account credential can manage test items; the Connect token only needs read access. The job compares browser receipts across first use and rotation, refuses replay and checks an invalid token and a missing field. Reports contain the revision, workflow run, environment, fixed case names and a pass, fail or skip status. A skipped report supplies no account evidence. Fork PRs use the simulator.

Before and after each run the harness inventories active canary items. It deletes only its own randomly named item, including when an upstream create returned an ambiguous result. A terminated runner can leave an orphan after its cleanup stops. Use the workflow's **inspect only** option, review the dedicated vault and remove confirmed leftovers before another run. Hosted checks qualify a specific deployment independently of SDK release eligibility.

Approved AWS and Google deployment operators can run `sdk/scripts/hosted_cloud.py` from a Linux checkout with Chromium, Rust and the official provider CLI. Use three distinct short-lived identities in the dedicated account: a manager limited to test resources, a reader, and an identity denied access. Supply AWS CLI profile names or Google service account addresses. The manager needs inventory access to check for orphans. The GCP fixture creates one user-managed secret replicated in the specified region. The AWS fixture requests a seven-day recovery window on deletion. AWS documents that secrets marked for deletion are inaccessible and incur no charge. [AWS deletion semantics](https://docs.aws.amazon.com/secretsmanager/latest/userguide/manage_delete-secret.html)

```sh
VEIL_CHROME=/path/to/chromium python3 sdk/scripts/hosted_cloud.py "$provider" \
  --account "$dedicated_account_or_project" --region "$approved_region" \
  --manager "$manager" --reader "$reader" --denied "$denied" --report qualification.json
```

Set a budget and run deadline in the account or job before provisioning. A run creates at most one secret and two versions. It checks the first browser write, pinned and current selection after rotation, denied access, a missing version and single-use replay. The report contains case outcomes and counts. Add `--inspect-only` to check active leftovers without creating a resource. Abrupt job or account loss requires an independent orphan check. Cloudflare qualification still requires a dedicated Workers deployment with approved deployment-secret and Secrets Store bindings.
