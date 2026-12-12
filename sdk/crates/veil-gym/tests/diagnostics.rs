//! The adapter wire payload and operator-facing diagnostics have different consumers.
use veil_adapter::Action;
use veil_projection::{Projection, Vocabulary};
use veil_vault::mint_handle;

#[test]
fn fill_diagnostics_exclude_the_value_but_wire_delivery_preserves_it() {
    let value = mint_handle("fixture");
    let fill = Action::Fill {
        handle: 7,
        value: value.clone(),
    };
    for diagnostic in [format!("{fill:?}"), format!("{fill:#?}")] {
        assert!(diagnostic.contains("Fill") && diagnostic.contains('7'));
        assert!(
            !diagnostic.contains(&value),
            "fill diagnostic contained a fixture value"
        );
    }
    assert_eq!(
        serde_json::to_value(fill).unwrap(),
        serde_json::json!({"op":"fill","handle":7,"value":value})
    );
}

#[test]
fn projection_diagnostics_exclude_registered_values_and_private_configuration() {
    let value = mint_handle("fixture");
    let payer = mint_handle("fixture-origin");
    let projection = Projection::with_tokens(
        payer.clone(),
        vec![(value.clone(), "MEMBER-ABCDE".into())],
        None,
        false,
        Vocabulary::default().into(),
    );
    for diagnostic in [format!("{projection:?}"), format!("{projection:#?}")] {
        assert!(diagnostic.contains("Projection"));
        assert!(
            !diagnostic.contains(&value) && !diagnostic.contains(&payer),
            "projection diagnostic contained fixture data"
        );
    }
}
