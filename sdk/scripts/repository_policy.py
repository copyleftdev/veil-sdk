"""Compare all effective rulesets with the approved policy and detect legacy protection."""
import argparse
import json
from pathlib import Path
import subprocess

REPO = "copyleftdev/veil-sdk"
BASE = Path(__file__).resolve().parents[2] / ".github/policy"


def api(route, *, optional=False):
    result = subprocess.run(["gh", "api", f"repos/{REPO}/{route}"], capture_output=True, text=True)
    if result.returncode:
        if optional and "HTTP 404" in result.stderr:
            return None
        raise RuntimeError(f"Cannot inspect {route} (gh exit {result.returncode})")
    return json.loads(result.stdout)


def canonical(value):
    if isinstance(value, dict):
        return {key: canonical(entry) for key, entry in value.items()}
    if isinstance(value, list):
        return sorted((canonical(entry) for entry in value), key=lambda row: json.dumps(row, sort_keys=True))
    return value


def verify(expected, actual, receipt):
    for key in expected:
        if key == "bypass_actors" and key not in actual:
            # GitHub hides this field from public readers. Bind the privileged audit
            # to the exact ruleset update timestamp exposed to read-only consumers.
            if receipt.get("updated_at") != actual.get("updated_at") or not receipt.get("updated_at"):
                raise ValueError(f"{actual['name']}: re-audit hidden bypass actors with administration read access")
        elif canonical(expected[key]) != canonical(actual.get(key)):
            raise ValueError(f"{actual['name']}: policy differs in {key}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--record", action="store_true", help="record a privileged inspection after review")
    args = parser.parse_args()
    expected = [json.loads((BASE / f"{key}.json").read_text()) for key in ("main", "tags")]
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
    if api("branches/main/protection", optional=True) is not None:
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
