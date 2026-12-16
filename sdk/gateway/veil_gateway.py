"""VEIL MCP gateway for a contract-bound, single-use HTTP tool."""
import argparse
from contextlib import closing
from hashlib import sha256
import http.client
import ipaddress
import json
import os
from pathlib import Path
import re
import secrets
import sqlite3
import subprocess
import time
from typing import Annotated, Literal
from urllib.parse import urlsplit

from mcp.server.mcpserver import MCPServer
from pydantic import BaseModel, ConfigDict, Field, ValidationError, field_validator

import veil


Name = Annotated[str, Field(pattern=r"^[A-Za-z_][A-Za-z0-9_]{0,63}$")]
# Operator-configured Vault paths are relative to their mount.
VaultPath = Annotated[str, Field(pattern=r"^[A-Za-z0-9_-]+(/[A-Za-z0-9_-]+)*$")]


class Settings(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True, frozen=True)


class VaultRecord(Settings):
    mount: VaultPath
    path: VaultPath
    account_field: Name
    bearer_field: Name
    version: Annotated[int, Field(gt=0)]


class Contract(Settings):
    tool: Name
    identity: Literal["launcher_session"]
    method: Literal["POST"]
    url: str
    vault: VaultRecord
    body_field: Name
    response_field: Name
    allowed_values: Annotated[list[Name], Field(min_length=1)]
    retry: Literal["single_use"]

    @field_validator("url")
    @classmethod
    def fixed_endpoint(cls, value):
        parts = urlsplit(value)
        if (not parts.hostname or parts.username is not None or parts.password is not None
                or any(ch in value for ch in "?#\\") or not value.isascii()
                or any(ord(ch) <= 32 or ord(ch) == 127 for ch in value)
                or not re.fullmatch(r"/[A-Za-z0-9_/-]*", parts.path)):
            raise ValueError("expected a fixed HTTP endpoint")
        # Accessing .port also validates port syntax and range.
        if parts.port == 0:
            raise ValueError("invalid port")
        if parts.scheme != "https":
            if parts.scheme != "http" or not ipaddress.ip_address(parts.hostname).is_loopback:
                raise ValueError("HTTP requires a numeric loopback address")
        return value

    def sink(self):
        parts = urlsplit(self.url)
        origin = f"{parts.scheme}://{parts.netloc}"
        return {"origin": origin, "action_origin": origin, "field": self.body_field,
                "method": self.method.lower()}

    def digest(self):
        canonical = json.dumps(self.model_dump(), sort_keys=True, separators=(",", ":"))
        return sha256(canonical.encode()).hexdigest()


class LeaseClock:
    """Sample persisted epoch deadlines without losing elapsed time during a call."""
    def __init__(self, wall_ns=time.time_ns, monotonic_ns=time.monotonic_ns):
        self.wall_ns = wall_ns
        self.monotonic_ns = monotonic_ns
        self.last_tick = monotonic_ns()
        self.epoch_ns = wall_ns()

    def seconds(self):
        tick = self.monotonic_ns()
        self.epoch_ns = max(self.wall_ns(), self.epoch_ns + tick - self.last_tick)
        self.last_tick = tick
        return self.epoch_ns // 1_000_000_000


def issue(ledger, contract, subject, ttl, *, clock=None):
    if not (0 < ttl <= 2**32) or not all(subject.values()):
        raise ValueError("invalid subject or TTL")
    handle = secrets.token_urlsafe(24)
    grant = {"handle": handle, "subject": subject, "sink": contract.sink(),
             "digest": contract.digest(), "lease": {"single_use": True,
                                                   "expires_at": (clock or LeaseClock()).seconds() + ttl}}
    with closing(sqlite3.connect(ledger)) as db, db:
        db.execute("CREATE TABLE IF NOT EXISTS grants "
                   "(handle TEXT PRIMARY KEY, grant_json TEXT NOT NULL, spent INTEGER NOT NULL)")
        db.execute("INSERT INTO grants VALUES (?, ?, 0)", (handle, json.dumps(grant)))
    return handle


def read_record(record):
    command = ["vault", "kv", "get", "-format=json", f"-mount={record.mount}"]
    command.append(f"-version={record.version}")
    command.extend(["--", record.path])
    reply = subprocess.run(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                           stderr=subprocess.DEVNULL, timeout=5, check=True)
    data = json.loads(reply.stdout)["data"]["data"]
    account, bearer = data[record.account_field], data[record.bearer_field]
    if not isinstance(account, str) or not isinstance(bearer, str) or not bearer:
        raise ValueError("invalid secret record")
    if not re.fullmatch(r"[!-~]+", bearer):
        raise ValueError("invalid bearer credential")
    return account, bearer


def deliver(contract, account, bearer):
    url = urlsplit(contract.url)
    transport = http.client.HTTPSConnection if url.scheme == "https" else http.client.HTTPConnection
    with closing(transport(url.hostname, url.port, timeout=5)) as conn:
        conn.request(contract.method, url.path, json.dumps({contract.body_field: account}),
                     {"Content-Type": "application/json", "Authorization": "Bearer " + bearer})
        response = conn.getresponse()
        if response.status == 200:
            body = response.read(4097)
            if len(body) <= 4096:
                value = json.loads(body)[contract.response_field]
                if value in contract.allowed_values:
                    return value
    return "unavailable"


def invoke(contract, ledger, subject, handle, *, clock=None):
    clock = clock or LeaseClock()
    sink = contract.sink()
    observation = {"handle": handle, "session_subject": subject, "chosen_field": sink["field"],
                   "page_origin": sink["origin"], "field_origin": sink["origin"],
                   "form_method": sink["method"], "form_action_origin": sink["action_origin"],
                   "page_digest": contract.digest(), "sink_verified": True}
    try:
        # One writer checks and spends a grant across all gateway processes sharing this file.
        # Release the DB lock before delivery. A crash after commit cannot cause a resend.
        with closing(sqlite3.connect(ledger.resolve().as_uri() + "?mode=rw", uri=True,
                                     timeout=8)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            row = db.execute("SELECT grant_json, spent FROM grants WHERE handle=?", (handle,)).fetchone()
            if row is None:
                return "unknown_handle"
            grant = json.loads(row[0])
            observation["consumed"] = bool(row[1])

            def authorize():
                return veil.authorize(grant, {**observation, "now": clock.seconds()})

            decision = authorize()
            if not decision["allow"]:
                return decision["refusal"]
            account, bearer = read_record(contract.vault)
            decision = authorize()
            if not decision["allow"]:
                return decision["refusal"]
            db.execute("UPDATE grants SET spent=1 WHERE handle=?", (handle,))
        return deliver(contract, account, bearer)
    except (sqlite3.Error, subprocess.SubprocessError, OSError, http.client.HTTPException,
            ValueError, TypeError, KeyError, RecursionError, veil.VeilError):
        return "unavailable"


def serve_http(server, connector_token, port):
    import uvicorn
    from starlette.responses import Response

    app = server.streamable_http_app(host="127.0.0.1", stateless_http=True, json_response=True,
                                     max_request_body_size=65536)

    async def authenticated(scope, receive, send):
        if scope["type"] == "http":
            tokens = [value for name, value in scope["headers"] if name == b"x-veil-connector-token"]
            if len(tokens) != 1 or not secrets.compare_digest(tokens[0], connector_token):
                await Response(status_code=403)(scope, receive, send)
                return
        await app(scope, receive, send)

    uvicorn.run(authenticated, host="127.0.0.1", port=port, access_log=False, proxy_headers=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for command in ("issue", "serve", "serve-http"):
        sub = commands.add_parser(command)
        sub.add_argument("--contract", required=True, type=Path)
        sub.add_argument("--ledger", required=True, type=Path)
        if command == "serve-http":
            sub.add_argument("--port", type=int, default=8765)
        if command == "issue":
            sub.add_argument("--tenant", required=True)
            sub.add_argument("--member", required=True)
            sub.add_argument("--ttl", required=True, type=int, help="grant lifetime in seconds")
    args = parser.parse_args()
    # The ledger should reside in a directory controlled by the host.
    os.umask(0o077)
    try:
        contract = Contract.model_validate_json(args.contract.read_bytes())
        if args.command == "issue":
            print(issue(args.ledger, contract, {"tenant": args.tenant, "member": args.member}, args.ttl))
            return
        if args.command == "serve-http":
            connector_token = os.environ.pop("VEIL_CONNECTOR_TOKEN")
            if not re.fullmatch(r"[a-f0-9]{64}", connector_token) or not 1 <= args.port <= 65535:
                raise ValueError("invalid HTTP listener configuration")
        subject = {"tenant": os.environ["VEIL_SESSION_TENANT"], "member": os.environ["VEIL_SESSION_MEMBER"]}
        if not all(subject.values()) or not args.ledger.is_file():
            raise ValueError("missing session identity or ledger")
    except (ValidationError, ValueError, KeyError, OSError, sqlite3.Error):
        parser.exit(2, "Invalid contract, ledger, or trusted session settings.\n")

    server = MCPServer("veil-gateway")

    @server.tool(name=contract.tool)
    def execute(handle: str) -> str:
        """Run the approved operation using its single-use handle."""
        return invoke(contract, args.ledger, subject, handle)

    if args.command == "serve-http":
        serve_http(server, connector_token.encode("ascii"), args.port)
    else:
        server.run()


if __name__ == "__main__":
    main()
