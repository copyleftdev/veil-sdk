#!/usr/bin/env bash
set -euo pipefail
cd "$SRC/veil/fuzz"
export CARGO_NET_OFFLINE=true
cargo fuzz build --fuzz-dir . --target-dir /tmp/veil-fuzz-build policy
cp /tmp/veil-fuzz-build/x86_64-unknown-linux-gnu/release/policy "$OUT/policy"
zip -q -j "$OUT/policy_seed_corpus.zip" seeds/policy/*
