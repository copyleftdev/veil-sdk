#!/usr/bin/env bash
# Prepare a container build stage from the signed Linux SDK release.
set -euo pipefail

tag=${1:?usage: build.sh vMAJOR.MINOR.PATCH output-directory}
[[ $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || { echo "Invalid release tag" >&2; exit 1; }
mkdir -p "${2:?missing output directory}"
out=$(realpath "$2")
repo=copyleftdev/veil-sdk
recipe=$(realpath "$(dirname "$0")/Dockerfile")
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

details=$(gh release view "$tag" --repo "$repo" --json tagName,isDraft,isPrerelease)
jq -e --arg tag "$tag" '.tagName == $tag and (.isDraft or .isPrerelease | not)' <<<"$details" >/dev/null
commit=$(gh api "repos/$repo/commits/refs/tags/$tag" --jq .sha)
archive="veil-ffi-${tag#v}-x86_64-unknown-linux-gnu.tar.gz"
gh release download "$tag" --repo "$repo" --pattern "$archive" --dir "$stage"
gh attestation verify "$stage/$archive" --repo "$repo" \
  --signer-workflow "$repo/.github/workflows/sdk.yml" --source-ref "refs/tags/$tag" \
  --source-digest "$commit" --deny-self-hosted-runners

mkdir -p "$stage/context/bundle"
tar -xzf "$stage/$archive" --no-same-owner --strip-components=1 -C "$stage/context/bundle"
image="ghcr.io/$repo:${tag#v}"
docker buildx build --file "$recipe" --platform linux/amd64 --network none \
  --build-arg SOURCE_DATE_EPOCH=0 --provenance=false --tag "$image" \
  --label "org.opencontainers.image.source=https://github.com/$repo" \
  --label "org.opencontainers.image.revision=$commit" --label "org.opencontainers.image.version=${tag#v}" \
  --label 'org.opencontainers.image.licenses=MIT OR Apache-2.0' \
  --output "type=docker,rewrite-timestamp=true,dest=$out/image.tar" "$stage/context"
docker load --input "$out/image.tar"
container=$(docker create "$image" /unused)
trap 'docker rm "$container" >/dev/null; rm -rf "$stage"' EXIT
docker cp "$container:/opt/veil" "$stage/installed"
diff -qr --no-dereference "$stage/context/bundle" "$stage/installed"
env -u VEIL_FFI_LIB PYTHONPATH="$stage/installed" python3 -s -c 'import veil; assert veil.abi_version() == 1'
cc "$stage/installed/examples/classify.c" -I"$stage/installed/include" -L"$stage/installed/veil" -lveil_ffi -o "$stage/classify"
LD_LIBRARY_PATH="$stage/installed/veil" "$stage/classify" | jq -e '.matched and .sensitivity == "identifier"'
