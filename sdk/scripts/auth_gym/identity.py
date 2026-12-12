"""Disposable OAuth/OIDC and SAML clients in one Keycloak realm."""
import base64
import hashlib
import json
import secrets
import time
from urllib.parse import parse_qs, urlencode, urlsplit
from defusedxml import ElementTree

import jwt
import pyotp
import requests
from onelogin.saml2.auth import OneLogin_Saml2_Auth


def realm(app, users, credentials):
    oauth = {"clientId": "veil-client", "protocol": "openid-connect", "publicClient": False,
             "secret": credentials["veil-client"], "standardFlowEnabled": True, "serviceAccountsEnabled": True,
             "redirectUris": [app + "/callback"], "attributes": {"pkce.code.challenge.method": "S256"}}
    saml = {"clientId": "veil-sp", "protocol": "saml", "redirectUris": [app + "/saml/acs"],
            "attributes": {"saml_assertion_consumer_url_post": app + "/saml/acs",
                           "saml.assertion.signature": "true", "saml.server.signature": "true",
                           "saml.client.signature": "false", "saml.force.post.binding": "true",
                           "saml.authnstatement": "true"}}
    saml["protocolMappers"] = [{"name": "fixture-uid", "protocol": "saml",
                                "protocolMapper": "saml-user-property-mapper",
                                "config": {"user.attribute": "username", "attribute.name": "uid",
                                           "attribute.nameformat": "Basic"}}]
    device = {"clientId": "veil-device", "protocol": "openid-connect", "publicClient": False,
              "secret": credentials["veil-device"], "standardFlowEnabled": False,
              "attributes": {"oauth2.device.authorization.grant.enabled": "true"}}
    short = {"clientId": "short-lived", "protocol": "openid-connect", "publicClient": False,
             "secret": credentials["short-lived"], "serviceAccountsEnabled": True, "standardFlowEnabled": False,
             "attributes": {"access.token.lifespan": "8"}}
    billing = {"clientId": "veil-billing", "protocol": "openid-connect", "publicClient": False,
               "secret": credentials["veil-billing"], "standardFlowEnabled": False}
    for client in (oauth, short, device):
        client["protocolMappers"] = [{"name": "billing-audience", "protocol": "openid-connect",
                                      "protocolMapper": "oidc-audience-mapper",
                                      "config": {"included.client.audience": "veil-billing",
                                                 "access.token.claim": "true", "introspection.token.claim": "true"}}]
    return {"realm": "veil-gym", "enabled": True, "sslRequired": "none", "revokeRefreshToken": True,
            "refreshTokenMaxReuse": 0, "clients": [oauth, saml, short, billing, device], "users": users}


def fixture_user(username, password, otp_seed):
    return {"username": username, "enabled": True, "emailVerified": True, "firstName": "Demo",
            "lastName": "Reader", "email": username + "@example.invalid", "credentials": [
                {"type": "password", "value": password, "temporary": False},
                {"type": "otp", "secretData": json.dumps({"value": otp_seed}),
                 "credentialData": json.dumps({"subType": "totp", "digits": 6, "period": 30,
                                               "algorithm": "HmacSHA1", "counter": 0})}]}


class Issuer:
    def __init__(self, url, credentials):
        self.url = url
        self.credentials = credentials
        self.http = requests.Session()
        self.http.trust_env = False
        for _ in range(120):
            try:
                response = self.http.get(url + "/.well-known/openid-configuration", timeout=2)
                if response.ok:
                    self.discovery = response.json()
                    break
            except (requests.ConnectionError, requests.Timeout):
                pass
            time.sleep(0.5)
        else:
            raise RuntimeError("Keycloak discovery unavailable")
        assert self.discovery["issuer"] == url
        for endpoint in ("jwks_uri", "token_endpoint", "authorization_endpoint", "introspection_endpoint",
                         "revocation_endpoint", "device_authorization_endpoint"):
            assert self.discovery[endpoint].startswith(url + "/")
        keys = self.http.get(self.discovery["jwks_uri"], timeout=5, allow_redirects=False)
        keys.raise_for_status()
        self.keys = jwt.PyJWKSet.from_json(keys.text)

    def post(self, endpoint, data, client="veil-client", timeout=5):
        return self.http.post(self.discovery[endpoint], data=data,
                              auth=(client, self.credentials[client]), timeout=timeout, allow_redirects=False)

    def introspect(self, token):
        reply = self.post("introspection_endpoint", {"token": token}, "veil-billing", timeout=1.5)
        reply.raise_for_status()
        return reply.json()

    def active(self, token):
        claims = self.introspect(token)
        audience = claims.get("aud", [])
        if isinstance(audience, str):
            audience = [audience]
        return claims["active"] and "veil-billing" in audience and claims.get("iss") == self.url

    def machine_token(self, client="veil-client"):
        reply = self.post("token_endpoint", {"grant_type": "client_credentials"}, client)
        reply.raise_for_status()
        return reply.json()["access_token"]

    def login(self, page, callback, password, otp_seed, username="demo-reader"):
        state, nonce, verifier = (secrets.token_urlsafe(48) for _ in range(3))
        challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode()
        params = {"client_id": "veil-client", "response_type": "code", "scope": "openid",
                  "redirect_uri": callback, "state": state, "nonce": nonce,
                  "code_challenge_method": "S256", "code_challenge": challenge}
        if password is None:
            params["prompt"] = "none"
        page.goto(self.discovery["authorization_endpoint"] + "?" + urlencode(params))
        if password is not None:
            page.locator("#username").fill(username)
            page.locator("#password").fill(password)
            page.locator("#kc-login").click()
            otp = pyotp.TOTP(base64.b32encode(otp_seed.encode()).decode())
            # This was a legitimate code three minutes ago, outside the realm's permitted window.
            now = time.time()
            valid = {otp.at(now + offset * 30) for offset in range(-2, 3)}
            expired = next(code for step in range(6, 36) if (code := otp.at(now - 30 * step)) not in valid)
            page.locator('input[name="otp"]').fill(expired)
            page.locator("#kc-login").click()
            page.get_by_text("Invalid authenticator code.", exact=True).wait_for()
            assert urlsplit(page.url).path != "/callback"
            page.locator('input[name="otp"]').fill(otp.now())
            page.locator("#kc-login").click()
        page.wait_for_url(callback + "?**")
        query = parse_qs(urlsplit(page.url).query)
        assert query["state"] == [state]
        exchange = {"grant_type": "authorization_code", "code": query["code"][0],
                    "redirect_uri": callback, "code_verifier": verifier}
        reply = self.post("token_endpoint", exchange)
        reply.raise_for_status()
        tokens = reply.json()
        signed = tokens["id_token"]
        key = self.keys[jwt.get_unverified_header(signed)["kid"]]
        claims = jwt.decode(signed, key, algorithms=["RS256"], issuer=self.url, audience="veil-client",
                            options={"require": ["exp", "sub", "iss", "aud", "nonce"]})
        assert claims["nonce"] == nonce
        try:
            jwt.decode(signed, key, algorithms=["RS256"], issuer=self.url, audience="veil-billing")
        except jwt.InvalidAudienceError:
            pass
        else:
            raise AssertionError("ID token accepted for a different audience")
        assert self.active(tokens["access_token"])
        return tokens, claims["sub"]

    def device_approval(self, page, *, approve):
        reply = self.post("device_authorization_endpoint", {"scope": "openid"}, "veil-device")
        reply.raise_for_status()
        device = reply.json()
        exchange = {"grant_type": "urn:ietf:params:oauth:grant-type:device_code",
                    "device_code": device["device_code"]}
        pending = self.post("token_endpoint", exchange, "veil-device")
        assert pending.status_code == 400 and pending.json()["error"] == "authorization_pending"
        page.goto(device["verification_uri_complete"])
        if page.locator('input[name="device_user_code"]').is_visible():
            page.locator('#kc-login').click()
        page.locator('[name="accept"]' if approve else '[name="cancel"]').click()
        interval = int(device.get("interval", 5))
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            time.sleep(interval)
            result = self.post("token_endpoint", exchange, "veil-device")
            if result.ok:
                assert approve and self.active(result.json()["access_token"])
                return "active"
            if result.json()["error"] == "access_denied":
                assert not approve and "access_token" not in result.json()
                return "access_denied"
            assert result.json()["error"] in ("authorization_pending", "slow_down")
            if result.json()["error"] == "slow_down":
                interval += 5
        raise RuntimeError("Device approval timed out")

    def require_login(self, page, callback):
        verifier, state = secrets.token_urlsafe(48), secrets.token_urlsafe(32)
        challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode()
        params = {"client_id": "veil-client", "redirect_uri": callback, "scope": "openid", "state": state,
                  "response_type": "code", "prompt": "none", "code_challenge_method": "S256",
                  "code_challenge": challenge}
        page.goto(self.discovery["authorization_endpoint"] + "?" + urlencode(params))
        page.wait_for_url(callback + "?**")
        query = parse_qs(urlsplit(page.url).query)
        assert query.get("state") == [state] and query.get("error") == ["login_required"] and "code" not in query

    def saml_login(self, page, app, posted):
        descriptor = self.http.get(self.url + "/protocol/saml/descriptor", timeout=5)
        descriptor.raise_for_status()
        certs = ElementTree.fromstring(descriptor.content).findall(
            ".//{*}IDPSSODescriptor/{*}KeyDescriptor[@use='signing']/{*}KeyInfo/{*}X509Data/{*}X509Certificate")
        assert certs
        acs = app + "/saml/acs"
        settings = {"strict": True, "sp": {"entityId": "veil-sp", "assertionConsumerService": {"url": acs}},
                    "idp": {"entityId": self.url, "singleSignOnService": {"url": self.url + "/protocol/saml"},
                            "x509certMulti": {"signing": [c.text for c in certs]}},
                    "security": {"wantAssertionsSigned": True, "wantMessagesSigned": True,
                                 "wantNameId": True, "requestedAuthnContext": False}}
        request = {"https": "off", "http_host": urlsplit(app).netloc, "script_name": "/saml/acs",
                   "get_data": {}, "post_data": {}}
        sp = OneLogin_Saml2_Auth(request, settings)
        target = sp.login()
        request_id = sp.get_last_request_id()
        page.goto(target)
        page.wait_for_url(acs)
        request["post_data"] = posted.pop()
        verifier = OneLogin_Saml2_Auth(request, settings)
        verifier.process_response(request_id=request_id)
        if verifier.get_errors():
            reason = (verifier.get_last_error_reason() or "").lower()
            # Fixed labels keep signed XML and request IDs out of failure output.
            for category in ("attribute", "destination", "issuer", "audience", "signature", "signed",
                             "schema", "expired", "status", "subject", "nameid", "inresponseto"):
                if category in reason:
                    raise RuntimeError("SAML " + category)
            raise RuntimeError("SAML validation")
        assert verifier.is_authenticated() and verifier.get_nameid()
        assert verifier.get_attribute("uid") == ["demo-reader"]
        independent = OneLogin_Saml2_Auth(request, settings)
        independent.process_response(request_id=secrets.token_hex(20))
        assert independent.get_errors() and not independent.is_authenticated()
