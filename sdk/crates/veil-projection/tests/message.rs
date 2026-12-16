//! Plaintext mail has a distinct schema and admission unit from a browser observation.
use serde_json::{Value, json};
use veil_projection::{Json, MessageVocabulary, Policy, Projection};

fn projection(
    config: Value,
    policy: Option<&str>,
    tokens: &[(&str, &str)],
    patterns: &[&str],
) -> Projection {
    Projection::with_tokens(
        "portal",
        tokens
            .iter()
            .map(|(v, h)| ((*v).into(), (*h).into()))
            .collect(),
        policy.map(|s| Policy::parse(s).unwrap()),
        false,
        std::sync::Arc::default(),
    )
    .with_sensitive_patterns(patterns)
    .unwrap()
    .with_message_vocabulary(&serde_json::from_value(config).unwrap())
    .unwrap()
}

fn inspect(p: &Projection, msg: Value) -> (Value, Value) {
    let msg: Json = serde_json::from_value(msg).unwrap();
    let (view, counts) = p.project_message(&msg);
    (
        serde_json::to_value(view).unwrap()["message"].clone(),
        json!(counts),
    )
}

#[test]
fn selects_fields_and_projects_in_order() {
    let config = json!({"words":[" Please ","pay","invoice","v42","x٤٢","rose","baker","café"],
                       "exclusions":["Rose Baker"]});
    let p = projection(config, None, &[], &[]);
    let request = json!({"state":{"page":"private"},"message":{
        "subject":"Please pay invoice v42—x٤٢!", "sender_name":"Please", "to":"pay",
        "body":"Rose BAKER hidden here, café 123.\nPlease pay.", "headers":{"secret":"café"}}});
    let view = p.project(&serde_json::from_value(request.clone()).unwrap());
    assert_eq!(
        json!(view),
        json!({"message":{"subject":"Please pay invoice v#—x#!",
        "body":"[withheld], café #.\nPlease pay."}})
    );
    assert_eq!(
        inspect(&p, request["message"].clone()).1,
        json!({"vocabulary":2,"exclusion":2})
    );
    let p = projection(
        json!({"words":["support"],"include_sender_name":true}),
        None,
        &[],
        &[],
    );
    assert_eq!(
        inspect(
            &p,
            json!({"sender_name":"Support","body":{"text":"Support"}})
        )
        .0,
        json!({"sender_name":"Support"})
    );
    assert_eq!(inspect(&p, Value::Null).0, json!({}));
}

#[test]
fn discovers_cross_field_echoes_even_when_words_are_admitted() {
    let p = projection(
        json!({"words":["confirm","name","silver","birch","pay","now","alias","team","key","password","spring","desk","at","example","test","blue","amber"]}),
        Some(
            "default withhold\nName sensitive\n\"Account (ID)\" sensitive\ninternal_* identifier\n*_alias quasi_identifier",
        ),
        &[("amber", "REF-TOKEN")],
        &["(?i)blue", "^"],
    );
    let (view, counts) = inspect(
        &p,
        json!({
        "subject":"silver birch spring amber blue",
        "body":"Confirm NAME: silver birch; pay now. password=spring. desk@example.test amber blue"}),
    );
    assert_eq!(
        view,
        json!({"subject":"[withheld] REF-TOKEN [withheld]",
        "body":"Confirm NAME: [withheld]; pay now. password=[withheld] REF-TOKEN [withheld]"})
    );
    assert_eq!(
        counts,
        json!({"label":2,"registered":2,"pattern":2,"address":1,"credential":2})
    );
    let (view, _) = inspect(
        &p,
        json!({"subject":"team","body":"internal_key is team, pay. user_alias=team\nnow"}),
    );
    assert_eq!(view["subject"], "[withheld]");
    assert!(view["body"].as_str().unwrap().ends_with("\nnow"));
    let (view, _) = inspect(
        &p,
        json!({"body":"Account (ID): silver birch; pay","subject":"birch silver birch"}),
    );
    assert_eq!(view["subject"], "birch [withheld]");
    let (view, _) = inspect(&p, json!({"body":"Name:\r\nsilver birch\npay"}));
    assert_eq!(view["body"], "Name:\r\n[withheld]\npay");
    let (view, counts) = inspect(&p, json!({"body":"Name:   ; pay password=!"}));
    assert_eq!(view["body"], "Name:   ; pay password=[withheld]");
    assert_eq!(counts, json!({"credential":1}));
}

#[test]
fn overlapping_and_adjacent_protected_spans() {
    let p = projection(
        json!({"words":["ok"]}),
        None,
        &[("abc", "REF-A"), ("cde", "REF-B"), ("fg", "REF-C")],
        &[],
    );
    let (view, counts) = inspect(&p, json!({"body":"ok abcdefg abcfg ok"}));
    assert_eq!(view["body"], "ok [withheld]REF-C REF-AREF-C ok");
    assert_eq!(counts, json!({"registered":4}));
}

#[test]
fn unusable_dictionary_fails_closed() {
    let p = projection(
        json!({"words":["","!","rose","two words"], "exclusions":["Rose"]}),
        None,
        &[],
        &[],
    );
    assert_eq!(
        inspect(&p, json!({"body":"234. 5!", "subject":""})),
        (
            json!({"body":"[withheld]","subject":""}),
            json!({"vocabulary":1})
        )
    );
    let v: MessageVocabulary = serde_json::from_value(json!({"exclusions":["private"]})).unwrap();
    assert_eq!(format!("{v:?}"), "MessageVocabulary { .. }");
}

#[test]
fn message_size_and_match_limits_fail_closed() {
    let p = projection(json!({"words":["ok"]}), None, &[], &[]);
    let text = format!("ok{}", " ".repeat(131_070));
    assert_eq!(inspect(&p, json!({"body":text})).0["body"], text);
    assert_eq!(
        inspect(&p, json!({"body":text,"subject":"x"})),
        (
            json!({"body":"[withheld]","subject":"[withheld]"}),
            json!({"limit":2})
        )
    );
    let p = projection(
        json!({"words":["ok"]}),
        None,
        &[("a", "A"), ("aa", "B"), ("aaa", "C")],
        &[],
    );
    assert_eq!(
        inspect(&p, json!({"body":"a".repeat(50_000)})).1,
        json!({"limit":1})
    );
}
