"""Build or independently verify the VEIL release assurance index using Python 3."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

CATALOG = Path(__file__).with_name("assurance-inventory.json")
INPUTS = {
    "provider": "provider-replay/provider-replay.json",
    "protocol": "protocol-replay/protocol-replay.json",
    "auth": "auth-replay/auth-replay.json",
    "review": "boundary-review/boundary-review.json",
    "formal": "formal-verdicts/formal.json",
    "security": "candidate-scans/security.json",
    "post-submit": "cascade-histories/post-submit.json",
    "cascade-browser": "cascade-histories/browser.json",
    "cascade-parameters": "cascade-histories/browser-parameters.json",
    "email": "cascade-histories/email.json",
    "email-cascade": "cascade-histories/email-cascade.json",
    "cascade-projection": "cascade-histories/projection.json",
    "cascade-protocol": "cascade-protocol/cascade-protocol.json",
}
RESIDUALS = ["Hosted provider credentials and deployment qualification.",
             "Interpreters, platforms and transport channels outside the listed suites.",
             "Delivery after a trusted destination receives plaintext."]


def require(test, message):
    if not test:
        raise ValueError(message)


def unique(pairs):
    result = {}
    for name, value in pairs:
        require(name not in result, f"duplicate JSON member {name}")
        result[name] = value
    return result


def read(path):
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def write(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


def validate_email(report, commit, verdicts):
    require(set(report) == {"generator", "revision", "seed", "pairs", "cases", "controls"}
            and report["revision"] == commit and type(report["generator"]) is int
            and report["generator"] == 1 and isinstance(report["seed"], str)
            and re.fullmatch("[a-f0-9]{64}", report["seed"]), "invalid email replay identity")
    require(report["controls"] == ["rule-counts", "private-echo", "public-utility"],
            "email controls differ")
    pairs = report["pairs"]
    require(set(pairs) == {"label", "credential", "registered", "pattern", "exclusion", "address"}
            and all(type(n) is int and n == 8 for n in pairs.values()), "email pair coverage differs")
    cases = report["cases"]
    require(sorted(row["case"] for row in cases) == sorted(verdicts), "email case inventory differs")
    for row in cases:
        require(set(row) == {"case", "raw_probability", "projected_probability", "private_matches"}
                and type(row["private_matches"]) is int and row["private_matches"] == 0,
                "email privacy check failed")
        before, after = row["raw_probability"], row["projected_probability"]
        require(all(type(p) in (float, int) and 0 <= p <= 1 and (p > 0.5) == verdicts[row["case"]]
                    for p in (before, after)) and abs(after - before) <= 0.05,
                "email classification differs")


def validate_email_cascade(report, commit, verdicts, tier):
    require(set(report) == {"revision", "generator", "tier", "seed", "controls", "cases"}
            and report["revision"] == commit and type(report["generator"]) is int
            and report["generator"] == 1 and tier in ("standard", "deep") and report["tier"] == tier
            and isinstance(report["seed"], str) and re.fullmatch("[0-9a-f]{64}", report["seed"]),
            "invalid email cascade identity")
    require(report["controls"] == {"private-echo": "replay", "public-utility": "replay",
                                   "branch-history": "join"}, "email cascade controls differ")
    rows = report["cases"]
    require(sorted(row["case"] for row in rows) == sorted(verdicts), "email cascade inventory differs")
    low, high = (16, 40) if tier == "deep" else (1, 5)
    for row in rows:
        require(set(row) == {"case", "forward_depth", "hops_per_run", "paired_transcripts_equal",
                             "max_probability_delta"}, "unexpected email cascade fields")
        depth, hops, delta = row["forward_depth"], row["hops_per_run"], row["max_probability_delta"]
        require(type(depth) is int and low <= depth <= high and type(hops) is int and hops == depth + 5
                and row["paired_transcripts_equal"] is True and type(delta) in (float, int)
                and 0 <= delta <= 0.05, "incomplete or failing email cascade")


def validate_browser(report, params, commit):
    require(set(report) == {"generator", "revision", "seed", "rows", "boundary", "schedules"}
            and set(params) == {"generator", "revision", "seed", "rows", "topology"}
            and params["topology"] == "immediate-and-delayed-browser-echo"
            and report["boundary"] == "Chromium DOM, judge requests, field writes",
            "unexpected browser evidence")
    for item in (report, params):
        require(type(item["generator"]) is int and item["generator"] == 2
                and type(item["rows"]) is int and item["rows"] == 96 and item["revision"] == commit
                and isinstance(item["seed"], str) and re.fullmatch("[a-fA-F0-9]{64}", item["seed"]),
                "invalid browser replay identity")
    require(report["seed"] == params["seed"], "browser seed differs")
    rows = report["schedules"]
    require(isinstance(rows, list) and len(rows) == 4, "expected four browser schedules")
    for row, field_type in zip(rows, ("password", "text", "password", "text")):
        counts = {"row", "delay", "field_receipts_per_run", "requests_per_run", "processes_per_pair"}
        require(set(row) == counts | {"field_type", "paired_transcripts_equal"}
                and all(type(row[k]) is int for k in counts)
                and row["field_type"] == field_type and row["paired_transcripts_equal"] is True
                and 0 <= row["row"] < 96 and 2 <= row["delay"] <= 12
                and row["field_receipts_per_run"] == 1 and row["processes_per_pair"] == 2
                and row["requests_per_run"] == row["delay"] + 5, "incomplete browser schedule")
    require([(r["row"], r["delay"]) for r in rows[:3]] == [(0, 2), (48, 4), (95, 3)],
            "fixed browser schedules differ")


def validate_post_submit(report, seed, commit):
    require(set(report) == {"revision", "seed", "case", "runs", "capture_phases", "projected_capture_turns", "requests_per_run", "paired_transcripts_equal"}
            and report["revision"] == commit and report["seed"] == seed
            and report["case"] == "post-submit-error-banner"
            and report["capture_phases"] == ["clear", "description", "pixels", "both", "clear", "both"]
            and type(report["projected_capture_turns"]) is int and report["projected_capture_turns"] == 7
            and type(report["runs"]) is int and report["runs"] == 3
            and type(report["requests_per_run"]) is int and report["requests_per_run"] == 9
            and report["paired_transcripts_equal"] is True, "invalid post-submit browser evidence")


def validate(data, commit, cat):
    require(set(data) == set(INPUTS) | {"mutation-" + k for k in cat["mutations"]}, "suite inventory differs")
    summary = {}

    def record(suite, cases):
        require(cases and len(cases) == len(set(cases)), f"{suite}: missing or duplicate cases")
        summary[suite] = {"cases": sorted(cases), "passed": len(cases), "failed": 0, "skipped": 0}

    for suite, report in data.items():
        require(report.get("commit", report.get("revision")) == commit, f"{suite}: wrong revision")
        if suite in {"provider", "auth", "review", "protocol"}:
            require(report["modified_checkout"] is False and report["status"] == "passed", f"{suite}: invalid result")
    for name, suite, key, field in [
        ("providers", "provider", "cases", "test"), ("auth", "auth", "cases", "case"),
        ("protocol", "protocol", "cases", "case"), ("review-browser", "review", "browser_pairs", "schedule"),
        ("review-gateway", "review", "gateway_boundaries", "boundary"),
        ("review-clock", "review", "lease_schedules", "schedule")
    ]:
        cases = [r[field] for r in data[suite][key]]
        require(sorted(cases) == sorted(cat[name]), f"{name}: required case inventory differs")
        if name in cat["case_result_sha256"]:
            rows = sorted(data[suite][key], key=lambda row: row[field])
            sanitized = json.dumps(rows, sort_keys=True, separators=(",",":")).encode()
            require(digest(sanitized) == cat["case_result_sha256"][name], f"{name}: bounded result differs")
        record(name, cases)
    require(data["provider"]["gym_exit_code"] == 0 and all(row["status"] == "passed" for row in data["provider"]["cases"]),
            "incomplete provider replay")
    require(all(row["canaries_in_trace"] is False for row in data["protocol"]["cases"]), "protocol evidence failed")
    require(all(row["public_transcripts_equal"] is True for row in data["review"]["browser_pairs"]), "paired review failed")
    for shard, expected in cat["mutations"].items():
        report = data["mutation-" + shard]
        cases = report["outcomes"]
        counts = Counter(cases.values())
        require(report["shard"] == shard and report["tier"] == "full" and report["status"] == "passed"
                and report["exit_code"] == 0 and counts == report["counts"] and counts["caught"]
                and set(counts) <= {"caught", "unviable"}, f"{shard}: incomplete mutation evidence")
        require(digest("\n".join(sorted(cases)).encode()) == expected, f"{shard}: mutation inventory differs")
        summary["mutation-" + shard] = dict(counts)
    formal = data["formal"]["verdicts"]
    require(formal == cat["formal"] and data["formal"]["tool"] == "ProVerif 2.05", "model verdicts differ")
    record("formal", [name + ": " + query for name, queries in formal.items() for query in queries])
    require(data["security"]["results"] == cat["security"], "incomplete candidate scans")
    record("security", list(cat["security"]))
    validate_email(data["email"], commit, cat["email-verdicts"])
    record("email", [row["case"] for row in data["email"]["cases"]])
    validate_email_cascade(data["email-cascade"], commit, cat["email-verdicts"], "deep")
    record("email-cascade", [row["case"] for row in data["email-cascade"]["cases"]])
    browser = data["cascade-browser"]
    params = data["cascade-parameters"]
    validate_browser(browser, params, commit)
    record("cascade-browser", [f"{i}/{r['row']}/{r['delay']}" for i,r in enumerate(browser["schedules"])])
    validate_post_submit(data["post-submit"], params["seed"], commit)
    record("post-submit", [data["post-submit"]["case"]])
    graph = data["cascade-projection"]
    require(graph["generator"] == 1 and graph["controls"] == ["private-echo","public-utility"] and "failure" not in graph,
            "projection oracle failed")
    rows = graph["cases"]
    require(len(rows) in (5,19) and all(r["status"] == "passed" and r["size"] == r["nodes_tested"] for r in rows)
            and {r["topology"] for r in rows} == {"branch","history"}, "incomplete projection campaign")
    record("cascade-projection", [f"{r['topology']}/{r['seed']}/{r['size']}" for r in rows])
    protocols = data["cascade-protocol"]["runs"]
    require([r["version"] for r in protocols] == [1,2] and all(r["receipts"] == 1 and r["messages"] > 0
            and r["restart"] == "lease_consumed" for r in protocols), "invalid protocol pair")
    record("cascade-protocol", ["version-1","version-2"])
    return summary


def archive_name(tag):
    require(re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag), "expected SDK version")
    return f"veil-ffi-{tag[1:]}-x86_64-unknown-linux-gnu.tar.gz"


def public_summary(summary):
    return ("# VEIL release assurance\n\nThe two ProVerif models returned their expected secrecy, correspondence, "
            "reachability and equivalence verdicts. These properties apply under the assumptions of the models.\n\n"
            f"The implementation campaign recorded {len(summary)} suite entries. The accompanying evidence contains "
            "provider receipts, protocol, authentication and restart cases, email privacy and classification results, cascade parameters and individual mutation outcomes. "
            "Unviable mutations are reported separately. Candidate security scans passed their configured thresholds.\n\n"
            "Deployment assumptions outside the campaign include:\n\n" + "".join("- " + x + "\n" for x in RESIDUALS))


def versions(data):
    return {"rustc":data["provider"]["rustc"], "python":data["formal"]["python"], "chromium":data["auth"]["browser"],
            "issuer":data["auth"]["issuer"], "proverif":data["formal"]["tool"], "cargo_mutants":data["mutation-veil-vault"]["tool"]}


def assemble(directory, tag, commit, run, attempt, data, ref):
    require(re.fullmatch("[0-9a-f]{40}", commit) and run > 0 and attempt > 0, "invalid workflow identity")
    summary = validate(data, commit, read(CATALOG))
    require(read(directory / "provider-replay.json") == data["provider"], "separate provider report differs")
    archive = archive_name(tag)
    require((directory / "SHA256SUMS").read_text().strip() == sha(directory / archive) + "  " + archive,
            "archive checksum differs")
    require((directory / "assurance-summary.md").read_text() == public_summary(summary), "human summary differs")
    tools = versions(data)
    require(all(isinstance(v, str) and v for v in tools.values()),
            "missing runtime version")
    names = [archive, "SHA256SUMS", "provider-replay.json", "provider-replay.md", "assurance-evidence.json", "assurance-summary.md"]
    return {"schema_version":1, "commit":commit, "tag":tag, "source_ref":ref, "clean_checkout":True,
            "workflow":".github/workflows/sdk.yml", "run_id":run, "run_attempt":attempt, "tools":tools,
            "assets":{name:sha(directory / name) for name in names}, "suites":summary, "residuals":RESIDUALS}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("build","verify"))
    parser.add_argument("directory", type=Path)
    parser.add_argument("tag")
    parser.add_argument("commit")
    parser.add_argument("run_id", type=int)
    parser.add_argument("--inputs", type=Path)
    args = parser.parse_args()
    directory = args.directory
    if args.command == "build":
        require(subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip() == args.commit
                and not subprocess.check_output(["git","status","--porcelain"]), "unclean or wrong source checkout")
        cat = read(CATALOG)
        paths = {**INPUTS, **{"mutation-"+s:f"mutation-{s}/{s}.json" for s in cat["mutations"]}}
        data = {key:read(args.inputs / name) for key,name in paths.items()}
        summary = validate(data, args.commit, cat)
        write(directory / "assurance-evidence.json", data)
        (directory / "assurance-summary.md").write_text(public_summary(summary))
        result = assemble(directory,args.tag,args.commit,args.run_id,int(os.environ["GITHUB_RUN_ATTEMPT"]),
                          data,os.environ["GITHUB_REF"])
        write(directory / "assurance-manifest.json",result)
    else:
        stored = read(directory / "assurance-manifest.json")
        data = read(directory / "assurance-evidence.json")
        actual = assemble(directory,args.tag,args.commit,args.run_id,stored["run_attempt"],data,stored["source_ref"])
        require(actual == stored, "manifest differs from evidence or release bytes")
        print("Verified release byte digests and suite inventories.")


if __name__ == "__main__":
    main()
