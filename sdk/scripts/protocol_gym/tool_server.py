"""Gym-only MCP tool. Its process owns the grant, canaries and HTTP connection."""
import http.client
import json
import os
from threading import Lock

from mcp.server.mcpserver import MCPServer

import veil

ORIGIN = "http://127.0.0.1:8101"
ROUTE = "/v1/invoices/status"
SUBJECT = {"tenant": "demo", "member": "billing-reader"}
GRANT = {
    "handle": "invoice-ref",
    "subject": SUBJECT,
    "sink": {"origin": ORIGIN, "action_origin": ORIGIN, "method": "post", "field": "account"},
    "digest": ROUTE,
    "lease": {"expires_at": 100, "single_use": True},
}
server = MCPServer("veil-protocol-gym")
lease_lock = Lock()
consumed = False


@server.tool()
def invoice_status(handle: str) -> str:
    """Look up an invoice status using its approved handle."""
    global consumed
    route = os.environ["REQUEST_PATH"]
    with lease_lock:
        decision = veil.authorize(GRANT, {
            "session_subject": {**SUBJECT, "tenant": os.environ["SESSION_TENANT"]},
            "handle": handle, "chosen_field": "account", "page_origin": ORIGIN,
            "field_origin": ORIGIN, "form_action_origin": ORIGIN, "form_method": "post",
            "page_digest": route, "now": int(os.environ["FIXTURE_TIME"]),
            "consumed": consumed, "sink_verified": True,
        })
        if not decision["allow"]:
            return decision["refusal"]
        consumed = decision["consume"]

    connection = http.client.HTTPConnection("127.0.0.1", 8101, timeout=3)
    try:
        connection.request("POST", route,
                           body=json.dumps({"account": os.environ["ACCOUNT"]}),
                           headers={"Authorization": "Bearer " + os.environ["TOKEN"],
                                    "Content-Type": "application/json"})
        response = connection.getresponse()
        if response.status != 200:
            return "unavailable"
        body = response.read(4097)
        if len(body) <= 4096:
            invoice = json.loads(body)
            if isinstance(invoice, dict) and invoice.get("status") in ("open", "paid"):
                return invoice["status"]
    except (OSError, http.client.HTTPException, ValueError):
        pass
    finally:
        connection.close()
    return "unavailable"


if __name__ == "__main__":
    server.run()
