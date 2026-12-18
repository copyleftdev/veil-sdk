"""Negative controls for candidate verification; no registry or release writes."""
import datetime as dt
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import candidate_gate as gate
import mutation_campaign as campaign
import publish_candidate as publish

COMMIT = "a" * 40


def jobs():
    result = {key: {"result": "success", "outputs": {}} for key in gate.SDK | {"audits"}}
    for key in ["sdk", "mutation", "audits"]:
        result[key]["outputs"]["commit"] = COMMIT
    result["mutation"]["outputs"]["tier"] = "full"
    return result


class CandidateChecks(unittest.TestCase):
    def test_full_requires_every_job_on_same_candidate(self):
        gate.require_jobs(jobs(), COMMIT, True)
        for key in jobs():
            for status in ["skipped", "failure", "cancelled", "missing"]:
                with self.subTest(key=key, status=status), self.assertRaises(ValueError):
                    data = jobs()
                    if status == "missing":
                        del data[key]
                    else:
                        data[key]["result"] = status
                    gate.require_jobs(data, COMMIT, True)
        for key in ["sdk", "mutation", "audits"]:
            data = jobs()
            data[key]["outputs"]["commit"] = "b" * 40
            with self.assertRaises(ValueError):
                gate.require_jobs(data, COMMIT, True)

    def test_pr_tier_cannot_authorize_release(self):
        data = jobs()
        data["mutation"]["outputs"]["tier"] = "targeted"
        with self.assertRaises(ValueError):
            gate.require_jobs(data, COMMIT, True)
        data["audits"]["result"] = "skipped"
        gate.require_jobs(data, COMMIT, False)

    def test_inventory_and_exit(self):
        inventory = [{"name": "fixture"}]
        raw = {"cargo_mutants_version": campaign.VERSION, "outcomes": [
            {"scenario": "Baseline", "summary": "Success"},
            {"scenario": {"Mutant": inventory[0]}, "summary": "CaughtMutant"}]}
        self.assertEqual(campaign.outcomes(inventory, raw), {"fixture": "caught"})
        with self.assertRaises(ValueError):
            campaign.outcomes(inventory + [{"name": "absent"}], raw)
        for status in ["survived", "timeout", "incomplete", "equivalent"]:
            report = {"tool": "cargo-mutants " + campaign.VERSION, "shard": "veil-grant",
                      "revision": COMMIT, "tier": "full", "status": "passed", "exit_code": 0,
                      "outcomes": {"first": "caught", "second": status}, "counts": {"caught": 1, status: 1}}
            with self.assertRaises(ValueError):
                campaign.validate(report, "veil-grant", "full", COMMIT)
        report.update(exit_code=2, outcomes={"first": "caught"}, counts={"caught": 1})
        with self.assertRaises(ValueError):
            campaign.validate(report, "veil-grant", "full", COMMIT)

    def test_absent_or_duplicate_shard(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for shard in campaign.shards("full"):
                cases = ({s.name: "caught" for s in campaign.browser_canary.SEEDS} if shard == "browser"
                         else {"fixture": "caught"})
                report = {"tool": f"browser_canary.py@{COMMIT}" if shard == "browser" else "cargo-mutants " + campaign.VERSION,
                          "revision": COMMIT, "tier": "full", "shard": shard, "exit_code": 0,
                          "status": "passed", "counts": {"caught": len(cases)}, "outcomes": cases}
                directory = root / shard
                directory.mkdir()
                (directory / f"{shard}.json").write_text(json.dumps(report))
            campaign.aggregate(root, "full", COMMIT)
            with self.assertRaises(ValueError):
                campaign.aggregate(root, "full", "b" * 40)
            (root / "browser/browser.json").unlink()
            with self.assertRaises(ValueError):
                campaign.aggregate(root, "full", COMMIT)
            (root / "browser/veil-grant.json").write_text((root / "veil-grant/veil-grant.json").read_text())
            with self.assertRaises(ValueError):
                campaign.aggregate(root, "full", COMMIT)

    def test_codeql(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            run = {"tool": {"driver": {"name": "CodeQL"}}, "automationDetails": {"id": "/language:rust/"},
                   "results": []}
            def save():
                (root / "rust.sarif").write_text(json.dumps({"version": "2.1.0", "runs": [run]}))
            with self.assertRaises(ValueError):
                gate.require_clean_codeql(root, "rust")
            save()
            gate.require_clean_codeql(root, "rust")
            with self.assertRaises(ValueError):
                gate.require_clean_codeql(root, "python")
            run["results"] = [{"ruleId": "example"}]
            save()
            with self.assertRaises(ValueError):
                gate.require_clean_codeql(root, "rust")

    def test_approval(self):
        tag = "v1.2.3"
        run = {"created_at": "2026-01-01T00:00:00Z", "head_branch": tag, "head_sha": COMMIT,
               "event": "push", "conclusion": "success", "path": publish.WORKFLOW}
        now = dt.datetime(2026, 1, 2, tzinfo=dt.timezone.utc)
        publish.require_run(run, COMMIT, tag, now)
        with self.assertRaises(ValueError):
            publish.require_run(run, COMMIT, tag, now + publish.MAX_AGE)
        for key in ["head_sha", "event", "path", "conclusion", "head_branch"]:
            with self.assertRaises(ValueError):
                publish.require_run({**run, key: "other"}, COMMIT, tag, now)
        proof = [{"verificationResult": {"statement": {"predicate": {"runDetails": {"metadata": {
            "invocationId": f"https://github.com/{publish.REPO}/actions/runs/123/attempts/1"}}}}}}]
        publish.verify_attestation(proof, 123)
        with self.assertRaises(ValueError):
            publish.verify_attestation(proof, 12)
        entries = [{"name": n, "digest": "digest", "id": i} for i,n in enumerate([
            "assurance-manifest.json", "assurance-evidence.json", "assurance-summary.md", "SHA256SUMS", "provider-replay.md", "provider-replay.json", "veil-ffi-1.2.3-x86_64-unknown-linux-gnu.tar.gz", "provenance.sigstore.json"])]
        draft = {"draft": True, "tag_name": tag, "assets": entries}
        self.assertEqual(len(publish.assets(draft, tag)), 8)
        with self.assertRaises(ValueError):
            publish.assets({**draft, "assets": entries[:-1]}, tag)


def survivor_control():
    # An ordinary boolean fixture has one intentionally incomplete test. The
    # unmodified program passes; replacing the predicate with true must survive.
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        (root / "src").mkdir()
        (root / "Cargo.toml").write_text('[package]\nname="example-control"\nversion="0.0.0"\nedition="2021"\n')
        (root / "src/lib.rs").write_text("pub fn enabled(n:u8)->bool {n>0}\n#[test] fn positive(){assert!(enabled(1));}\n")
        proc = subprocess.run(["cargo", "mutants", "--re", "replace enabled -> bool with true",
                               "--jobs", "1", "--jobserver-tasks", "2", "--timeout", "60"], cwd=root)
        raw = root / "mutants.out"
        cases = campaign.outcomes(json.loads((raw / "mutants.json").read_text()),
                                  json.loads((raw / "outcomes.json").read_text()))
        if proc.returncode != 2 or list(cases.values()) != ["survived"]:
            raise RuntimeError("expected exactly one viable surviving mutant")
        report = {"revision": COMMIT, "tier": "targeted", "shard": "veil-grant", "exit_code": proc.returncode,
                  "status": "failed", "tool": "cargo-mutants " + campaign.VERSION, "outcomes": cases,
                  "counts": {"survived": 1}}
        try:
            campaign.validate(report, "veil-grant", "targeted", COMMIT)
        except ValueError:
            print("Gate rejected the surviving control.")
            return
        raise RuntimeError("accepted the surviving control")


if __name__ == "__main__":
    if sys.argv[1:] == ["--survivor-control"]:
        survivor_control()
    else:
        unittest.main()
