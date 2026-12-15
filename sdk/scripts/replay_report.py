"""Run the checked-out provider gym and report its single-use replay assertions."""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import platform
import re
import shlex
import subprocess
import tempfile
from xml.etree import ElementTree


NATIVE_TESTS = {
    "OpenBao KV v2": ("openbao_pinned_version_to_browser", "OpenBao dev server"),
    "AWS Secrets Manager": ("aws_pinned_version_to_browser", "AWS CLI and Moto"),
    "HashiCorp Vault KV v2": ("hashicorp_vault_versions_to_browser", "HashiCorp Vault 2.2.2 dev server"),
    "Google Cloud Secret Manager": ("google_versions_to_browser", "gcloud and local Secret Manager emulator"),
}
NATIVE_SUITE = "test_provider_contracts"
CONNECT_SUITE = "test_onepassword_connect_simulator"
WORKER_SUITE = "test_cloudflare_worker_contract"
SOURCE = "https://github.com/copyleftdev/veil-sdk/blob"
REPRODUCE = "./sdk/scripts/provider_gym.sh"


def suite_outcomes(junit):
    if not junit.exists():
        return {}
    outcomes = {}
    for case in ElementTree.parse(junit).iter("testcase"):
        if case.get("classname", "").split(".")[-1] != "provider_gym":
            continue
        status = next((status for tag, status in (("error", "error"), ("failure", "failed"),
                      ("skipped", "skipped")) if case.find(tag) is not None), "passed")
        outcomes[case.attrib["name"]] = status
    return outcomes


def run_gym(root, junit):
    options = os.environ.get("PYTEST_ADDOPTS", "")
    env = {**os.environ, "PYTEST_ADDOPTS": f"{options} --junitxml={shlex.quote(str(junit))}"}
    native = {}
    with subprocess.Popen([REPRODUCE], cwd=root, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, errors="replace") as child:
        for line in child.stdout:
            print(line, end="", flush=True)
            match = re.fullmatch(r"test (\w+) \.\.\. (ok|FAILED|ignored)(?:, [^\n]*)?\n?", line)
            if match:
                name, outcome = match.groups()
                native[name] = {"ok": "passed", "FAILED": "failed", "ignored": "skipped"}[outcome]
        return child.wait(), native


def results(commit, native, suites):
    rows = []
    for provider, (test, env) in NATIVE_TESTS.items():
        status = native.get(test, "unobserved")
        suite = suites.get(NATIVE_SUITE)
        if suite == "skipped":
            status = "skipped"
        elif status == "passed" and suite != "passed":
            status = "unconfirmed"
        rows.append({
            "provider": provider, "environment": env + " with local Chrome", "test": test,
            "assertions": f"{SOURCE}/{commit}/sdk/crates/veil-gym/tests/providers.rs",
            "status": status,
            "first_use": "Independent Chrome connection read the pinned version 1 from the password field."
                         if status == "passed" else None,
            "replay": "AlreadySpent" if status == "passed" else None,
        })
    status = suites.get(CONNECT_SUITE, "unobserved")
    rows.append({
        "provider": "1Password Connect", "environment": "local Connect simulator with Chromium",
        "test": CONNECT_SUITE, "assertions": f"{SOURCE}/{commit}/sdk/crates/veil-gym/tests/onepassword.rs",
        "test_file": f"{SOURCE}/{commit}/sdk/scripts/onepassword_gym.py",
        "status": status,
        "first_use": "An independent browser connection verified the portal receipt before and after rotation."
                     if status == "passed" else None,
        "replay": "AlreadySpent" if status == "passed" else None,
    })
    status = suites.get(WORKER_SUITE, "unobserved")
    rows.append({
        "provider": "Cloudflare", "environment": "Miniflare/workerd", "test": WORKER_SUITE,
        "assertions": f"{SOURCE}/{commit}/sdk/scripts/fixtures/cloudflare/src/lib.rs",
        "test_file": f"{SOURCE}/{commit}/sdk/scripts/provider_gym.py",
        "driver": f"{SOURCE}/{commit}/sdk/scripts/fixtures/cloudflare/contract.mjs",
        "status": status,
        "first_use": "Worker matched the expected fixture value for deployment and Secrets Store bindings."
                     if status == "passed" else None,
        "replay": "AlreadySpent" if status == "passed" else None,
    })
    return rows


def markdown(report):
    commit = report["commit"]
    dirty = " (local changes present)" if report["modified_checkout"] else ""
    lines = [
        "## Single-use replay evidence", "",
        f"Tested [{commit[:12]}](https://github.com/copyleftdev/veil-sdk/commit/{commit}){dirty} "
        f"on {report['started_utc']}. Overall result **{report['status']}**.", "",
        f"Host: {report['host']}. Browser: {report['browser']}.", "",
        "| Adapter and local runtime | Result | First authorized use | Same grant on replay | Test |",
        "| --- | --- | --- | --- | --- |",
    ]
    for row in report["cases"]:
        source_link = f"[`{row['test']}`]({row.get('test_file', row['assertions'])})"
        if "driver" in row:
            source_link += f" · [Worker assertion]({row['assertions']})"
        lines.append(f"| {row['provider']} · {row['environment']} | {row['status']} | "
                     f"{row['first_use'] or 'Unconfirmed'} | {row['replay'] or 'Unconfirmed'} | "
                     f"{source_link} |")
    lines.extend(["", "All six adapters use local fixtures. Hosted deployment is unverified by this run. Verify identity, permissions, "
                  "and deployment settings in your target account.", "",
                  "To repeat the assertions in a fresh clone, install the "
                  "[provider gym prerequisites](https://copyleftdev.github.io/veil-sdk/run-the-provider-gym/#prepare-the-host), "
                  "then run from the repository root.", "", "```sh", f"git switch --detach {commit}",
                  REPRODUCE, "```", ""])
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path("sdk/target/replay-evidence"))
    args = parser.parse_args()
    root = Path(subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip())
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    modified = bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=root))
    chrome = os.environ.get("VEIL_CHROME")
    browser = (subprocess.check_output([chrome, "--version"], text=True).strip() if chrome
               else "auto-discovered by the gym (version unrecorded)")
    started = datetime.now(timezone.utc).isoformat(timespec="seconds")
    with tempfile.TemporaryDirectory(prefix="veil-replay-") as temp:
        junit = Path(temp) / "provider.xml"
        code, native = run_gym(root, junit)
        cases = results(commit, native, suite_outcomes(junit))
    passed = code == 0 and all(row["status"] == "passed" for row in cases)
    report = {"schema_version": 1, "rustc": subprocess.check_output(["rustc","--version"],text=True).strip(), "behavior": "single-use-replay", "environment": "local-fixtures", "hosted_qualification": "unverified", "commit": commit,
              "modified_checkout": modified, "started_utc": started, "host": f"{platform.system()} {platform.machine()}",
              "browser": browser, "reproduce": REPRODUCE, "gym_exit_code": code,
              "status": "passed" if passed else "incomplete or failed", "cases": cases}
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output / "provider-replay.json").write_text(json.dumps(report, indent=2) + "\n")
    (args.output / "provider-replay.md").write_text(markdown(report))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
