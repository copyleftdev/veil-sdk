#!/usr/bin/env bash
# The house gate for the VEIL SDK: format, lint, test, and a bounded mutation sweep per crate at
# zero survivors. One documented exclusion: `Secret::drop`'s zeroization is a security side-effect
# not observable from safe Rust, so no test can catch its removal; it is verified by reading.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "fmt";    cargo fmt --check
echo "clippy"; cargo clippy --release --all-targets -- -D warnings
echo "test";   cargo test --release

sweep() { # crate [extra bounded-mutants args...]
  local crate="$1"; shift
  echo "mutants: $crate"
  local log; log="$(mktemp)"
  ( cd "crates/$crate" && MUTANT_CPU_BUDGET="${MUTANT_CPU_BUDGET:-4}" bounded-mutants --timeout 150 "$@" ) 2>&1 | tee "$log"
  grep -aoE '[0-9]+ mutants tested[^\r]*' "$log" | tail -1 | grep -qE '[0-9]+ caught' || { echo "GATE FAIL: $crate no summary"; exit 1; }
  ! grep -qE '[1-9][0-9]* missed' "$log" || { echo "GATE FAIL: $crate survivors"; exit 1; }
}

sweep veil-policy
sweep veil-grant --exclude '**/bin/*.rs'
sweep veil-projection --exclude-re 'expecting'
sweep veil-vault --exclude-re 'Drop for Secret'
sweep veil-worker
# The CDP live transport (ws.rs) drives a real browser and is covered by the ignored live test, not
# the gate; its mutants are excluded, as E06/E08 set out for a production adapter.
sweep veil-adapter-cdp --exclude '**/ws.rs'
# veil_abi_version returns the ABI_VERSION constant (1); the literal-1 mutant is identical.
sweep veil-ffi --exclude-re 'veil_abi_version'

# veil-gym is an instrument (an adversarial bench over the gated crates), covered by the fmt,
# clippy and test steps above but not mutation-swept, as the experiment harnesses were not.
echo "python binding"
cargo build --release -p veil-ffi
if command -v python3 >/dev/null && python3 -c "import pytest" 2>/dev/null; then
  ( cd bindings/python && python3 -m pytest tests -q )
else
  echo "  (pytest unavailable; skipping python binding tests)"
fi

echo "GATE PASSED"
