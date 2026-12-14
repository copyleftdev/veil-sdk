"""Disposable simulator for the Connect item-read endpoint. Configuration is host-mounted."""
import hmac
import json
import os
import ssl
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/heartbeat":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b".")
            return
        config = json.loads(Path("/cases/current.json").read_text())
        status = config["status"]
        path = f'/v1/vaults/{config["vault"]}/items/{config["item"]}'
        if self.path != path:
            status = 404
        elif not hmac.compare_digest(self.headers.get("Authorization", ""), "Bearer " + os.environ["FIXTURE_TOKEN"]):
            status = 401
        with Path("/cases/reads").open("a") as log:
            print(status, file=log)
        time.sleep(config.get("delay", 0))
        body = config["body"] if status == 200 else {"status": status, "message": "fixture error"}
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(("0.0.0.0", 8080), Handler)
tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
tls.minimum_version = ssl.TLSVersion.TLSv1_2
tls.load_cert_chain("/cases/connect.pem", "/cases/connect.key")
server.socket = tls.wrap_socket(server.socket, server_side=True)
server.serve_forever()
