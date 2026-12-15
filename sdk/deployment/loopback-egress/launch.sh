#!/usr/bin/env bash
# Start a trusted local runner in a new network namespace on Linux.
set -euo pipefail
if (( EUID == 0 || $# == 0 )); then
    echo 'Run as the browser user with a runner command and sudo access.' >&2
    exit 2
fi
here=$(cd -- "$(dirname -- "$0")" && pwd)
exec sudo -n -- /usr/bin/unshare --net --fork --kill-child -- \
    "$here/install-and-run.sh" "$(readlink /proc/self/ns/net)" "$(id -u)" "$(id -g)" "$@"
