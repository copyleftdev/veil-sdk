//! The C ABI, exercised from Rust (the extern "C" fns are ordinary Rust fns too). Covers the happy
//! path of each call, that errors and bad input return a freeable {"error":...} rather than
//! crashing or unwinding, and that free of the returned pointer and of null are safe.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use veil_ffi::{
    veil_abi_version, veil_grant_authorize, veil_kanon_classes, veil_policy_classify, veil_project,
    veil_string_free,
};

fn call(
    f: extern "C" fn(*const c_char, *const c_char) -> *mut c_char,
    a: &str,
    b: &str,
) -> serde_json::Value {
    let (ca, cb) = (CString::new(a).unwrap(), CString::new(b).unwrap());
    let ptr = f(ca.as_ptr(), cb.as_ptr());
    assert!(!ptr.is_null());
    let v: serde_json::Value =
        serde_json::from_slice(unsafe { CStr::from_ptr(ptr) }.to_bytes()).unwrap();
    unsafe { veil_string_free(ptr) };
    v
}

const GRANT: &str = r#"{"handle":"MEMBER-ABCDE","subject":{"tenant":"acme","member":"m1"},"sink":{"origin":"https://p.example","field":"member_id","method":"post","action_origin":"https://p.example"},"digest":"d1","lease":{"expires_at":1000,"single_use":true}}"#;
fn obs(action_origin: &str) -> String {
    format!(
        r#"{{"session_subject":{{"tenant":"acme","member":"m1"}},"handle":"MEMBER-ABCDE","chosen_field":"member_id","field_origin":"https://p.example","form_method":"post","form_action_origin":"{action_origin}","page_origin":"https://p.example","page_digest":"d1","now":1,"consumed":false,"sink_verified":true}}"#
    )
}

#[test]
fn abi_version_is_one() {
    assert_eq!(veil_abi_version(), 1);
}

#[test]
fn grant_authorize_allows_the_matching_observation_and_refuses_a_retarget() {
    let ok = call(veil_grant_authorize, GRANT, &obs("https://p.example"));
    assert_eq!(ok["allow"], true);
    assert_eq!(ok["sink"]["field"], "member_id");
    let bad = call(veil_grant_authorize, GRANT, &obs("https://evil.example"));
    assert_eq!(bad["allow"], false);
    assert_eq!(bad["refusal"], "retargeted_action");
}

#[test]
fn policy_classify_reads_the_dsl() {
    let v = call(
        veil_policy_classify,
        "default withhold\n\"Member ID\" identifier\ncdt_code reference_code qi",
        "Member ID",
    );
    assert_eq!(v["matched"], true);
    assert_eq!(v["sensitivity"], "identifier");
    let code = call(
        veil_policy_classify,
        "cdt_code reference_code qi",
        "cdt_code",
    );
    assert_eq!(code["in_qi_set"], true);
}

#[test]
fn project_sanitizes_the_state() {
    let request = r#"{"model":"jev","state":{"elements":[],"page":{"text":"member MEM-9","title":null,"url":null},"recent_actions":[]},"questions":{"operation":{"instructions":{"goal":"find MEM-9"}}}}"#;
    let config = r#"{"payer":"Acme","tokens":[["MEM-9","MEMBER-XQ7KT"]],"page_text_aware":false}"#;
    let v = call(veil_project, request, config);
    let goal = v["questions"]["operation"]["instructions"]["goal"]
        .as_str()
        .unwrap();
    assert!(
        goal.contains("MEMBER-XQ7KT") && !goal.contains("MEM-9"),
        "held value tokenized: {goal}"
    );
}

#[test]
fn kanon_classes_sizes_the_cohort() {
    let cohort = r#"{"attributes":["payer","codes"],"records":[{"payer":"p1","codes":"D1,D2"},{"payer":"p1","codes":"D1,D2"},{"payer":"p2","codes":"D3"}]}"#;
    let (c,) = (CString::new(cohort).unwrap(),);
    let ptr = veil_kanon_classes(c.as_ptr());
    let v: serde_json::Value =
        serde_json::from_slice(unsafe { CStr::from_ptr(ptr) }.to_bytes()).unwrap();
    unsafe { veil_string_free(ptr) };
    assert_eq!(v["total"], 3);
    assert_eq!(v["min_k"], 1);
    assert_eq!(v["unique"], 1);
}

#[test]
fn malformed_input_returns_an_error_not_a_crash() {
    let v = call(veil_grant_authorize, "{not json", "{}");
    assert!(v["error"].is_string(), "bad JSON -> error object: {v}");
    let p = call(veil_policy_classify, "field not_a_type", "field");
    assert!(p["error"].is_string());
}

#[test]
fn null_and_free_are_safe() {
    unsafe { veil_string_free(std::ptr::null_mut()) };
    let ptr = veil_grant_authorize(std::ptr::null(), std::ptr::null());
    let v: serde_json::Value =
        serde_json::from_slice(unsafe { CStr::from_ptr(ptr) }.to_bytes()).unwrap();
    assert!(v["error"].is_string(), "null arg -> error: {v}");
    unsafe { veil_string_free(ptr) };
}

#[test]
fn project_config_defaults_for_theta_and_floor_are_load_bearing() {
    // Acme: 20 sessions, "Common" in all (share 1.0), "Rare" in 1 (share 0.05). With the default
    // theta 0.1 and floor 20, Common is admitted and Rare withheld.
    // Mid is in 10 of 20 (share 0.5): admitted at the default theta 0.1, withheld at theta 1.0.
    let mut sessions: Vec<String> = (0..20)
        .map(|i| {
            let units = if i == 0 {
                r#"["Common","Mid","Rare"]"#
            } else if i < 10 {
                r#"["Common","Mid"]"#
            } else {
                r#"["Common"]"#
            };
            format!(r#"{{"payer":"Acme","units":{units}}}"#)
        })
        .collect();
    // Small: only 5 sessions, all showing "SmallUnit" (share 1.0 but below the floor of 20).
    for _ in 0..5 {
        sessions.push(r#"{"payer":"Small","units":["SmallUnit"]}"#.to_owned());
    }
    let crawl = format!(r#"{{"sessions":[{}]}}"#, sessions.join(","));

    let project_text = |payer: &str, text: &str| -> String {
        let request = format!(
            r#"{{"model":"j","state":{{"elements":[],"page":{{"text":"{text}","title":null,"url":null}},"recent_actions":[]}},"questions":{{}}}}"#
        );
        let config = format!(
            r#"{{"payer":"{payer}","tokens":[],"page_text_aware":false,"crawl":{}}}"#,
            serde_json::to_string(&crawl).unwrap()
        );
        let v = call(veil_project, &request, &config);
        v["state"]["page"]["text"].as_str().unwrap().to_owned()
    };

    let acme = project_text("Acme", "Common\\nMid\\nRare");
    let lines: Vec<&str> = acme.lines().collect();
    assert_eq!(lines[0], "Common", "share 1.0 admitted");
    assert_eq!(
        lines[1], "Mid",
        "share 0.5 admitted at default theta 0.1 (withheld if theta were 1.0)"
    );
    assert_eq!(
        lines[2], "[withheld]",
        "share 0.05 withheld at default theta 0.1"
    );

    let small = project_text("Small", "SmallUnit");
    assert_eq!(
        small, "[withheld]",
        "default floor 20 withholds a line seen in only 5 sessions"
    );
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config {
        failure_persistence: Some(Box::new(proptest::test_runner::FileFailurePersistence::Direct(
            "tests/abi.regressions"
        ))),
        ..proptest::test_runner::Config::default()
    })]
    #[test]
    fn corpus_inputs_return_owned_json(
        index in 0usize..10,
        pos in 0usize..64,
        extra in proptest::collection::vec(1u8..=255, 0..32),
        truncate in proptest::bool::ANY,
    ) {
        let corpus: Vec<String> = serde_json::from_str(include_str!("../../../tests/surface-corpus/inputs.json")).unwrap();
        assert_eq!(corpus.len(), 10);
        let mut input = corpus[index].as_bytes().to_vec();
        let cut = pos.min(input.len());
        if truncate { input.truncate(cut); }
        input.splice(cut..cut, extra);
        let input = CString::new(input).unwrap();
        let sample = c"{}";
        let pointers = [
            veil_kanon_classes(input.as_ptr()),
            veil_policy_classify(input.as_ptr(), sample.as_ptr()),
            veil_policy_classify(sample.as_ptr(), input.as_ptr()),
            veil_project(input.as_ptr(), sample.as_ptr()),
            veil_project(sample.as_ptr(), input.as_ptr()),
            veil_grant_authorize(input.as_ptr(), sample.as_ptr()),
            veil_grant_authorize(sample.as_ptr(), input.as_ptr()),
        ];
        for ptr in pointers {
            assert!(!ptr.is_null());
            let bytes = unsafe { CStr::from_ptr(ptr) }.to_bytes();
            let response = serde_json::from_slice::<serde_json::Value>(bytes);
            unsafe { veil_string_free(ptr) };
            let value = response.unwrap();
            assert_ne!(value["error"], "internal panic");
            if input.to_str().is_err() {
                assert!(value["error"].is_string());
            }
        }
    }
}

#[test]
fn message_report_is_host_only_and_optional() {
    let req = r#"{"message":{"body":"pay 123 today","from":"private"}}"#;
    let cfg = r#"{"message_vocabulary":{"words":["pay"]}}"#;
    let expected = serde_json::json!({"message":{"body":"pay # [withheld]"}});
    assert_eq!(call(veil_project, req, cfg), expected);
    let with_report = r#"{"message_vocabulary":{"words":["pay"]},"include_report":true}"#;
    assert_eq!(
        call(veil_project, req, with_report),
        serde_json::json!({"request":expected, "report":{"vocabulary":1}})
    );
    assert!(
        call(
            veil_project,
            "{}",
            r#"{"payer":"portal","include_report":true}"#
        )["error"]
            .is_string()
    );
    assert!(call(veil_project, "{}", "{}")["error"].is_string());
}
