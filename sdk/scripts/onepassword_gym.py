# /// script
# requires-python = ">=3.10"
# dependencies = ["testcontainers==4.13.3", "pyyaml==6.0.3", "jsonschema==4.25.1"]
# ///
"""Exercise VEIL's Connect adapter with a disposable simulator or a dedicated live vault."""
import argparse
import hashlib
import json
import os
import secrets
import subprocess
import tempfile
from copy import deepcopy
from pathlib import Path
from urllib.request import urlopen

import jsonschema
import yaml
from testcontainers.core.container import DockerContainer
from testcontainers.core.wait_strategies import HttpWaitStrategy

SDK = Path(__file__).resolve().parents[1]
FIXTURE = SDK / "scripts/fixtures/onepassword"
SPEC_URL = "https://raw.githubusercontent.com/1Password/connect/420a61d55b8744b3732afa65f340ab5629526190/docs/openapi/spec.yaml"
SPEC_SHA = "e597c52210719e5bf9b27556d6f3ead28434a35a8e8c827f71eec19899cc873d"
PYTHON_IMAGE = "python:3.14-slim@sha256:f57c4c23b985d95deea5bc5249e2f9c8a512b4cc9d5d3fd31900cbd2f5f0a604"


def run_case(env, name):
    child_env = {k: v for k, v in os.environ.items() if not k.startswith(("OP_", "VEIL_OP_"))}
    subprocess.run(["cargo", "test", "--locked", "-p", "veil-gym", "--features",
                    "onepassword-connect", "--test", "onepassword", name, "--", "--ignored", "--exact"],
                   cwd=SDK, env={**child_env, **env}, check=True)


def walk(origin, token, vault, item, field, selected, neighbor, trace):
    env = {"VEIL_CONNECT_ORIGIN": origin, "VEIL_CONNECT_TOKEN": token, "VEIL_CONNECT_VAULT": vault,
           "VEIL_CONNECT_ITEM": item, "VEIL_CONNECT_FIELD": field, "VEIL_CONNECT_EXPECT": selected,
           "VEIL_CONNECT_NEIGHBOR": neighbor, "VEIL_CONNECT_TRACE": str(trace)}
    trace.unlink(missing_ok=True)
    run_case(env, "portal_walk")
    return json.loads(trace.read_text())


def validate_example(item):
    with urlopen(SPEC_URL, timeout=20) as response:
        raw = response.read()
    if hashlib.sha256(raw).hexdigest() != SPEC_SHA:
        raise ValueError("Unexpected 1Password OpenAPI digest")
    spec = yaml.safe_load(raw)
    operation = spec["paths"]["/vaults/{vaultUuid}/items/{itemUuid}"]["get"]
    schema = operation["responses"]["200"]["content"]["application/json"]["schema"]
    jsonschema.Draft7Validator({**schema, "components": spec["components"]}).validate(item)


def simulator(work):
    vault, item = "v" * 26, "i" * 26
    token, neighbor = secrets.token_hex(32), secrets.token_hex(24)
    body = {"id": item, "vault": {"id": vault}, "category": "LOGIN", "title": "Synthetic portal",
            "version": 1, "fields": [{"id": "other", "type": "CONCEALED", "label": "Password", "value": neighbor},
                                     {"id": "password", "type": "CONCEALED", "label": "Password", "value": ""}]}
    validate_example(body)

    def configure(response, status=200, delay=0):
        path = work / "next.json"
        path.write_text(json.dumps({"vault": vault, "item": item, "body": response,
                                    "status": status, "delay": delay}))
        path.replace(work / "current.json")

    service = (DockerContainer(PYTHON_IMAGE).with_bind_ports(8080, ("127.0.0.1", None))
               .with_volume_mapping(str(work), "/cases", "rw")
               .with_volume_mapping(str(FIXTURE / "server.py"), "/server.py", "ro")
               .with_env("FIXTURE_TOKEN", token).with_command(["python", "/server.py"])
               .waiting_for(HttpWaitStrategy(8080, "/heartbeat")))
    with service:
        origin = f"http://127.0.0.1:{service.get_exposed_port(8080)}"
        traces = []
        for version in [1, 2]:
            selected = "synthetic-" + secrets.token_hex(16)
            body["version"] = version
            body["fields"][1]["value"] = selected
            configure(body)
            traces.append(walk(origin, token, vault, item, "password", selected, neighbor, work / "trace.json"))
            assert (work / "reads").read_text().splitlines() == ["200"] * version
        assert traces[0] == traces[1], "Projected requests changed after rotation"

        env = {"VEIL_CONNECT_ORIGIN": origin, "VEIL_CONNECT_TOKEN": token,
               "VEIL_CONNECT_VAULT": vault, "VEIL_CONNECT_ITEM": item, "VEIL_CONNECT_FIELD": "password"}

        def failure(expected, **overrides):
            run_case({**env, "VEIL_CONNECT_EXPECT_ERROR": expected, **overrides}, "failed_read")

        failure("unavailable", VEIL_CONNECT_TOKEN="invalid")
        failure("invalid", VEIL_CONNECT_FIELD="unknown")
        for status in (403, 404, 503):
            configure(body, status)
            failure("unavailable")
        malformed = deepcopy(body)
        malformed["fields"].append(malformed["fields"][1])
        configure(malformed)
        failure("invalid")
        configure({**body, "id": "x" * 26})
        failure("invalid")
        configure({**body, "vault": {"id": "x" * 26}})
        failure("invalid")
        configure({**body, "fields": [{"id": "password", "type": "STRING", "value": 7}]})
        failure("invalid")
        configure(body, delay=35)
        failure("timeout")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true", help="use dedicated account-backed Connect containers")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="veil-connect-") as directory:
        if args.live:
            from onepassword_live import live
            live(Path(directory), walk)
        else:
            simulator(Path(directory))
