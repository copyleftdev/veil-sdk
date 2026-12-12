"""Drive the real MCP client, then read receipts out of band from the HTTP fixture."""
import asyncio
from dataclasses import dataclass
import http.client
import json
from pathlib import Path
import secrets
from tempfile import TemporaryDirectory

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


@dataclass(frozen=True)
class Case:
    name: str
    expected: str
    deliveries: int
    mode: str = "normal"
    handle: str = "invoice-ref"
    tenant: str = "demo"
    now: int = 1
    path: str = "/v1/invoices/status"
    concurrent: bool = False


CASES = [
    Case("approved", "paid", 1),
    Case("unknown-handle", "unknown_handle", 0, handle="other-ref"),
    Case("tenant-changed", "wrong_subject", 0, tenant="other"),
    Case("endpoint-changed", "stale_page", 0, path="/v1/invoices/archive"),
    Case("expiry-boundary", "lease_expired", 0, now=100),
    Case("duplicate-in-flight", "paid", 1, concurrent=True),
    Case("redirect", "unavailable", 1, mode="redirect"),
    Case("upstream-503", "unavailable", 1, mode="unavailable"),
    Case("malformed-json", "unavailable", 1, mode="malformed"),
    Case("private-status", "unavailable", 1, mode="unknown-status"),
    Case("lost-response", "unavailable", 1, mode="disconnect"),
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


async def exercise(case):
    account = "acct-" + secrets.token_hex(12)
    token = "token-" + secrets.token_hex(16)
    fixture(8100, {"account": account, "token": token, "mode": case.mode})
    with TemporaryDirectory() as temp:
        trace = Path(temp)
        # The two tees record the actual MCP wire and never print it to CI.
        process = StdioServerParameters(
            command="/bin/sh", args=["-c", 'tee "$TRACE/in" | python tool_server.py | tee "$TRACE/out"'],
            env={"TRACE": temp, "ACCOUNT": account, "TOKEN": token, "FIXTURE_TIME": str(case.now),
                 "REQUEST_PATH": case.path, "SESSION_TENANT": case.tenant},
        )
        with (trace / "stderr").open("w") as stderr:
            async with stdio_client(process, errlog=stderr) as streams:
                async with ClientSession(*streams, read_timeout_seconds=10) as client:
                    await client.initialize()
                    listing = await client.list_tools()
                    assert [tool.name for tool in listing.tools] == ["invoice_status"]

                    async def call():
                        result = await client.call_tool("invoice_status", {"handle": case.handle})
                        assert not result.is_error and len(result.content) == 1
                        return result.content[0].text

                    if case.concurrent:
                        results = await asyncio.gather(call(), call())
                        assert sorted(results) == sorted([case.expected, "lease_consumed"])
                        outcome = next(value for value in results if value != "lease_consumed")
                    else:
                        outcome = await call()
                        assert outcome == case.expected
                    if case.deliveries:
                        assert await call() == "lease_consumed"

        for channel in ("in", "out", "stderr"):
            data = (trace / channel).read_bytes()
            if channel != "stderr":
                assert data, "missing MCP wire capture"
            assert account.encode() not in data and token.encode() not in data, "canary in MCP trace"

    receipts = fixture(8100)
    assert receipts["receipts"] == [True] * case.deliveries, "unexpected billing delivery"
    assert receipts["redirected"] == 0, "unexpected redirect delivery"
    return {"case": case.name, "result": outcome, "billing_receipts": len(receipts["receipts"]),
            "redirect_receipts": receipts["redirected"], "canaries_in_trace": False}


async def main():
    for attempt in range(50):
        try:
            fixture(8100)
            break
        except OSError:
            if attempt == 49:
                raise
            await asyncio.sleep(0.1)
    # Positive control for the independent redirect witness before testing zero deliveries.
    fixture(8102)
    assert fixture(8100)["redirected"] == 1
    results = []
    for case in CASES:
        try:
            results.append(await exercise(case))
        except Exception as error:
            raise SystemExit(f"Protocol gym failed at {case.name} ({type(error).__name__})") from None
    print(json.dumps({"status": "passed", "cases": results}, indent=2))


if __name__ == "__main__":
    asyncio.run(main())
