# /// script
# requires-python = ">=3.10"
# dependencies = ["pytest==8.4.2", "testcontainers==4.13.3", "google-crc32c==1.8.0"]
# ///
"""Live provider contract tests. Run scripts/provider_gym.sh from any directory."""

from contextlib import ExitStack
import base64
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import tempfile
import time

import google_crc32c
import pytest
from testcontainers.core.container import DockerContainer
from testcontainers.core.image import DockerImage


SDK = Path(__file__).resolve().parents[1]


def client_wrapper(directory, name, command):
    path = directory / name
    path.write_text('#!/bin/sh\nexec docker exec -i ' + command + ' "$@"\n')
    path.chmod(0o700)


def wait_for_client(command, env):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        try:
            status = subprocess.run(command, env=env, capture_output=True, timeout=5)
        except subprocess.TimeoutExpired:
            continue
        if status.returncode == 0:
            return
        time.sleep(0.25)
    pytest.fail(f"{command[0]} failed its readiness check")


def aws_cli_image():
    # The two official registries serve byte-identical Linux/amd64 manifests.
    arch = subprocess.check_output(["docker","info","--format","{{.Architecture}}"], text=True).strip()
    digest = "sha256:7637f1a9537dd19b1f74fa69d2000c8affd0a2229a55f493d21a10cb6cbd5f1f"
    primary = "public.ecr.aws/aws-cli/aws-cli:2.27.41@"
    if arch not in {"x86_64", "amd64"}:
        return primary + "sha256:1c2d7a51b1ff4f460bc3f1e1ee46a6cef47c7429ad9089ef99012a95e472a1a5"
    for name in (primary + digest, "docker.io/amazon/aws-cli:2.27.41@" + digest):
        for command in (["docker","image","inspect",name], ["docker","pull",name]):
            try:
                result = subprocess.run(command, capture_output=True, timeout=120)
            except subprocess.TimeoutExpired:
                continue
            if result.returncode == 0:
                return name
    raise RuntimeError("Neither official registry supplied the pinned AWS CLI image")


@pytest.fixture
def provider_env():
    with ExitStack() as stack:
        workspace = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="veil-provider-gym-")))
        root_token = secrets.token_hex(24)

        def start(image, network, *, command=None, entrypoint=None, env=None):
            options = {"network_mode": network}
            if entrypoint:
                options["entrypoint"] = entrypoint
            service = DockerContainer(image).with_kwargs(**options)
            for key, value in (env or {}).items():
                service.with_env(key, value)
            if command:
                service.with_command(command)
            return stack.enter_context(service).get_wrapped_container().id

        bao = start("ghcr.io/openbao/openbao:2.7.3", "none", command=["server", "-dev"],
                    env={"BAO_DEV_ROOT_TOKEN_ID": root_token, "SKIP_SETCAP": "true"})
        vault_root_token = secrets.token_hex(24)
        vault = start("hashicorp/vault:2.2.2@sha256:dfa48c2fa2b0099ccb47681ec5c4804bf5aec9d6879ecfee07ad4b92a5427ad6",
                      "none", command=["server", "-dev"],
                      env={"VAULT_DEV_ROOT_TOKEN_ID": vault_root_token, "SKIP_SETCAP": "true"})
        moto = start("motoserver/moto:5.2.7", "none")
        aws = start(aws_cli_image(), f"container:{moto}",
                    entrypoint="/bin/sleep", command=["infinity"], env={
                        "AWS_ENDPOINT_URL_SECRETS_MANAGER": "http://127.0.0.1:5000",
                        "AWS_DEFAULT_REGION": "us-east-1", "AWS_ACCESS_KEY_ID": "fixture",
                        "AWS_SECRET_ACCESS_KEY": "fixture", "AWS_PAGER": "",
                    })

        gcp = start("ghcr.io/blackwell-systems/gcp-secret-manager-emulator-dual@sha256:2c9d3bb0453fdff102b29af00b4abd9b2c6fa466031a9d8e6d93a270ba22a6e2", "none")
        gcloud = start("gcr.io/google.com/cloudsdktool/google-cloud-cli:550.0.0-slim",
                       f"container:{gcp}", entrypoint="/bin/sleep", command=["infinity"], env={
                           "CLOUDSDK_API_ENDPOINT_OVERRIDES_SECRETMANAGER": "http://127.0.0.1:8080/",
                           "CLOUDSDK_AUTH_DISABLE_CREDENTIALS": "true",
                           "CLOUDSDK_CORE_PROJECT": "veil-gym",
                       })
        client_wrapper(workspace, "gcloud", f"{gcloud} gcloud")
        client_wrapper(workspace, "bao", f"-e BAO_ADDR=http://127.0.0.1:8200 -e BAO_TOKEN {bao} bao")
        client_wrapper(workspace, "vault", f"-e VAULT_ADDR=http://127.0.0.1:8200 -e VAULT_TOKEN {vault} vault")
        client_wrapper(workspace, "aws", f"{aws} aws")
        local_env = {"PATH": f'{workspace}{os.pathsep}{os.environ["PATH"]}',
                     "TMPDIR": str(workspace), "BAO_TOKEN": root_token}
        env = {**os.environ, **local_env, "VAULT_TOKEN": vault_root_token}
        wait_for_client(["vault", "status"], env)
        wait_for_client(["bao", "status"], env)
        wait_for_client(["aws", "secretsmanager", "list-secrets"], env)

        def seed(*command, stdin=None):
            return subprocess.run(command, input=stdin, text=True, stdout=subprocess.PIPE,
                                  env=env, timeout=30, check=True).stdout

        wait_for_client(["gcloud", "secrets", "list"], env)
        def add_google_version(name, raw):
            # Supply CRC32C on the REST write. The emulator omits the write acknowledgement
            # expected by the CLI; its access response returns this checksum to gcloud.
            payload = {"data": base64.b64encode(raw).decode(), "dataCrc32c": str(google_crc32c.value(raw))}
            seed("docker", "exec", "-i", gcloud, "curl", "--fail", "--silent", "--show-error",
                 "-H", "Content-Type: application/json", "--data-binary", "@-",
                 f"http://127.0.0.1:8080/v1/projects/veil-gym/secrets/{name}:addVersion",
                 stdin=json.dumps({"payload": payload}))

        for name in ("veil-fixture", "veil-encoding"):
            seed("gcloud", "secrets", "create", name, "--replication-policy=automatic")
        add_google_version("veil-encoding", "café🌐\n".encode())
        add_google_version("veil-encoding", bytes([255, 0]))
        for version in (1, 2):
            add_google_version("veil-fixture", f"fixture-password-v{version}".encode())
            seed("vault", "kv", "put", "-mount=secret", "veil", "-",
                 stdin=json.dumps({"password": f"fixture-password-v{version}", "counter": version}))
            seed("bao", "kv", "put", "-mount=secret", "veil", f"password=fixture-password-v{version}")
        seed("aws", "secretsmanager", "create-secret", "--name", "veil-fixture",
             "--secret-string", "fixture-password-v1",
             "--client-request-token", "00000000-0000-4000-8000-000000000001")
        seed("aws", "secretsmanager", "put-secret-value", "--secret-id", "veil-fixture",
             "--secret-string", "fixture-password-v2")
        seed("bao", "policy", "write", "veil-fixture-read", "-",
             stdin='path "secret/data/veil" { capabilities = ["read"] }\n')
        local_env["BAO_TOKEN"] = seed("bao", "token", "create", "-policy=veil-fixture-read",
                                "-field=token", "-ttl=5m").strip()
        seed("vault", "kv", "put", "-mount=secret", "restricted", "password=fixture-password-restricted")
        seed("vault", "policy", "write", "veil-fixture-read", "-",
             stdin='path "secret/data/veil" { capabilities = ["read"] }\n')
        local_env["VAULT_TOKEN"] = seed("vault", "token", "create", "-policy=veil-fixture-read",
                                        "-field=token", "-ttl=20m").strip()
        yield {**local_env, "VEIL_PROVIDER_GYM": "1"}


def test_provider_contracts(provider_env):
    subprocess.run(["cargo", "test", "--locked", "-p", "veil-gym", "--features", "providers",
                    "--test", "providers", "--", "--ignored"], cwd=SDK, env={**os.environ, **provider_env}, check=True)


def test_onepassword_connect_simulator():
    subprocess.run(["uv", "run", "--locked", "--python", "3.13",
                    str(SDK / "scripts/onepassword_gym.py")], cwd=SDK, check=True)


def test_cloudflare_worker_contract():
    fixture = SDK / "scripts/fixtures/cloudflare"
    build = subprocess.run(["cargo", "build", "--release", "--locked", "--target",
                            "wasm32-unknown-unknown", "--message-format=json"],
                           cwd=fixture, capture_output=True, text=True)
    if build.returncode:
        pytest.fail(build.stderr + build.stdout)
    artifacts = [json.loads(line) for line in build.stdout.splitlines()]
    wasm = next(path for item in artifacts if item.get("target", {}).get("name") == "veil_cloudflare_contract"
                for path in item.get("filenames", []) if path.endswith(".wasm"))
    with tempfile.TemporaryDirectory(prefix="veil-cloudflare-gym-") as directory:
        context = Path(directory)
        subprocess.run(["wasm-bindgen", "--target", "web", "--no-typescript", "--out-name",
                        "glue", "--out-dir", directory, wasm], check=True)
        (context / "glue_bg.wasm").rename(context / "contract.wasm")
        for name in ("Dockerfile", "package.json", "package-lock.json", "contract.mjs"):
            shutil.copy2(fixture / name, context / name)
        with DockerImage(path=directory, rm=True, forcerm=True) as image:
            with DockerContainer(str(image)).with_kwargs(network_mode="none").with_command("sleep infinity") as worker:
                result = worker.exec(["node", "contract.mjs"])
                assert result.exit_code == 0, result.output.decode(errors="replace")


if __name__ == "__main__":
    raise SystemExit(pytest.main([__file__, "-q", "-s", "-p", "no:cacheprovider",
                                  "--assert=plain"]))
