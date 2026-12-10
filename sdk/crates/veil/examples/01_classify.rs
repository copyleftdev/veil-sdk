//! Declare what is sensitive, and let the policy type a field. The sensitivity DSL is pure and
//! synchronous: no browser, no model, no async. "What is sensitive is up to the beholder", so you
//! write the rules; VEIL applies them the same way every time.
//!
//! Run: `cargo run -p veil --example 01_classify`

use veil::Policy;

fn main() {
    // Each line is `<pattern> <type> [qi]`. The default applies to anything unmatched. A
    // reference_code marked `qi` is admitted to the model yet still counts toward re-identification.
    let policy = Policy::parse(
        "\
default withhold
\"Case reference\" identifier
\"Office location\" quasi_identifier
\"Service code\" reference_code qi
\"Queue name\" label
",
    )
    .expect("the policy parses");

    for field in [
        "Case reference",
        "Office location",
        "Service code",
        "Queue name",
        "Mystery Field",
    ] {
        let c = policy.classify(field);
        let kind = c
            .sensitivity
            .map_or("<default: withheld>", veil::Sensitivity::as_str);
        let qi = if c.in_qi_set {
            " [counts toward re-identification]"
        } else {
            ""
        };
        println!("{field:<16} -> {kind}{qi}");
    }
}
