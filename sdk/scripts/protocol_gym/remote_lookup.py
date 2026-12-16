"""Exercise the Remote MCP wire contract with a real vault and a SQLite-backed billing API."""
import asyncio
from contextlib import asynccontextmanager, closing, contextmanager
import http.client
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import secrets
import sqlite3
import subprocess
import sys
import tempfile
from threading import Thread
import time

import httpx2
from mcp import ClientSession
from mcp.client.streamable_http import streamable_http_client

from orchestrator_proxy import ASSET, ProxyRun, orchestrator_proxy
from scenarios import call


@contextmanager
def billing_api(database, account, bearer, note):
    with closing(sqlite3.connect(database)) as db, db:
        db.execute("CREATE TABLE invoice (tenant, account, status, note, PRIMARY KEY(tenant, account))")
        db.executemany("INSERT INTO invoice VALUES (?, ?, ?, ?)",
                       [("other", account, "open", note), ("demo", account, "paid", note)])
    receipts = []
    requests = []

    class Billing(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_POST(self):
            raw = self.rfile.read(int(self.headers["Content-Length"]))
            requests.append(self.headers.as_bytes() + raw)
            if self.path != "/v1/invoices/status" or self.headers.get("Authorization") != "Bearer " + bearer:
                self.send_error(403)
                return
            body = json.loads(raw)
            # This fixture's validated billing credential belongs to the demo tenant.
            with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as db:
                row = db.execute("SELECT status, note FROM invoice WHERE tenant=? AND account=?",
                                 ("demo", body["account"])).fetchone()
            receipts.append((body, row))
            self.send_response(200 if row else 404)
            self.end_headers()
            self.wfile.write(json.dumps({"status": row[0], "note": row[1]} if row else {}).encode())

    with HTTPServer(("127.0.0.1", 0), Billing) as http:
        thread = Thread(target=http.serve_forever)
        thread.start()
        try:
            yield http.server_port, receipts, requests
        finally:
            http.shutdown()
            thread.join()


@contextmanager
def gateway(args, env, log):
    with log.open("ab") as output:
        child = subprocess.Popen([sys.executable, "veil_gateway.py", "serve-http", *args],
                                 env=env, stdout=output, stderr=output)
        try:
            deadline = time.monotonic() + 10
            while child.poll() is None and time.monotonic() < deadline:
                try:
                    with closing(http.client.HTTPConnection("127.0.0.1", 8765, timeout=1)) as probe:
                        probe.request("GET", "/mcp")
                        if probe.getresponse().status == 403:
                            break
                except OSError:
                    pass
                time.sleep(0.05)
            else:
                raise RuntimeError("HTTP gateway did not become ready")
            yield
        finally:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()


@asynccontextmanager
async def discovered_tool(http, url, tool):
    async with streamable_http_client(url, http_client=http) as streams:
        async with ClientSession(*streams, read_timeout_seconds=15) as client:
            init = await client.initialize()
            listing = await client.list_tools()
            assert [t.name for t in listing.tools] == [tool]
            assert set(listing.tools[0].input_schema["properties"]) == {"handle"}
            yield client, init.protocol_version


async def proxy_cases(folder, args, env, issue, tool, note, receipts, billing_wire):
    connector = env["VEIL_CONNECTOR_TOKEN"]
    caller = secrets.token_hex(32)
    account, bearer = os.environ["TEST_ACCOUNT"], os.environ["TEST_BEARER"]
    vault_token = os.environ["VAULT_TOKEN"]
    approved, lost = issue("demo"), issue("demo")
    initial_receipts, initial_requests = len(receipts), len(billing_wire)
    assets, run, returned = {}, ProxyRun(), []

    async def observe(response):
        returned.extend(value for _, value in response.headers.raw)
        returned.append(await response.aread())

    with orchestrator_proxy(caller, assets, run) as url:
        headers = {"Authorization": "Bearer " + caller, "X-Veil-Connector-Token": "caller-supplied"}
        async with httpx2.AsyncClient(headers=headers, trust_env=False,
                                      event_hooks={"response": [observe]}) as http:
            for restart in (False, True):
                with gateway(args, env, folder / "log"):
                    if not restart:
                        assert (await http.post(url, json={}, headers={"Authorization": "Bearer wrong"})).status_code == 401
                        assert (await http.post(url, json={})).status_code == 503
                        assert not run.forwarded and len(receipts) == initial_receipts
                        assets[ASSET] = connector
                    async with discovered_tool(http, url, tool) as (client, version):
                        if restart:
                            assert await call(client, tool, lost) == "lease_consumed"
                            continue
                        assert await call(client, tool, approved) == "paid"
                        assert len(receipts) == initial_receipts + 1
                        before_loss = len(receipts)
                        run.drop_handle = lost
                        # Observe an actual disconnect at the HTTP client after the
                        # destination commits. Retry explicitly in a fresh MCP session.
                        request = {"jsonrpc": "2.0", "id": 100, "method": "tools/call",
                                   "params": {"name": tool, "arguments": {"handle": lost}}}
                        try:
                            await http.post(url, json=request, headers={
                                "Accept": "application/json, text/event-stream",
                                "MCP-Protocol-Version": version})
                        except httpx2.RemoteProtocolError:
                            pass
                        else:
                            raise AssertionError("caller received a reply to the dropped call")
                        assert run.dropped_results == ["paid"]
                        assert len(receipts) == initial_receipts + 2

    lost_receipts = len(receipts) - before_loss
    assert lost_receipts == 1
    billing = billing_wire[initial_requests:]
    assert len(billing) == 2 and receipts[initial_receipts:] == [({"account": account}, ("paid", note))] * 2
    for handle in (approved, lost):
        assert any(handle.encode() in msg and caller.encode() in msg for msg in run.received)
        assert any(handle.encode() in msg for msg in run.forwarded)
    assert all(connector.encode() in msg for msg in run.forwarded)
    assert all(bearer.encode() in msg for msg in billing)
    for messages, forbidden in [
        (run.received, [connector, bearer, account, note, vault_token]),
        (run.forwarded, [caller, "caller-supplied", bearer, account, note, vault_token]),
        (billing, [caller, connector, note, vault_token]),
        (run.responses + returned, [caller, connector, bearer, account, note, vault_token]),
        ([(folder / "log").read_bytes()], [caller, connector, bearer, account, note, vault_token]),
    ]:
        assert messages and all(value.encode() not in message for message in messages for value in forbidden)
    return {"environment": "local-orchestrator-proxy-simulation", "status": "passed",
            "caller_authenticated": True, "caller_token_forwarded": False,
            "connector_asset_resolved": True, "billing_credential_at_proxy": False,
            "approved_result": "paid", "lost_reply_observed": True, "lost_reply_receipts": lost_receipts,
            "replay_after_gateway_restart": "lease_consumed"}


async def exercise(folder):
    token, note = secrets.token_hex(32), secrets.token_hex(24)
    account, bearer = os.environ["TEST_ACCOUNT"], os.environ["TEST_BEARER"]
    env = {**os.environ, "VEIL_CONNECTOR_TOKEN": token, "VEIL_SESSION_TENANT": "demo",
           "VEIL_SESSION_MEMBER": "billing-reader", "VAULT_ADDR": "http://127.0.0.1:8200"}
    args = ["--contract", str(folder / "contract"), "--ledger", str(folder / "ledger")]
    private = [account, bearer, os.environ["VAULT_TOKEN"], note, token]
    wire = []

    async def observe(response):
        wire.extend(value for _, value in response.headers.raw)
        wire.append(await response.aread())

    def issue(tenant):
        return subprocess.check_output([sys.executable, "veil_gateway.py", "issue", *args,
                                        "--tenant", tenant, "--member", "billing-reader", "--ttl", "120"],
                                       text=True).strip()

    url = "http://127.0.0.1:8765/mcp"
    header = "X-Veil-Connector-Token"
    with billing_api(folder / "invoices.db", account, bearer, note) as (port, receipts, billing_wire):
        contract = json.loads(Path("invoice.json").read_text())
        contract["url"] = f"http://127.0.0.1:{port}/v1/invoices/status"
        (folder / "contract").write_text(json.dumps(contract))
        handle, other = issue("demo"), issue("other")
        for restart in (False, True):
            with gateway(args, env, folder / "log"):
                async with httpx2.AsyncClient(headers={header: token}, trust_env=False,
                                              event_hooks={"response": [observe]}) as http:
                    async with discovered_tool(http, url, contract["tool"]) as (client, _):
                        if restart:
                            assert await call(client, contract["tool"], handle) == "lease_consumed"
                            continue
                        # Authentication is required even after an authenticated initialize.
                        for values in ([], ["wrong"], [token, token]):
                            request = http.build_request("POST", url, json={})
                            del request.headers[header]
                            request.headers = httpx2.Headers([*request.headers.multi_items(),
                                                              *((header, v) for v in values)])
                            assert (await http.send(request)).status_code == 403
                        assert await call(client, contract["tool"], other) == "wrong_subject"
                        assert not receipts
                        assert await call(client, contract["tool"], handle) == "paid"
        assert receipts == [({"account": account}, ("paid", note))]
        direct_count = len(receipts)
        proxy_report = await proxy_cases(folder, args, env, issue, contract["tool"], note, receipts, billing_wire)
    transcript = b"".join(wire)
    assert transcript and all(v.encode() not in transcript for v in private)
    assert all(v.encode() not in (folder / "log").read_bytes() for v in private)
    return {"status": "passed", "environment": "local-streamable-http", "uipath_tenant": "unverified",
            "orchestrator_proxy": proxy_report,
            "database": "SQLite", "destination_receipts": direct_count, "result": "paid",
            "replay_after_restart": "lease_consumed", "private_values_in_response_or_logs": False}


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        print(json.dumps(asyncio.run(exercise(Path(directory)))))
