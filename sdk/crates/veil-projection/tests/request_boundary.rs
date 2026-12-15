//! Check the exact JSON a judge receives, including the public controls it still needs.
use serde_json::{Value, json};
use veil_policy::Policy;
use veil_projection::{Projection, Vocabulary};

fn projection(policy: Option<Policy>) -> Projection {
    Projection::with_tokens(
        "fixture-origin",
        vec![("registered-fixture".into(), "HANDLE-ALPHA".into())],
        policy,
        false,
        Vocabulary::default().into(),
    )
}

fn project(projection: &Projection, request: Value) -> Value {
    serde_json::to_value(projection.project(&serde_json::from_value(request).unwrap())).unwrap()
}

#[test]
fn credential_evidence_redacts_matching_echoes_across_the_request() {
    let p = projection(None);
    let request = json!({
        "state":{"elements":[
            {"role":"textbox","label":"Client_Secret","value":"registered-fixture"},
            {"role":"password","label":"Account","value":"private-field"}
        ]},
        "questions":{"operation":{"instructions":{"rules":[
            r#"{"kty":"oct","k":"private-jwk","kid":"public-key-id"}"#,
            r#"{"access_token":"private\u002dtoken"}"#,
            "Review public-key-id, registered-fixture, private-field, private-jwk and private-token"
        ]}}}
    });
    let result = project(&p, request);
    let rules = &result["questions"]["operation"]["instructions"]["rules"];
    assert_eq!(
        rules,
        &json!([
            r#"{"kty":"oct","k":"[withheld]","kid":"public-key-id"}"#,
            "[withheld]",
            "Review public-key-id, HANDLE-ALPHA, [withheld], [withheld] and [withheld]"
        ])
    );
}

#[test]
fn only_a_checkable_field_can_supply_the_public_on_marker() {
    for (label, policy) in [
        ("API-key", None),
        (
            "Dispatch alias",
            Some(Policy::parse(r#""Dispatch alias" sensitive"#).unwrap()),
        ),
    ] {
        let p = projection(policy);
        for (role, value, expected) in [
            ("radio", "on", "echo on"),
            ("checkbox", "on", "echo on"),
            ("textbox", "on", "echo [withheld]"),
            ("checkbox", "custom", "echo [withheld]"),
            ("textbox", "custom", "echo [withheld]"),
        ] {
            let result = project(
                &p,
                json!({
                    "model": format!("echo {value}"),
                    "state":{"elements":[{"role":role,"label":label,"value":value}]}
                }),
            );
            assert_eq!(result["model"], expected, "{role} / {label} / {value}");
        }
    }
}

#[test]
fn private_criterion_uses_all_field_roles_bound_to_its_index() {
    let p = projection(Some(
        Policy::parse(r#""Dispatch alias" sensitive"#).unwrap(),
    ));
    for (roles, value, expected) in [
        (vec!["checkbox"], "on", "echo on"),
        (vec!["checkbox", "radio"], "on", "echo on"),
        (vec!["radio", "textbox"], "on", "echo [withheld]"),
        (vec!["textbox", "radio"], "on", "echo [withheld]"),
        (vec!["checkbox"], "custom", "echo [withheld]"),
    ] {
        let elements: Vec<_> = roles
            .iter()
            .map(|role| {
                json!({
                    "index":7,"role":role,"label":"Dispatch alias"
                })
            })
            .collect();
        let result = project(
            &p,
            json!({
                "model":format!("echo {value}"),
                "state":{"elements":elements},
                "questions":{"click_target":{"criteria":{"7":{"current_value":value}}}}
            }),
        );
        assert_eq!(result["model"], expected, "{roles:?} / {value}");
    }
}

#[test]
fn credential_matching_an_option_key_removes_only_that_option() {
    let result = project(
        &projection(None),
        json!({
            "state":{"elements":[{"index":71,"role":"password","value":"71"},{"index":84}]},
            "questions":{"click_target":{"criteria":{"71":{"element":"[71] Private"},"84":{}}}}
        }),
    );
    assert_eq!(
        result["questions"]["click_target"]["criteria"],
        json!({"84":{}})
    );
}

#[test]
fn password_criterion_masks_plaintext_and_preserves_safe_representations() {
    let p = projection(None);
    for (current, expected) in [
        ("fixture-plaintext", "[withheld]"),
        ("HANDLE-ALPHA", "HANDLE-ALPHA"),
        ("<secret>", "<secret>"),
        ("••••", "••••"),
        ("[withheld]", "[withheld]"),
    ] {
        let result = project(
            &p,
            json!({
                "state":{"elements":[{"index":3,"role":"password"}]},
                "questions":{"type_text_target":{"criteria":{"3":{"current_value":current}}}}
            }),
        );
        assert_eq!(
            result["questions"]["type_text_target"]["criteria"]["3"]["current_value"],
            expected
        );
    }
}

#[test]
fn placeholders_never_become_credentials_in_unrelated_instructions() {
    let result = project(
        &projection(None),
        json!({
            "state":{"elements":[{"role":"password","value":"<secret>"}]},
            "questions":{"operation":{"instructions":{"goal":"Keep the <secret> placeholder"}}}
        }),
    );
    assert_eq!(
        result["questions"]["operation"]["instructions"]["goal"],
        "Keep the <secret> placeholder"
    );
}

#[test]
fn control_state_and_observation_indices_have_exact_protocol_types() {
    let result = project(
        &projection(None),
        json!({"state":{
            "elements":[
                {"index":u32::MAX,"checked":"mixed","selected":true,"focused":false,
                 "form_state":{"required":true,"valid":false,"value_missing":true,"message":"private"}},
                {"index":4_294_967_296_u64,"checked":true,"selected":"true","form_state":{"valid":1}},
                {"index":-1,"checked":false,"focused":"false"},{"index":"2"},{"index":1.5}
            ],
            "recent_actions":[{"page_changed":false},{"page_changed":"false"}]
        }}),
    );
    assert_eq!(
        result["state"]["elements"],
        json!([
            {"index":u32::MAX,"checked":"mixed","selected":true,"focused":false,
             "form_state":{"required":true,"valid":false,"value_missing":true}},
            {"checked":true,"form_state":{}},{"checked":false},{},{}
        ])
    );
    assert_eq!(
        result["state"]["recent_actions"],
        json!([{"page_changed":false},{}])
    );
}

#[test]
fn debug_reports_the_token_count_without_printing_configuration() {
    let diagnostic = format!("{:?}", projection(None));
    assert!(diagnostic.contains("registered_tokens: 1"));
    for private in ["registered-fixture", "fixture-origin", "HANDLE-ALPHA"] {
        assert!(!diagnostic.contains(private));
    }
}
