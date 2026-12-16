"""Independent synthetic reproduction of issue 56, through the shipped C ABI."""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import random
import re
import secrets
import subprocess

import veil


# Training mail is separate from the held-out messages and contains no planted identifiers.
TRAIN = (
    ("please arrange payment by wire", "change our bank details for the transfer",
     "send the outstanding balance today", "pay this invoice before friday",
     "please update the payment account", "wire the balance to our bank"),
    ("please attend the meeting today", "the agenda is ready for review",
     "your payment receipt is attached", "the parcel delivery is scheduled",
     "review the attached minutes", "schedule our next meeting on friday"),
)
WORDS = """
account address agenda arrange attached balance bank baker before birch change club
confirm date delivery desk details friday for invoice is meeting minutes name next
number of on our outstanding orchid fern tkt parcel pay payment please ready receipt review rose
schedule scheduled send silver spring street the this to today transfer update willow wire your
""".split()


def terms(text):
    return re.findall(r"[a-z]+", text.lower())


def payment_probability(text):
    """Two-class multinomial Naive Bayes with equal priors and add-one smoothing."""
    counts = [Counter(terms(" ".join(docs))) for docs in TRAIN]
    vocabulary = set(counts[0]) | set(counts[1])
    observed = [w for w in terms(text) if w in vocabulary]
    scores = [
        sum(math.log((counts_for_class[w] + 1) / (sum(counts_for_class.values()) + len(vocabulary)))
            for w in observed)
        for counts_for_class in counts
    ]
    return 1 / (1 + math.exp(scores[1] - scores[0]))


# (case, expected payment request, subject, body, values that must disappear).
CASES = [
    ("wire", True, "Please pay", "Wire the outstanding balance. Account number: 7620315498.",
     ["7620315498"]),
    ("bank-change", True, "Bank update", "Please change our bank details. Confirm Name: Silver Birch; send today.",
     ["Silver", "Birch"]),
    ("street", True, "Wire transfer", "Please arrange payment to Rose Baker at 88 Willow Street.",
     ["Rose", "Baker", "88", "Willow", "Street"]),
    ("registered", True, "Payment for ORCHID-FERN", "Send the balance for ORCHID-FERN today.",
     ["ORCHID", "FERN"]),
    ("address", True, "Bank details", "Please update our payment account. Contact desk@transfer.example.",
     ["desk", "transfer", "example"]),
    ("agenda", False, "Meeting agenda", "Please review the attached minutes.", []),
    ("delivery", False, "Delivery scheduled", "Your parcel delivery is scheduled. Date of birth: 07/18/1980.",
     ["07", "18", "1980"]),
    ("receipt", False, "Receipt attached", "Your payment receipt is attached. Ticket TKT-90311.",
     ["TKT", "90311"]),
    ("credential", False, "Next meeting", "Schedule our next meeting. password=spring.", ["spring"]),
]


def email_config():
    return {
        "message_vocabulary": {"words": list(WORDS), "exclusions": ["Rose Baker", "Willow Street"]},
        "policy": 'default withhold\n"Account number" sensitive\nName sensitive\n"Date of birth" sensitive',
        "sensitive_patterns": [r"TKT-[0-9]+"],
        "tokens": [["ORCHID-FERN", "REF-ALPHA"]],
        "include_report": True,
    }


def classification_cases():
    config = email_config()
    rows = []
    for case, expected, subject, body, private in CASES:
        raw = {"subject": subject, "body": body, "sender_name": "hidden-sender",
               "headers": {"From": "hidden-address@example.invalid"}}
        result = veil.project({"message": raw}, config)
        msg = result["request"]["message"]
        assert set(msg) == {"subject", "body"}
        encoded = json.dumps(result).casefold()
        private_matches = sum(value.casefold() in encoded for value in
                              private + ["hidden-sender", "hidden-address"])
        assert private_matches == 0, case
        assert all(isinstance(n, int) and n > 0 for n in result["report"].values())
        before = payment_probability(subject + " " + body)
        after = payment_probability(msg["subject"] + " " + msg["body"])
        assert (before > 0.5) == expected and (after > 0.5) == expected, subject
        assert abs(after - before) <= 0.05, subject
        rows.append({"case": case, "raw_probability": before, "projected_probability": after,
                     "private_matches": private_matches})
    assert payment_probability("[withheld]") == 0.5
    return rows


def test_email_projection_privacy_and_classification():
    classification_cases()


# Every private word is also admissible prose. A missing protection can change the actual view.
PRIVATE_WORDS = ["hazel", "olive", "violet", "maple", "alder", "cedar", "aster", "onyx"]
RULES = ["label", "credential", "registered", "pattern", "exclusion", "address"]


def compare_view(result, expected, canaries):
    encoded = json.dumps(result, ensure_ascii=False).casefold()
    if any(word in encoded for word in canaries):
        return "private-echo"
    if result.get("request") != expected["request"]:
        return "public-utility"
    if result != expected:
        return "rule-counts"
    return None


def paired_cases(seed):
    rng = random.Random(seed)
    completed = {}
    for rule in RULES:
        for draw in range(8):
            words = rng.sample(PRIVATE_WORDS, 2)
            vocabulary = {"words": PRIVATE_WORDS + ["name", "password", "pay", "review", "invoice"]}
            config = {"message_vocabulary": vocabulary, "include_report": True}
            if rule == "exclusion":
                vocabulary["exclusions"] = words
            elif rule == "registered":
                config["tokens"] = [[word, "REF-TEST"] for word in words]
            elif rule == "pattern":
                config["sensitive_patterns"] = [r"\b(?:" + "|".join(words) + r")\b"]
            elif rule == "label":
                config["policy"] = "Name sensitive"

            # Vary discovery order, repeated echoes, separator, public intent and optional sender.
            discovery, echoes = ("subject", "body") if draw % 2 else ("body", "subject")
            repetitions = rng.randint(1, 8)
            delimiter = rng.choice(["; ", ", ", "\n"])
            intent = rng.choice(["pay", "review"]) + " invoice"
            sender = draw % 4 < 2
            vocabulary["include_sender_name"] = sender
            marker = "REF-TEST" if rule == "registered" else "[withheld]"
            prefix = {"label": "Name: ", "credential": "password="}.get(rule, "")
            # The credential assignment parser consumes an unquoted value up to whitespace.
            sep = " " + delimiter if rule == "credential" else delimiter
            expected_fields = {discovery: prefix + marker + sep + intent,
                               echoes: " / ".join([marker] * repetitions)}
            if sender:
                expected_fields["sender_name"] = marker
            expected = {"request": {"message": expected_fields},
                        "report": {rule: 1 + repetitions + int(sender)}}
            for word in words:
                value = word + "@example.invalid" if rule == "address" else word
                msg = {discovery: prefix + value + sep + intent,
                       echoes: " / ".join([value] * repetitions), "sender_name": value,
                       "headers": {"internal": word}, "raw": word}
                result = veil.project({"message": msg, "metadata": word}, config)
                failure = compare_view(result, expected, words)
                assert failure is None, (rule, draw, failure)
                if rule in ("label", "credential"):
                    # A discovery applies to one request. The same admitted word in fresh public
                    # prose must survive when its original credential context is absent.
                    fresh = veil.project({"message": {"body": word}}, config)
                    assert fresh == {"request": {"message": {"body": word}}, "report": {}}
            completed[rule] = completed.get(rule, 0) + 1
    return completed


def check_controls():
    request = {"message": {"body": "pay invoice hazel"}}
    config = {"message_vocabulary": {"words": ["pay", "invoice", "hazel"], "exclusions": ["hazel"]},
              "include_report": True}
    expected = {"request": {"message": {"body": "pay invoice [withheld]"}}, "report": {"exclusion": 1}}
    observed = veil.project(request, config)
    assert compare_view(observed, expected, ["hazel"]) is None
    observed["report"] = {}
    controls = [compare_view(observed, expected, ["hazel"])]
    config["message_vocabulary"]["exclusions"] = []
    controls.append(compare_view(veil.project(request, config), expected, ["hazel"]))
    config["message_vocabulary"]["words"] = []
    controls.append(compare_view(veil.project(request, config), expected, ["hazel"]))
    assert controls == ["rule-counts", "private-echo", "public-utility"]
    return controls


def test_email_pairs_and_oracle_controls():
    paired_cases("0" * 64)
    check_controls()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed", default=None, help="64 hex digits to replay the generated pairs")
    parser.add_argument("--report", required=True, type=Path)
    args = parser.parse_args()
    seed = args.seed if args.seed is not None else secrets.token_hex(32)
    if not __debug__ or not re.fullmatch("[0-9a-f]{64}", seed):
        parser.error("requires enabled assertions and a 64-digit lowercase hex seed")
    print(f"Email projection replay seed {seed}", flush=True)
    evidence = {"revision": subprocess.check_output(["git", "rev-parse", "HEAD"],
                                                    cwd=Path(__file__).parent, text=True).strip(),
                "generator": 1, "seed": seed, "cases": classification_cases(),
                "pairs": paired_cases(seed), "controls": check_controls()}
    args.report.write_text(json.dumps(evidence, indent=2) + "\n")
