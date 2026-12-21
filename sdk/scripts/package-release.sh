#!/usr/bin/env bash
# Build and exercise the same Linux bundle a maintainer attaches to a release.
set -euo pipefail
cd "$(dirname "$0")/.."
sdk=$PWD
if [[ $# -gt 1 || $(uname -sm) != "Linux x86_64" ]]; then
  echo "Usage on x86-64 Linux: package-release.sh [vMAJOR.MINOR.PATCH]" >&2
  exit 2
fi

version=$(python3 - <<'PY'
import re
import tomllib
from pathlib import Path

def manifest(path):
    return tomllib.loads(Path(path).read_text())

version = manifest("Cargo.toml")["workspace"]["package"]["version"]
if version != manifest("bindings/python/pyproject.toml")["project"]["version"]:
    raise SystemExit("The Python and SDK versions differ.")
number = r"(?:0|[1-9][0-9]*)"
if not re.fullmatch(rf"{number}\.{number}\.{number}", version):
    raise SystemExit("The release bundle requires a stable MAJOR.MINOR.PATCH version.")
print(version)
PY
)
if [[ $# == 1 && $1 != "v$version" ]]; then
  echo "Tag $1 does not match the SDK version v$version." >&2
  exit 1
fi

target=x86_64-unknown-linux-gnu
name="veil-ffi-$version-$target"
dist="$sdk/target/dist/v$version"
umask 022
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
# Rust records dependency and workspace paths in panic locations in the shared library.
rust_config=$(python3 - <<'PYFLAGS'
import json
import os
from pathlib import Path

sdk = Path.cwd()
cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).absolute()
flags = [f"--remap-path-prefix={sdk}=/veil/sdk", f"--remap-path-prefix={cargo}=/cargo"]
print("build.rustflags=" + json.dumps(flags, ensure_ascii=False))
PYFLAGS
)
cargo build --config "$rust_config" --locked -p veil-ffi --release --target "$target" --target-dir "$sdk/target"
mkdir -p "$stage/$name/include" "$stage/$name/veil" "$stage/$name/examples" "$stage/check"
cp bindings/README.md ../LICENSE-MIT ../LICENSE-APACHE "$stage/$name/"
cp bindings/c/classify.c "$stage/$name/examples/"
cp crates/veil-ffi/include/veil.h "$stage/$name/include/"
cp bindings/python/veil/{__init__,documents}.py "target/$target/release/libveil_ffi.so" "$stage/$name/veil/"
# Keep archive bytes independent of staging time, traversal order and builder identity.
LC_ALL=C tar --sort=name --format=gnu --mtime="@${SOURCE_DATE_EPOCH:-0}" \
  --owner=0 --group=0 --numeric-owner -C "$stage" -cf - "$name" \
  | gzip -n > "$stage/$name.tar.gz"

# Exercise the extracted header, shared library and wrapper in isolation.
cd "$stage/check"
tar -xzf "../$name.tar.gz"
bundle="$PWD/$name"
cc "$bundle/examples/classify.c" -I"$bundle/include" -L"$bundle/veil" -lveil_ffi -o classify
LD_LIBRARY_PATH="$bundle/veil" ./classify | python3 -c '
import json, sys
assert json.load(sys.stdin) == {"matched": True, "sensitivity": "identifier", "in_qi_set": False}
'
mkdir tests
cp "$sdk/bindings/python/tests/"test_*.py tests/
env -u VEIL_FFI_LIB PYTHONPATH="$bundle" \
  uv run --isolated --python 3.9 --with pytest==8.4.2 --with defusedxml==0.7.1 python -m pytest -q tests

cd "$stage"
sha256sum "$name.tar.gz" > SHA256SUMS
mkdir -p "$dist"
cp "$name.tar.gz" SHA256SUMS "$dist/"
echo "Verified bundle in $dist"
