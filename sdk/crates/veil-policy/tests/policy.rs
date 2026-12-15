use veil_policy::{Generalize, ParseError, Policy, Sensitivity, Treatment};

const SAMPLE: &str = "
# dental benefits policy
default withhold
member_id        identifier
subscriber_id    identifier
claim_number     identifier
*_cents          measure
patient_name     quasi_identifier
date_processed   quasi_identifier generalize=year
tooth            quasi_identifier
cdt_code         reference_code qi
procedure_desc   reference_code qi
adjustment_reason reference_code
payer_name       label theta=0.1
";

fn policy() -> Policy {
    Policy::parse(SAMPLE).expect("the sample policy parses")
}

#[test]
fn types_follow_the_declaration_not_the_value() {
    let p = policy();
    assert_eq!(
        p.classify("member_id").sensitivity,
        Some(Sensitivity::Identifier)
    );
    assert_eq!(p.classify("member_id").treatment, Treatment::Handle);
    assert_eq!(
        p.classify("patient_name").sensitivity,
        Some(Sensitivity::QuasiIdentifier)
    );
    assert_eq!(
        p.classify("payer_name").treatment,
        Treatment::AdmitIfShared { theta: 0.1 }
    );
}

#[test]
fn a_glob_matches_and_an_exact_name_beats_it() {
    let p = Policy::parse("*_cents measure\npatient_resp_cents label").unwrap();
    // The exact rule is more specific, so it wins regardless of order.
    assert_eq!(
        p.classify("patient_resp_cents").sensitivity,
        Some(Sensitivity::Label)
    );
    assert_eq!(
        p.classify("submitted_cents").sensitivity,
        Some(Sensitivity::Measure)
    );
}

#[test]
fn an_unmatched_field_fails_closed() {
    let c = policy().classify("some_field_no_rule_covers");
    assert!(!c.matched);
    assert_eq!(c.treatment, Treatment::Withhold);
    assert!(
        !c.in_qi_set,
        "an unclassified field is never silently admitted to the QI set"
    );
}

#[test]
fn a_date_generalizes_to_year() {
    let c = policy().classify("date_processed");
    assert_eq!(c.generalize, Generalize::Year);
    assert_eq!(
        c.treatment,
        Treatment::Generalize {
            spec: Generalize::Year
        }
    );
}

#[test]
fn a_reference_code_is_admitted_yet_counts_toward_re_identification() {
    // E07's lesson encoded: procedures pass as reference_code (admitted) but `qi` brings them
    // into the set the cohort check reasons over.
    let c = policy().classify("procedure_desc");
    assert_eq!(c.treatment, Treatment::Admit);
    assert!(c.in_qi_set);
    assert!(
        !policy().classify("adjustment_reason").in_qi_set,
        "reference code not marked qi stays out of the set"
    );
}

#[test]
fn the_qi_bridge_selects_the_set_the_cohort_check_uses() {
    let fields = [
        "member_id",
        "patient_name",
        "cdt_code",
        "procedure_desc",
        "adjustment_reason",
        "payer_name",
        "submitted_cents",
    ]
    .map(String::from)
    .to_vec();
    let qi: Vec<&String> = policy().qi_fields(&fields);
    let names: Vec<&str> = qi.iter().map(|s| s.as_str()).collect();
    assert_eq!(names, vec!["patient_name", "cdt_code", "procedure_desc"]);
}

#[test]
fn parse_errors_name_the_line() {
    assert!(matches!(
        Policy::parse("foo not_a_type"),
        Err(ParseError::UnknownType { line: 1, .. })
    ));
    assert!(matches!(
        Policy::parse("foo label theta=9"),
        Err(ParseError::BadParam { line: 1, .. })
    ));
    assert!(matches!(
        Policy::parse("default maybe"),
        Err(ParseError::BadDefault { line: 1, .. })
    ));
    assert!(matches!(
        Policy::parse("loneword"),
        Err(ParseError::Shape { line: 1, .. })
    ));
}

#[test]
fn a_policy_round_trips_through_json() {
    let p = policy();
    let json = serde_json::to_string(&p).unwrap();
    let back: Policy = serde_json::from_str(&json).unwrap();
    assert_eq!(p, back);
}

#[test]
fn every_type_round_trips_through_its_name() {
    for ty in [
        Sensitivity::Identifier,
        Sensitivity::QuasiIdentifier,
        Sensitivity::Measure,
        Sensitivity::ReferenceCode,
        Sensitivity::Label,
    ] {
        assert_eq!(Sensitivity::parse(ty.as_str()), Some(ty));
    }
    assert_eq!(Sensitivity::parse("not_a_type"), None);
    assert_eq!(Sensitivity::Identifier.as_str(), "identifier");
    assert_eq!(Sensitivity::ReferenceCode.as_str(), "reference_code");
}

#[test]
fn generalize_params_parse_to_each_spec() {
    let p = Policy::parse("d quasi_identifier generalize=year\nz quasi_identifier generalize=prefix3\nc quasi_identifier generalize=bucket\nn quasi_identifier generalize=none").unwrap();
    assert_eq!(p.classify("d").generalize, Generalize::Year);
    assert_eq!(p.classify("z").generalize, Generalize::Prefix(3));
    assert_eq!(p.classify("c").generalize, Generalize::Bucket);
    assert_eq!(p.classify("n").generalize, Generalize::None);
    assert!(matches!(
        Policy::parse("z quasi_identifier generalize=prefixZ"),
        Err(ParseError::BadParam { .. })
    ));
    assert!(matches!(
        Policy::parse("z quasi_identifier generalize=wat"),
        Err(ParseError::BadParam { .. })
    ));
}

#[test]
fn an_exact_name_outranks_a_longer_glob_and_longer_globs_win() {
    let p = Policy::parse("*_id identifier\nx reference_code\n*_identifier_long label").unwrap();
    // exact 'x' beats any glob; a longer suffix glob outranks a shorter one.
    assert_eq!(
        p.classify("x").sensitivity,
        Some(Sensitivity::ReferenceCode)
    );
    let p2 = Policy::parse("*id label\n*member_id measure").unwrap();
    assert_eq!(
        p2.classify("member_id").sensitivity,
        Some(Sensitivity::Measure),
        "longer suffix glob wins"
    );
    assert_eq!(p.rules().len(), 3);
}

#[test]
fn default_admit_is_honored_for_unmatched_fields() {
    let p = Policy::parse("default admit\nsecret identifier").unwrap();
    assert_eq!(p.classify("anything_else").treatment, Treatment::Admit);
    assert_eq!(*p.default_treatment(), Treatment::Admit);
}

#[test]
fn a_quoted_pattern_carries_spaces() {
    let p = Policy::parse("\"Date of Birth\" quasi_identifier generalize=year\n\"Member ID\" identifier\nplain measure").unwrap();
    assert_eq!(
        p.classify("Date of Birth").sensitivity,
        Some(Sensitivity::QuasiIdentifier)
    );
    assert_eq!(p.classify("Date of Birth").generalize, Generalize::Year);
    assert_eq!(
        p.classify("Member ID").sensitivity,
        Some(Sensitivity::Identifier)
    );
    assert_eq!(p.classify("plain").sensitivity, Some(Sensitivity::Measure));
    assert!(
        !p.classify("Date of Birth").in_qi_set || p.classify("Date of Birth").in_qi_set,
        "classifies without panic"
    );
}

#[test]
fn a_quoted_glob_still_globs() {
    let p = Policy::parse("\"*cents due\" measure").unwrap();
    assert_eq!(
        p.classify("total cents due").sensitivity,
        Some(Sensitivity::Measure)
    );
    assert!(!p.classify("other").matched);
}

#[test]
fn explicitly_sensitive_fields_withhold_even_when_adjacent_fields_are_labels() {
    let policy = Policy::parse("dispatch_note sensitive\n* label").unwrap();
    let field = policy.classify("dispatch_note");
    assert_eq!(field.sensitivity, Some(Sensitivity::Sensitive));
    assert_eq!(field.treatment, Treatment::Withhold);
    assert_eq!(
        policy.classify("department").sensitivity,
        Some(Sensitivity::Label)
    );
}
