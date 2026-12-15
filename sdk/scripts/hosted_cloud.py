"""Qualify AWS or Google Secret Manager in an explicitly selected disposable account."""
import argparse
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import tempfile
import time

SDK = Path(__file__).resolve().parents[1]


def command(args, env, *, data=None, timeout=45):
    # Diagnostics must not include provider stdout, stderr, input or credentials.
    result = subprocess.run(args, cwd=SDK, input=data, env=env, text=True, capture_output=True, timeout=timeout)
    if result.returncode:
        raise RuntimeError(f"{args[0]} qualification command failed")
    return result.stdout


def qualify(args, report):
    name = "veil-gym-" + secrets.token_hex(16)
    if args.provider == "aws":
        if not re.fullmatch(r"[0-9]{12}", args.account):
            raise ValueError("expected a dedicated AWS account ID")
        # Profiles can name short-lived roles. Remove ambient credentials which override profiles.
        env = {k:v for k,v in os.environ.items() if not k.startswith("AWS_")
               or k in {"AWS_CONFIG_FILE","AWS_SHARED_CREDENTIALS_FILE"}}
        env.update(AWS_REGION=args.region, AWS_DEFAULT_REGION=args.region, AWS_PAGER="")
        def identity(profile):
            return {**env,"AWS_PROFILE":profile}
        def aws(*params):
            return json.loads(command(["aws","secretsmanager",*params,"--output","json"],identity(args.manager)) or "{}")
        principals = set()
        for profile in (args.manager, args.reader, args.denied):
            caller = json.loads(command(["aws","sts","get-caller-identity","--output","json"],identity(profile)))
            if caller["Account"] != args.account:
                raise ValueError("AWS account mismatch")
            principals.add(caller["UserId"].split(":")[0])
        if len(principals) != 3:
            raise ValueError("profiles resolve to the same principal")
        def orphans():
            return [r["Name"] for r in aws("list-secrets","--filters","Key=name,Values=veil-gym-")["SecretList"]
                    if r["Name"].startswith("veil-gym-")]
        def store(path, first):
            if first:
                return aws("create-secret","--name",name,"--tags","Key=suite,Value=veil-gym",
                           "--secret-string","file://"+str(path))["VersionId"]
            return aws("put-secret-value","--secret-id",name,"--secret-string","file://"+str(path))["VersionId"]
        def cleanup():
            aws("delete-secret","--secret-id",name,"--recovery-window-in-days","7")
        missing = "00000000-0000-4000-8000-000000000099"
    else:
        if not re.fullmatch(r"[a-z][a-z0-9-]{4,28}[a-z0-9]", args.account):
            raise ValueError("expected a dedicated GCP project")
        def identity(service_account):
            if not re.fullmatch(r"[a-z0-9-]+@" + re.escape(args.account) + r"\.iam\.gserviceaccount\.com",service_account):
                raise ValueError("expected a service account in the dedicated project")
            return {**{k:v for k,v in os.environ.items() if not k.startswith("CLOUDSDK_API_ENDPOINT_OVERRIDES_")},
                    "CLOUDSDK_AUTH_IMPERSONATE_SERVICE_ACCOUNT":service_account,
                    "CLOUDSDK_CORE_PROJECT":args.account,"CLOUDSDK_CORE_DISABLE_PROMPTS":"1"}
        def gcp(*params):
            return json.loads(command(["gcloud","secrets",*params,"--project="+args.account,"--format=json"],
                                      identity(args.manager)) or "{}")
        for who in (args.manager, args.reader, args.denied):
            command(["gcloud","auth","print-access-token"],identity(who))
        def orphans():
            return [r["name"].split("/")[-1] for r in gcp("list","--filter=labels.suite=veil-gym")]
        def store(path, first):
            if first:
                gcp("create",name,"--replication-policy=user-managed","--locations="+args.region,"--labels=suite=veil-gym")
            return gcp("versions","add",name,"--data-file="+str(path))["name"].split("/")[-1]
        def cleanup():
            gcp("delete",name,"--quiet")
        missing = "999999"

    if orphans():
        raise RuntimeError("Dedicated account contains an active gym canary; inspect before proceeding")
    if args.inspect_only:
        report["cases"].append("orphan-inventory")
        return

    def delivery(version, expected, who):
        env = {**identity(who), "VEIL_PROVIDER_GYM":"1", "VEIL_QUALIFY_ID":name, "VEIL_QUALIFY_PROVIDER":args.provider,
               "VEIL_QUALIFY_VERSION":str(version), "VEIL_QUALIFY_PROJECT":args.account,"VEIL_QUALIFY_EXPECT":expected}
        test = "qualified_version_reaches_the_approved_field_once"
        output = command(["cargo","test","--locked","-p","veil-gym","--features","providers","--test","hosted_provider",
                          test,"--","--exact","--ignored"], env, timeout=180)
        if f"test {test} ... ok" not in output:
            raise RuntimeError("Missing destination test result")

    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "value"
        created = False
        try:
            first = "fixture-password-" + secrets.token_hex(16)
            path.write_text(first)
            version = store(path, True)
            created = True
            delivery(version, first, args.reader)
            report["cases"].append("first-use-and-single-use-replay")
            second = "fixture-password-" + secrets.token_hex(24)
            path.write_text(second)
            store(path, False)
            delivery(version, first, args.reader)
            delivery("", second, args.reader)
            report["cases"].append("pinned-and-current-after-rotation")
            delivery(version, "", args.denied)
            delivery(missing, "", args.reader)
            report["cases"].extend(["denied-identity","missing-version","independent-browser-receipts"])
        finally:
            if created or name in orphans():
                cleanup()
            for _ in range(15):
                if not orphans():
                    break
                time.sleep(2)
            else:
                raise RuntimeError("Orphan canary remains after cleanup")
            report["cases"].append("orphan-inventory")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("provider", choices=["aws","gcp"])
    for name in ["account","region","manager","reader","denied"]:
        parser.add_argument("--"+name, required=True)
    parser.add_argument("--report", required=True, type=Path)
    parser.add_argument("--inspect-only", action="store_true")
    args = parser.parse_args()
    if len({args.manager,args.reader,args.denied}) != 3:
        parser.error("configure distinct manager, reader and denied identities")
    report = {"schema":1,"provider":args.provider,"environment":"hosted","cases":[],"status":"failed",
              "mode":"inspect" if args.inspect_only else "qualification",
              "revision":subprocess.check_output(["git","rev-parse","HEAD"],cwd=SDK,text=True).strip()}
    try:
        qualify(args,report)
        report["status"] = "passed"
    finally:
        args.report.write_text(json.dumps(report,indent=2)+"\n")


if __name__ == "__main__":
    main()
