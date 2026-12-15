"""Run bounded native contract campaigns and preserve their test inventories."""
import argparse
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import time
import tomllib

SDK = Path(__file__).resolve().parents[1]
GIB = 1024 ** 3
# Each binary must pass its named positive controls and fuzz entry point.
SUITES = [
    ("veil-ffi", "abi", "", {"abi_version_is_one", "grant_authorize_allows_the_matching_observation_and_refuses_a_retarget",
                             "project_sanitizes_the_state", "kanon_classes_sizes_the_cohort",
                             "policy_classify_reads_the_dsl", "corpus_inputs_return_owned_json"}),
    ("veil-adapter-cdp", "adapter", "", {"corpus_browser_replies_preserve_action_and_measurement_contracts",
                                        "measure_sink_assembles_the_e08_contract"}),
    ("veil-vault", None, "provider-cli", {"providers::tests::cli_output_requires_success_valid_json_and_a_string_secret"}),
    ("veil-vault", None, "onepassword-connect", {"onepassword::tests::connect_requires_ok_and_both_item_identifiers"}),
    ("veil-vault", None, "provider-cli,onepassword-connect",
     {"providers::tests::cli_output_requires_success_valid_json_and_a_string_secret",
      "onepassword::tests::connect_requires_ok_and_both_item_identifiers"}),
]


def limit():
    resource.setrlimit(resource.RLIMIT_AS, (3 * GIB, 3 * GIB))
    resource.setrlimit(resource.RLIMIT_CPU, (60, 65))


def run_binary(path, args, env, deadline):
    started = time.monotonic()
    with subprocess.Popen([path, *args], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          env=env, cwd=env["SUITE_DIR"],
                          preexec_fn=limit, start_new_session=True, text=True) as process:
        try:
            output, _ = process.communicate(timeout=deadline)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.communicate()
            return "wall_timeout", "", time.monotonic() - started
        code = process.returncode
    if code == -signal.SIGXCPU:
        status = "cpu_limit"
    elif code < 0:
        status = f"crash_signal_{-code}"
    elif code:
        status = "test_failure"
    else:
        status = "passed"
    return status, output, time.monotonic() - started


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--deep", action="store_true")
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--seed", type=int, default=39040)
    args = parser.parse_args()
    cases = 4096 if args.deep else 128
    lock = tomllib.loads((SDK / "Cargo.lock").read_text())
    engine, = [p["version"] for p in lock["package"] if p["name"] == "proptest"]
    report = {"schema": 1, "revision": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SDK, text=True).strip(),
              "rust": subprocess.check_output(["rustc", "--version"], text=True).strip(),
              "engine": f"proptest {engine}", "seed": args.seed, "cases_per_property": cases,
              "limits": {"virtual_bytes": 3 * GIB, "cpu_seconds": 60, "binary_wall_seconds": 90},
              "suites": []}
    try:
        for package, target, features, required in SUITES:
            name = target or package.replace("-", "_")
            command = ["cargo", "test", "--locked", "-p", package, "--no-default-features", "--no-run",
                       "--message-format=json", *(["--test", target] if target else ["--lib"])]
            if features:
                command.extend(["--features", features])
            row = {"package": package, "target": name, "features": features}
            report["suites"].append(row)
            row["status"] = "build_failure"
            try:
                build = subprocess.check_output(command, cwd=SDK, text=True, timeout=600)
            except subprocess.TimeoutExpired:
                row["status"] = "build_timeout"
                raise
            binaries = [m["executable"] for m in map(json.loads, build.splitlines())
                        if m.get("executable") and m["target"]["name"] == name]
            path, = binaries
            env = dict(os.environ, PROPTEST_CASES=str(cases), PROPTEST_RNG_SEED=str(args.seed),
                       SUITE_DIR=str(SDK / "crates" / package))
            status, listing, _ = run_binary(path, ["--list", "--format", "terse"], env, 10)
            inventory = {line.removesuffix(": test") for line in listing.splitlines() if line.endswith(": test")}
            row["inventory"] = sorted(inventory)
            if status != "passed" or not required <= inventory:
                row["status"] = "inventory_failure"
                raise SystemExit(f"Missing named test in {package}/{features}")
            result, output, elapsed = run_binary(path, ["--test-threads=1"], env, 90)
            completed = {line.removeprefix("test ").removesuffix(" ... ok") for line in output.splitlines() if line.startswith("test ") and line.endswith(" ... ok")}
            row.update(status=result, elapsed_seconds=round(elapsed, 3), passed=len(completed))
            if result == "passed" and completed != inventory:
                row["status"] = "incomplete"
            if row["status"] != "passed":
                raise SystemExit(f'{package}/{features}: {row["status"]}')
    finally:
        args.report.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
