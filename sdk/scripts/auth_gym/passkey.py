"""Run browser WebAuthn ceremonies using a Chromium virtual CTAP2 authenticator."""
import json

from webauthn import (generate_authentication_options, generate_registration_options, options_to_json,
                      verify_authentication_response, verify_registration_response)
from webauthn.helpers.structs import AuthenticatorSelectionCriteria, PublicKeyCredentialDescriptor, UserVerificationRequirement


def check(page, app):
    page.goto(app + "/passkey")
    devtools = page.context.new_cdp_session(page)
    devtools.send("WebAuthn.enable")
    device = devtools.send("WebAuthn.addVirtualAuthenticator", {"options": {
        "protocol": "ctap2", "transport": "internal", "hasResidentKey": True,
        "hasUserVerification": True, "isUserVerified": True, "automaticPresenceSimulation": True}})
    rp = "localhost"
    verify_user = UserVerificationRequirement.REQUIRED
    try:
        registration = generate_registration_options(
            rp_id=rp, rp_name="VEIL local gym", user_name="demo-reader",
            authenticator_selection=AuthenticatorSelectionCriteria(user_verification=verify_user))
        raw = page.evaluate("""async o => (await navigator.credentials.create({
            publicKey: PublicKeyCredential.parseCreationOptionsFromJSON(o)})).toJSON()""",
                            json.loads(options_to_json(registration)))
        credential = verify_registration_response(credential=raw, expected_challenge=registration.challenge,
                                                  expected_rp_id=rp, expected_origin=app,
                                                  require_user_verification=True)
        challenge = generate_authentication_options(
            rp_id=rp, user_verification=verify_user,
            allow_credentials=[PublicKeyCredentialDescriptor(id=credential.credential_id)])
        assertion = page.evaluate("""async o => (await navigator.credentials.get({
            publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(o)})).toJSON()""",
                                  json.loads(options_to_json(challenge)))
        checked = verify_authentication_response(
            credential=assertion, expected_challenge=challenge.challenge, expected_rp_id=rp,
            expected_origin=app, credential_public_key=credential.credential_public_key,
            credential_current_sign_count=credential.sign_count, require_user_verification=True)
        assert checked.user_verified and checked.credential_id == credential.credential_id
        devtools.send("WebAuthn.setAutomaticPresenceSimulation",
                      {**device, "enabled": False})
        cancelled = page.evaluate("""async o => {
          const controller = new AbortController();
          const pending = navigator.credentials.get({publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(o),
                                                      signal: controller.signal});
          setTimeout(() => controller.abort(), 100);
          try { await pending; return false; } catch (e) { return e.name === "AbortError"; }
        }""", json.loads(options_to_json(generate_authentication_options(rp_id=rp))))
        assert cancelled
    finally:
        devtools.send("WebAuthn.removeVirtualAuthenticator", device)
        devtools.detach()
