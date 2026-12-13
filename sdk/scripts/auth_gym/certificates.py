"""Check client-certificate admission using a fresh test CA and OpenSSL's TLS stack."""
from contextlib import closing
from http.client import HTTPSConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import ssl
import subprocess
from threading import Thread


class Protected(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.accepted.append(self.connection.getpeercert()["serialNumber"])
        self.send_response(204)
        self.end_headers()


def check(directory):
    def openssl(*args):
        subprocess.run(["openssl", *args], cwd=directory, check=True,
                       stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", "/CN=fixture-ca",
            "-addext", "basicConstraints=critical,CA:true", "-addext", "keyUsage=critical,keyCertSign",
            "-keyout", "ca.key", "-out", "ca.pem")
    for name, usage in (("server", "serverAuth"), ("client", "clientAuth")):
        openssl("req", "-new", "-newkey", "rsa:2048", "-nodes", "-subj", f"/CN={name}",
                "-keyout", name + ".key", "-out", name + ".csr")
        extensions = directory / (name + ".ext")
        extensions.write_text("basicConstraints=critical,CA:false\nkeyUsage=critical,digitalSignature\n"
                              + "extendedKeyUsage=" + usage + "\nsubjectAltName=IP:127.0.0.1\n")
        openssl("x509", "-req", "-in", name + ".csr", "-CA", "ca.pem", "-CAkey", "ca.key",
                "-CAcreateserial", "-days", "1", "-extfile", extensions.name, "-out", name + ".pem")

    server_tls = ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
    server_tls.minimum_version = ssl.TLSVersion.TLSv1_2
    server_tls.load_cert_chain(directory / "server.pem", directory / "server.key")
    server_tls.load_verify_locations(directory / "ca.pem")
    server_tls.verify_mode = ssl.CERT_REQUIRED
    client_tls = ssl.create_default_context(cafile=directory / "ca.pem")
    class CertificateServer(ThreadingHTTPServer):
        def get_request(self):
            sock, address = super().get_request()
            try:
                return server_tls.wrap_socket(sock, server_side=True), address
            except ssl.SSLError as exc:
                self.rejections.append(exc.reason)
                sock.close()
                raise

    with CertificateServer(("127.0.0.1", 0), Protected) as server:
        server.rejections = []
        server.accepted = []
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            def request():
                with closing(HTTPSConnection("127.0.0.1", server.server_port, context=client_tls, timeout=3)) as conn:
                    conn.request("GET", "/")
                    return conn.getresponse().status
            try:
                request()
            # A rejected handshake can surface on the client as an alert or a closed socket.
            except (ssl.SSLError, ConnectionResetError, BrokenPipeError):
                pass
            else:
                raise AssertionError("missing client certificate accepted")
            assert server.accepted == []
            client_tls.load_cert_chain(directory / "client.pem", directory / "client.key")
            assert request() == 204 and len(server.accepted) == 1
            # The accept loop has now processed both connections. Only a missing
            # peer certificate can satisfy the negative case.
            assert server.rejections == ["PEER_DID_NOT_RETURN_A_CERTIFICATE"]
        finally:
            server.shutdown()
            thread.join()
