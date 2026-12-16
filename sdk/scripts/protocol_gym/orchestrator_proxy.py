"""Loopback fixture for UiPath's documented Remote MCP forwarding contract."""
from contextlib import closing, contextmanager
from dataclasses import dataclass, field
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from threading import Thread


ASSET = "VeilConnectorToken"
CONFIGURED_HEADERS = {"X-Veil-Connector-Token": "%ASSETS/VeilConnectorToken%"}
MCP_HEADERS = ("Accept", "Content-Type", "MCP-Protocol-Version", "MCP-Session-Id", "Last-Event-ID")


@dataclass
class ProxyRun:
    # Request and response bytes stay in disposable fixture memory.
    received: list[bytes] = field(default_factory=list)
    forwarded: list[bytes] = field(default_factory=list)
    responses: list[bytes] = field(default_factory=list)
    drop_handle: str | None = None
    dropped_results: list[str] = field(default_factory=list)


@contextmanager
def orchestrator_proxy(caller_token, assets, run):
    """One configured endpoint, one caller and a local dictionary of synthetic assets."""
    class ObservedConnection(http.client.HTTPConnection):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, **kwargs)
            self.sent = []

        def send(self, data):
            self.sent.append(data)
            super().send(data)

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def forward(self):
            body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            run.received.append(self.headers.as_bytes() + body)
            if self.path != "/mcp":
                self.send_error(404)
                return
            if self.headers.get_all("Authorization") != ["Bearer " + caller_token]:
                self.send_error(401)
                return
            headers = {k: self.headers[k] for k in MCP_HEADERS if k in self.headers}
            for name, ref in CONFIGURED_HEADERS.items():
                value = assets.get(ref.removeprefix("%ASSETS/").removesuffix("%"))
                if not value:
                    self.send_error(503)
                    return
                headers[name] = value
            with closing(ObservedConnection("127.0.0.1", 8765, timeout=8)) as upstream:
                upstream.request(self.command, "/mcp", body=body, headers=headers)
                run.forwarded.append(b"".join(upstream.sent))
                response = upstream.getresponse()
                payload = response.read()
                run.responses.append(response.headers.as_bytes() + payload)
                if run.drop_handle is not None and body:
                    message = json.loads(body)
                    params = message.get("params", {})
                    if (message.get("method") == "tools/call"
                            and params.get("arguments", {}).get("handle") == run.drop_handle):
                        run.drop_handle = None
                        if response.status == 200:
                            run.dropped_results.extend(
                                item["text"] for item in json.loads(payload)["result"]["content"]
                                if item.get("type") == "text")
                        self.close_connection = True
                        return
                self.send_response(response.status)
                for name in ("Content-Type", "MCP-Session-Id", "MCP-Protocol-Version"):
                    if name in response.headers:
                        self.send_header(name, response.headers[name])
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

        do_GET = do_POST = do_DELETE = forward

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}/mcp"
        finally:
            server.shutdown()
            thread.join()
