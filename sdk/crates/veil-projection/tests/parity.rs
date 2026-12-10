//! The Rust projection must reproduce the one E03 licensed, request for request: same strings,
//! same key order. The fixture is `export-parity.mjs` over every fourth recorded request.

use std::sync::Arc;

use serde::Deserialize;
use veil_projection::ordered::Json;
use veil_projection::{Projection, Subject, Vocabulary};

const CRAWL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/crawl.json");
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/template10.json"
);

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

fn projection(vocabulary: &Arc<Vocabulary>, w: Walk) -> Projection {
    Projection::new(
        Subject {
            seed: w.seed,
            member: w.member,
            claim: w.claim,
            payer: w.payer,
        },
        vocabulary.clone(),
    )
}

#[test]
fn every_fixture_request_projects_exactly_as_the_licensed_harness_did() {
    let vocabulary = vocabulary();
    let cases = cases();
    assert_eq!(cases.len(), 112);
    let mut withheld = 0;
    for (i, case) in cases.into_iter().enumerate() {
        let got = projection(&vocabulary, case.walk).project(&case.request);
        let text = serde_json::to_string(&got).unwrap();
        withheld += text.matches("[withheld]").count();
        assert_eq!(
            text,
            serde_json::to_string(&case.projected).unwrap(),
            "case {i}"
        );
    }
    assert!(withheld > 0, "the fixture must exercise withholding");
}

#[test]
fn a_projection_with_nothing_admitted_still_offers_every_option() {
    let empty = Arc::new(Vocabulary::from_crawl(r#"{"sessions":[]}"#, 0.1, 20).unwrap());
    for case in cases().into_iter().take(40) {
        let options = |j: &Json| -> Vec<String> {
            let Some(Json::Object(heads)) = j.get("questions") else {
                panic!()
            };
            heads
                .iter()
                .flat_map(|(h, q)| match q.get("criteria") {
                    Some(Json::Object(o)) => o.iter().map(|(k, _)| format!("{h}/{k}")).collect(),
                    _ => Vec::new(),
                })
                .collect()
        };
        let before = options(&case.request);
        let after = options(&projection(&empty, case.walk).project(&case.request));
        assert_eq!(before, after);
    }
}

#[test]
fn the_parity_check_can_fail() {
    let strict = Arc::new(
        Vocabulary::from_crawl(&std::fs::read_to_string(CRAWL).unwrap(), 0.5, 20).unwrap(),
    );
    let differs = cases().into_iter().any(|case| {
        let expected = serde_json::to_string(&case.projected).unwrap();
        serde_json::to_string(&projection(&strict, case.walk).project(&case.request)).unwrap()
            != expected
    });
    assert!(
        differs,
        "a 50% threshold must disagree with the licensed 10% somewhere"
    );
}

mod forms {
    use super::*;
    use veil_projection::projection::HandleForm;

    fn check(form: HandleForm, fixture: &str) {
        let vocabulary = vocabulary();
        let cases: Vec<Case> =
            serde_json::from_str(&std::fs::read_to_string(fixture).unwrap()).unwrap();
        assert_eq!(cases.len(), 112);
        for (i, case) in cases.into_iter().enumerate() {
            let p = veil_projection::Projection::with_form(
                veil_projection::Subject {
                    seed: case.walk.seed,
                    member: case.walk.member,
                    claim: case.walk.claim,
                    payer: case.walk.payer,
                },
                form,
                vocabulary.clone(),
            );
            assert_eq!(
                serde_json::to_string(&p.project(&case.request)).unwrap(),
                serde_json::to_string(&case.projected).unwrap(),
                "{form:?} case {i}"
            );
        }
    }

    #[test]
    fn typed_matches_the_licensed_harness() {
        check(
            HandleForm::Typed,
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/typed.json"),
        );
    }

    #[test]
    fn declared_matches_the_licensed_harness() {
        check(
            HandleForm::Declared,
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/declared.json"),
        );
    }
}
