//! In a synthetic staff directory, each office and shift is shared by two people. Looking at
//! both attributes together singles out each person. The k-anonymity check reports the smallest
//! group with the same displayed attributes. Compare showing both attributes with showing only
//! the office.
//!
//! Run: `cargo run -p veil --example 02_kanon`

use std::collections::BTreeMap;

use veil::Cohort;

fn record(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn report(label: &str, attributes: &[&str], records: Vec<BTreeMap<String, String>>) {
    let cohort = Cohort::new(
        attributes.iter().map(|s| (*s).to_owned()).collect(),
        records,
    );
    let c = cohort.classes();
    println!(
        "{label}: min_k = {}, distinct classes = {}, unique = {}/{}",
        c.min_k, c.distinct, c.unique, c.total
    );
}

fn main() {
    // Each office and each shift has two staff. Each office-and-shift pair identifies one.
    let staff = || {
        vec![
            record(&[("office", "north"), ("shift", "early")]),
            record(&[("office", "north"), ("shift", "late")]),
            record(&[("office", "south"), ("shift", "early")]),
            record(&[("office", "south"), ("shift", "late")]),
        ]
    };

    report("by office and shift", &["office", "shift"], staff());
    report("by office alone", &["office"], staff());
}
