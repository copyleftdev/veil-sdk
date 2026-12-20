---
search_title: "Build and verify an SDK release | VEIL"
description: "Rehearse VEIL’s release checks, package the Linux C and Python bundle, verify its checksum, and prepare a tagged GitHub Release."
---

# Ship an SDK release

VEIL distributes SDK source at a Git tag and a Linux x86-64 bundle through GitHub Releases. You need a GitHub account with permission to push the version tag and publish the draft. GitHub Actions supplies the job token for uploading assets. The Cloudflare fixture uses npm to install public test dependencies. The release process requires zero npm, crates.io, PyPI, or cloud-provider credentials. [GitHub job tokens](https://docs.github.com/en/actions/concepts/security/github_token)

## Rehearse before tagging

Open a pull request to run **SDK CI and release**. The workflow also runs on pushes to `main`. The following checks run independently.

| Check | What must pass |
| --- | --- |
| SDK and release bundle | Rust 1.90 formatting, Clippy, locked workspace tests, and published cryptographic vectors. A separate Rust application consumes the checkout as a Git dependency. CI extracts the Linux bundle, compiles its C example, and runs the Python binding tests from outside the extracted directory. |
| Browser and provider contracts | Chrome exercises the browser adapter and the [field replacement and retry schedules](release-model.md#test-a-change-at-the-release-boundary). The provider gym runs the HashiCorp Vault, OpenBao, AWS, Google Cloud, and Cloudflare contracts against disposable services and the local Workers runtime. |
| MCP and HTTP protocol contracts | The [protocol gym](run-the-protocol-gym.md) checks exact billing delivery, transcript confidentiality, and single-use grants under deterministic faults. |
| Boundary review harness | The [review harness](boundary-review.md) compares paired judge requests and checks the committed ledger against billing receipts after gateway interruption and restart. Its CI artifact is **boundary-review**. |
| Authentication lifecycle contracts | Open the **auth-replay** artifact for the tested commit. It records sign-in, token rotation and expiry, and gateway responses during issuer outage and session revocation. [Read an example run](authentication-gym.md#read-a-verified-run) |
| Documentation build | MkDocs builds the site in strict mode and resolves the source excerpts from the same checkout. |

To practice the handoff on GitHub, select **Actions → SDK CI and release → Run workflow** on your branch. Download **verified-linux-bundle** from that run and open its version directory. Only a tag push triggers the draft job. The separate Pages workflow publishes documentation from `main`.

To rehearse packaging locally, use x86-64 GNU/Linux with Rust 1.90.0, a C compiler, Python 3.11 or newer for reading the manifests, and uv. From the repository root run the following for the current 0.1.3 manifests.

```sh
RUSTUP_TOOLCHAIN=1.90.0 ./sdk/scripts/package-release.sh v0.1.3
cd sdk/target/dist/v0.1.3
sha256sum --check SHA256SUMS
```

To check the Rust consumer locally, run `RUSTUP_TOOLCHAIN=1.90.0 ./sdk/scripts/test-git-consumer.sh` from the repository root. Cargo resolves the current **commit**, so run this check after committing candidate changes in your rehearsal checkout.

The SDK job builds the Linux archive twice from the same commit on one runner. The second build uses a fresh checkout, Cargo home and target directory. Both copies pass the C and Python consumer tests, then CI compares the compressed archives byte for byte. The archive uses numeric owner and group zero, sorted entries and an epoch timestamp. Set `SOURCE_DATE_EPOCH` to the same Unix timestamp for both builds if overriding the default of zero. The compiler maps checkout and dependency paths to fixed prefixes. For a local comparison, use the same Rust toolchain, target, system linker, GNU tar and gzip versions.

The tag argument checks the intended version. Omit it to package the version declared by the workspace. Run the [provider gym](run-the-provider-gym.md) to exercise the live contracts locally. Maintainers can also run `sdk/scripts/gate.sh` with the local bounded mutation tooling for the longer mutation sweep.

## Mutation and candidate evidence

Every PR and push to main runs the grant, projection and C ABI mutation sweeps and the browser canaries. The Rust shards run each mutated crate’s own tests. The vault shard enables the native CLI and 1Password features. A separate WebAssembly shard compiles the Cloudflare module for `wasm32-unknown-unknown` and exercises deployment values and asynchronous store bindings with the matching wasm-bindgen test runner. The provider gym separately exercises the Workers runtime. The weekly campaign, each release tag, and manual SDK dispatches with **Rehearse the complete candidate gate** selected run all seven Rust crates plus the browser canaries. Each shard has one mutation worker, two build slots, and a three-hour wall-clock limit. CI runs at most four shards concurrently. Every tag produces fresh evidence, including when another run already tested the same commit.

For browser observations, download `cascade-histories` from the same run. The PR check and candidate verifier both require version 2 of the browser replay, including the immediate echo on the first model turn after a fill. They check four paired schedules across password and ordinary text fields, one field receipt per run, and matching model requests in each pair. The same artifact includes `post-submit.json` for the HTTP 422 trial. The gate requires a matching revision and seed, three runs of nine requests with seven projected capture turns per run, the ordered accessibility and pixel phases, and equal paired transcripts. [Reproduce the error-banner trial](testing-philosophy.md#a-validation-error-after-submission)

Use the verifier from the candidate revision when reviewing historical evidence. [Replay the Chromium test](testing-philosophy.md#delayed-browser-echoes)

Download the `mutation-*` artifacts from one workflow run. Each JSON report identifies the revision, tier, shard, tool version, individual outcomes, counts and reproduction command. A caught mutant failed its tests. An unviable mutant failed to build and earns no test credit. A survivor, timeout, unknown outcome, missing shard or unsuccessful process blocks the gate. Each passing shard must catch at least one regression. The browser canaries require the designated assertion to fail after a clean baseline. To reproduce the grant shard in a clean checkout, run:

```sh
cargo +1.90.0 install --locked cargo-mutants --version 27.0.0
RUSTUP_TOOLCHAIN=1.90.0 python3 sdk/scripts/mutation_campaign.py run targeted reports/veil-grant veil-grant
```

### Reviewed mutation exclusions

| Exclusion | Reason and compensating check |
| --- | --- |
| Grant CLI entry point | The sweep measures the grant kernel. The SDK workspace builds and tests the CLI and exercises grant authorization directly. |
| Projection deserializer’s `expecting` function | It formats a diagnostic. Parser and projection tests cover the accepted input and output. |
| Vault `Drop for Secret` | Safe Rust cannot inspect freed storage to confirm erasure. Review the zeroizing drop implementation when changing secret ownership. |
| Chromium `ws.rs` | A transport needs a real browser. The live adapter and browser gym exercise it against Chromium and independent receivers. |
| FFI `veil_abi_version` | Returning the current literal ABI version is equivalent. Extracted C and Python consumers check it in the release bundle. |

Changes to these filters require review alongside the tests that cover the excluded behavior. No surviving mutant is automatically classified as equivalent. The gym supplies the test oracle and sits outside the seven production crates in this sweep.

### Candidate security policy

The release gate requires successful SDK, contract, formal, documentation, mutation, and candidate-specific security jobs. The four CodeQL language analyses must each produce a completed SARIF report with zero findings. OSV must complete a full dependency scan with zero reported vulnerabilities. The candidate workflow blocks medium and high zizmor findings. There are no standing severity waivers. A policy exception requires a reviewed change with a named owner, a specific finding and an expiry; the current gate implements no runtime waiver. Missing evidence blocks signing. Run the full manual rehearsal on the intended revision before tagging.

## Prepare the release commit

1. Set the same stable `MAJOR.MINOR.PATCH` version in `sdk/Cargo.toml` under `workspace.package` and in `sdk/bindings/python/pyproject.toml` under `project`.
2. Refresh the lockfiles for the SDK and the standalone Cloudflare fixture using the commands below. Review the lockfile changes with the version bump and keep the C header and Python binding in sync with the ABI.
3. Merge the reviewed changes after the SDK, browser/provider gym, protocol gym, authentication gym, boundary review harness, and documentation checks pass. The checks can be required in the repository’s `main` branch rules. A repository administrator can restrict creation, movement, and deletion of `v*` tags to release maintainers.

From the repository root, Cargo can refresh the local package versions while retaining the existing dependency selections.

```sh
cargo metadata --format-version 1 --manifest-path sdk/Cargo.toml >/dev/null
cargo metadata --format-version 1 --manifest-path sdk/scripts/fixtures/cloudflare/Cargo.toml >/dev/null
```

## Create the draft and publish

Tag the reviewed commit using `v` followed by the exact SDK version. For example, to ship 0.1.3 from the current reviewed `origin/main`, inspect the commit before pushing its tag.

```sh
git fetch origin main
git show --no-patch --oneline origin/main
git tag -a v0.1.3 origin/main -m "VEIL 0.1.3"
git push origin refs/tags/v0.1.3
```

GitHub reruns the SDK, browser/provider, protocol, authentication, boundary review, documentation, and ProVerif jobs at the tag. The **Release candidate eligibility** check collects their results and requires every job to succeed before signing. A version mismatch or a failing check blocks the draft. After they pass, the draft job downloads the tested archive, verifies its SHA-256 checksum, confirms the tag still points to the tested commit, checks that the provider replay report passed against the same clean commit, and attaches the archive, checksum, provider replay reports, and three assurance files using its repository-scoped `contents: write` permission. The draft job runs without checking out or executing project code. [GitHub CLI release creation](https://cli.github.com/manual/gh_release_create)

Review the draft notes and the candidate’s workflow results. From the reviewed checkout, verify the seven signed assets and their downloadable Sigstore bundle using the full approved commit SHA and the numeric ID of the successful tag workflow run. The release maintainer needs draft access and read access to the repository’s immutable-release setting.

```sh
python3 sdk/scripts/publish_candidate.py "$tag" "$approved_commit" "$run_id"
```

Repeat that command with `--publish` to approve publication. Approval expires seven days after the tag run was created. The command verifies every downloaded digest, its signer, source tag, commit and run, then rechecks the tag and draft inventory. GitHub must have immutable releases enabled before publication. GitHub locks published assets and the tag. Maintainers with release write access can still edit drafts and publish through GitHub directly; restrict that authority to trusted release operators. [GitHub immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)

If independent verification of a published release fails, suspend distribution, preserve the run ID, tag commit, asset digests and verification logs, and notify release maintainers. Investigate the signing workflow and repository access before issuing a corrected version under a new tag. Keep the incident and affected version visible to consumers.

## Verify release provenance

Starting with v0.1.3, the tagged SDK workflow attests the Linux archive and the machine-readable provider replay report after the required workflow jobs pass. The signing job requires a protected tag and runs on GitHub-hosted infrastructure. The current workflow also attests the checksum, Markdown replay report and three assurance files. New drafts attach the signing output as `provenance.sigstore.json`. The approval command checks that bundle against each of its seven subjects and the approved workflow run. Each subject is verified against the tested commit before the draft is created. Older tags retain their original signed assets.

After a signed release is published, use an authenticated GitHub CLI in an empty directory. Set the tag to that release. Maintainers with draft access can run the same checks before publication.

```sh
set -eu
repo=copyleftdev/veil-sdk
tag=v0.1.3
archive="veil-ffi-${tag#v}-x86_64-unknown-linux-gnu.tar.gz"
gh release download "$tag" --repo "$repo" --pattern "$archive" --pattern provider-replay.json
commit=$(gh api "repos/$repo/commits/refs/tags/$tag" --jq .sha)
for asset in "$archive" provider-replay.json; do
  gh attestation verify "$asset" --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/sdk.yml" \
    --source-ref "refs/tags/$tag" --source-digest "$commit" --deny-self-hosted-runners
done
```

Both verifications must succeed. The replay report describes the local environments and assertions exercised in the run. [GitHub artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations)

## Package a published SDK for container builds

The GHCR workflow packages an already-published, stable x86-64 GNU/Linux release. It verifies the archive against the SDK signer, tag and source commit, then copies the C header, shared library, Python wrapper, examples and license texts into `/opt/veil`. It builds and runs the C example and loads the native ABI from Python before giving the publishing job the tested image.

A maintainer can dispatch the workflow on `main` with the desired release tag.

```sh
gh workflow run publish-sdk-package.yml --repo copyleftdev/veil-sdk --ref main -f release_tag=v0.1.3
```

After the first publication, set the package visibility to public in GitHub Packages and confirm an anonymous pull. The workflow summary records the published digest. For deployment, pin the package by that digest. The SDK image is a build stage for a glibc-based application image. After publishing version 0.1.3, a Python application can load the binding during its own image build.

```dockerfile
FROM ghcr.io/copyleftdev/veil-sdk:0.1.3 AS veil
FROM python:3.13-slim-trixie
COPY --from=veil /opt/veil/ /opt/veil/
ENV PYTHONPATH=/opt/veil
RUN python -c "import veil; assert veil.abi_version() == 1"
```

Use a final image with Python installed for the Python wrapper, or compile a C consumer against `/opt/veil/include` and load `/opt/veil/veil/libveil_ffi.so`. To rehearse locally on x86-64 GNU/Linux, run `sdk/deployment/oci/build.sh v0.1.3 /tmp/veil-package` with a Docker Buildx builder that supports Docker archive export (CI uses the `docker-container` driver), an authenticated GitHub CLI, jq, Python 3 and a C compiler. The same command runs in read-only PR checks.

## Use the published files

A Rust application can depend on a published tag in its own `Cargo.toml`. For version 0.1.3, use the following dependency entry.

```toml
[dependencies]
veil = { git = "https://github.com/copyleftdev/veil-sdk.git", tag = "v0.1.3" }
```

C and Python users on x86-64 GNU/Linux can download the archive and `SHA256SUMS` into one directory. The hosted binary is built on Ubuntu 24.04. On other platforms build `veil-ffi` from the tagged source.

```sh
sha256sum --check SHA256SUMS
tar -xzf veil-ffi-0.1.3-x86_64-unknown-linux-gnu.tar.gz
cd veil-ffi-0.1.3-x86_64-unknown-linux-gnu
python3 -c 'import veil; print(veil.abi_version())'
```

The example prints `1` for ABI version 1. Open the bundled `README.md` to run a field classification from your application directory in Python or compile `examples/classify.c` against the same library. C headers live under `include/`. The shared library sits beside the Python wrapper under `veil/`. The wrapper finds the library there automatically.

## Verify the release assurance manifest

Download all assets for the version. The versioned `assurance-manifest.json` records the tested commit, workflow run and attempt, source ref, checkout state, runtime versions, case inventories and SHA-256 digests. The signed evidence file holds the individual case outcomes, mutation identities, formal verdicts, projection seeds and bounded browser and MCP receipts. The accompanying Markdown summary names the scope and remaining deployment assumptions. Hosted credentials are outside the local provider campaign.

Start from a tag and commit you trust. For a release that includes `provenance.sigstore.json`, start from a checkout of that revision. Use the downloaded bundle to verify the archive and six evidence files against the protected tag and SDK workflow, then reconstruct the manifest from the downloaded bytes. Set `tag`, `commit`, and `run` to the expected release values. The verifier and its inventory use only Python 3.11 or newer.

```sh
(
set -e
repo=copyleftdev/veil-sdk
gh release verify "$tag" --repo "$repo"
mkdir downloads
gh release download "$tag" --repo "$repo" --dir downloads
archive="veil-ffi-${tag#v}-x86_64-unknown-linux-gnu.tar.gz"
for asset in "$archive" SHA256SUMS provider-replay.json provider-replay.md assurance-manifest.json assurance-evidence.json assurance-summary.md; do
  gh attestation verify "downloads/$asset" --bundle downloads/provenance.sigstore.json \
    --repo "$repo" --signer-workflow "$repo/.github/workflows/sdk.yml" \
    --source-ref "refs/tags/$tag" --source-digest "$commit" --deny-self-hosted-runners
done
python3 sdk/scripts/assurance_manifest.py verify downloads "$tag" "$commit" "$run"
)
```

A full tagless rehearsal exercises assembly, reconstruction and rejection of damaged evidence using the same suite inventories. The protected-tag path signs the assurance files along with the SDK bytes. Older releases retain the evidence originally attached to their tags.

## Repository enforcement and recovery

The main ruleset requires a pull request, successful checks from GitHub Actions on the up-to-date integration, and clean results under the configured CodeQL, zizmor and OSV alert thresholds. The required check names and GitHub App IDs are recorded in `.github/policy/main.json`. The SDK aggregate runs even after an upstream failure and verifies its named prerequisites. The full tag gate uses a separate status name. CODEOWNERS routes changes to workflows, model files, verification scripts, runtime code and bindings to the project owner. The repository has a single maintainer. PR review is visible, with zero independent approvals required. A second ruleset blocks deletion and force pushes to main. Both main rulesets have empty bypass lists.

For changes to grants, vault reads, projection, workflows, or release signing, an independent reviewer should trace the affected boundary before approving. For a secret-handling change, check what the destination received and what reached the model on the next turn. For a workflow or release change, check who can trigger it, which token permissions it receives, and which commit produced the published artifact. Record the review on the pull request so readers can distinguish human approval from passing CI.

Dependabot opens weekly version-update PRs for GitHub Actions, Cargo, Python packages, the Cloudflare fixture’s npm packages, and the gym container images. Routine updates have a seven-day cooldown after upstream publication. Security updates can open separately in response to alerts. Review these changes through the ordinary pull request checks. For workflow changes, verify that action references remain pinned to the intended upstream commit. [Dependency update configuration](https://github.com/copyleftdev/veil-sdk/blob/main/.github/dependabot.yml)

The separate tag ruleset covers creation, updates and deletion of `v*` tags. Repository administrators hold its release authority. That exception applies to the tag pattern; it grants no exemption on main. The policy inventory includes inherited active rulesets and checks for overlapping legacy main protection.

The daily read-only audit compares the live inventory, ref patterns, required checks, integration IDs, review parameters, scanning thresholds and tag restrictions to the reviewed snapshots. GitHub hides bypass actors from ordinary readers. A privileged inspection records the ruleset's update timestamp after verifying the complete actor list. A changed timestamp fails the public audit until a maintainer inspects the new version. Treat inspection errors as a failed audit. To reproduce it locally, use a token with repository administration read access and run `python3 sdk/scripts/repository_policy.py`. The scheduled workflow uses its contents-read token to query the exact main ref. An inaccessible legacy rule or a failed lookup makes the audit fail.

For intentional changes, validate the proposed rules on a disposable branch first. Inspect the ruleset history and legacy protection with repository administration read access. Compare the live rules to the proposed snapshots. Run `python3 sdk/scripts/repository_policy.py --record` only after the privileged comparison passes and submit the changed snapshot and inspection record for review. To recover from unintended drift, restore the reviewed configuration using repository administration authority, record the inspection, and rerun the workflow. Handle any emergency change through the same retrospective review.

## Input and ABI qualification

The release bundle targets x86-64 Linux with glibc and C ABI 1. The input-assurance workflow builds and installs the Python wheel separately on CPython 3.9 through 3.14. Each interpreter loads the same shared library through its installed wheel and runs the binding tests, including the optional document parsers. macOS, Windows, musl, other architectures and newer interpreters require separate deployment qualification. The Rust workspace uses the pinned release compiler. The native feature jobs exercise the default core, CLI providers, 1Password Connect, and the two native provider features together. Chromium live transport and the wasm32 Workers binding run in their own browser and isolate jobs.

The native campaign mutates a checked-in synthetic corpus across the four C calls and the Chromium adapter's response handling. It checks named positive controls before accepting a suite result. The report lists the exact test inventory, Rust and proptest versions, seed, case count, resource limits and Git revision. PRs exercise 128 generated cases per property and weekly runs exercise 4,096. Reproduce the latter on Linux with Python 3.11 or newer:

```sh
RUSTUP_TOOLCHAIN=1.90.0 python3 sdk/scripts/surface_campaign.py --deep --seed 39040 --report surfaces.json
```

A signal crash, nonzero test exit, CPU limit, build timeout and test wall timeout produce distinct outcomes. A test wall timeout identifies a possible hang; it cannot establish the cause. Replay a failing seed using the same tier and compiler. Proptest shrinks failing inputs and writes replay seeds in the relevant crate's `tests/*.regressions` file. Commit the minimized regression with the fix. The workflow retains these files even on failure.

The C smoke program exercises independent allocation lifetimes, invalid UTF-8, null arguments, error records and null cleanup under AddressSanitizer and UndefinedBehaviorSanitizer. The sanitizers instrument the C caller. A pinned Miri job separately checks the Rust side of selected ABI ownership and error paths. Callers must supply readable, NUL-terminated input and free each VEIL-owned output once. The harness excludes fabricated pointers and double frees, which violate the C contract. Real browser I/O, provider clients and subprocesses run in the integration gyms outside Miri.

The controlled policy trial advanced a disposable target after its checks passed. With the proposed rules active, GitHub reported the pull request as behind. Updating the branch reran the checks. Each required context appeared once from the configured Actions app and the integrated pull request merged without bypass. [Disposable policy trial](https://github.com/copyleftdev/veil-sdk/pull/47)
