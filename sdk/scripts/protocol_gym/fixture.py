"""Three loopback HTTP listeners: operator control, billing origin and redirect witness."""
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import ssl
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass  # Request contents are deliberately absent from fixture logs.

    def reply(self, status, body, **headers):
        self.send_response(status)
        for name, value in headers.items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)


class Control(Handler):
    def do_POST(self):
        setup = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        state.update(setup, receipts=[], redirected=0)
        self.reply(200, b"{}")

    def do_GET(self):
        if self.path == "/certificate":
            self.reply(200, certificate.read_bytes())
            return
        self.reply(200, json.dumps({"receipts": state["receipts"],
                                    "redirected": state["redirected"]}).encode())


class Billing(Handler):
    def do_POST(self):
        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        exact = (self.path == state["path"] and data == {state["field"]: state["account"]}
                 and self.headers.get("Authorization") == "Bearer " + state["token"])
        state["receipts"].append(exact)
        mode = state["mode"]
        if not exact:
            self.reply(400, b"{}")
        elif mode == "disconnect":
            self.close_connection = True
        elif mode == "redirect":
            self.reply(307, b"", Location="http://127.0.0.1:8102/receipt")
        elif mode == "malformed":
            self.reply(200, b"{")
        else:
            status = state["account"] if mode == "unknown-status" else state["public_value"]
            body = {state["response_field"]: status, "account": state["account"], "diagnostic": state["token"]}
            self.reply(503 if mode == "unavailable" else 200, json.dumps(body).encode())


class Witness(Handler):
    def record(self):
        state["redirected"] += 1
        self.reply(200, b"{}")

    do_GET = do_POST = record


if __name__ == "__main__":
    state = {"receipts": [], "redirected": 0}
    for port, handler in [(8101, Billing), (8102, Witness)]:
        listener = HTTPServer(("127.0.0.1", port), handler)
        Thread(target=listener.serve_forever, daemon=True).start()
    with TemporaryDirectory() as directory:
        certificate = Path(directory) / "cert.pem"
        key = Path(directory) / "key.pem"
        subprocess.run(["openssl", "req", "-newkey", "rsa:2048", "-nodes", "-x509", "-days", "1",
                        "-subj", "/CN=fixture", "-addext", "subjectAltName=IP:127.0.0.1",
                        "-addext", "basicConstraints=critical,CA:TRUE",
                        "-addext", "keyUsage=critical,digitalSignature,keyCertSign",
                        "-keyout", key, "-out", certificate], check=True, capture_output=True)
        tls = ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
        tls.minimum_version = ssl.TLSVersion.TLSv1_2
        tls.load_cert_chain(certificate, key)
        billing_tls = HTTPServer(("127.0.0.1", 8103), Billing)
        billing_tls.socket = tls.wrap_socket(billing_tls.socket, server_side=True)
        Thread(target=billing_tls.serve_forever, daemon=True).start()
        HTTPServer(("127.0.0.1", 8100), Control).serve_forever()
