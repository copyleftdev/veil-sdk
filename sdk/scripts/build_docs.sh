#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
uv run --isolated --python 3.13 --with-requirements sdk/docs-requirements.txt mkdocs build --strict
python3 sdk/scripts/test_docs_drift.py
python3 sdk/scripts/check_discovery.py
python3 sdk/scripts/docs_drift.py "$@"
