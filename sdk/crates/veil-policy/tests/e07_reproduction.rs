//! The crate must reproduce E07's finding on E07's own data: with a policy that admits procedure
//! codes as reference codes but marks them into the QI set, the cohort of 60 members is not
//! k-anonymous — every member is unique under (payer, procedure set) — and the suppression search
//! confirms only dropping the procedure attribute reaches k >= 2. This ties the primitive to the
//! experiment that justified building it.

use std::collections::BTreeMap;
use veil_policy::{Cohort, Policy, Record, Sensitivity};

#[derive(serde::Deserialize)]
struct Members {
    members: Vec<Member>,
}
#[derive(serde::Deserialize)]
struct Member {
    payer: String,
    claims: Vec<Claim>,
}
#[derive(serde::Deserialize)]
struct Claim {
    lines: Vec<Line>,
}
#[derive(serde::Deserialize)]
struct Line {
    code: String,
}

const POLICY: &str = "
default withhold
member_id      identifier
*_cents        measure
patient_name   quasi_identifier
cdt_code       reference_code qi
payer_name     label
";

fn members() -> Vec<Member> {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/e07-members.json"
    ))
    .unwrap();
    serde_json::from_str::<Members>(&raw).unwrap().members
}

fn record(m: &Member) -> Record {
    let mut codes: Vec<String> = m
        .claims
        .iter()
        .flat_map(|c| c.lines.iter().map(|l| l.code.clone()))
        .collect();
    codes.sort();
    BTreeMap::from([
        ("payer_name".to_owned(), m.payer.clone()),
        ("cdt_code".to_owned(), codes.join(",")),
    ])
}

#[test]
fn the_policy_admits_procedures_yet_keeps_them_in_the_qi_set() {
    let p = Policy::parse(POLICY).unwrap();
    let c = p.classify("cdt_code");
    assert_eq!(c.sensitivity, Some(Sensitivity::ReferenceCode));
    assert!(
        c.in_qi_set,
        "E07: the admitted procedure code still counts toward re-identification"
    );
    // the QI set the cohort reasons over, derived from the policy
    let fields = ["payer_name", "cdt_code", "member_id", "submitted_cents"]
        .map(String::from)
        .to_vec();
    let qi: Vec<&String> = p.qi_fields(&fields);
    assert!(qi.iter().any(|f| *f == "cdt_code"));
    assert!(
        !qi.iter().any(|f| *f == "member_id"),
        "a handled identifier is not a quasi-identifier"
    );
}

#[test]
fn the_procedure_set_re_identifies_every_member_and_only_suppression_fixes_it() {
    let ms = members();
    assert_eq!(ms.len(), 60);
    let records: Vec<Record> = ms.iter().map(record).collect();

    let qi = Cohort::new(
        vec!["payer_name".to_owned(), "cdt_code".to_owned()],
        records.clone(),
    );
    let classes = qi.classes();
    assert_eq!(
        classes.min_k, 1,
        "E07: everyone is unique under (payer, procedure set)"
    );
    assert_eq!(classes.unique, 60);
    assert!(!classes.is_k_anonymous(2));

    // payer alone is k-anonymous (8 payers, 60 members) — only full suppression of the procedure
    // attribute reaches k, exactly E07's result.
    let payer_only = Cohort::new(vec!["payer_name".to_owned()], records.clone());
    assert!(payer_only.classes().min_k >= 2);

    let s = qi.suppress_to_reach(2);
    assert!(s.reached);
    assert_eq!(
        s.suppressed,
        vec!["cdt_code".to_owned()],
        "the useful clinical content is the quasi-identifier that must go"
    );
}
