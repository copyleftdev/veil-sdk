"""Drive the gateway entry points over stdio and compare MCP transcripts with HTTP receipts."""
import asyncio
from contextlib import asynccontextmanager, closing
from dataclasses import dataclass
import http.client
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
from tempfile import TemporaryDirectory
import time
from urllib.parse import urlsplit

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


@dataclass(frozen=True)
class Case:
    name: str
    expected: str
    deliveries: int
    mode: str = "normal"
    tenant: str = "demo"
    concurrent: bool = False


CASES = [
    Case("approved", "paid", 1),
    Case("unknown-handle", "unknown_handle", 0),
    Case("tenant-changed", "wrong_subject", 0, tenant="other"),
    Case("endpoint-changed", "stale_page", 0),
    Case("response-policy-changed", "stale_page", 0),
    Case("vault-reference-changed", "stale_page", 0),
    Case("expiry-boundary", "lease_expired", 0),
    Case("duplicate-in-flight", "paid", 1, concurrent=True),
    Case("redirect", "unavailable", 1, mode="redirect"),
    Case("upstream-503", "unavailable", 1, mode="unavailable"),
    Case("malformed-json", "unavailable", 1, mode="malformed"),
    Case("private-status", "unavailable", 1, mode="unknown-status"),
    Case("lost-response", "unavailable", 1, mode="disconnect"),
    Case("vault-read-retry", "paid", 1),
    Case("trusted-https", "paid", 1),
    Case("untrusted-certificate", "unavailable", 0),
    Case("expiry-during-vault-read", "lease_expired", 0),
    Case("second-tool-contract", "shipped", 1),
]


def fixture(port, setup=None):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=3)
    try:
        if setup is None:
            conn.request("GET", "/")
        else:
            conn.request("POST", "/", json.dumps(setup))
        response = conn.getresponse()
        assert response.status == 200
        return json.loads(response.read())
    finally:
        conn.close()


@asynccontextmanager
async def session(directory, case, label, *, valid_token=True):
    trace = directory / label
    trace.mkdir()
    command = 'tee "$TRACE/in" | python veil_gateway.py serve --contract "$CONFIG" --ledger "$LEDGER" | tee "$TRACE/out"'
    env = {"TRACE": str(trace), "LEDGER": str(directory / "ledger"), "CONFIG": str(directory / "contract"),
           "VEIL_SESSION_TENANT": case.tenant, "VEIL_SESSION_MEMBER": "billing-reader",
           "VAULT_ADDR": "http://127.0.0.1:8200", "VAULT_TOKEN": os.environ["VAULT_TOKEN"] if valid_token else "invalid",
           "PATH": f'{directory}:{os.environ["PATH"]}', "READS": str(directory / "reads")}
    if case.name == "trusted-https":
        env["SSL_CERT_FILE"] = str(directory / "ca.pem")
    params = StdioServerParameters(command="/bin/sh", args=["-c", command], env=env)
    with (trace / "stderr").open("w") as stderr:
        async with stdio_client(params, errlog=stderr) as streams:
            async with ClientSession(*streams, read_timeout_seconds=15) as client:
                await client.initialize()
                yield client
    for channel in ("in", "out", "stderr"):
        data = (trace / channel).read_bytes()
        if channel != "stderr":
            assert data, "missing MCP trace"
        for name in ("TEST_ACCOUNT", "TEST_BEARER", "VAULT_TOKEN"):
            assert os.environ[name].encode() not in data, "private value in MCP trace"


async def call(client, tool, handle):
    result = await client.call_tool(tool, {"handle": handle})
    assert not result.is_error and len(result.content) == 1
    return result.content[0].text


async def exercise(case, directory, *, version=1):
    contract = json.loads(Path("invoice.json").read_text())
    contract["vault"]["version"] = version
    if case.name == "second-tool-contract":
        contract.update(tool="shipment_status", url="http://127.0.0.1:8101/v1/shipping/status",
                        body_field="customer", response_field="state", allowed_values=["shipped"])
    if case.name in ("trusted-https", "untrusted-certificate"):
        contract["url"] = "https://127.0.0.1:8103/v1/invoices/status"
        with closing(http.client.HTTPConnection("127.0.0.1", 8100, timeout=3)) as control:
            control.request("GET", "/certificate")
            (directory / "ca.pem").write_bytes(control.getresponse().read())
    prefix = "" if version == 1 else "rotated-"
    fixture(8100, {"account": prefix + os.environ["TEST_ACCOUNT"], "token": prefix + os.environ["TEST_BEARER"],
                   "mode": case.mode, "path": urlsplit(contract["url"]).path, "field": contract["body_field"],
                   "response_field": contract["response_field"], "public_value": contract["allowed_values"][-1]})
    config = directory / "contract"
    ledger = directory / "ledger"
    config.write_text(json.dumps(contract))
    handle = subprocess.check_output([sys.executable, "veil_gateway.py", "issue", "--contract", config,
                                      "--ledger", ledger, "--tenant", "demo", "--member", "billing-reader",
                                      "--ttl", "300"], text=True).strip()

    # Count provider invocations without logging arguments, credentials, or record contents.
    wrapper = directory / "vault"
    wrapper.write_text('#!/bin/sh\necho read >> "$READS"\nexec /usr/local/bin/vault "$@"\n')
    if case.name == "expiry-during-vault-read":
        wrapper.write_text(wrapper.read_text().replace("exec /usr/local", "sleep 3\nexec /usr/local"))
    wrapper.chmod(0o700)
    reads = directory / "reads"
    reads.touch()

    if case.name == "endpoint-changed":
        contract["url"] += "/archive"
    if case.name == "response-policy-changed":
        contract["allowed_values"].append("late")
    if case.name == "vault-reference-changed":
        contract["vault"]["path"] = "billing/other"
    config.write_text(json.dumps(contract))
    if case.name == "unknown-handle":
        handle = "unknown"
    if case.name == "expiry-boundary":
        # Set a past deadline in the isolated operator ledger, keeping the production clock real.
        with closing(sqlite3.connect(ledger)) as db, db:
            db.execute("UPDATE grants SET grant_json=json_set(grant_json,'$.lease.expires_at',?)",
                       (int(time.time()),))
    tool = contract["tool"]
    if case.name == "vault-read-retry":
        async with session(directory, case, "bad-token", valid_token=False) as client:
            assert await call(client, tool, handle) == "unavailable"
        assert fixture(8100)["receipts"] == []
    async with session(directory, case, "first") as client:
        listing = await client.list_tools()
        assert [t.name for t in listing.tools] == [tool]
        if case.name == "expiry-during-vault-read":
            with closing(sqlite3.connect(ledger)) as db, db:
                db.execute("UPDATE grants SET grant_json=json_set(grant_json,'$.lease.expires_at',?)",
                           (int(time.time()) + 2,))
        if case.concurrent:
            async with session(directory, case, "competing") as other:
                results = await asyncio.gather(call(client, tool, handle), call(other, tool, handle))
                assert sorted(results) == sorted([case.expected, "lease_consumed"])
                outcome = next(r for r in results if r != "lease_consumed")
        else:
            outcome = await call(client, tool, handle)
            assert outcome == case.expected
    replay = None
    if case.deliveries or case.name == "untrusted-certificate":
        async with session(directory, case, "restart") as client:
            replay = await call(client, tool, handle)
            assert replay == "lease_consumed"
    receipts = fixture(8100)
    assert receipts["receipts"] == [True] * case.deliveries and receipts["redirected"] == 0
    count = len(reads.read_text().splitlines())
    assert count == case.deliveries + int(case.name in ("vault-read-retry", "untrusted-certificate", "expiry-during-vault-read"))
    return {"case": case.name, "result": outcome, "billing_receipts": len(receipts["receipts"]),
            "redirect_receipts": receipts["redirected"], "restart_result": replay, "vault_reads": count, "canaries_in_trace": False}


async def main():
    for attempt in range(50):
        try:
            fixture(8100)
            break
        except OSError:
            if attempt == 49:
                raise
            await asyncio.sleep(0.1)
    fixture(8102)
    assert fixture(8100)["redirected"] == 1
    results = []
    for case in CASES:
        try:
            with TemporaryDirectory() as temp:
                results.append(await exercise(case, Path(temp)))
        except Exception as error:
            raise SystemExit(f"Protocol gym failed at {case.name} ({type(error).__name__})") from None
    print(json.dumps({"status": "passed", "cases": results}, indent=2))


if __name__ == "__main__":
    asyncio.run(main())
