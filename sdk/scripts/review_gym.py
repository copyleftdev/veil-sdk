# /// script
# requires-python = ">=3.10"
# dependencies = ["testcontainers==4.13.3"]
# ///
"""Compare public browser transcripts and verify the gateway's crash/restart contract."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from protocol_gym import SDK, run_container_cases


def main():
    with TemporaryDirectory(prefix="veil-review-") as directory:
        results = Path(directory) / "browser.json"
        subprocess.run(["cargo", "test", "--locked", "-p", "veil-gym", "--features", "browser",
                        "--test", "review_privacy"], cwd=SDK, check=True, stdout=sys.stderr, timeout=600,
                       env={**os.environ, "VEIL_REVIEW_BROWSER_REPORT": str(results)})
        browser = json.loads(results.read_text())
    gateway = run_container_cases("review_gateway.py")
    # Guard the advertised coverage if discovery skips a scenario or a fixture is removed.
    if sorted(row["schedule"] for row in browser) != [
        "authorized", "form-changed-before-read", "form-changed-during-read"
    ] or sorted(row["boundary"] for row in gateway) != [
        "after-commit-before-send", "after-http-return", "after-provider-read", "ordinary-return"
    ]:
        raise SystemExit("Incomplete or duplicate review coverage")
    print(json.dumps({"schema_version": 1, "status": "passed",
                      "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SDK, text=True).strip(),
                      "modified_checkout": bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=SDK)),
                      "browser_pairs": browser, "gateway_boundaries": gateway}, indent=2))


if __name__ == "__main__":
    main()
