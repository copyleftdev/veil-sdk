import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
import veil  # noqa: E402

PORTAL = "https://p.example"
GRANT = {
    "handle": "MEMBER-ABCDE",
    "subject": {"tenant": "acme", "member": "m1"},
    "sink": {"origin": PORTAL, "field": "member_id", "method": "post", "action_origin": PORTAL},
    "digest": "d1",
    "lease": {"expires_at": 1000, "single_use": True},
}


def obs(action_origin):
    return {
        "session_subject": {"tenant": "acme", "member": "m1"},
        "handle": "MEMBER-ABCDE",
        "chosen_field": "member_id",
        "field_origin": PORTAL,
        "form_method": "post",
        "form_action_origin": action_origin,
        "page_origin": PORTAL,
        "page_digest": "d1",
        "now": 1,
        "consumed": False,
        "sink_verified": True,
    }


def test_abi_version():
    assert veil.abi_version() == veil.ABI_VERSION == 1


def test_authorize_allows_and_refuses():
    ok = veil.authorize(GRANT, obs(PORTAL))
    assert ok["allow"] is True and ok["sink"]["field"] == "member_id"
    bad = veil.authorize(GRANT, obs("https://evil.example"))
    assert bad["allow"] is False and bad["refusal"] == "retargeted_action"


def test_authorize_refuses_unverifiable_sink():
    o = obs(PORTAL)
    o["sink_verified"] = False
    assert veil.authorize(GRANT, o)["refusal"] == "unverifiable_sink"


def test_classify():
    c = veil.classify('default withhold\n"Member ID" identifier\ncdt_code reference_code qi', "Member ID")
    assert c["matched"] and c["sensitivity"] == "identifier"
    assert veil.classify("cdt_code reference_code qi", "cdt_code")["in_qi_set"] is True


def test_project_tokenizes_held_value():
    request = {
        "model": "jev",
        "state": {"elements": [], "page": {"text": "member MEM-9", "title": None, "url": None}, "recent_actions": []},
        "questions": {"operation": {"instructions": {"goal": "find MEM-9"}}},
    }
    config = {"payer": "Acme", "tokens": [["MEM-9", "MEMBER-XQ7KT"]], "page_text_aware": False}
    out = veil.project(request, config)
    goal = out["questions"]["operation"]["instructions"]["goal"]
    assert "MEMBER-XQ7KT" in goal and "MEM-9" not in goal


def test_kanon():
    cohort = {"attributes": ["payer", "codes"], "records": [
        {"payer": "p1", "codes": "D1,D2"}, {"payer": "p1", "codes": "D1,D2"}, {"payer": "p2", "codes": "D3"}]}
    k = veil.kanon(cohort)
    assert k["total"] == 3 and k["min_k"] == 1 and k["unique"] == 1


def test_bad_input_raises_veilerror():
    import pytest
    with pytest.raises(veil.VeilError):
        veil.classify("field not_a_type", "field")


def test_application_sensitivity_rules_reach_projection():
    request = {
        "state": {"elements": [{"label": "Research alias", "value": "Marigold"}]},
        "questions": {"operation": {"instructions": {"goal": "Find Marigold and LOT-947"}}},
    }
    config = {"payer": "demo", "policy": '"Research alias" sensitive',
              "sensitive_patterns": [r"\bLOT-[0-9]{3}\b"]}
    projected = veil.project(request, config)
    assert projected["questions"]["operation"]["instructions"]["goal"] == "Find [withheld] and [withheld]"
    import pytest
    with pytest.raises(veil.VeilError, match="sensitive_patterns"):
        veil.project(request, {**config, "sensitive_patterns": ["["]})
