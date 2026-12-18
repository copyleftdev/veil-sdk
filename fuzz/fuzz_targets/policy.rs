#![no_main]

use libfuzzer_sys::fuzz_target;
use veil_policy::{Policy, Sensitivity, Treatment};

fuzz_target!(|input: &str| {
    // The corpus puts a field name on the first line and its policy on the rest.
    let (field, rules) = input.split_once('\n').unwrap_or(("", input));
    let Ok(policy) = Policy::parse(rules) else {
        return;
    };
    let classification = policy.classify(field);
    assert_eq!(classification.matched, classification.sensitivity.is_some());
    if classification.sensitivity == Some(Sensitivity::Sensitive) {
        assert_eq!(classification.treatment, Treatment::Withhold);
    }

    // Changing only the fallback must preserve matched fields, and close unmatched ones.
    let closed = Policy::parse(&format!("{rules}\ndefault withhold")).unwrap();
    let result = closed.classify(field);
    if classification.matched {
        assert_eq!(classification, result);
    } else {
        assert_eq!(result.treatment, Treatment::Withhold);
        assert!(!result.in_qi_set);
    }
});
