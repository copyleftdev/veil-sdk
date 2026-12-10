use proptest::prelude::*;
use std::collections::BTreeMap;
use veil_policy::{Cohort, Record};

fn rec(pairs: &[(&str, &str)]) -> Record {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn attrs(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn an_empty_cohort_is_vacuously_k_anonymous() {
    let c = Cohort::new(attrs(&["a"]), vec![]);
    assert_eq!(c.classes().min_k, 0);
    assert!(c.classes().is_k_anonymous(5));
}

#[test]
fn a_unique_quasi_identifier_tuple_is_re_identifiable() {
    let c = Cohort::new(
        attrs(&["payer", "codes"]),
        vec![
            rec(&[("payer", "p1"), ("codes", "D0120,D3310")]),
            rec(&[("payer", "p1"), ("codes", "D0120,D1110")]),
            rec(&[("payer", "p2"), ("codes", "D0120,D3310")]),
        ],
    );
    let classes = c.classes();
    assert_eq!(classes.min_k, 1);
    assert_eq!(classes.unique, 3);
    assert!(!classes.is_k_anonymous(2));
}

// E07's shape: procedures make everyone unique; coarsening to category does not help; only
// suppressing the procedure attribute entirely reaches k >= 2 (dropping to payer-only).
#[test]
fn coarsening_fails_where_suppression_succeeds() {
    let records = vec![
        rec(&[
            ("payer", "p1"),
            ("codes", "D0120,D3310"),
            ("cats", "diag,endo"),
            ("count", "2"),
        ]),
        rec(&[
            ("payer", "p1"),
            ("codes", "D0120,D2954"),
            ("cats", "diag,rest"),
            ("count", "2"),
        ]),
        rec(&[
            ("payer", "p2"),
            ("codes", "D1110,D4341"),
            ("cats", "prev,perio"),
            ("count", "2"),
        ]),
        rec(&[
            ("payer", "p2"),
            ("codes", "D0120,D3310"),
            ("cats", "diag,endo"),
            ("count", "2"),
        ]),
    ];
    let full = Cohort::new(attrs(&["payer", "codes"]), records.clone());
    assert_eq!(
        full.classes().min_k,
        1,
        "specific codes single everyone out"
    );

    let coarse = Cohort::new(attrs(&["payer", "cats"]), records.clone());
    assert_eq!(
        coarse.classes().min_k,
        1,
        "category multiset still unique within a payer"
    );

    let payer_only = Cohort::new(attrs(&["payer"]), records);
    assert_eq!(
        payer_only.classes().min_k,
        2,
        "dropping the procedure attribute reaches k>=2"
    );
}

#[test]
fn suppression_search_reports_the_attributes_it_had_to_drop() {
    let records = vec![
        rec(&[("payer", "p1"), ("codes", "D0120,D3310"), ("count", "2")]),
        rec(&[("payer", "p1"), ("codes", "D0120,D2954"), ("count", "2")]),
        rec(&[("payer", "p2"), ("codes", "D0120,D3310"), ("count", "3")]),
        rec(&[("payer", "p2"), ("codes", "D0120,D2954"), ("count", "3")]),
    ];
    let c = Cohort::new(attrs(&["payer", "codes", "count"]), records);
    assert!(!c.classes().is_k_anonymous(2));
    let s = c.suppress_to_reach(2);
    assert!(s.reached);
    assert!(
        s.suppressed.contains(&"codes".to_owned()),
        "the high-cardinality attribute must be dropped: {:?}",
        s.suppressed
    );
    assert!(s.result.min_k >= 2);
}

#[test]
fn suppression_reports_failure_rather_than_pretending() {
    // Every subject differs on payer alone: no suppression of other attributes can help, and
    // dropping payer too leaves one class of size n (k = n), so k=2 is reachable only by full
    // suppression here. With a single distinguishing attribute and a target above n, it fails.
    let records = vec![rec(&[("x", "a")]), rec(&[("x", "b")])];
    let c = Cohort::new(attrs(&["x"]), records);
    let s = c.suppress_to_reach(3); // impossible: only 2 subjects
    assert!(!s.reached);
    assert_eq!(
        s.result.min_k, 2,
        "after dropping x, both share the empty tuple"
    );
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    // min_k never exceeds the cohort size, and is >=1 for a non-empty cohort.
    #[test]
    fn min_k_is_bounded_by_cohort_size(rows in prop::collection::vec(("[a-c]", "[x-z]"), 1..30)) {
        let records: Vec<Record> = rows.iter().map(|(a, b)| BTreeMap::from([("a".to_owned(), a.clone()), ("b".to_owned(), b.clone())])).collect();
        let n = records.len();
        let c = Cohort::new(attrs(&["a", "b"]), records);
        let k = c.classes().min_k;
        prop_assert!(k >= 1 && k <= n);
    }

    // Suppressing an attribute can only keep or raise min_k (fewer distinctions, larger classes).
    #[test]
    fn dropping_an_attribute_never_lowers_min_k(rows in prop::collection::vec(("[a-d]", "[a-d]"), 1..40)) {
        let records: Vec<Record> = rows.iter().map(|(a, b)| BTreeMap::from([("a".to_owned(), a.clone()), ("b".to_owned(), b.clone())])).collect();
        let c = Cohort::new(attrs(&["a", "b"]), records);
        let both = c.classes_over(&attrs(&["a", "b"])).min_k;
        let one = c.classes_over(&attrs(&["a"])).min_k;
        prop_assert!(one >= both);
    }

    // Suppressing everything puts every subject in one class: k = n.
    #[test]
    fn full_suppression_yields_one_class(rows in prop::collection::vec("[a-e]", 1..25)) {
        let records: Vec<Record> = rows.iter().map(|a| BTreeMap::from([("a".to_owned(), a.clone())])).collect();
        let n = records.len();
        let c = Cohort::new(attrs(&["a"]), records);
        prop_assert_eq!(c.classes_over(&[]).min_k, n);
    }
}

#[test]
fn cohort_accessors_report_shape() {
    let c = Cohort::new(
        attrs(&["a", "b"]),
        vec![
            rec(&[("a", "1"), ("b", "2")]),
            rec(&[("a", "1"), ("b", "3")]),
        ],
    );
    assert_eq!(c.len(), 2);
    assert!(!c.is_empty());
    assert_eq!(c.attributes(), &["a".to_owned(), "b".to_owned()]);
    assert!(Cohort::new(attrs(&["a"]), vec![]).is_empty());
}

#[test]
fn greedy_drops_the_highest_min_k_attribute_first_and_minimally() {
    // Dropping `codes` alone reaches k=2; dropping `region` alone does not. Greedy must pick
    // `codes` first and stop after one drop.
    let records = vec![
        rec(&[("region", "n"), ("codes", "D1,D2")]),
        rec(&[("region", "n"), ("codes", "D3,D4")]),
        rec(&[("region", "s"), ("codes", "D1,D2")]),
        rec(&[("region", "s"), ("codes", "D3,D4")]),
    ];
    let c = Cohort::new(attrs(&["region", "codes"]), records);
    let s = c.suppress_to_reach(2);
    assert!(s.reached);
    assert_eq!(
        s.suppressed,
        vec!["codes".to_owned()],
        "exactly the high-cardinality attribute, once"
    );
    assert_eq!(s.result.min_k, 2);
}
