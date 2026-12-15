# /// script
# requires-python = ">=3.10"
# dependencies = ["testcontainers==4.13.3"]
# ///
"""Compare public browser transcripts and verify the gateway's crash/restart contract."""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory

from protocol_gym import SDK, run_container_cases


def main():
    with TemporaryDirectory(prefix="veil-review-") as directory:
        results = Path(directory) / "browser.json"
        command = ["cargo", "test", "--locked", "-p", "veil-gym", "--features", "browser",
                   "--test", "review_privacy"]
        with subprocess.Popen(command, cwd=SDK, stdout=sys.stderr, start_new_session=True,
                              env={**os.environ, "VEIL_REVIEW_BROWSER_REPORT": str(results)}) as cargo:
            try:
                status = cargo.wait(timeout=600)
            except (subprocess.TimeoutExpired, KeyboardInterrupt):
                # Cargo, its test binary, and Chromium belong to this invocation.
                try:
                    os.killpg(cargo.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                raise
            if status:
                raise subprocess.CalledProcessError(status, command)
        browser = json.loads(results.read_text())
    gateway = run_container_cases("review_gateway.py")
    # Guard the advertised coverage if discovery skips a scenario or a fixture is removed.
    if sorted(row["schedule"] for row in browser) != [
        "authorized", "form-changed-before-read", "form-changed-during-read"
    ] or sorted(row["boundary"] for row in gateway["boundaries"]) != [
        "after-commit-before-send", "after-http-return", "after-provider-read", "ordinary-return"
    ]:
        raise SystemExit("Incomplete or duplicate review coverage")
    if sorted(row["schedule"] for row in gateway["lease_schedules"]) != [
        "at-expiry", "concurrent-before-expiry", "expires-during-read", "just-before-expiry",
        "past-expiry", "wall-jumps-forward", "wall-rolls-back-during-read",
    ]:
        raise SystemExit("Incomplete or duplicate clock coverage")
    print(json.dumps({"schema_version": 1, "status": "passed",
                      "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SDK, text=True).strip(),
                      "modified_checkout": bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=SDK)),
                      "browser_pairs": browser, "gateway_boundaries": gateway["boundaries"],
                      "lease_schedules": gateway["lease_schedules"]}, indent=2))


if __name__ == "__main__":
    main()
