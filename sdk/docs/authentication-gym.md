---
search_title: "Authentication chaos gym | VEIL SDK"
description: "Reproduce browser, federated, workload and passkey authentication lifecycles. Observe what an identity provider authorizes and what the protected service accepts."
---

# Authentication chaos gym

An invoice handle can have a valid VEIL grant after the user’s identity-provider session has been revoked. The gym exercises both decisions. With an active downstream bearer, the gateway returns `paid`. After revocation, the same protected service receives a request from a **fresh** VEIL grant, rejects the bearer, and the gateway returns `unavailable`. Changing the tenant is a different failure: the [protocol gym](run-the-protocol-gym.md) verifies that the gateway then makes zero provider reads and zero service requests.

## Read a verified run

All 15 lifecycle scenarios passed on the clean main-branch commit `5797ce0`. Three invoice lookups show why the gym observes both the gateway and billing. Each lookup used a fresh VEIL grant. [CI run and auth-replay artifact](https://github.com/copyleftdev/veil-sdk/actions/runs/49037581837) · [Assertions at the tested revision](https://github.com/copyleftdev/veil-sdk/blob/5797ce00de3ea054d2caae7f7fce643be21e2324/sdk/scripts/auth_gym.py)

| State of the downstream credential | What billing observed | What the MCP caller received |
| --- | --- | --- |
| Active bearer | Billing accepted the request and returned HTTP 200. | `paid` |
| Issuer paused | Billing could not check the bearer and returned HTTP 503. After recovery, the issuer confirmed the same bearer was active. | `unavailable` |
| Session revoked | Billing rejected the bearer with HTTP 401. | `unavailable` |

Two other checks observe rejection directly. Chromium displays Keycloak’s validation error for an expired TOTP. In a separate session, the token endpoint accepts a refresh token once, then returns HTTP 400 with `invalid_grant` when that token is used again.

## Reproduce the evidence

From a Linux source checkout, use Docker, uv, Rust/Cargo, OpenSSL, and Chromium. The first run downloads the locked Python dependencies and pinned Keycloak and Vault container images and builds the VEIL core.

```sh
report=$(mktemp)
VEIL_CHROME=/usr/bin/google-chrome \
  uv run --locked --python 3.13 --script sdk/scripts/auth_gym.py > "$report"
jq '{status, commit, modified_checkout, issuer, browser, cases}' "$report"
```

To use the same Chromium build as CI, run `uv run --isolated --python 3.13 --with playwright==1.65.3 playwright install --no-shell chromium` and omit `VEIL_CHROME`. Keycloak listens on a random loopback port. Vault runs in a separate disposable container. Each run generates its own realm, users, credentials, CA, and ledger. Normal and failed runs tear down the services. The JSON report contains outcomes, source revision, and runtime versions. A failed assertion exits nonzero and identifies the stage.

Open **Authentication lifecycle contracts** in the SDK workflow and download **auth-replay** from the run’s artifacts. The same job gates release attestations.

## What each case establishes

| Mechanism | Transition under test | Independent evidence |
| --- | --- | --- |
| HTTP Basic | Request a fixture resource, receive the challenge, then present the approved credentials. | The resource returns 401 with a Basic challenge, then 200. |
| API key | Rotate a local resource’s key between calls. | The old key changes from 200 to 401. The replacement gets 200. |
| Mutual TLS | Connect first without a client certificate, then with a certificate from the fixture CA. | The TLS server records that the peer supplied no certificate, and the HTTP handler receives zero requests on that connection. The handler records exactly one authenticated request on the second connection. |
| Password and TOTP | Submit a password to Keycloak, present an expired code, then a current code. | Chromium displays the OTP validation error after the expired code. The valid code completes the OIDC authorization flow. |
| OIDC authorization code and PKCE | Exchange a code using the S256 verifier from the initiating session. | The client verifies state, the ID-token signature using discovered keys, issuer, audience, expiry, and nonce. A different audience is refused. |
| Browser session | Request silent sign-in before and after clearing browser cookies. | An active session returns the same subject. A fresh browser session returns `login_required` and no code. |
| SAML browser SSO | Reuse the signed-in browser to complete an SP-initiated SAML exchange. | A strict service-provider validator checks the signed response and assertion against Keycloak metadata and the initiating request. It verifies the expected test-user attribute and refuses the same response for a different request ID. |
| Device authorization | Poll before consent, then exercise separate approval and denial flows. | The token endpoint reports pending before approval, issues an active access token after approval, and returns `access_denied` after denial. |
| WebAuthn passkey | Register and authenticate using a virtual CTAP2 authenticator with user verification. Cancel a subsequent pending request. | The relying-party library verifies challenge, RP ID, origin, credential key and signature. The cancelled browser request ends with `AbortError`. |
| Workload token | Authenticate a confidential client, issue a short-lived access token, then wait for expiry. | The billing client introspects a token for its audience. It observes active, then inactive. |
| Refresh token | Rotate a refresh token in a separate user session, then submit the spent token again. | The issuer returns a different refresh token and the new access token is active for billing. The spent refresh token receives HTTP 400 with `invalid_grant`. |
| Identity-provider outage | Pause the live issuer while the billing service introspects a previously active bearer. Resume it and recheck the same token. | The billing fixture returns 503, the gateway returns `unavailable`, and the issuer confirms the token is still active after recovery. |
| Gateway bearer | Store the issued access token in Vault, perform an MCP lookup, revoke the session, then try a fresh handle. | The billing resource observes one accepted request and one refusal. The caller receives `paid`, then `unavailable`. The MCP results and gateway stderr are checked for the private values. |

The HTTP Basic and API-key resources are local fixtures. Browser SSO and token lifecycles run against Keycloak. Passkeys use Chromium’s virtual authenticator. The last row exercises the actual VEIL gateway. These are distinct claims: a passing SAML sign-in, for example, establishes the fixture’s SSO behavior; the gateway currently accepts its trusted launcher session and sends a bearer credential to the downstream service.

The [browser grant gym](architecture/evidence.md) covers VEIL’s own handoff into protected form fields, including redirected identity-provider pages. The [protocol gym](run-the-protocol-gym.md) covers concurrent calls, destination changes, expired grants, and lost acknowledgments. Inspect the three reports when evaluating a workflow that crosses all three boundaries.

## Extending coverage

Add each new mechanism with a real verifier, a normal success, a lifecycle change, and an observation made by the recipient. Record exactly what the observer saw. A denied login and a rejected downstream operation are separate outcomes.

Physical security keys and attestation, hardware-backed smart cards, external push/SMS/email challenges, account recovery, upstream directory federation, and multi-provider failover need their own fixtures. The current tests establish behavior on one local issuer and Chromium. They do not certify a hosted provider, a physical authenticator, or another browser engine.

The exercises follow published protocol contracts. [OIDC Core](https://openid.net/specs/openid-connect-core-1_0.html) · [TOTP](https://www.rfc-editor.org/rfc/rfc6238) · [OAuth token revocation](https://www.rfc-editor.org/rfc/rfc7009) · [OAuth device authorization](https://www.rfc-editor.org/rfc/rfc8628) · [WebAuthn](https://www.w3.org/TR/webauthn-3/)
