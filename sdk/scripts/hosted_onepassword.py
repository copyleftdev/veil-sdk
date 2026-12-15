"""Write bounded evidence for one protected account qualification or orphan inspection."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

REQUIRED = ("VEIL_OP_TEST_VAULT", "VEIL_OP_CREDENTIALS_JSON", "OP_CONNECT_TOKEN", "OP_SERVICE_ACCOUNT_TOKEN")


def qualify(report_path, inspect_only):
    report = {"schema":1, "revision":subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip(),
              "run_id":os.getenv("GITHUB_RUN_ID"), "provider":"1Password Connect", "environment":"onepassword-gym",
              "mode":"inspect" if inspect_only else "qualification", "cases":[], "status":"failed"}
    try:
        if not all(os.environ.get(key) for key in REQUIRED):
            report["status"] = "skipped"
            report["reason"] = "dedicated environment is unconfigured"
            return
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "connect.json"
            with path.open("x") as file:
                os.chmod(path, 0o600)
                file.write(os.environ.pop("VEIL_OP_CREDENTIALS_JSON"))
            if inspect_only:
                from onepassword_live import orphan_check
                orphan_check(os.environ["VEIL_OP_TEST_VAULT"])
                report["cases"] = ["orphan-inventory"]
            else:
                result = subprocess.run([sys.executable,str(Path(__file__).with_name("onepassword_gym.py")),"--live"],
                                        env={**os.environ,"VEIL_OP_CREDENTIALS_FILE":str(path)}, capture_output=True)
                if result.returncode:
                    raise SystemExit("Account qualification failed. Inspect the dedicated vault for orphan items.")
                report["cases"] = ["first-use","rotation","denied-token","missing-field","replay","destination-receipts",
                                   "paired-model-requests","orphan-inventory"]
        report["status"] = "passed"
    finally:
        report_path.write_text(json.dumps(report, indent=2) + "\n")
        print(f"Account qualification: {report['status']}")

