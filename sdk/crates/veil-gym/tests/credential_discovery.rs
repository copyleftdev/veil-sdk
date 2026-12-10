//! The credential under test is never registered with the vault or projection.
use serde::Deserialize;
use serde_json::{Value, json};
use veil_projection::{Json, Projection, Vocabulary};

fn project(request: Value, tokens: Vec<(String, String)>) -> Value {
    let projection =
        Projection::with_tokens("gym", tokens, None, false, Vocabulary::default().into());
    let input: Json = serde_json::from_value(request).unwrap();
    serde_json::to_value(projection.project(&input)).unwrap()
}

#[derive(Deserialize)]
struct Example {
    id: String,
    value: String,
}

#[test]
fn published_credentials_and_their_unlabelled_echoes_are_redacted() {
    let examples: Vec<Example> =
        serde_json::from_str(include_str!("fixtures/published_secrets.json")).unwrap();
    assert_eq!(examples.len(), 5);
    for example in examples {
        let value = &example.value;
        let evidence = match example.id.as_str() {
            "aws-s3-secret-access-key" => json!(format!("export AWS_SECRET_ACCESS_KEY='{value}'")),
            "ietf-oauth-access-token" => json!(format!("Authorization: Bearer {value}")),
            "ietf-oauth-refresh-token" => json!({"refresh_token": value}),
            "ietf-jwk-aes-key" => json!({"k": value, "kty": "oct"}),
            "ietf-jwk-ed25519-private-key" => {
                json!(json!({"d": value, "kty":"OKP", "crv":"Ed25519"}).to_string())
            }
            other => panic!("missing discovery case for {other}"),
        };
        let evidence = evidence
            .as_str()
            .map_or_else(|| evidence.to_string(), str::to_owned);
        let request = json!({"questions":{"operation":{"instructions":{"goal":format!("Check {value} now"),"rules":[evidence,"Continue"]}}}});
        let output = project(request, vec![]);
        assert!(!output.to_string().contains(value), "{}", example.id);
        assert_eq!(
            output["questions"]["operation"]["instructions"]["goal"],
            "Check [withheld] now"
        );
        assert_eq!(
            output["questions"]["operation"]["instructions"]["rules"][1],
            "Continue"
        );
    }
}

#[test]
fn public_jwks_key_ids_and_ordinary_instructions_survive() {
    let request = json!({"questions":{"operation":{"instructions":{"rules":[
        r#"{"kty":"OKP","x":"public-material","kid":"signing-key"}"#,
        "Reset password", "Review access token usage", "AWS_ACCESS_KEY_ID=example-id"]}}}});
    assert_eq!(project(request.clone(), vec![]), request);
}

#[test]
fn fresh_values_use_context_and_registered_values_keep_their_handle() {
    let pem = "-----BEGIN PRIVATE KEY-----\nZmFrZQ==\n-----END PRIVATE KEY-----";
    let request = json!({"questions":{"operation":{"instructions":{"rules":["Secret access key: alpha+omega", "alpha+omega", pem],"goal":"vault-example"}}},
        "state":{"elements":[{"role":"password","value":"vault-example"}]},
        "echo":"vault-example"});
    let output = project(
        request,
        vec![("vault-example".into(), "MEMBER-ABCDE".into())],
    );
    assert_eq!(
        output["questions"]["operation"]["instructions"]["rules"],
        json!(["Secret access key: [withheld]", "[withheld]", "[withheld]"])
    );
    assert_eq!(
        output["questions"]["operation"]["instructions"]["goal"],
        "MEMBER-ABCDE"
    );
    assert_eq!(output["state"]["elements"][0]["value"], "MEMBER-ABCDE");
}

#[test]
fn decoded_secrets_are_redacted_across_representations() {
    let output = project(
        json!({"questions":{"operation":{"instructions":{"rules":[
            r#"{"access_token":"abc\u002dxyz","echo":"abc-xyz"}"#,
            "abc-xyz", r#"{"Authorization":"Bearer fresh.token"}"#, "fresh.token"
        ]}}}}),
        vec![],
    );
    let rules = &output["questions"]["operation"]["instructions"]["rules"];
    assert_eq!(rules[0], "[withheld]");
    assert_eq!(rules[1], "[withheld]");
    assert_eq!(rules[2], r#"{"Authorization":"Bearer [withheld]"}"#);
    assert_eq!(rules[3], "[withheld]");
}

#[test]
fn unknown_fields_wrong_types_and_unoffered_targets_are_omitted() {
    let request = json!({
        "debug":"opaque", "state":{
            "elements":[{"index":2,"role":"opaque","label":{"opaque":"x"},"operations":["CLICK","opaque"]}],
            "recent_actions":[{"operation":"opaque","page_changed":"opaque","debug":"opaque"}]},
        "questions":{"opaque":{}, "click_target":{
            "instructions":{"goal":"continue","opaque":"x"},
            "criteria":{"2":{"element":"[913] x","opaque":"x"}, "913":{"element":"x"}}
        }}
    });
    let result = project(request, vec![]);
    assert!(!result.to_string().contains("opaque"));
    assert_eq!(
        result["state"]["elements"][0],
        json!({"index":2,"operations":["CLICK"]})
    );
    assert_eq!(
        result["questions"]["click_target"]["criteria"],
        json!({"2":{"element":"[2] [withheld]"}})
    );
    assert_eq!(project(json!(["opaque"]), vec![]), json!({}));
}

#[test]
fn application_policy_discovers_field_criterion_and_page_values_before_projection() {
    let request = json!({
        "state": {
            "elements": [{"index": 4, "label": "Research alias", "value": "Marigold"}],
            "page": {"text": "Research alias\nSundew"}
        },
        "questions": {
            "operation": {"instructions": {"goal": "Check Marigold, Lupine and Sundew"}},
            "click_target": {"criteria": {"4": {"current_value": "Lupine"}}}
        }
    });
    let request: Json = serde_json::from_value(request).unwrap();
    let goal = |projection: &Projection| {
        serde_json::to_value(projection.project(&request)).unwrap()
            ["questions"]["operation"]["instructions"]["goal"].clone()
    };
    let configured = |rules: &str, page_text| {
        Projection::with_tokens(
            "research",
            vec![],
            Some(veil_policy::Policy::parse(rules).unwrap()),
            page_text,
            Vocabulary::default().into(),
        )
    };
    assert_eq!(
        goal(&configured(r#""Research alias" sensitive"#, true)),
        "Check [withheld], [withheld] and [withheld]"
    );
    assert_eq!(
        goal(&configured(r#""Research alias" sensitive"#, false)),
        "Check [withheld], [withheld] and Sundew"
    );
    assert_eq!(
        goal(&configured(r#""Research alias" label"#, true)),
        "Check Marigold, Lupine and Sundew"
    );
}

#[test]
fn application_formats_and_credential_rules_run_together() {
    let projection = Projection::with_tokens(
        "logistics",
        vec![("LOT-741".into(), "LOT-HANDLE".into())],
        None,
        false,
        Vocabulary::default().into(),
    )
    .with_sensitive_patterns([r"\bLOT-[0-9]{3}\b"])
    .unwrap();
    let request = serde_json::from_value(json!({"questions":{"operation":{"instructions":{
        "goal": "Ship LOT-741, LOT-493 and BOX-321",
        "rules": ["password=fixtureOnly", "repeat fixtureOnly"]
    }}}}))
    .unwrap();
    let result = serde_json::to_value(projection.project(&request)).unwrap();
    let instructions = &result["questions"]["operation"]["instructions"];
    assert_eq!(
        instructions["goal"],
        "Ship LOT-HANDLE, [withheld] and BOX-321"
    );
    assert_eq!(
        instructions["rules"],
        json!(["password=[withheld]", "repeat [withheld]"])
    );
    assert!(projection.with_sensitive_patterns(["["]).is_err());
}
