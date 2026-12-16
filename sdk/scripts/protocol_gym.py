# /// script
# requires-python = ">=3.10"
# dependencies = ["testcontainers==4.13.3"]
# ///
"""Run the protocol gym in disposable containers. Requires Docker and uv."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import secrets
import shutil
import time
import subprocess
import tempfile
from uuid import uuid4

from testcontainers.core.container import DockerContainer

SDK = Path(__file__).resolve().parents[1]
GYM = SDK / "scripts/protocol_gym"


VAULT_IMAGE = "hashicorp/vault:2.2.2@sha256:dfa48c2fa2b0099ccb47681ec5c4804bf5aec9d6879ecfee07ad4b92a5427ad6"


def provision_vault(stack, network, account, bearer):
    root = secrets.token_hex(24)
    vault = stack.enter_context(DockerContainer(VAULT_IMAGE).with_kwargs(network_mode=network)
                                .with_env("VAULT_DEV_ROOT_TOKEN_ID", root)
                                .with_env("SKIP_SETCAP", "true").with_command(["server", "-dev"]))
    command = ["docker", "exec", "-i", "-e", "VAULT_ADDR=http://127.0.0.1:8200", "-e", "VAULT_TOKEN",
               vault.get_wrapped_container().id, "vault"]

    def run(*args, data=None):
        return subprocess.run(command + list(args), env={**os.environ, "VAULT_TOKEN": root},
                              input=data, text=True, capture_output=True, timeout=10)

    for attempt in range(60):
        if run("status").returncode == 0:
            break
        time.sleep(0.25)
    else:
        raise RuntimeError("Vault fixture failed to become ready")
    run("kv", "put", "-mount=secret", "billing/demo", "-",
        data=json.dumps({"account": account, "token": bearer})).check_returncode()
    # A later revision names a different synthetic account. Only the approved revision may be sent.
    run("kv", "put", "-mount=secret", "billing/demo", "-",
        data=json.dumps({"account": "rotated-" + account, "token": "rotated-" + bearer})).check_returncode()
    run("policy", "write", "gateway-read", "-",
        data='path "secret/data/billing/demo" { capabilities = ["read"] }').check_returncode()
    token = run("token", "create", "-policy=gateway-read", "-ttl=10m", "-field=token")
    token.check_returncode()
    return token.stdout.strip()


def run_container_cases(driver):
    with ExitStack() as stack:
        context = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="veil-protocol-")))
        # Stage only build inputs. Cargo targets and local credentials stay outside the context.
        shutil.copytree(GYM, context, dirs_exist_ok=True, ignore=shutil.ignore_patterns("__pycache__"))
        for name in ("requirements.txt", "veil_gateway.py", "invoice.json"):
            shutil.copy2(SDK / "gateway" / name, context)
        for name in ("Cargo.toml", "Cargo.lock"):
            shutil.copy2(SDK / name, context)
        shutil.copytree(SDK / "crates", context / "crates", ignore=shutil.ignore_patterns("target"))
        shutil.copytree(SDK / "bindings/python/veil", context / "veil",
                        ignore=shutil.ignore_patterns("__pycache__"))
        image = "veil-protocol-gym:" + uuid4().hex
        subprocess.run(["docker", "build", "--quiet", "--tag", image, str(context)],
                       stdout=subprocess.DEVNULL, check=True)
        stack.callback(subprocess.run, ["docker", "image", "rm", image],
                       stdout=subprocess.DEVNULL, check=True)
        fixture = stack.enter_context(DockerContainer(image).with_kwargs(network_mode="none")
                                      .with_command(["python", "fixture.py"]))
        network = "container:" + fixture.get_wrapped_container().id
        account, bearer = "acct-" + secrets.token_hex(12), "token-" + secrets.token_hex(24)
        vault_token = provision_vault(stack, network, account, bearer)
        runner = stack.enter_context(DockerContainer(image).with_kwargs(network_mode=network)
                                     .with_env("VAULT_TOKEN", vault_token).with_env("TEST_ACCOUNT", account)
                                     .with_env("TEST_BEARER", bearer).with_command(["sleep", "infinity"]))
        # An overall deadline also bounds teardown when a protocol peer stalls.
        result = subprocess.run(["docker", "exec", runner.get_wrapped_container().id,
                                 "python", driver], capture_output=True, timeout=200)
        if result.returncode:
            raise SystemExit(result.stderr.decode().strip() or "Protocol gym failed")
        report = json.loads(result.stdout)
    return report


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--cascade", action="store_true")
    modes.add_argument("--remote-lookup", action="store_true")
    args = parser.parse_args()
    driver = "scenarios.py"
    if args.cascade:
        driver = "cascade_protocol.py"
    elif args.remote_lookup:
        driver = "remote_lookup.py"
    report = run_container_cases(driver)
    report.update(commit=subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SDK, text=True).strip(),
                  modified_checkout=bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=SDK)))
    if args.cascade:
        report.update(generator=1, topology="version-pair-restart",
                      revision=subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SDK, text=True).strip())
    print(json.dumps(report, indent=2))
