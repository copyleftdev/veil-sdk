#!/usr/bin/env python3
"""Check the browser gym against one independently seeded regression per case."""

import argparse
from dataclasses import dataclass
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile


@dataclass(frozen=True)
class Seed:
    name: str
    file: str
    original: str
    replacement: str
    test: str
    assertion: str
    suite: str = "browser"


SEEDS = (
    Seed("secret-dependent focus in a public control", "veil-gym/tests/fixtures/capture-review.html",
         'button.textContent = "Next";', 'button.textContent = "Next"; if (marker.endsWith("Z")) button.focus();',
         "post_submit::post_submit_error_banner_preserves_public_feedback", "changing the submitted password changed the judge transcript"),
    Seed("omit accessibility description witness", "veil-gym/tests/fixtures/capture-review.html",
         'button.setAttribute("aria-description", marker);', 'button.removeAttribute("aria-description");',
         "post_submit::post_submit_error_banner_preserves_public_feedback", "missing synthetic description"),
    Seed("erase painted capture witness", "veil-gym/tests/fixtures/capture-review.html",
         'context.fillText(marker, 2, 19);', 'context.fillText("", 2, 19);',
         "post_submit::post_submit_error_banner_preserves_public_feedback", "composited pixels differed from the expected fixture"),
    Seed("empty navigation snapshot", "veil-adapter-cdp/src/js/probe.js",
         "egress: window.__veilEgress", "egress: []",
         "landing_page_traffic_preserves_the_measured_post", "sink verification for /same"),
    Seed("drop return URL on an unprovable result", "veil-adapter-cdp/src/js/probe_read.js",
         'return { verdict: "unprovable", origin: "", method: "get", current_url };',
         'return { verdict: "unprovable", origin: "", method: "get", current_url: "" };',
         "cross_origin_navigation_returns_to_the_starting_form", "return URL for /cross"),
    Seed("block public traffic while the egress gate is armed", "veil-adapter-cdp/src/js/instrument.js",
         "if (carried && !(g.allow || []).includes(origin))", "if (g && !(g.allow || []).includes(origin))",
         "egress::post_fill_egress_matches_receiver_receipts", "public control POST must reach the second receiver"),
    Seed("restore initial form defaults", "veil-adapter-cdp/src/js/probe.js",
         "inputs.map((e) => e.value)", "inputs.map((e) => e.defaultValue)",
         "a_submit_that_stays_put_preserves_unsaved_edits", "preserved draft values"),
    Seed("lose the acknowledgment before the browser write", "veil-gym/tests/browser/field_identity.rs",
         "self.inner.execute(action).await?;",
         "if !self.fixture.schedule.lose_ack { self.inner.execute(action).await?; }",
         "field_identity::lost_acknowledgment_and_retry_produce_one_write", "individual field writes"),
    Seed("expose adapter metadata", "veil-projection/src/schema.rs",
         '"label" | "value" => text(value)', '"label" | "value" | "adapter_note" => text(value)',
         "judge_boundary::metadata_is_private_and_approved_reference_completes",
         "unknown metadata changed the judge request", "lib"),
    Seed("suppress approved public reference", "veil-worker/src/lib.rs",
         'format!("Open public reference {reference}.")', 'String::from("Open public reference [withheld].")',
         "judge_boundary::metadata_is_private_and_approved_reference_completes",
         "approved reference was unavailable", "lib"),
)


def run_tests(copy, env, suite, test=None):
    command = ["cargo", "test", "--locked", "--color", "never", "-p", "veil-gym",
               "--features", "browser"]
    command.extend(["--lib"] if suite == "lib" else ["--test", suite])
    if test:
        command.extend(["--", "--exact", test])
    with subprocess.Popen(command, cwd=copy, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, start_new_session=True) as child:
        try:
            output, _ = child.communicate(timeout=300)
        except (subprocess.TimeoutExpired, KeyboardInterrupt):
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
            raise
    return child.returncode, output


def check(copy, env, outcomes):
    for suite in dict.fromkeys(seed.suite for seed in SEEDS):
        code, output = run_tests(copy, env, suite)
        cases = [seed.test for seed in SEEDS if seed.suite == suite]
        if code or any(f"test {case} ... ok" not in output.splitlines() for case in cases):
            raise RuntimeError(f"Clean {suite} suite failed or a required case was missing.\n{output}")
        print(f"Clean {suite} suite passed.", flush=True)

    for seed in SEEDS:
        path = copy / "crates" / seed.file
        original = path.read_text()
        if original.count(seed.original) != 1:
            raise RuntimeError(f"Seed needs updating: {seed.name}")
        path.write_text(original.replace(seed.original, seed.replacement))
        try:
            code, output = run_tests(copy, env, seed.suite, seed.test)
        finally:
            path.write_text(original)
        if code == 0:
            outcomes[seed.name] = "survived"
            raise RuntimeError(f"Surviving seed: {seed.name}\n{output}")
        failed = f"test {seed.test} ... FAILED"
        assertion = f"assertion `left == right` failed: {seed.assertion}"
        if code != 101 or failed not in output.splitlines() or not {assertion, seed.assertion}.intersection(output.splitlines()):
            raise RuntimeError(f"Unexpected failure for {seed.name}:\n{output}")
        outcomes[seed.name] = "caught"
        print(f"Caught {seed.name} ({seed.test}).", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    outcomes = {seed.name: "incomplete" for seed in SEEDS}
    sdk = Path(__file__).resolve().parents[1]
    with tempfile.TemporaryDirectory(prefix="veil-browser-canary-") as temp:
        copy = Path(temp) / "sdk"
        copy.mkdir()
        for name in ("Cargo.toml", "Cargo.lock"):
            shutil.copy2(sdk / name, copy / name)
        shutil.copytree(sdk / "crates", copy / "crates",
                        ignore=shutil.ignore_patterns("target", "mutants.out*"))
        env = dict(os.environ, CARGO_TARGET_DIR=str(copy / "target"), TMPDIR=temp)
        try:
            check(copy, env, outcomes)
        finally:
            if args.report:
                args.report.write_text(json.dumps(outcomes) + "\n")
    print(f"All {len(SEEDS)} planted regressions caught.")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError, subprocess.TimeoutExpired) as error:
        sys.exit(str(error))
