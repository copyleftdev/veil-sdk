#!/usr/bin/env bash
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
exec uv run --script "$(dirname "$0")/provider_gym.py"
