#!/usr/bin/env bash
# The house gate for veil-policy: format, lint, test, and a bounded mutation sweep whose counts
# must reconcile. Prints a single GATE line only when every stage passed.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "fmt";    cargo fmt --check
echo "clippy"; cargo clippy --release --all-targets -- -D warnings
echo "test";   cargo test --release

echo "mutants"
log="$(mktemp)"
MUTANT_CPU_BUDGET="${MUTANT_CPU_BUDGET:-4}" bounded-mutants --timeout 150 2>&1 | tee "$log"
summary="$(grep -aoE '[0-9]+ mutants tested[^\r]*' "$log" | tail -1)"
[ -n "$summary" ] || { echo "GATE FAIL: no mutation summary line"; exit 1; }
echo "$summary" | grep -qE '[0-9]+ caught' || { echo "GATE FAIL: no caught count"; exit 1; }
# cargo-mutants prints "N missed" only when N>0; its absence means zero survivors.
! grep -qE '[1-9][0-9]* missed' "$log" || { echo "GATE FAIL: surviving mutants"; exit 1; }

echo "GATE PASSED: $summary"
