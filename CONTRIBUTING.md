# Contributing to VEIL

VEIL accepts bug reports, documentation corrections, test cases and code changes through GitHub. The supported SDK lives in `sdk/`. A good first change is a synthetic test case that shows which value the destination receives and what the model sees afterward.

## Report a problem

Open a [GitHub issue](https://github.com/copyleftdev/veil-sdk/issues/new) with the SDK version or commit, the runtime or adapter, the steps to reproduce the behavior, and the expected and observed results. Replace private data with invented values before sharing a fixture, screenshot or log. If the finding could expose a secret or bypass a grant, use [private vulnerability reporting](SECURITY.md).

## Test a change

From the repository root, run the tests for the affected crate. For example, the sensitivity policy crate uses the following commands. CI uses Rust 1.90.0 for the SDK.

```sh
cargo +1.90.0 fmt --manifest-path sdk/Cargo.toml --all --check
cargo +1.90.0 test --locked --manifest-path sdk/Cargo.toml -p veil-policy
```

For a change to secret handling, include a synthetic regression case that observes both the approved destination and the model-facing output. For a vault adapter, exercise the provider contract and its failure path. The [testing philosophy](sdk/docs/testing-philosophy.md) describes the checks and the [provider gym guide](sdk/docs/run-the-provider-gym.md) explains how to run the disposable fixtures.

## Open a pull request

Target `main`. Describe the behavior change, link the issue if one exists, and list the tests you ran. Update the relevant guide when changing a public contract or installation step. Reviewers can use the CI results and the [release guide](sdk/docs/sdk-releases.md) to trace evidence for the affected component.

VEIL is distributed under the [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) license.
