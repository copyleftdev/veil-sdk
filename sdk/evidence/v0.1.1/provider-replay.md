## Single-use replay evidence

Tested [a09cb14fa6cb](https://github.com/copyleftdev/veil-sdk/commit/a09cb14fa6cb6d89d5e30e563132635d8642b42b) on 2026-12-12T06:08:41+00:00. Overall result **passed**.

Host: Linux x86_64. Browser: Google Chrome 153.0.8010.36.

| Adapter and local runtime | Result | First authorized use | Same grant on replay | Test |
| --- | --- | --- | --- | --- |
| OpenBao KV v2 · OpenBao dev server with local Chrome | passed | Independent Chrome connection read the pinned version 1 from the password field. | AlreadySpent | [`openbao_pinned_version_to_browser`](https://github.com/copyleftdev/veil-sdk/blob/a09cb14fa6cb6d89d5e30e563132635d8642b42b/sdk/crates/veil-gym/tests/providers.rs) |
| AWS Secrets Manager · AWS CLI and Moto with local Chrome | passed | Independent Chrome connection read the pinned version 1 from the password field. | AlreadySpent | [`aws_pinned_version_to_browser`](https://github.com/copyleftdev/veil-sdk/blob/a09cb14fa6cb6d89d5e30e563132635d8642b42b/sdk/crates/veil-gym/tests/providers.rs) |
| Google Cloud Secret Manager · gcloud and local Secret Manager emulator with local Chrome | passed | Independent Chrome connection read the pinned version 1 from the password field. | AlreadySpent | [`google_versions_to_browser`](https://github.com/copyleftdev/veil-sdk/blob/a09cb14fa6cb6d89d5e30e563132635d8642b42b/sdk/crates/veil-gym/tests/providers.rs) |
| Cloudflare · Miniflare/workerd | passed | Worker matched the expected fixture value for deployment and Secrets Store bindings. | AlreadySpent | [`test_cloudflare_worker_contract`](https://github.com/copyleftdev/veil-sdk/blob/a09cb14fa6cb6d89d5e30e563132635d8642b42b/sdk/scripts/provider_gym.py) · [Worker assertion](https://github.com/copyleftdev/veil-sdk/blob/a09cb14fa6cb6d89d5e30e563132635d8642b42b/sdk/scripts/fixtures/cloudflare/src/lib.rs) |

Each row covers a local fixture. Verify hosted identity, permissions, and deployment settings in your target account.

To repeat the assertions in a fresh clone, install the [provider gym prerequisites](https://copyleftdev.github.io/veil-sdk/run-the-provider-gym/#prepare-the-host), then run from the repository root.

```sh
git switch --detach a09cb14fa6cb6d89d5e30e563132635d8642b42b
./sdk/scripts/provider_gym.sh
```
