"""Exercise the Remote MCP wire contract with a real vault and a SQLite-backed billing API."""
import asyncio
from contextlib import closing, contextmanager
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

from scenarios import call


@contextmanager
def billing_api(database, account, bearer, note):
    with closing(sqlite3.connect(database)) as db, db:
        db.execute("CREATE TABLE invoice (tenant, account, status, note, PRIMARY KEY(tenant, account))")
        db.executemany("INSERT INTO invoice VALUES (?, ?, ?, ?)",
                       [("other", account, "open", note), ("demo", account, "paid", note)])
    receipts = []

    class Billing(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_POST(self):
            if self.path != "/v1/invoices/status" or self.headers.get("Authorization") != "Bearer " + bearer:
                self.send_error(403)
                return
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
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
            yield http.server_port, receipts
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
    with billing_api(folder / "invoices.db", account, bearer, note) as (port, receipts):
        contract = json.loads(Path("invoice.json").read_text())
        contract["url"] = f"http://127.0.0.1:{port}/v1/invoices/status"
        (folder / "contract").write_text(json.dumps(contract))
        handle, other = issue("demo"), issue("other")
        for restart in (False, True):
            with gateway(args, env, folder / "log"):
                async with httpx2.AsyncClient(headers={header: token}, trust_env=False,
                                              event_hooks={"response": [observe]}) as http:
                    async with streamable_http_client(url, http_client=http) as streams:
                        async with ClientSession(*streams, read_timeout_seconds=15) as client:
                            await client.initialize()
                            listing = await client.list_tools()
                            assert [t.name for t in listing.tools] == [contract["tool"]]
                            assert set(listing.tools[0].input_schema["properties"]) == {"handle"}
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
    transcript = b"".join(wire)
    assert transcript and all(v.encode() not in transcript for v in private)
    assert all(v.encode() not in (folder / "log").read_bytes() for v in private)
    return {"status": "passed", "environment": "local-streamable-http", "uipath_tenant": "unverified",
            "database": "SQLite", "destination_receipts": len(receipts), "result": "paid",
            "replay_after_restart": "lease_consumed", "private_values_in_response_or_logs": False}


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        print(json.dumps(asyncio.run(exercise(Path(directory)))))
