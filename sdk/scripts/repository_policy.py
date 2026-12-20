"""Compare all effective rulesets with the approved policy and detect legacy protection."""
import argparse
from datetime import datetime
import json
from pathlib import Path
from urllib.parse import quote
import subprocess

REPO = "copyleftdev/veil-sdk"
BASE = Path(__file__).resolve().parents[2] / ".github/policy"


def api(route):
    result = subprocess.run(["gh", "api", f"repos/{REPO}/{route}"], capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(f"Cannot inspect {route} (gh exit {result.returncode})")
    return json.loads(result.stdout)


def legacy_protection(branch="main", *, actions_read_only=False):
    if not actions_read_only:
        route = f"repos/{REPO}/branches/{quote(branch, safe='')}/protection"
        response = subprocess.run(["gh", "api", route], capture_output=True, text=True)
        if response.returncode:
            if "HTTP 404" in response.stderr and json.loads(response.stdout)["message"] == "Branch not protected":
                return None
            raise ValueError("Verifying legacy protection locally requires administration read access")
        return json.loads(response.stdout)

    query = """
      query($owner: String!, $repo: String!, $ref: String!) {
        repository(owner: $owner, name: $repo) {
          ref(qualifiedName: $ref) { name branchProtectionRule { id } }
        }
      }
    """
    owner, repo = REPO.split("/")
    response = subprocess.run(
        ["gh", "api", "graphql", "-f", f"query={query}", "-f", f"owner={owner}",
         "-f", f"repo={repo}", "-f", f"ref=refs/heads/{branch}"],
        capture_output=True, text=True,
    )
    result = json.loads(response.stdout)
    if response.returncode or result.get("errors"):
        errors = [entry.get("type", "unknown") for entry in result.get("errors", [])]
        raise ValueError(f"Cannot verify absence of a legacy protection rule on {branch}: {errors}")
    ref = result["data"]["repository"]["ref"]
    if not ref or ref["name"] != branch:
        raise ValueError(f"Cannot inspect refs/heads/{branch}")
    return ref["branchProtectionRule"]


def canonical(value):
    if isinstance(value, dict):
        return {key: canonical(entry) for key, entry in value.items()}
    if isinstance(value, list):
        return sorted((canonical(entry) for entry in value), key=lambda row: json.dumps(row, sort_keys=True))
    return value


def revision_time(record):
    timestamp = datetime.fromisoformat(record["updated_at"].replace("Z", "+00:00"))
    if timestamp.tzinfo is None:
        raise ValueError("Ruleset revision timestamp must include a time zone")
    return timestamp


def verify(expected, actual, receipt):
    for key in expected:
        if key == "bypass_actors" and key not in actual:
            # GitHub hides this field from public readers. Bind the privileged audit
            # to the exact ruleset update timestamp exposed to read-only consumers.
            if revision_time(receipt) != revision_time(actual):
                raise ValueError(f"{actual['name']}: re-audit hidden bypass actors with administration read access")
        elif canonical(expected[key]) != canonical(actual.get(key)):
            raise ValueError(f"{actual['name']}: policy differs in {key}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--actions-read-only", action="store_true", help="use the contents-read workflow token")
    mode.add_argument("--record", action="store_true", help="record a privileged inspection after review")
    args = parser.parse_args()
    expected = [json.loads((BASE / f"{key}.json").read_text()) for key in ("main", "main-history", "tags")]
    path = BASE / "inspection.json"
    saved = json.loads(path.read_text()) if path.exists() else {}
    # A short page terminates pagination. Include rules inherited from the owner.
    active = []
    page = 1
    while True:
        batch = api(f"rulesets?includes_parents=true&per_page=100&page={page}")
        active.extend(row["id"] for row in batch if row["enforcement"] == "active")
        if len(batch) < 100:
            break
        page += 1
    ids = {row["id"] for row in expected}
    if set(active) != ids or len(active) != len(ids):
        raise ValueError(f"active ruleset inventory changed: {sorted(active)}")
    if legacy_protection(actions_read_only=args.actions_read_only) is not None:
        raise ValueError("legacy main protection is active; review combined effective policy")
    current = {}
    for rule in expected:
        rid = str(rule["id"])
        actual = api(f"rulesets/{rid}")
        if args.record and "bypass_actors" not in actual:
            raise ValueError("recording requires visibility into bypass actors")
        verify(rule, actual, saved.get(rid, {}))
        current[rid] = {"updated_at": actual["updated_at"]}
    if args.record:
        path.write_text(json.dumps(current, indent=2) + "\n")
    print("Verified active main and tag rules, ruleset revisions and legacy protection status.")


if __name__ == "__main__":
    main()
