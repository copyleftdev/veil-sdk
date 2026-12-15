"""Stop only a disposable gateway child at named handoffs and observe restart effects."""
import asyncio
from contextlib import closing
from dataclasses import dataclass
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

import lease_schedules
import veil_gateway
from scenarios import Case, call, fixture, session


STOPPED = 73
SUBJECT = {"tenant": "demo", "member": "billing-reader"}


@dataclass(frozen=True)
class Boundary:
    name: str
    spent: int
    deliveries: int
    retry_result: str


BOUNDARIES = (
    Boundary("ordinary-return", 1, 1, "lease_consumed"),
    Boundary("after-provider-read", 0, 0, "paid"),
    Boundary("after-commit-before-send", 1, 0, "lease_consumed"),
    Boundary("after-http-return", 1, 1, "lease_consumed"),
)


def interrupted_call(directory, name):
    # Only this test child replaces the call boundary. SQLite, Vault, grant
    # authorization and (when reached) the HTTP implementation remain real.
    contract = veil_gateway.Contract.model_validate_json((directory / "contract").read_bytes())
    if name not in {"after-provider-read", "after-commit-before-send", "after-http-return"}:
        raise ValueError("unknown review boundary")
    hook = "read_record" if name == "after-provider-read" else "deliver"
    original = getattr(veil_gateway, hook)

    def stop(*args):
        if name == "after-provider-read":
            original(*args)
        elif name == "after-http-return":
            assert original(*args) == "paid"
        os._exit(STOPPED)

    with patch.object(veil_gateway, hook, stop):
        veil_gateway.invoke(contract, directory / "ledger", SUBJECT, sys.stdin.read())
    raise RuntimeError("gateway returned without reaching the selected boundary")


def spent_flag(ledger, handle):
    with closing(sqlite3.connect(ledger.as_uri() + "?mode=ro", uri=True)) as db:
        return db.execute("SELECT spent FROM grants WHERE handle = ?", (handle,)).fetchone()[0]


async def observe(boundary, directory):
    config, ledger = directory / "contract", directory / "ledger"
    config.write_bytes(Path("invoice.json").read_bytes())
    tool = json.loads(config.read_text())["tool"]
    case = Case(boundary.name, "paid", 1)
    fixture(8100, {"account": os.environ["TEST_ACCOUNT"], "token": os.environ["TEST_BEARER"],
                   "mode": "normal", "path": "/v1/invoices/status", "field": "account",
                   "response_field": "status", "public_value": "paid"})
    handle = subprocess.check_output([sys.executable, "veil_gateway.py", "issue", "--contract", config,
                                      "--ledger", ledger, "--tenant", SUBJECT["tenant"], "--member",
                                      SUBJECT["member"], "--ttl", "300"], text=True).strip()
    reads = directory / "reads"
    reads.touch()
    wrapper = directory / "vault"
    wrapper.write_text('#!/bin/sh\necho read >> "$READS"\nexec /usr/local/bin/vault "$@"\n')
    wrapper.chmod(0o700)
    if boundary.name == "ordinary-return":
        async with session(directory, case, "first") as client:
            assert await call(client, tool, handle) == "paid"
    else:
        child = subprocess.run([sys.executable, __file__, directory, boundary.name], input=handle, text=True,
                               capture_output=True, timeout=30, env={**os.environ, "READS": str(reads),
                               "PATH": f'{directory}:{os.environ["PATH"]}', "VAULT_ADDR": "http://127.0.0.1:8200"})
        assert child.returncode == STOPPED, "child did not stop at the specified boundary"
        assert not child.stdout and not child.stderr, "unexpected child output"
    spent = spent_flag(ledger, handle)
    before = fixture(8100)["receipts"]
    first_reads = len(reads.read_text().splitlines())
    assert spent == boundary.spent and before == [True] * boundary.deliveries and first_reads == 1
    async with session(directory, case, "restart") as client:
        retry = await call(client, tool, handle)
    assert retry == boundary.retry_result
    after = fixture(8100)["receipts"]
    total_reads = len(reads.read_text().splitlines())
    assert after == before + ([True] if retry == "paid" else [])
    assert total_reads == first_reads + int(retry == "paid") and spent_flag(ledger, handle) == 1
    return {"boundary": boundary.name, "spent_before_restart": bool(spent), "receipts_before_restart": len(before),
            "reads_before_restart": first_reads, "restart_result": retry, "total_receipts": len(after),
            "total_reads": total_reads}


async def main():
    rows = []
    for boundary in BOUNDARIES:
        with TemporaryDirectory() as directory:
            try:
                rows.append(await observe(boundary, Path(directory)))
            except Exception as error:
                raise SystemExit(f"Gateway review failed at {boundary.name} ({type(error).__name__})") from None
    contract = veil_gateway.Contract.model_validate_json(Path("invoice.json").read_bytes())
    with patch.dict(os.environ, {"VAULT_ADDR": "http://127.0.0.1:8200"}):
        clocks = lease_schedules.run(contract, SUBJECT, spent_flag)
    print(json.dumps({"boundaries": rows, "lease_schedules": clocks}))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run the review harness with assertions enabled.")
    if len(sys.argv) == 3:
        interrupted_call(Path(sys.argv[1]), sys.argv[2])
    else:
        asyncio.run(main())
