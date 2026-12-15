"""Evaluate the named SDK job results and the candidate's local CodeQL output."""
import json
import os
from pathlib import Path
import re
import sys

SDK = {"sdk", "gym", "protocol", "auth", "review", "docs", "proverif", "mutation"}
LANGUAGES = {"rust", "python", "javascript-typescript", "actions"}


def require_jobs(jobs, revision, full):
    if not re.fullmatch("[0-9a-f]{40}", revision):
        raise ValueError("invalid candidate commit")
    if set(jobs) != SDK | {"audits"}:
        raise ValueError("missing or unexpected gate dependency")
    for name, job in jobs.items():
        expected = "skipped" if name == "audits" and not full else "success"
        if job["result"] != expected:
            raise ValueError(f"{name}: expected {expected}, got {job['result']}")
    for name in ["sdk", "mutation"] + (["audits"] if full else []):
        if jobs[name]["outputs"]["commit"] != revision:
            raise ValueError(f"{name}: wrong commit")
    if jobs["mutation"]["outputs"]["tier"] != ("full" if full else "targeted"):
        raise ValueError("wrong mutation tier")


def require_clean_codeql(directory, language):
    if language not in LANGUAGES:
        raise ValueError("unknown CodeQL language")
    files = list(directory.glob("*.sarif"))
    if len(files) != 1:
        raise ValueError("expected one CodeQL database result")
    report = json.loads(files[0].read_text())
    if report["version"] != "2.1.0" or not report["runs"]:
        raise ValueError("invalid CodeQL report")
    for run in report["runs"]:
        if run["tool"]["driver"]["name"] != "CodeQL":
            raise ValueError("unexpected SARIF producer")
        if run["automationDetails"]["id"].rstrip("/") != "/language:" + language:
            raise ValueError("wrong CodeQL analysis category")
        if any(inv.get("executionSuccessful") is False for inv in run.get("invocations", [])):
            raise ValueError("CodeQL execution failed")
        results = run["results"]
        if not isinstance(results, list) or results:
            raise ValueError("candidate policy requires zero CodeQL findings")


if __name__ == "__main__":
    if sys.argv[1] == "codeql":
        require_clean_codeql(Path(sys.argv[2]), sys.argv[3])
    else:
        require_jobs(json.loads(os.environ["JOB_RESULTS"]), sys.argv[2], sys.argv[1] == "full")
