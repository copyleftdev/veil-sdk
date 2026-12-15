"""Check all expected results from the pinned ProVerif 2.05 models."""
from collections import Counter
from pathlib import Path
import subprocess
import json
import os
import platform
import sys


MODELS = Path(__file__).resolve().parents[1] / "models"
# ProVerif prints negated secrecy and reachability queries. The paid path must
# have a witness, hence 'false' for that query only.
GATEWAY = [
    "RESULT not attacker(account[]) is true.",
    "RESULT not attacker(bearer[]) is true.",
    "RESULT inj-event(dispatched(h_1,s_1,c_1)) ==> inj-event(issued(h_1,s_1,c_1)) is true.",
    "RESULT not event(completed) is false.",
]


def check(name, expected):
    result = subprocess.run(["proverif", str(MODELS / name)], capture_output=True, text=True, timeout=90)
    observed = [line for line in result.stdout.splitlines() if line.startswith("RESULT ")]
    if result.returncode or Counter(observed) != Counter(expected):
        sys.stderr.write(result.stdout + result.stderr)
        raise SystemExit(f"{name} failed to produce the expected verdicts.")
    print(name, *observed, sep="\n")
    return observed


if __name__ == "__main__":
    verdicts = {"gateway-grant.pv": check("gateway-grant.pv", GATEWAY),
                "private-outputs.pv": check("private-outputs.pv", ["RESULT Observational equivalence is true."])}
    if path := os.getenv("VEIL_FORMAL_REPORT"):
        commit = subprocess.check_output(["git","rev-parse","HEAD"],cwd=MODELS,text=True).strip()
        Path(path).write_text(json.dumps({"revision":commit, "tool":"ProVerif 2.05", "python":platform.python_version(),
                                         "verdicts":verdicts}) + "\n")
