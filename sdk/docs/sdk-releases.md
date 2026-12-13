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

The tag argument checks the intended version. Omit it to package the version declared by the workspace. Run the [provider gym](run-the-provider-gym.md) to exercise the live contracts locally. Maintainers can also run `sdk/scripts/gate.sh` with the local bounded mutation tooling for the longer mutation sweep.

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

GitHub reruns the SDK, browser/provider, protocol, authentication, boundary review, documentation, and ProVerif jobs at the tag. The required **SDK and release bundle** check collects their results and requires every job to succeed before signing. A version mismatch or a failing check blocks the draft. After they pass, the draft job downloads the tested archive, verifies its SHA-256 checksum, confirms the tag still points to the tested commit, checks that the provider replay report passed against the same clean commit, and attaches the archive, checksum manifest, and replay reports using its repository-scoped `contents: write` permission. The draft job runs without checking out or executing project code. [GitHub CLI release creation](https://cli.github.com/manual/gh_release_create)

Open **Releases**, review the draft notes, binary checksum, and the Markdown and JSON replay evidence, and select **Publish release**. For a transient test failure, rerun the failed jobs at the same tag. If an upload was interrupted after draft creation, download **verified-linux-bundle** from that tag run, check the checksum, and download **provider-replay** from the same run to recover either report. Confirm its commit matches the tag before attaching missing files in the draft editor. For a code correction after publication, ship a new patch version.

## Verify release provenance

Starting with v0.1.3, the tagged SDK workflow attests the Linux archive and the machine-readable provider replay report after the required workflow jobs pass. The signing job requires a protected tag and runs on GitHub-hosted infrastructure. The draft job verifies both subjects against the tested commit before attaching the files. The SHA-256 manifest covers the archive. The attestation links the two files to their producing workflow.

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
