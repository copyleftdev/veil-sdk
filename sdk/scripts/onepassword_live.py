"""Opt-in account-backed exercise for the dedicated 1Password gym vault."""
from contextlib import ExitStack
from http.client import HTTPSConnection
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import ssl
import subprocess
import time

import docker
from testcontainers.core.container import DockerContainer
from testcontainers.core.network import Network

API = "1password/connect-api:1.8.5@sha256:9b653c5e6dc66e7cf61f247a27044b8bb2abecc7a55911eb32916d4fbfb3be12"
SYNC = "1password/connect-sync:1.8.5@sha256:3e4210b2fd11871782d4aaf9c46c132787c97456f2c857986b38dd0465527020"
CLI = "1password/op:2.39.0@sha256:3cd5a1febc662c93d46b944b983b301e710da5c016ef63be9d436cf2b1ed30d5"


def upstream(*args, template=None):
    command = ["docker", "run", "--rm", "-i", "-e", "OP_SERVICE_ACCOUNT_TOKEN", "--entrypoint",
               "op", CLI, "item", *args]
    result = subprocess.run(command, input=json.dumps(template) if template is not None else "",
                            capture_output=True, text=True, timeout=90)
    if result.returncode:
        raise RuntimeError(f"Upstream fixture {args[0]} failed")
    return None if args[0] == "delete" else json.loads(result.stdout)


PREFIX = "VEIL hosted canary "


def orphan_check(vault):
    records = upstream("list", "--vault", vault, "--format", "json")
    if any(row["title"].startswith(PREFIX) for row in records):
        raise RuntimeError("An active canary remains in the dedicated vault. Review it before another run.")


def remove_created(vault, title):
    # Recover even when the create succeeded upstream but its response was lost.
    records = upstream("list", "--vault", vault, "--format", "json")
    for row in records:
        if row["title"] == title:
            upstream("delete", row["id"], "--vault", vault)
    orphan_check(vault)


def wait_for_sync(port, vault, item, token, expected, neighbor, context):
    start = time.monotonic()
    while time.monotonic() - start < 120:
        conn = HTTPSConnection("127.0.0.1", port, timeout=5, context=context)
        try:
            conn.request("GET", f"/v1/vaults/{vault}/items/{item}", headers={"Authorization": "Bearer " + token})
            response = conn.getresponse()
            if response.status == 200:
                fields = json.load(response)["fields"]
                values = {f["id"]: f.get("value") for f in fields}
                if values.get("password") == expected and values.get("username") == neighbor:
                    return time.monotonic() - start
            elif response.status in (401, 403):
                raise RuntimeError(f"Connect refused the test vault (HTTP {response.status})")
        except OSError:
            pass
        finally:
            conn.close()
        time.sleep(1)
    raise TimeoutError("Connect did not serve the upstream fixture revision within 120 seconds")


def live(work, walk, wait_for_tls, run_case):
    required = ("VEIL_OP_TEST_VAULT", "VEIL_OP_CREDENTIALS_FILE", "OP_CONNECT_TOKEN", "OP_SERVICE_ACCOUNT_TOKEN")
    missing = [key for key in required if not os.getenv(key)]
    if missing:
        raise SystemExit("Live gym requires " + ", ".join(missing))
    vault = os.environ["VEIL_OP_TEST_VAULT"]
    if not re.fullmatch("[a-z0-9]{26}", vault):
        raise ValueError("Expected the dedicated test vault ID")
    orphan_check(vault)
    token = os.environ["OP_CONNECT_TOKEN"]
    creds = work / "connect.json"
    shutil.copyfile(Path(os.environ["VEIL_OP_CREDENTIALS_FILE"]), creds)
    # The parent temp directory is private. The two non-root images mount just this file.
    creds.chmod(0o444)
    with ExitStack() as stack:
        client = docker.from_env()
        stack.callback(client.close)
        volume = client.volumes.create()
        stack.callback(volume.remove)
        network = stack.enter_context(Network())

        def service(image, name, peer):
            return (DockerContainer(image).with_network(network).with_network_aliases(name)
                    .with_volume_mapping(str(creds), "/home/opuser/.op/1password-credentials.json")
                    .with_volume_mapping(volume.name, "/home/opuser/.op/data", "rw")
                    .with_env("OP_BUS_PORT", "11223").with_env("OP_BUS_PEERS", f"{peer}:11223"))

        stack.enter_context(service(SYNC, "sync", "api"))
        api = stack.enter_context(service(API, "api", "sync")
                                  .with_env("OP_TLS_CERT_FILE", "/tls/connect.pem")
                                  .with_env("OP_TLS_KEY_FILE", "/tls/connect.key")
                                  .with_env("OP_HTTPS_PORT", "8443")
                                  .with_volume_mapping(str(work / "connect.pem"), "/tls/connect.pem")
                                  .with_volume_mapping(str(work / "connect.key"), "/tls/connect.key")
                                  .with_bind_ports(8443, ("127.0.0.1", None)))
        port = int(api.get_exposed_port(8443))
        origin = f"https://127.0.0.1:{port}"
        wait_for_tls(origin, work)
        context = ssl.create_default_context(cafile=str(work / "connect.pem"))
        neighbor = secrets.token_hex(24)
        selected = secrets.token_hex(24)
        template = upstream("template", "get", "Login", "--format", "json")
        template["title"] = PREFIX + secrets.token_hex(16)
        for field in template["fields"]:
            if field["id"] == "password":
                field["value"] = selected
            if field["id"] == "username":
                field["value"] = neighbor
        stack.callback(remove_created, vault, template["title"])
        record = upstream("create", "--vault", vault, "--format", "json", "-", template=template)
        item = record["id"]

        traces = []
        for version in [1, 2]:
            if version == 2:
                selected = secrets.token_hex(24)
                next(f for f in record["fields"] if f["id"] == "password")["value"] = selected
                upstream("edit", item, "--vault", vault, "--format", "json", template=record)
            elapsed = wait_for_sync(port, vault, item, token, selected, neighbor, context)
            print(f"Connect served fixture revision {version} after {elapsed:.1f}s", flush=True)
            traces.append(walk(origin, token, vault, item, "password",
                               selected, neighbor, work / "trace.json"))
        assert traces[0] == traces[1], "Projected requests changed after upstream rotation"
        env = {"SSL_CERT_FILE":str(work / "connect.pem"), "VEIL_CONNECT_ORIGIN":origin, "VEIL_CONNECT_VAULT":vault,
               "VEIL_CONNECT_ITEM":item, "VEIL_CONNECT_FIELD":"password"}
        run_case({**env,"VEIL_CONNECT_TOKEN":"invalid","VEIL_CONNECT_EXPECT_ERROR":"unavailable"}, "failed_read")
        run_case({**env,"VEIL_CONNECT_TOKEN":token,"VEIL_CONNECT_FIELD":"absent","VEIL_CONNECT_EXPECT_ERROR":"invalid"},
                 "failed_read")
