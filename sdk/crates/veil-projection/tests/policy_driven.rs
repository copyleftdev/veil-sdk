//! The DSL drives the live projection. Two claims: a gym policy reproduces the licensed
//! template-typed projection on every recorded request (so wiring the policy in changed nothing
//! that was proven), and the policy withholds a declared displayed field that the blanket
//! shared-vocabulary rule would have admitted (so the policy generalizes past the two held values).

use std::sync::Arc;

use serde::Deserialize;
use veil_policy::Policy;
use veil_projection::ordered::Json;
use veil_projection::projection::HandleForm;
use veil_projection::{Projection, Subject, Vocabulary};

const CRAWL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/crawl.json");
const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/typed.json");

// The gym's fields, declared. Non-editable displayed values are reference codes or labels, which
// fall through to the same shared-vocabulary rule the licensed projection used; identifiers and
// measures match the held-value and shaping behaviour already in force. So on the gym this policy
// is a faithful re-statement of the licensed rule, not a change to it.
const GYM_POLICY: &str = "
default withhold
\"Account ID\"        identifier
\"Subscriber ID\"     identifier
\"Member ID\"         identifier
\"Policy Number\"     identifier
\"Member Number\"     identifier
\"Enrollee Number\"   identifier
\"ID Number\"         identifier
\"Claim Number\"      identifier
*                     label
";

#[derive(Deserialize)]
struct Case {
    walk: Walk,
    request: Json,
    projected: Json,
}
#[derive(Deserialize)]
struct Walk {
    seed: String,
    member: String,
    claim: String,
    payer: String,
}

fn vocabulary() -> Arc<Vocabulary> {
    Arc::new(Vocabulary::from_crawl(&std::fs::read_to_string(CRAWL).unwrap(), 0.1, 20).unwrap())
}
fn cases() -> Vec<Case> {
    serde_json::from_str(&std::fs::read_to_string(FIXTURE).unwrap()).unwrap()
}
fn subject(w: &Walk) -> Subject {
    Subject {
        seed: w.seed.clone(),
        member: w.member.clone(),
        claim: w.claim.clone(),
        payer: w.payer.clone(),
    }
}

#[test]
fn a_gym_policy_reproduces_the_licensed_typed_projection_on_every_request() {
    let vocab = vocabulary();
    let policy = Policy::parse(GYM_POLICY).expect("the gym policy parses");
    let cases = cases();
    assert_eq!(cases.len(), 112);
    for (i, case) in cases.into_iter().enumerate() {
        let licensed = Projection::with_form(subject(&case.walk), HandleForm::Typed, vocab.clone());
        let policied = Projection::with_policy(
            subject(&case.walk),
            HandleForm::Typed,
            policy.clone(),
            vocab.clone(),
        );
        let a = serde_json::to_string(&licensed.project(&case.request)).unwrap();
        let b = serde_json::to_string(&policied.project(&case.request)).unwrap();
        assert_eq!(
            a, b,
            "policy diverged from the licensed projection at case {i}"
        );
        assert_eq!(
            a,
            serde_json::to_string(&case.projected).unwrap(),
            "licensed projection drifted at case {i}"
        );
    }
}

#[test]
fn the_policy_withholds_a_declared_field_the_blanket_rule_would_admit() {
    // An inline vocabulary where the value is provably admitted (shown in 20 of 20 sessions of
    // this origin), so the outcome does not depend on the real crawl's contents.
    let shared_value = "Springfield";
    let sessions: String = (0..20)
        .map(|_| format!(r#"{{"payer":"Lab Portal","units":["{shared_value}"]}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let vocab = Arc::new(
        Vocabulary::from_crawl(&format!(r#"{{"sessions":[{sessions}]}}"#), 0.1, 20).unwrap(),
    );
    let walk = Walk {
        seed: "0xtest".into(),
        member: "M-123".into(),
        claim: "C-456".into(),
        payer: "Lab Portal".into(),
    };
    let request = Json::Object(vec![
        ("model".into(), Json::String("jev-latest".into())),
        (
            "state".into(),
            Json::Object(vec![
                (
                    "elements".into(),
                    Json::Array(vec![Json::Object(vec![
                        ("index".into(), Json::Number(0.into())),
                        ("label".into(), Json::String("Date of Birth".into())),
                        ("role".into(), Json::String("text".into())),
                        (
                            "operations".into(),
                            Json::Array(vec![Json::String("CLICK".into())]),
                        ),
                        ("value".into(), Json::String(shared_value.into())),
                    ])]),
                ),
                (
                    "page".into(),
                    Json::Object(vec![
                        ("text".into(), Json::String(String::new())),
                        ("title".into(), Json::Null),
                        ("url".into(), Json::Null),
                    ]),
                ),
                ("recent_actions".into(), Json::Array(vec![])),
            ]),
        ),
        (
            "questions".into(),
            Json::Object(vec![(
                "operation".into(),
                Json::Object(vec![("criteria".into(), Json::Object(vec![]))]),
            )]),
        ),
    ]);

    let value_of = |p: &Projection| -> String {
        let projected = p.project(&request);
        let elements = projected
            .get("state")
            .and_then(|s| s.get("elements"))
            .unwrap()
            .clone();
        let Json::Array(els) = elements else { panic!() };
        els[0]
            .get("value")
            .unwrap()
            .as_str()
            .unwrap_or("")
            .to_owned()
    };

    let licensed = Projection::with_form(subject(&walk), HandleForm::Typed, vocab.clone());
    let policy =
        Policy::parse("default withhold\n\"Date of Birth\" quasi_identifier\n* label").unwrap();
    let policied =
        Projection::with_policy(subject(&walk), HandleForm::Typed, policy, vocab.clone());

    assert_eq!(
        value_of(&licensed),
        shared_value,
        "the blanket rule admits a shared value"
    );
    assert_eq!(
        value_of(&policied),
        "[withheld]",
        "the policy withholds the declared quasi-identifier field"
    );
}

// E03c: the gym label set, declared, so the Rust page-text addressing matches the measured JS.
const GYM_LABELAWARE_POLICY: &str = "
default withhold
\"Claim Number\"     identifier
\"Account ID\"       identifier
\"Subscriber ID\"    identifier
\"Member ID\"        identifier
\"Policy Number\"    identifier
\"Member Number\"    identifier
\"Enrollee Number\"  identifier
\"ID Number\"        identifier
\"Group\"            identifier
\"Patient\"          quasi_identifier
\"Provider\"         quasi_identifier
\"Date Received\"    quasi_identifier
\"Date Processed\"   quasi_identifier
\"Processed\"        quasi_identifier
*                    label
";

#[test]
fn page_text_addressing_matches_the_measured_label_aware_projection() {
    let vocab = vocabulary();
    let policy = Policy::parse(GYM_LABELAWARE_POLICY).expect("the label-aware gym policy parses");
    let cases: Vec<Case> = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/typed_labelaware.json"
        ))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(cases.len(), 112);
    let mut withheld_lines = 0;
    for (i, case) in cases.into_iter().enumerate() {
        let p = Projection::with_policy(
            subject(&case.walk),
            HandleForm::Typed,
            policy.clone(),
            vocab.clone(),
        )
        .addressing_page_text(true);
        let got = serde_json::to_string(&p.project(&case.request)).unwrap();
        withheld_lines += got.matches("[withheld]").count();
        assert_eq!(
            got,
            serde_json::to_string(&case.projected).unwrap(),
            "label-aware diverged at case {i}"
        );
    }
    assert!(
        withheld_lines > 0,
        "the fixture must exercise page-text withholding"
    );
}

#[test]
fn page_text_addressing_is_off_by_default_and_opt_in() {
    let vocab = vocabulary();
    let policy = Policy::parse(GYM_LABELAWARE_POLICY).unwrap();
    // A claims page with a label/value pair in the text. Off: the blunt rule; on: the value line
    // after "Claim Number" is withheld (it is not the held target claim).
    let page_text = "Claims\nClaim Number\n9999-0000000\nView";
    let request = Json::Object(vec![
        ("model".into(), Json::String("jev-latest".into())),
        (
            "state".into(),
            Json::Object(vec![
                ("elements".into(), Json::Array(vec![])),
                (
                    "page".into(),
                    Json::Object(vec![
                        ("text".into(), Json::String(page_text.into())),
                        ("title".into(), Json::Null),
                        ("url".into(), Json::Null),
                    ]),
                ),
                ("recent_actions".into(), Json::Array(vec![])),
            ]),
        ),
        ("questions".into(), Json::Object(vec![])),
    ]);
    let text_of = |p: &Projection| {
        p.project(&request)
            .get("state")
            .and_then(|s| s.get("page"))
            .and_then(|pg| pg.get("text"))
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    };

    let walk = Walk {
        seed: "0xz".into(),
        member: "M".into(),
        claim: "C".into(),
        payer: "Pacific Crest Dental".into(),
    };
    let off = Projection::with_policy(
        subject(&walk),
        HandleForm::Typed,
        policy.clone(),
        vocab.clone(),
    );
    let on = Projection::with_policy(
        subject(&walk),
        HandleForm::Typed,
        policy.clone(),
        vocab.clone(),
    )
    .addressing_page_text(true);
    let line_after_label = |t: &str| t.split('\n').nth(2).unwrap_or("").to_owned();
    assert_ne!(line_after_label(&text_of(&on)), "", "sanity");
    assert_eq!(
        line_after_label(&text_of(&on)),
        "[withheld]",
        "opt-in: the claim-number value line is withheld"
    );
    assert_ne!(
        line_after_label(&text_of(&off)),
        "[withheld]",
        "default off: the blunt rule, not label-aware"
    );
}

#[test]
fn page_text_measure_label_shapes_its_value_line() {
    let vocab = vocabulary();
    let policy = Policy::parse("default withhold\n\"Balance\" measure\n* label").unwrap();
    let walk = Walk {
        seed: "0xm".into(),
        member: "M".into(),
        claim: "C".into(),
        payer: "Pacific Crest Dental".into(),
    };
    let request = Json::Object(vec![
        ("model".into(), Json::String("jev-latest".into())),
        (
            "state".into(),
            Json::Object(vec![
                ("elements".into(), Json::Array(vec![])),
                (
                    "page".into(),
                    Json::Object(vec![
                        ("text".into(), Json::String("Balance\n1234 USD".into())),
                        ("title".into(), Json::Null),
                        ("url".into(), Json::Null),
                    ]),
                ),
                ("recent_actions".into(), Json::Array(vec![])),
            ]),
        ),
        ("questions".into(), Json::Object(vec![])),
    ]);
    let p = Projection::with_policy(subject(&walk), HandleForm::Typed, policy, vocab)
        .addressing_page_text(true);
    let text = p
        .project(&request)
        .get("state")
        .and_then(|s| s.get("page"))
        .and_then(|pg| pg.get("text"))
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        text.split('\n').nth(1).unwrap(),
        "# USD",
        "a measure-labelled value line is shaped, not withheld"
    );
}
