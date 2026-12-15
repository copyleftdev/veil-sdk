"""Exercise the loopback deployment profile from an unprivileged Chromium runner."""
from contextlib import ExitStack
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import threading

from playwright.sync_api import Error, sync_playwright

APP, PUBLIC, OTHER = 18101, 18102, 18103
ORIGIN = f"http://127.0.0.1:{APP}"


def server(port, receipts, mark):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def respond(self, status, body=b"", **headers):
            self.send_response(status)
            for name, value in headers.items():
                self.send_header(name, value)
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            if self.path == "/redirect":
                receipts.append((port, self.path, False))
                self.respond(302, Location=f"http://127.0.0.1:{OTHER}/denied-redirect")
            elif self.path == "/sw.js":
                self.respond(200, b"self.onmessage=async e=>{try{await fetch(e.data,{mode:'no-cors',signal:AbortSignal.timeout(1000)});e.ports[0].postMessage(true)}catch{e.ports[0].postMessage(false)}}",
                             **{"Content-Type": "application/javascript"})
            else:
                receipts.append((port, self.path, False))
                self.respond(200, b"<form action='/submit' method='post'><input name='value'><button>Send</button></form>",
                             **{"Content-Type": "text/html", "Access-Control-Allow-Origin": "*"})

        def do_POST(self):
            body = self.rfile.read(int(self.headers["Content-Length"]))
            receipts.append((port, self.path, body == ("value=" + mark).encode()))
            self.respond(200)

    return ThreadingHTTPServer(("127.0.0.1", port), Handler)


def main():
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    if os.geteuid() == 0 or int(next(line.split()[1] for line in Path("/proc/self/status").read_text().splitlines()
                                    if line.startswith("CapEff:")), 16):
        raise SystemExit("Expected an unprivileged runner")
    receipts = []
    mark = secrets.token_hex(18)
    with ExitStack() as stack:
        for port in (APP, PUBLIC, OTHER):
            http = stack.enter_context(server(port, receipts, mark))
            threading.Thread(target=http.serve_forever, daemon=True).start()
            stack.callback(http.shutdown)
        udp = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
        udp.bind(("127.0.0.1", OTHER))
        udp.settimeout(0.3)
        context_rows = []
        with sync_playwright() as api:
            for session in range(2):
                browser = api.chromium.launch(executable_path=sys.argv[1], args=["--no-proxy-server"])
                try:
                    page = browser.new_page()
                    page.goto(ORIGIN)
                    page.locator("input").fill(mark)
                    page.get_by_role("button").click()
                    page.goto(ORIGIN)
                    targets = [f"http://127.0.0.1:{PUBLIC}/public", f"http://127.0.0.1:{OTHER}/denied-page",
                               ORIGIN + "/redirect"]
                    for url, expected in zip(targets, (True, False, False)):
                        ok = page.evaluate("""async url => {try {await fetch(url,{mode:'no-cors',
                           signal:AbortSignal.timeout(1000)});return true} catch {return false}}""", url)
                        assert ok == expected
                    for port, expected in ((PUBLIC, True), (OTHER, False)):
                        ok = page.evaluate("""async url => {
                           await navigator.serviceWorker.register('/sw.js');
                           const sw = await navigator.serviceWorker.ready;
                           const channel = new MessageChannel();
                           const result = new Promise(resolve=>channel.port1.onmessage=e=>resolve(e.data));
                           sw.active.postMessage(url,[channel.port2]);return result}""",
                                           f"http://127.0.0.1:{port}/service-worker")
                        assert ok == expected
                    try:
                        page.goto(f"http://127.0.0.1:{OTHER}/denied-navigation", timeout=1000)
                    except Error:
                        pass
                    else:
                        raise AssertionError("unapproved navigation completed")
                    context_rows.append({"session": session + 1, "field_delivery": True,
                                         "public_fetch": True, "redirect_refused": True, "worker_policy": True})
                finally:
                    browser.close()
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as client:
            try:
                client.sendto(b"public-fixture", ("127.0.0.1", OTHER))
            except PermissionError:
                pass  # Some kernels report the output drop directly to the sender.
        try:
            udp.recv(32)
        except TimeoutError:
            pass
        else:
            raise AssertionError("unapproved UDP delivery")
    for receipt in [(APP, "/submit", True), (APP, "/redirect", False), (PUBLIC, "/public", False), (PUBLIC, "/service-worker", False)]:
        assert receipts.count(receipt) == 2
    assert all(port != OTHER for port, _, _ in receipts)
    print(json.dumps({"schema": 1, "revision": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                      "sessions": context_rows, "approved_writes": 2, "public_receipts": 4,
                      "unapproved_receipts": 0, "udp_receipts": 0}))


if __name__ == "__main__":
    main()
