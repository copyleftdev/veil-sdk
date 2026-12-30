"""Verify a complete tagged draft, optionally publish it with explicit commit approval."""
import argparse
import datetime as dt
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile
import sys

REPO = "copyleftdev/veil-sdk"
WORKFLOW = ".github/workflows/sdk.yml"
PROVENANCE = "provenance.sigstore.json"
MAX_AGE = dt.timedelta(days=7)


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True)


def api(path):
    return json.loads(gh("api", f"repos/{REPO}/{path}"))


def require_run(run, commit, tag, now):
    created = dt.datetime.fromisoformat(run["created_at"].replace("Z", "+00:00"))
    if not dt.timedelta() <= now - created <= MAX_AGE:
        raise ValueError("candidate evidence is outside its seven-day approval window")
    if (run["head_sha"], run["head_branch"], run["event"], run["path"], run["conclusion"]) != (
            commit, tag, "push", WORKFLOW, "success"):
        raise ValueError("expected a successful SDK tag run for the approved commit")


def assets(release, tag):
    names = {PROVENANCE, f"veil-ffi-{tag[1:]}-x86_64-unknown-linux-gnu.tar.gz", "SHA256SUMS",
             "provider-replay.json", "provider-replay.md", "assurance-manifest.json", "assurance-evidence.json", "assurance-summary.md"}
    entries = release["assets"]
    if (release["tag_name"] != tag or release["draft"] is not True or
            len(entries) != len(names) or {a["name"] for a in entries} != names):
        raise ValueError("draft or asset inventory mismatch")
    return {a["name"]: (a["id"], a["digest"]) for a in entries}


def verify_attestation(data, run_id):
    prefix = f"https://github.com/{REPO}/actions/runs/{run_id}/attempts/"
    for entry in data:
        predicate = entry["verificationResult"]["statement"]["predicate"]
        invocation = predicate["runDetails"]["metadata"]["invocationId"]
        if invocation.startswith(prefix) and invocation[len(prefix):].isdigit():
            return
    raise ValueError("asset lacks provenance from the approved run")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("commit")
    parser.add_argument("run_id", type=int)
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    tag, commit = args.tag, args.commit
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag) or not re.fullmatch("[0-9a-f]{40}", commit):
        parser.error("expected version tag and full approved commit SHA")
    # The REST tag endpoint can omit drafts. Resolve the draft with the release CLI,
    # then use its database ID for both inspections.
    release_id = int(gh("release", "view", tag, "--repo", REPO, "--json", "databaseId", "--jq", ".databaseId"))
    release = api(f"releases/{release_id}")
    inventory = assets(release, tag)
    with tempfile.TemporaryDirectory() as temp:
        gh("release", "download", tag, "--repo", REPO, "--dir", temp)
        for name, (_, digest) in inventory.items():
            path = Path(temp) / name
            if "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest() != digest:
                raise ValueError("download differs from draft asset digest")
            if name == PROVENANCE:
                continue  # The bundle signs the seven subjects. Its bytes are pinned by the draft inventory.
            attestations = gh("attestation", "verify", str(path), "--bundle", str(Path(temp) / PROVENANCE), "--repo", REPO,
                              "--signer-workflow", f"{REPO}/{WORKFLOW}", "--source-ref", f"refs/tags/{tag}",
                              "--source-digest", commit, "--deny-self-hosted-runners", "--format", "json")
            verify_attestation(json.loads(attestations), args.run_id)
        subprocess.run([sys.executable, str(Path(__file__).with_name("assurance_manifest.py")), "verify",
                        temp, tag, commit, str(args.run_id)], check=True)
        if json.loads((Path(temp) / "assurance-manifest.json").read_text())["source_ref"] != f"refs/tags/{tag}":
            raise ValueError("manifest source is not the release tag")
    require_run(api(f"actions/runs/{args.run_id}"), commit, tag, dt.datetime.now(dt.timezone.utc))
    if api(f"commits/refs/tags/{tag}")["sha"] != commit:
        raise ValueError("release tag moved")
    current = api(f"releases/{release['id']}")
    if assets(current, tag) != inventory:
        raise ValueError("draft assets changed during approval")
    if api("immutable-releases")["enabled"] is not True:
        raise ValueError("enable immutable releases before publication")
    if args.publish:
        gh("api", "--method", "PATCH", f"repos/{REPO}/releases/{release['id']}", "-F", "draft=false")
    print(f"{'Published' if args.publish else 'Verified'} {tag} at {commit} from run {args.run_id}")


if __name__ == "__main__":
    main()
