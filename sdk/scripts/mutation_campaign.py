"""Collect and check commit-bound mutation evidence. Run from any checkout directory."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import browser_canary

ROOT = Path(__file__).resolve().parents[2]
VERSION = "27.0.0"
# The corresponding exclusion ledger is in sdk/docs/sdk-releases.md.
CRATES = {
    "veil-grant": ["--exclude", "**/bin/*.rs"],
    "veil-policy": [],
    "veil-projection": ["--exclude-re", "expecting"],
    "veil-worker": [],
    "veil-vault": ["--features", "onepassword-connect,provider-cli", "--exclude", "**/cloudflare.rs",
                   "--exclude-re", "Drop for Secret"],
    "veil-vault-wasm": ["--features", "cloudflare-workers", "--file", "**/cloudflare.rs",
                        "--cargo-arg=--target=wasm32-unknown-unknown", "--cargo-arg=--test=cloudflare_worker"],
    "veil-adapter-cdp": ["--exclude", "**/ws.rs"],
    "veil-ffi": ["--exclude-re", "veil_abi_version"],
}
STATUSES = {"CaughtMutant": "caught", "MissedMutant": "survived",
            "Unviable": "unviable", "Timeout": "timeout",
            "Failure": "inconclusive", "Success": "inconclusive"}


def shards(tier):
    if tier == "targeted":
        return ["veil-grant", "veil-projection", "veil-ffi", "browser"]
    if tier == "full":
        return [*CRATES, "browser"]
    raise ValueError("unknown campaign tier")


def outcomes(inventory, raw):
    expected = [m["name"] for m in inventory]
    if not expected or len(set(expected)) != len(expected):
        raise ValueError("empty or duplicate mutant inventory")
    if raw["cargo_mutants_version"] != VERSION:
        raise ValueError("unexpected cargo-mutants version")
    baseline = []
    observed = {}
    for item in raw["outcomes"]:
        if item["scenario"] == "Baseline":
            baseline.append(item["summary"])
        else:
            name = item["scenario"]["Mutant"]["name"]
            if name in observed:
                raise ValueError("duplicate outcome")
            observed[name] = STATUSES[item["summary"]]
    if baseline != ["Success"] or set(observed) != set(expected):
        raise ValueError("baseline or mutant inventory incomplete")
    return observed


def collect(shard, tier, directory):
    if shard not in shards(tier):
        raise ValueError("unexpected shard")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    report = {"revision": revision, "tier": tier, "shard": shard, "status": "incomplete",
              "outcomes": {}, "counts": {}, "reproduce": f"python3 sdk/scripts/mutation_campaign.py run {tier} reports {shard}"}
    directory.mkdir(parents=True, exist_ok=True)
    try:
        if shard == "browser":
            report["tool"] = f"browser_canary.py@{revision}"
            with tempfile.TemporaryDirectory() as temp:
                result_file = Path(temp) / "canaries.json"
                result = subprocess.run([sys.executable, str(ROOT / "sdk/scripts/browser_canary.py"),
                                         "--report", str(result_file)], check=False)
                report["outcomes"] = json.loads(result_file.read_text())
        else:
            report["tool"] = "cargo-mutants " + VERSION
            with tempfile.TemporaryDirectory() as temp:
                env = os.environ.copy()
                package = "veil-vault" if shard == "veil-vault-wasm" else shard
                if shard == "veil-vault-wasm":
                    env["CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER"] = "wasm-bindgen-test-runner"
                result = subprocess.run(["cargo", "mutants", "--package", package, *CRATES[shard],
                                         "--no-shuffle", "--jobs", "1", "--jobserver-tasks", "2",
                                         "--build-timeout", "600", "--timeout", "150", "--cargo-arg=--locked",
                                         "--output", temp], cwd=ROOT / "sdk", env=env, check=False)
                raw = Path(temp) / "mutants.out"
                report["outcomes"] = outcomes(json.loads((raw / "mutants.json").read_text()),
                                              json.loads((raw / "outcomes.json").read_text()))
        report["counts"] = dict(Counter(report["outcomes"].values()))
        report["exit_code"] = result.returncode
        report["status"] = "passed" if result.returncode == 0 else "failed"
        validate(report, shard, tier, revision)
    except Exception:
        report["status"] = "failed"
        raise
    finally:
        (directory / f"{shard}.json").write_text(json.dumps(report, indent=2) + "\n")


def validate(report, shard, tier, revision):
    if (report["revision"], report["shard"], report["tier"]) != (revision, shard, tier):
        raise ValueError("evidence from wrong campaign")
    cases = report["outcomes"]
    counts = Counter(cases.values())
    if shard == "browser":
        if set(cases) != {seed.name for seed in browser_canary.SEEDS}:
            raise ValueError("browser canary inventory mismatch")
        tool = f"browser_canary.py@{revision}"
    else:
        tool = "cargo-mutants " + VERSION
    if (report["tool"] != tool or report["status"] != "passed" or report["exit_code"] != 0
            or not counts["caught"] or counts != report["counts"]
            or set(counts) - {"caught", "unviable"}):
        raise ValueError(f"invalid or failing evidence for {shard}: {dict(counts)}")


def aggregate(directory, tier, revision):
    reports = list(directory.glob("*/*.json"))
    expected = set(shards(tier))
    if len(reports) != len(expected) or {p.stem for p in reports} != expected:
        raise ValueError("missing, duplicate or unexpected campaign shard")
    for path in reports:
        validate(json.loads(path.read_text()), path.stem, tier, revision)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("matrix", "run", "check"))
    parser.add_argument("tier", choices=("full", "targeted"))
    parser.add_argument("directory", type=Path, nargs="?")
    parser.add_argument("subject", nargs="?")
    args = parser.parse_args()
    if args.mode == "matrix":
        print(json.dumps(shards(args.tier)))
    elif args.mode == "run":
        collect(args.subject, args.tier, args.directory)
    else:
        aggregate(args.directory, args.tier, args.subject)


if __name__ == "__main__":
    main()
