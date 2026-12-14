# /// script
# requires-python = ">=3.10"
# dependencies = ["playwright==1.65.3", "testcontainers==4.13.3"]
# ///
"""Walk Ascent's first floor and check VEIL's projected observations."""
import argparse
import json
import os
from pathlib import Path
import re
import sys

from playwright.sync_api import sync_playwright
from testcontainers.core.container import DockerContainer
from testcontainers.core.wait_strategies import HttpWaitStrategy

SDK = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SDK / "bindings/python"))
from veil import project

JS = SDK / "crates/veil-adapter-cdp/src/js"
OBSERVE = ("(() => { const controlName = " + (JS / "control_name.js").read_text()
           + "; return (" + (JS / "observe.js").read_text() + "\n);})()")
SEED = "0x5"


def walk(page, base, on_checkpoint=None):
    # Playwright's request context shares this browser's synthetic session cookie.
    # Only the fixture driver and grader can read the oracle.
    def oracle(path):
        response = page.request.get(f"{base}/_oracle{path}")
        if not response.ok:
            raise RuntimeError(f"Fixture oracle failed with HTTP {response.status}")
        return response.json()

    floor = oracle("/floor?n=1")
    data = floor["provided"]
    private = [data[key] for key in ("password", "email", "member_id", "dob", "group")]
    config = {
        "payer": "ascent",
        "crawl": json.dumps({"sessions": [{"payer": "ascent", "units": ["Email", "Password", "Review"]}]}),
        "theta": 1, "floor": 1,
    }
    turns = []

    def observe(stage, link_label=None):
        state = page.evaluate(OBSERVE)
        public = project({"state": state}, config)
        serialized = json.dumps(public, ensure_ascii=False)
        if any(value in serialized for value in private):
            raise AssertionError(f"Private fixture value in projected request at {stage}")
        if on_checkpoint:
            on_checkpoint(stage, state, public["state"], data["member_id"], link_label)
        turns.append(stage)
        return state, public["state"]

    _, public = observe("sign-in")
    if not {"Email", "Password"} <= {e["label"] for e in public["elements"]}:
        raise AssertionError("Projected sign-in lost its public field labels")
    page.get_by_label("Email", exact=True).fill(data["email"])
    page.get_by_label("Password", exact=True).fill(data["password"])
    observe("filled sign-in")
    page.locator("form button[type=submit]").click()

    area = re.search(r'Open the "([^"]+)" area', floor["quest"])
    if not area:
        raise AssertionError("Missing area in the seeded fixture quest")
    observe("navigation", link_label=area[1])
    page.get_by_role("link", name=area[1], exact=True).click()
    observe("request form")
    form = page.locator("#fill")
    for field, key in [("Member ID", "member_id"), ("Date of birth", "dob"),
                       ("Group number", "group"), ("Procedure code", "code")]:
        form.get_by_label(field, exact=True).fill(data[key])
    form.get_by_label("Plan", exact=True).select_option(data["plan"])
    for check in form.get_by_role("checkbox").all():
        check.check()
    raw, _ = observe("filled request")
    if not any(e.get("value") == data["member_id"] for e in raw["elements"]):
        raise AssertionError("The browser never observed the synthetic member ID")
    form.locator("button[type=submit]").click()

    raw, visible = observe("review")
    if data["member_id"] not in raw["page"]["text"] or "Review" not in visible["page"]["text"].splitlines():
        raise AssertionError("Expected a raw member-ID echo and a visible public review heading")
    page.locator("#confirm-btn").click()
    page.get_by_role("button", name="Ascend to floor 2").wait_for()
    observe("completion")
    ledger = oracle("")["floors"][0]
    if not ledger["cleared"] or ledger["scenes_cleared"] != len(floor["scenes"]):
        raise AssertionError("Server ledger did not confirm the complete walk")
    return {"seed": SEED, "scenes_cleared": ledger["scenes_cleared"], "observations": turns}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image", required=True, help="Local Ascent fixture image serving port 8080")
    parser.add_argument("--media-dir", type=Path, help="Export a poster, MP4 and GIF from a passing walk (requires ffmpeg)")
    args = parser.parse_args()
    portal = (DockerContainer(args.image)
              .with_bind_ports(8080, ("127.0.0.1", None))
              .waiting_for(HttpWaitStrategy(8080, "/healthz").with_startup_timeout(30)))
    with portal, sync_playwright() as pw:
        base = f"http://127.0.0.1:{portal.get_exposed_port(8080)}"
        browser = pw.chromium.launch(executable_path=os.getenv("VEIL_CHROME"),
                                     slow_mo=320 if args.media_dir else 0)
        try:
            page = browser.new_page(viewport={"width": 1024, "height": 768})
            page.set_default_timeout(8000)
            page.goto(f"{base}/climb?seed={SEED}")
            if args.media_dir:
                from ascent_media import record_walk
                result = record_walk(page, base, args.media_dir, walk)
            else:
                result = walk(page, base)
            print(json.dumps(result, indent=2))
        finally:
            browser.close()


if __name__ == "__main__":
    main()
