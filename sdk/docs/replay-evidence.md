---
search_title: "Single-use replay results by vault adapter | VEIL SDK"
description: "Find the current local vault contracts, check the CI receipt for a specific commit, and compare the archived v0.1.1 results."
---

# Provider replay evidence

## Current adapter contracts

The table lists the cases required by the release assurance inventory. To inspect an observed result, open a completed SDK run on `main` and download **provider-replay**. Its JSON records the tested commit, fixture, first-use observation and replay outcome for each adapter. These runs use local fixtures. Hosted deployments require separate qualification. [SDK runs on main](https://github.com/copyleftdev/veil-sdk/actions/workflows/sdk.yml?query=branch%3Amain) · [Verified six-adapter run](https://github.com/copyleftdev/veil-sdk/actions/runs/49640576056)

<!-- generated: provider contracts -->

| Adapter | Local fixture | Contract |
| --- | --- | --- |
| OpenBao KV v2 | OpenBao dev server with local Chrome | [`openbao_pinned_version_to_browser`](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/providers.rs) |
| AWS Secrets Manager | AWS CLI and Moto with local Chrome | [`aws_pinned_version_to_browser`](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/providers.rs) |
| HashiCorp Vault KV v2 | HashiCorp Vault 2.2.2 dev server with local Chrome | [`hashicorp_vault_versions_to_browser`](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/providers.rs) |
| Google Cloud Secret Manager | gcloud and local Secret Manager emulator with local Chrome | [`google_versions_to_browser`](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/providers.rs) |
| 1Password Connect | local Connect simulator with Chromium | [`test_onepassword_connect_simulator`](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/scripts/onepassword_gym.py) |
| Cloudflare | Miniflare/workerd | [`test_cloudflare_worker_contract`](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/scripts/provider_gym.py) |

<!-- end: provider contracts -->

## Archived v0.1.1 results

This retrospective run exercised the published v0.1.1 commit in disposable local environments. To evaluate an adapter, find its row, follow the named test to inspect the assertion, and use the command below the table to repeat the run. That run covered four adapters and tore down its fixtures afterward. Current coverage is listed in the [provider reference](provider-reference.md).

--8<-- "sdk/evidence/v0.1.1/provider-replay.md"

The [v0.1.1 release](https://github.com/copyleftdev/veil-sdk/releases/tag/v0.1.1) includes the Markdown and JSON reports. Subsequent tagged CI builds produce these files from the same job that exercises the providers. [Generate a report](run-the-provider-gym.md#generate-a-replay-report)
