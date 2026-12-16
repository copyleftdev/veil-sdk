"""Independent synthetic reproduction of issue 56, through the shipped C ABI."""
from collections import Counter
import json
import math
import re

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


# (expected payment request, subject, body, values that must disappear).
CASES = [
    (True, "Please pay", "Wire the outstanding balance. Account number: 7620315498.",
     ["7620315498"]),
    (True, "Bank update", "Please change our bank details. Confirm Name: Silver Birch; send today.",
     ["Silver", "Birch"]),
    (True, "Wire transfer", "Please arrange payment to Rose Baker at 88 Willow Street.",
     ["Rose", "Baker", "88", "Willow", "Street"]),
    (True, "Payment for ORCHID-FERN", "Send the balance for ORCHID-FERN today.",
     ["ORCHID", "FERN"]),
    (True, "Bank details", "Please update our payment account. Contact desk@transfer.example.",
     ["desk", "transfer", "example"]),
    (False, "Meeting agenda", "Please review the attached minutes.", []),
    (False, "Delivery scheduled", "Your parcel delivery is scheduled. Date of birth: 07/18/1980.",
     ["07", "18", "1980"]),
    (False, "Receipt attached", "Your payment receipt is attached. Ticket TKT-90311.",
     ["TKT", "90311"]),
    (False, "Next meeting", "Schedule our next meeting. password=spring.", ["spring"]),
]


def test_email_projection_privacy_and_classification():
    config = {
        "message_vocabulary": {"words": WORDS, "exclusions": ["Rose Baker", "Willow Street"]},
        "policy": 'default withhold\n"Account number" sensitive\nName sensitive\n"Date of birth" sensitive',
        "sensitive_patterns": [r"TKT-[0-9]+"],
        "tokens": [["ORCHID-FERN", "REF-ALPHA"]],
        "include_report": True,
    }
    for expected, subject, body, private in CASES:
        raw = {"subject": subject, "body": body, "sender_name": "hidden-sender",
               "headers": {"From": "hidden-address@example.invalid"}}
        result = veil.project({"message": raw}, config)
        msg = result["request"]["message"]
        assert set(msg) == {"subject", "body"}
        encoded = json.dumps(result).casefold()
        for value in private + ["hidden-sender", "hidden-address"]:
            assert value.casefold() not in encoded, subject
        assert all(isinstance(n, int) and n > 0 for n in result["report"].values())
        before = payment_probability(subject + " " + body)
        after = payment_probability(msg["subject"] + " " + msg["body"])
        assert (before > 0.5) == expected and (after > 0.5) == expected, subject
        assert abs(after - before) <= 0.05, subject
    assert payment_probability("[withheld]") == 0.5
