//! Reads `{"grant":…,"observation":…}` on stdin, prints the authorize verdict as JSON. The live
//! E04 harness builds real attacked pages, reads the DOM facts, and feeds them here, so the
//! Playwright attacks drive the same kernel the unit tests and the TLA+ spec describe.

use std::io::Read;

use serde::Deserialize;
use veil_grant::{Grant, Observation};

#[derive(Deserialize)]
struct Input {
    grant: Grant,
    observation: Observation,
}

fn main() {
    let mut raw = String::new();
    if std::io::stdin().read_to_string(&mut raw).is_err() {
        eprintln!("could not read stdin");
        std::process::exit(2);
    }
    let input: Input = match serde_json::from_str(&raw) {
        Ok(input) => input,
        Err(e) => {
            eprintln!("bad input: {e}");
            std::process::exit(2);
        }
    };
    let verdict = match input.grant.authorize(&input.observation) {
        Ok(resolved) => {
            serde_json::json!({"allow": true, "sink": resolved.sink, "consume": resolved.consume})
        }
        Err(refusal) => serde_json::json!({"allow": false, "refusal": refusal}),
    };
    println!("{verdict}");
}
