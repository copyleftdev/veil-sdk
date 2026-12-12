# /// script
# requires-python = ">=3.13,<3.15"
# dependencies = ["testcontainers==4.13.3", "requests==2.34.2", "defusedxml==0.7.1", "PyJWT[crypto]==2.15.1", "pyotp==2.12.5", "webauthn==3.0.1", "python3-saml==1.16.0", "playwright==1.65.3", "mcp==2.3.0", "pydantic==2.14.4"]
# ///
"""Exercise real identity lifecycles on loopback with disposable credentials and services."""
import asyncio
import base64
import hmac
from contextlib import ExitStack, contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
from threading import Thread
import time
import traceback
from urllib.parse import parse_qs, urlsplit

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client
from playwright.sync_api import sync_playwright
from requests import RequestException
from testcontainers.core.container import DockerContainer

from auth_gym.certificates import check as check_mtls
from auth_gym.identity import Issuer, fixture_user, realm
from auth_gym.passkey import check as check_passkey


SDK = Path(__file__).resolve().parents[1]
KEYCLOAK = "quay.io/keycloak/keycloak:26.8.2@sha256:b12c63c23040beff917078db3d32acfefae21383dc96362cd4b47dd7a9e3ec43"
VAULT = "hashicorp/vault:2.2.2@sha256:dfa48c2fa2b0099ccb47681ec5c4804bf5aec9d6879ecfee07ad4b92a5427ad6"


class Resource(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, code, body=b"ok"):
        if self.path == "/billing":
            self.server.receipts.append(code)
        self.send_response(code)
        self.send_header("Content-Type", "text/html" if body == b"ok" else "application/json")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path == "/legacy/basic":
            expected = "Basic " + base64.b64encode(("reader:" + self.server.basic_password).encode()).decode()
            if not hmac.compare_digest(self.headers.get("Authorization", ""), expected):
                self.send_response(401)
                self.send_header("WWW-Authenticate", 'Basic realm="fixture"')
                self.end_headers()
                return
        if self.path == "/legacy/key" and not hmac.compare_digest(
                self.headers.get("X-API-Key", ""), self.server.api_key):
            self.reply(401)
            return
        self.reply(200)

    def do_POST(self):
        data = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path == "/saml/acs":
            params = parse_qs(data.decode())
            self.server.saml.append({k: v[0] for k, v in params.items()})
            self.reply(200)
        elif self.path == "/billing":
            bearer = self.headers.get("Authorization", "").removeprefix("Bearer ")
            try:
                allowed = self.server.issuer.active(bearer) and json.loads(data) == {"account": self.server.account}
            except RequestException:
                self.reply(503, b'{}')
                return
            self.reply(200 if allowed else 401, b'{"status":"paid"}' if allowed else b"{}")
        else:
            self.reply(404)


@contextmanager
def resource():
    with ThreadingHTTPServer(("127.0.0.1", 0), Resource) as server:
        server.receipts = []
        server.saml = []
        server.basic_password = secrets.token_hex(24)
        server.api_key = secrets.token_hex(24)
        server.account = "acct-" + secrets.token_hex(20)
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


def start_vault(stack, directory, account, access_token):
    root = secrets.token_urlsafe(32)
    vault = stack.enter_context(DockerContainer(VAULT).with_kwargs(network_mode="none")
                                .with_env("VAULT_DEV_ROOT_TOKEN_ID", root)
                                .with_env("SKIP_SETCAP", "true").with_command(["server", "-dev"]))
    wrapper = directory / "vault"
    wrapper.write_text('#!/bin/sh\nexec docker exec -i -e VAULT_ADDR=http://127.0.0.1:8200 -e VAULT_TOKEN '
                       + vault.get_wrapped_container().id + ' vault "$@"\n')
    wrapper.chmod(0o700)
    env = {**os.environ, "VAULT_TOKEN": root}

    def run(*args, data=None):
        return subprocess.run([wrapper, *args], input=data, env=env, text=True,
                              capture_output=True, timeout=10)

    for _ in range(60):
        if run("status").returncode == 0:
            break
        time.sleep(0.25)
    else:
        raise RuntimeError("Vault readiness")
    run("kv", "put", "-mount=secret", "billing/demo", "-",
        data=json.dumps({"account": account, "token": access_token})).check_returncode()
    run("policy", "write", "read-invoice", "-",
        data='path "secret/data/billing/demo" { capabilities = ["read"] }').check_returncode()
    token = run("token", "create", "-policy=read-invoice", "-field=token", "-ttl=5m")
    token.check_returncode()
    return token.stdout.strip()


def core_path():
    # Build from this checkout so the conformance run exercises the same source as CI.
    result = subprocess.run(["cargo", "build", "--locked", "--release", "-p", "veil-ffi",
                             "--message-format=json"], cwd=SDK, check=True,
                            text=True, stdout=subprocess.PIPE)
    for line in result.stdout.splitlines():
        for filename in json.loads(line).get("filenames", []):
            if filename.endswith("libveil_ffi.so"):
                return filename
    raise RuntimeError("Linux VEIL core unavailable")


def write_fixture_contract(directory, port):
    contract = json.loads((SDK / "gateway/invoice.json").read_text())
    contract["url"] = f"http://127.0.0.1:{port}/billing"
    config = directory / "invoice.json"
    config.write_text(json.dumps(contract))
    return config, contract["tool"]


async def gateway_call(directory, config, tool, vault_token, lib, stage, canaries):
    args = ["--contract", str(config), "--ledger", str(directory / "ledger")]
    program = str(SDK / "gateway/veil_gateway.py")
    env = {"PYTHONPATH": str(SDK / "bindings/python"), "VEIL_FFI_LIB": lib,
           "VEIL_SESSION_TENANT": "demo", "VEIL_SESSION_MEMBER": "reader",
           "VAULT_TOKEN": vault_token, "PATH": f'{directory}:{os.environ["PATH"]}'}
    handle = subprocess.check_output([sys.executable, program, "issue", *args,
                                      "--tenant", "demo", "--member", "reader", "--ttl", "120"],
                                     env={**os.environ, **env}, text=True).strip()
    params = StdioServerParameters(command=sys.executable, args=[program, "serve", *args], env=env)
    errors = directory / f"{stage}.stderr"
    with errors.open("w") as stderr:
        async with stdio_client(params, errlog=stderr) as streams, ClientSession(*streams, read_timeout_seconds=15) as client:
            await client.initialize()
            result = await client.call_tool(tool, {"handle": handle})
            assert not result.is_error and len(result.content) == 1
    visible = result.model_dump_json() + errors.read_text()
    assert all(secret not in visible for secret in canaries)
    return result.content[0].text


def main():
    if not __debug__:
        raise SystemExit("Run the gym with Python assertions enabled.")
    report = []
    stage = "setup"
    try:
        with ExitStack() as stack:
            directory = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="veil-auth-")))
            lib = core_path()
            service = stack.enter_context(resource())
            app = f"http://localhost:{service.server_port}"
            password, seed = secrets.token_hex(24), secrets.token_hex(24)
            rotation_password, rotation_seed = secrets.token_hex(24), secrets.token_hex(24)
            users = [fixture_user("demo-reader", password, seed),
                     fixture_user("rotation-reader", rotation_password, rotation_seed)]
            credentials = {name: secrets.token_hex(24) for name in ("veil-client", "short-lived", "veil-billing", "veil-device")}
            config, tool = write_fixture_contract(directory, service.server_port)
            stage = "keycloak-discovery"
            # Import atomically into private tmpfs. Only the public tool contract lives on the host.
            import_dir = "/opt/keycloak/data/import"
            keycloak = stack.enter_context(DockerContainer(KEYCLOAK)
                        .with_kwargs(tmpfs={import_dir: "rw,noexec,nosuid,nodev,uid=1000,mode=0700"},
                                     entrypoint="/bin/bash")
                        .with_bind_ports(8080, ("127.0.0.1", None))
                        .with_command(["-c", 'until [ -s /opt/keycloak/data/import/realm.json ]; do sleep 0.1; done; '
                                       'exec /opt/keycloak/bin/kc.sh start-dev --db=dev-mem --import-realm']))
            subprocess.run(["docker", "exec", "-i", keycloak.get_wrapped_container().id, "/bin/bash", "-c",
                            f"umask 077 && cd {import_dir} && cat > realm.tmp && mv realm.tmp realm.json"],
                           input=json.dumps(realm(app, users, credentials)), text=True,
                           capture_output=True, check=True, timeout=10)
            issuer = Issuer(f"http://127.0.0.1:{keycloak.get_exposed_port(8080)}/realms/veil-gym", credentials)
            stack.callback(issuer.http.close)
            service.issuer = issuer
            stage = "http-basic-challenge"
            basic = app + "/legacy/basic"
            challenge = issuer.http.get(basic, timeout=3)
            assert challenge.status_code == 401 and challenge.headers["WWW-Authenticate"].startswith("Basic ")
            assert issuer.http.get(basic, auth=("reader", service.basic_password), timeout=3).status_code == 200
            report.append({"case": stage, "http_status": [401, 200]})
            stage = "api-key-rotation"
            def key_status(key):
                return issuer.http.get(app + "/legacy/key", headers={"X-API-Key": key}, timeout=3).status_code
            old = service.api_key
            assert key_status(old) == 200
            service.api_key = secrets.token_hex(24)
            assert key_status(old) == 401 and key_status(service.api_key) == 200
            report.append({"case": stage, "http_status": [200, 401, 200]})
            stage = "mutual-tls-client-certificate"
            check_mtls(directory)
            report.append({"case": stage, "accepted_requests_without_and_with_certificate": [0, 1]})
            stage = "browser-password-totp-pkce"
            with sync_playwright() as pw:
                browser = pw.chromium.launch(executable_path=os.environ.get("VEIL_CHROME") or pw.chromium.executable_path,
                                             args=["--disable-background-networking"])
                browser_version = browser.version
                page = browser.new_page()
                page.set_default_timeout(10000)
                # The browser may visit only the two ephemeral origins provisioned for this run.
                allowed_origins = {urlsplit(app).netloc, urlsplit(issuer.url).netloc}
                page.context.route("**/*", lambda route: route.continue_() if
                                   urlsplit(route.request.url).netloc in allowed_origins else route.abort())
                issued, subject = issuer.login(page, app + "/callback", password, seed)
                report.append({"case": stage, "oidc_signature_issuer_audience_nonce": "verified",
                               "other_audience": "refused", "expired_otp": "error displayed"})
                stage = "browser-session-continuity"
                _, same_subject = issuer.login(page, app + "/callback", None, None)
                assert same_subject == subject
                report.append({"case": stage, "prompt_none": "same subject"})
                stage = "saml-signed-sso"
                issuer.saml_login(page, app, service.saml)
                report.append({"case": stage, "signed_response_and_assertion": "verified",
                               "different_request_id": "refused"})
                stage = "device-authorization"
                accepted = issuer.device_approval(page, approve=True)
                report.append({"case": stage, "before_approval": "authorization_pending", "after_approval": accepted})
                stage = "device-consent-denied"
                refused = issuer.device_approval(page, approve=False)
                report.append({"case": stage, "token_endpoint": refused, "access_token_issued": False})
                stage = "passkey-user-verification"
                check_passkey(page, app)
                report.append({"case": stage, "registration_and_assertion": "verified with virtual CTAP2", "cancelled_request": "AbortError"})
                stage = "browser-session-cleared"
                page.context.clear_cookies()
                issuer.require_login(page, app + "/callback")
                report.append({"case": stage, "prompt_none": "login_required"})
                stage = "refresh-rotation"
                rotation, rotation_subject = issuer.login(page, app + "/callback", rotation_password, rotation_seed,
                                                        username="rotation-reader")
                assert rotation_subject != subject
                original = {"grant_type": "refresh_token", "refresh_token": rotation["refresh_token"]}
                rotated = issuer.post("token_endpoint", original)
                rotated.raise_for_status()
                replacement = rotated.json()
                assert replacement["refresh_token"] != rotation["refresh_token"] and issuer.active(replacement["access_token"])
                spent = issuer.post("token_endpoint", original)
                assert spent.status_code == 400 and spent.json()["error"] == "invalid_grant"
                report.append({"case": stage, "new_refresh_token": True, "spent_token": spent.json()["error"]})
                browser.close()

            stage = "workload-token-expiry"
            machine = issuer.machine_token("short-lived")
            assert issuer.active(machine)
            deadline = time.monotonic() + 20
            while issuer.active(machine) and time.monotonic() < deadline:
                time.sleep(0.3)
            assert issuer.introspect(machine)["active"] is False
            report.append({"case": stage, "introspection": ["active", "inactive"]})
            stage = "gateway-authorized-bearer"
            vault_token = start_vault(stack, directory, service.account, issued["access_token"])
            canaries = (service.account, issued["access_token"], vault_token, seed, password, rotation_password, rotation_seed, *credentials.values())
            value = asyncio.run(gateway_call(directory, config, tool, vault_token, lib, stage, canaries))
            assert value == "paid" and service.receipts == [200]
            report.append({"case": stage, "gateway": value, "resource_accepted": True})
            stage = "gateway-during-issuer-outage"
            container = keycloak.get_wrapped_container()
            container.pause()
            try:
                value = asyncio.run(gateway_call(directory, config, tool, vault_token, lib, stage, canaries))
                assert value == "unavailable" and service.receipts == [200, 503]
            finally:
                container.unpause()
            assert issuer.active(issued["access_token"])
            report.append({"case": stage, "gateway": value, "resource_status": service.receipts[-1], "issuer_recovered": True})
            stage = "gateway-after-session-revocation"
            revoke = issuer.post("revocation_endpoint", {"token": issued["refresh_token"],
                                                         "token_type_hint": "refresh_token"})
            revoke.raise_for_status()
            assert issuer.introspect(issued["access_token"])["active"] is False
            value = asyncio.run(gateway_call(directory, config, tool, vault_token, lib, stage, canaries))
            assert value == "unavailable" and service.receipts == [200, 503, 401]
            report.append({"case": stage, "gateway": value, "resource_accepted": False})
    except Exception as exc:
        # Browser exceptions can include URLs with authorization codes. Report stage and type only.
        frame = traceback.extract_tb(exc.__traceback__)[-1]
        location = f"{Path(frame.filename).name}:{frame.lineno}"
        if stage == "saml-signed-sso" and type(exc) is RuntimeError and str(exc).startswith("SAML "):
            location += " " + str(exc)
        raise SystemExit(f"Authentication gym failed during {stage} ({type(exc).__name__} at {location})") from None
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SDK, text=True).strip()
    dirty = bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=SDK))
    print(json.dumps({"schema_version": 1, "status": "passed", "commit": commit, "modified_checkout": dirty,
                      "issuer": "Keycloak 26.8.2", "browser": browser_version, "cases": report}, indent=2))


if __name__ == "__main__":
    main()
