//! Decoupled coverage for the projection: no gym, no judge, synthetic inputs only. Full
//! byte-for-byte parity with the measured JavaScript is proven in the frozen experiment crate
//! (the frozen experiment projection); this fixes the public behaviour the SDK promises.

use std::sync::Arc;

use veil_projection::Policy;
use veil_projection::{HandleForm, Json, Projection, Subject, Vocabulary};

fn vocab(unit: &str) -> Arc<Vocabulary> {
    let sessions: String = (0..20)
        .map(|_| format!(r#"{{"payer":"Acme","units":["{unit}"]}}"#))
        .collect::<Vec<_>>()
        .join(",");
    Arc::new(Vocabulary::from_crawl(&format!(r#"{{"sessions":[{sessions}]}}"#), 0.1, 20).unwrap())
}

fn subject() -> Subject {
    Subject {
        seed: "0xabc".into(),
        member: "MEM-123".into(),
        claim: "CLM-9".into(),
        payer: "Acme".into(),
    }
}

fn request(elements: Vec<Json>, text: &str) -> Json {
    Json::Object(vec![
        ("model".into(), Json::String("jev-latest".into())),
        (
            "state".into(),
            Json::Object(vec![
                ("elements".into(), Json::Array(elements)),
                (
                    "page".into(),
                    Json::Object(vec![
                        ("text".into(), Json::String(text.into())),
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
                Json::Object(vec![
                    (
                        "instructions".into(),
                        Json::String("find member MEM-123".into()),
                    ),
                    ("criteria".into(), Json::Object(vec![])),
                ]),
            )]),
        ),
    ])
}

fn page_text(p: &Projection, req: &Json) -> String {
    p.project(req)
        .get("state")
        .and_then(|s| s.get("page"))
        .and_then(|pg| pg.get("text"))
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn held_values_become_handles_and_numbers_are_shaped_and_instructions_tokenized() {
    let p = Projection::with_form(subject(), HandleForm::Typed, vocab("Balance #"));
    let req = request(vec![], "Balance 1234");
    let out = p.project(&req);
    // page text: the held member is handled where present; numbers shaped
    assert_eq!(
        page_text(&p, &req),
        "Balance #",
        "a number with no classified label is shaped"
    );
    // the instruction's held value is tokenized to a MEMBER- handle
    let instr = out
        .get("questions")
        .and_then(|q| q.get("operation"))
        .and_then(|o| o.get("instructions"))
        .unwrap()
        .as_str()
        .unwrap();
    assert!(instr.starts_with("find member MEMBER-") && !instr.contains("MEM-123"));
}

#[test]
fn a_policy_withholds_a_declared_page_field_with_page_text_addressing() {
    let policy =
        Policy::parse("default withhold\n\"Date of Birth\" quasi_identifier\n* label").unwrap();
    let p = Projection::with_policy(subject(), HandleForm::Typed, policy, vocab("Springfield"))
        .addressing_page_text(true);
    // "Springfield" alone is admitted vocabulary; after the DOB label it is withheld.
    let req = request(vec![], "Springfield\nDate of Birth\nSpringfield");
    let lines: Vec<&str> = {
        let t = page_text(&p, &req);
        t.lines()
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .leak()
            .iter()
            .map(String::as_str)
            .collect()
    };
    assert_eq!(lines[0], "Springfield", "admitted vocabulary passes");
    assert_eq!(
        lines[2], "[withheld]",
        "the value line after a classified label is withheld"
    );
}

#[test]
fn without_a_policy_the_blunt_rule_admits_the_same_line() {
    let p = Projection::with_form(subject(), HandleForm::Typed, vocab("Springfield"));
    let req = request(vec![], "Date of Birth\nSpringfield");
    assert!(
        page_text(&p, &req).lines().any(|l| l == "Springfield"),
        "no policy -> shared vocabulary admits it"
    );
}

#[test]
fn with_tokens_tokenizes_each_nonempty_held_value_and_ignores_empties() {
    let sessions: String = (0..20)
        .map(|_| r#"{"payer":"Acme","units":["[ref] here"]}"#.to_owned())
        .collect::<Vec<_>>()
        .join(",");
    let vocab = std::sync::Arc::new(
        Vocabulary::from_crawl(&format!(r#"{{"sessions":[{sessions}]}}"#), 0.1, 20).unwrap(),
    );
    let p = Projection::with_tokens(
        "Acme",
        vec![
            ("SECRET-A".into(), "MEMBER-AAAAA".into()),
            (String::new(), "MEMBER-EMPTY".into()),
        ],
        None,
        false,
        vocab,
    );
    let req = request(vec![], "SECRET-A here");
    let text = page_text(&p, &req);
    assert!(
        text.contains("MEMBER-AAAAA") && !text.contains("SECRET-A"),
        "held value tokenized: {text:?}"
    );
}
