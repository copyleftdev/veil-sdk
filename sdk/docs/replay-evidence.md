---
search_title: "Single-use replay results by vault adapter | VEIL SDK"
description: "Inspect replay results from the VEIL v0.1.1 provider gym. See which runtime received the value, how replay was refused, and how to repeat each check."
---

# Provider replay report for v0.1.1

This retrospective run exercised the published v0.1.1 commit in disposable local environments. To evaluate an adapter, find its row, follow the named test to inspect the assertion, and use the command below the table to repeat the run. That run covered four adapters and tore down its fixtures afterward. Current coverage is listed in the [provider reference](provider-reference.md).

--8<-- "sdk/evidence/v0.1.1/provider-replay.md"

The [v0.1.1 release](https://github.com/copyleftdev/veil-sdk/releases/tag/v0.1.1) includes the Markdown and JSON reports. Subsequent tagged CI builds produce these files from the same job that exercises the providers. [Generate a report](run-the-provider-gym.md#generate-a-replay-report)
