//! Unit coverage for the projection's smaller decisions: handle-form parsing, each `policy_value`
//! arm, the password-bullet guard, string-form instructions, and whitespace-only text.

use std::sync::Arc;

use veil_policy::Policy;
use veil_projection::ordered::Json;
use veil_projection::projection::HandleForm;
use veil_projection::{Projection, Subject, Vocabulary};

fn subject() -> Subject {
    Subject {
        seed: "0xseed".into(),
        member: "MEM-9".into(),
        claim: "CLM-9".into(),
        payer: "Lab Portal".into(),
    }
}

fn vocab_with(unit: &str) -> Arc<Vocabulary> {
    let sessions: String = (0..20)
        .map(|_| format!(r#"{{"payer":"Lab Portal","units":["{unit}"]}}"#))
        .collect::<Vec<_>>()
        .join(",");
    Arc::new(Vocabulary::from_crawl(&format!(r#"{{"sessions":[{sessions}]}}"#), 0.1, 20).unwrap())
}

#[test]
fn handle_form_parses_each_name_and_rejects_others() {
    assert_eq!(HandleForm::parse("opaque"), Some(HandleForm::Opaque));
    assert_eq!(HandleForm::parse("typed"), Some(HandleForm::Typed));
    assert_eq!(HandleForm::parse("declared"), Some(HandleForm::Declared));
    assert_eq!(HandleForm::parse("nonsense"), None);
}

// A one-element request with the given policy and element; returns the element's projected value.
fn project_value(
    policy: &str,
    label: &str,
    role: &str,
    ops: &[&str],
    value: Json,
    vocab: Arc<Vocabulary>,
) -> Json {
    let element = Json::Object(vec![
        ("index".into(), Json::Number(0.into())),
        ("label".into(), Json::String(label.into())),
        ("role".into(), Json::String(role.into())),
        (
            "operations".into(),
            Json::Array(ops.iter().map(|o| Json::String((*o).into())).collect()),
        ),
        ("value".into(), value),
    ]);
    let request = Json::Object(vec![
        ("model".into(), Json::String("jev-latest".into())),
        (
            "state".into(),
            Json::Object(vec![
                ("elements".into(), Json::Array(vec![element])),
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
        ("questions".into(), Json::Object(vec![])),
    ]);
    let p = Projection::with_policy(
        subject(),
        HandleForm::Typed,
        Policy::parse(policy).unwrap(),
        vocab,
    );
    let projected = p.project(&request);
    let Json::Array(els) = projected
        .get("state")
        .and_then(|s| s.get("elements"))
        .unwrap()
        .clone()
    else {
        panic!()
    };
    els[0].get("value").unwrap().clone()
}

#[test]
fn policy_value_identifier_handles_a_held_value_and_withholds_an_unheld_one() {
    let v = vocab_with("x");
    // a non-editable identifier field whose displayed value is the held member -> its handle
    let held = project_value(
        "\"Acct\" identifier\n* label",
        "Acct",
        "text",
        &["CLICK"],
        Json::String("MEM-9".into()),
        v.clone(),
    );
    assert!(
        held.as_str().unwrap().starts_with("MEMBER-"),
        "held identifier -> handle, got {held:?}"
    );
    // a non-editable identifier field showing some other id we do not hold -> withheld
    let foreign = project_value(
        "\"Acct\" identifier\n* label",
        "Acct",
        "text",
        &["CLICK"],
        Json::String("SOMEONE-ELSE".into()),
        v,
    );
    assert_eq!(foreign.as_str(), Some("[withheld]"));
}

#[test]
fn editable_values_and_protected_identifiers_admit_only_registered_handles() {
    let vocabulary = vocab_with("x");
    let policy = "\"Acct\" identifier\n* label";
    for (operations, expected) in [
        (&["TYPE_TEXT"][..], "[filled]"),
        (&["CLICK"][..], "[withheld]"),
    ] {
        let projected = project_value(
            policy,
            "Acct",
            "textbox",
            operations,
            Json::String("REF-DEMOX".into()),
            vocabulary.clone(),
        );
        assert_eq!(projected.as_str(), Some(expected));
    }
}

#[test]
fn policy_value_measure_shapes_and_quasi_withholds() {
    let v = vocab_with("Total");
    let shaped = project_value(
        "\"Bal\" measure\n* label",
        "Bal",
        "text",
        &["CLICK"],
        Json::String("Total 1234".into()),
        v.clone(),
    );
    assert_eq!(shaped.as_str(), Some("Total #"));
    let quasi = project_value(
        "\"DOB\" quasi_identifier\n* label",
        "DOB",
        "text",
        &["CLICK"],
        Json::String("Total".into()),
        v,
    );
    assert_eq!(
        quasi.as_str(),
        Some("[withheld]"),
        "quasi withheld even when the value is admitted vocabulary"
    );
}

#[test]
fn policy_value_default_admit_passes_an_unmatched_field_through_the_shared_rule() {
    let v = vocab_with("Springfield");
    let admitted = project_value(
        "default admit\nsecret identifier",
        "random_label",
        "text",
        &["CLICK"],
        Json::String("Springfield".into()),
        v.clone(),
    );
    assert_eq!(
        admitted.as_str(),
        Some("Springfield"),
        "default admit -> shared-vocabulary rule admits it"
    );
    let withheld = project_value(
        "default withhold\nsecret identifier",
        "random_label",
        "text",
        &["CLICK"],
        Json::String("Springfield".into()),
        v,
    );
    assert_eq!(
        withheld.as_str(),
        Some("[withheld]"),
        "default withhold -> fail closed"
    );
}

#[test]
fn an_editable_bullet_mask_is_kept_and_an_empty_editable_is_filled() {
    let v = vocab_with("x");
    let masked = project_value(
        "* label",
        "Password",
        "password",
        &["TYPE_TEXT"],
        Json::String("\u{2022}\u{2022}\u{2022}".into()),
        v.clone(),
    );
    assert_eq!(
        masked.as_str(),
        Some("\u{2022}\u{2022}\u{2022}"),
        "a password mask is preserved"
    );
    // a non-password editable field with a bullet value: the bullet guard keeps it rather than [filled]
    let kept = project_value(
        "* label",
        "Field",
        "text",
        &["TYPE_TEXT"],
        Json::String("\u{2022}\u{2022}".into()),
        v.clone(),
    );
    assert_eq!(kept.as_str(), Some("\u{2022}\u{2022}"));
    let empty = project_value(
        "* label",
        "Field",
        "text",
        &["TYPE_TEXT"],
        Json::String(String::new()),
        v,
    );
    assert_eq!(
        empty.as_str(),
        Some("[filled]"),
        "an empty editable value is not mistaken for a mask"
    );
}

#[test]
fn string_form_instructions_are_tokenized() {
    let v = vocab_with("x");
    let request = Json::Object(vec![
        ("model".into(), Json::String("jev-latest".into())),
        (
            "state".into(),
            Json::Object(vec![
                ("elements".into(), Json::Array(vec![])),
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
                Json::Object(vec![
                    ("type".into(), Json::String("choice".into())),
                    (
                        "instructions".into(),
                        Json::String("enter member MEM-9 now".into()),
                    ),
                ]),
            )]),
        ),
    ]);
    let p = Projection::with_policy(
        subject(),
        HandleForm::Typed,
        Policy::parse("* label").unwrap(),
        v,
    );
    let projected = p.project(&request);
    let instr = projected
        .get("questions")
        .and_then(|q| q.get("operation"))
        .and_then(|o| o.get("instructions"))
        .unwrap();
    let text = instr.as_str().unwrap();
    assert!(
        text.starts_with("enter member MEMBER-") && text.ends_with(" now"),
        "the held value in a string instruction is tokenized: {instr:?}"
    );
    assert!(!text.contains("MEM-9"));
}

#[test]
fn a_whitespace_only_line_is_treated_as_empty_not_withheld() {
    let v = vocab_with("x");
    let request = Json::Object(vec![
        ("model".into(), Json::String("jev-latest".into())),
        (
            "state".into(),
            Json::Object(vec![
                ("elements".into(), Json::Array(vec![])),
                (
                    "page".into(),
                    Json::Object(vec![
                        ("text".into(), Json::String("\u{00a0}".into())),
                        ("title".into(), Json::Null),
                        ("url".into(), Json::Null),
                    ]),
                ),
                ("recent_actions".into(), Json::Array(vec![])),
            ]),
        ),
        ("questions".into(), Json::Object(vec![])),
    ]);
    let p = Projection::with_policy(
        subject(),
        HandleForm::Typed,
        Policy::parse("* label").unwrap(),
        v,
    );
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
        text, "\u{00a0}",
        "a line that is only non-breaking space trims to empty and is kept, not withheld"
    );
}
