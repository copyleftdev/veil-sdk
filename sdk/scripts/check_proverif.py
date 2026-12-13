"""Check the gateway model with ProVerif 2.05, including its reachability control."""
from collections import Counter
from pathlib import Path
import subprocess
import sys


MODEL = Path(__file__).resolve().parents[1] / "models/gateway-grant.pv"
# ProVerif prints negated secrecy and reachability queries. The paid path must
# have a witness, hence 'false' for that query only.
EXPECTED = [
    "RESULT not attacker(account[]) is true.",
    "RESULT not attacker(bearer[]) is true.",
    "RESULT inj-event(dispatched(h_1,s_1,c_1)) ==> inj-event(issued(h_1,s_1,c_1)) is true.",
    "RESULT not event(completed) is false.",
]


def main():
    result = subprocess.run(["proverif", str(MODEL)], capture_output=True, text=True, timeout=90)
    observed = [line for line in result.stdout.splitlines() if line.startswith("RESULT ")]
    if result.returncode or Counter(observed) != Counter(EXPECTED):
        sys.stderr.write(result.stdout + result.stderr)
        raise SystemExit("ProVerif failed or the model did not produce all expected verdicts.")
    print(*observed, sep="\n")


if __name__ == "__main__":
    main()
