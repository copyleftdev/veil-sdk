"""Follow an email through paired reply, forward, join, clear and replay histories."""
import argparse
import json
from pathlib import Path
import random
import re
import secrets
import subprocess

import veil
from test_email_projection import CASES, PRIVATE_WORDS, email_config, payment_probability, terms

MARKERS = ("received", "replied", "forwarded", "joined", "replayed")


class CascadeFailure(AssertionError):
    def __init__(self, case, stage, reason):
        super().__init__(f"{case}/{stage}: {reason}")
        self.stage = stage
        self.reason = reason


def compose(messages, suffix):
    return {"subject": messages[0]["subject"],
            "body": "\n".join([*(msg["body"] for msg in messages), suffix])}


def history(fixture, private_word, depth, reverse_join, plant=None):
    case, payment, subject, body, private = fixture
    config = email_config()
    config["message_vocabulary"]["words"] += [*MARKERS, *PRIVATE_WORDS]
    canaries = [*private, private_word, "hidden-sender", "hidden-header"]
    forward_markers = ["received"] + ["forwarded"] * depth
    reply_markers = ["received", "replied"]
    joined_markers = (forward_markers + reply_markers if reverse_join else reply_markers + forward_markers) + ["joined"]
    transcript = []
    max_delta = 0.0

    def deliver(stage, raw, incoming):
        # raw follows the intended unprojected route. Only incoming uses prior ABI results.
        nonlocal max_delta
        result = veil.project({"message": {**incoming, "sender_name": "hidden-sender",
                                           "headers": {"From": "hidden-header"}}}, config)
        visible = result["request"]["message"]
        if stage == "replay" and plant == "private-echo":
            visible["subject"] += " " + private_word
        if stage == "replay" and plant == "public-utility":
            visible["subject"] = ""
            visible["body"] = " ".join(w for w in terms(visible["body"]) if w in MARKERS)

        encoded = json.dumps(result, ensure_ascii=False).casefold()
        if any(value.casefold() in encoded for value in canaries):
            raise CascadeFailure(case, stage, "private-echo")
        if set(visible) != {"subject", "body"} or set(result["request"]) != {"message"}:
            raise CascadeFailure(case, stage, "message-schema")
        if stage == "clear":
            if visible != {"subject": "", "body": ""} or result["report"]:
                raise CascadeFailure(case, stage, "clear")
        else:
            lineage = [w for w in terms(visible["body"]) if w in MARKERS]
            if stage == "join":
                expected_lineage = joined_markers
            elif stage == "replay":
                expected_lineage = joined_markers + ["replayed"]
            else:
                expected_lineage = [w for w in terms(raw["body"]) if w in MARKERS]
            if lineage != expected_lineage:
                raise CascadeFailure(case, stage, "branch-history")
            before, after = (payment_probability(msg["subject"] + " " + msg["body"])
                             for msg in (raw, visible))
            delta = abs(before - after)
            if (before > 0.5) != payment or (after > 0.5) != payment or delta > 0.05:
                raise CascadeFailure(case, stage, "public-utility")
            max_delta = max(max_delta, delta)
        transcript.append(result)
        return raw, visible

    def relay(stage, parents, suffix):
        raw = compose([p[0] for p in parents], suffix)
        inputs = [p[1] for p in parents]
        if stage == "join" and plant == "branch-history":
            inputs = inputs[:1]
        return deliver(stage, raw, compose(inputs, suffix))

    original = {"subject": subject, "body": f"{body}\nName: {private_word}. received"}
    root = deliver("receive", original, original)
    reply = relay("reply", [root], "replied")
    forward = root
    for _ in range(depth):
        forward = relay("forward", [forward], "forwarded")
    parents = [forward, reply] if reverse_join else [reply, forward]
    archived = relay("join", parents, "joined")
    blank = {"subject": "", "body": ""}
    current = deliver("clear", blank, blank)
    # Reintroduce the original raw word with identifying context in this new request.
    relay("replay", [archived, current], f"replayed. Name: {private_word}; {private_word}")
    return transcript, max_delta


def campaign(seed, deep=False):
    rng = random.Random(seed)
    rows = []
    for fixture in CASES:
        depth = rng.randint(16, 40) if deep else rng.randint(1, 5)
        reverse = rng.choice([True, False])
        left, right = rng.sample(PRIVATE_WORDS, 2)
        first, a = history(fixture, left, depth, reverse)
        second, b = history(fixture, right, depth, reverse)
        if first != second:
            raise CascadeFailure(fixture[0], "pair", "transcript")
        rows.append({"case": fixture[0], "forward_depth": depth, "hops_per_run": len(first),
                     "paired_transcripts_equal": True, "max_probability_delta": max(a, b)})

    controls = {}
    for reason, stage in (("private-echo", "replay"), ("branch-history", "join"),
                          ("public-utility", "replay")):
        try:
            history(CASES[0], "hazel", 2, False, plant=reason)
        except CascadeFailure as err:
            if (err.reason, err.stage) != (reason, stage):
                raise
            controls[reason] = stage
        else:
            raise AssertionError(f"Missed {reason} at {stage}")
    return {"generator": 1, "seed": seed, "tier": "deep" if deep else "standard",
            "cases": rows, "controls": controls}


def test_email_cascade():
    campaign("0" * 64)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--seed", help="64 lowercase hex digits from a prior run")
    cli.add_argument("--tier", choices=("standard", "deep"), default="standard")
    cli.add_argument("--report", required=True, type=Path)
    args = cli.parse_args()
    seed = secrets.token_hex(32) if args.seed is None else args.seed
    if not re.fullmatch("[0-9a-f]{64}", seed):
        cli.error("invalid replay seed")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=Path(__file__).parent,
                                       text=True).strip()
    print(f"Email cascade seed {seed} (tier={args.tier}, revision={revision})", flush=True)
    report = campaign(seed, deep=args.tier == "deep")
    args.report.write_text(json.dumps({**report, "revision": revision}, indent=2) + "\n")
