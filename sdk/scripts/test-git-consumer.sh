#!/usr/bin/env bash
# Build outside the workspace so Cargo performs normal Git dependency discovery.
set -euo pipefail
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
cargo new --quiet --edition 2024 --vcs none app
cd app
python3 - "$repo" <<'PY'
import json
from pathlib import Path
import subprocess
import sys

repo = Path(sys.argv[1])
commit = subprocess.check_output(["git", "-C", repo, "rev-parse", "HEAD"], text=True).strip()
with Path("Cargo.toml").open("a") as manifest:
    manifest.write(f'veil = {{ git = {json.dumps(repo.as_uri())}, rev = "{commit}" }}\n')
PY
cat > src/main.rs <<'RS'
use veil::{Policy, Sensitivity};

fn main() {
    let policy = Policy::parse("default withhold\n\"Case reference\" identifier").unwrap();
    assert_eq!(policy.classify("Case reference").sensitivity, Some(Sensitivity::Identifier));
}
RS
cargo run --quiet
