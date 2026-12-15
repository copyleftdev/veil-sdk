"""Compare two pinned provider versions across MCP process restarts and HTTP receipts."""
import asyncio
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from scenarios import Case, exercise


def public_trace(directory):
    messages = []
    for session in ("first", "restart"):
        for channel in ("in", "out"):
            for line in (directory / session / channel).read_text().splitlines():
                message = json.loads(line)
                if channel == "in" and message.get("method") == "tools/call":
                    # The two independent grants have different public random handles.
                    # Canonicalize only this protocol field and require it to be stable on replay.
                    args = message["params"]["arguments"]
                    if session == "first":
                        handle = args["handle"]
                    assert args["handle"] == handle
                    args["handle"] = "<issued-handle>"
                messages.append([session, channel, message])
    return messages


async def main():
    first = None
    rows = []
    for version in (1, 2):
        with TemporaryDirectory() as root:
            directory = Path(root)
            result = await exercise(Case("paired-restart", "paid", 1), directory, version=version)
            transcript = public_trace(directory)
            if first is None:
                first = transcript
            else:
                assert first == transcript, "public MCP messages differed"
            if result["billing_receipts"] != 1 or result["restart_result"] != "lease_consumed":
                raise AssertionError("unexpected receipt or restart result")
            rows.append({"version": version, "messages": len(transcript),
                         "receipts": 1, "restart": "lease_consumed"})
    print(json.dumps({"boundary": "MCP stdio and independent HTTP receiver", "runs": rows}))


if __name__ == "__main__":
    asyncio.run(main())
