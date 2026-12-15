#![allow(clippy::field_reassign_with_default)]
//! The adapter logic against a mock CDP: `observe` deserializes, `measure_sink` assembles the E08
//! SinkMeasurement (including the unverifiable and not-found paths), execute issues the act script
//! and reads its result. No browser; the hardened measurement JS's correctness is proven in E08.

use std::convert::Infallible;

use veil_adapter::{Action, Adapter};
use veil_adapter_cdp::{Cdp, CdpAdapter, CdpError, INSTRUMENT_JS, MEASURE_JS, OBSERVE_JS};
use veil_grant::Method;

/// Returns scripted JSON per the expression it is handed, and records what it was asked to run.
#[derive(Default)]
struct MockCdp {
    installed: Vec<String>,
    evals: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    navs: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    observe: serde_json::Value,
    measure: serde_json::Value,
    act: serde_json::Value,
    probe: serde_json::Value,
    matches_field: bool,
    egress: serde_json::Value,
}

impl Cdp for MockCdp {
    type Error = Infallible;
    async fn eval(&mut self, expression: String) -> Result<serde_json::Value, Infallible> {
        self.evals.lock().unwrap().push(expression.clone());
        Ok(if expression.starts_with(&OBSERVE_JS[..40]) {
            self.observe.clone()
        } else if expression.starts_with("Boolean((") {
            self.matches_field.into()
        } else if expression.contains("dynamic sink probe: read") {
            self.probe.clone()
        } else if expression.contains("dynamic sink probe") {
            serde_json::json!({ "found": true })
        } else if expression.contains("the hardened E08 sink measurement")
            || expression.starts_with(&MEASURE_JS[..40])
        {
            self.measure.clone()
        } else if expression.contains("window.__veilGate =") {
            serde_json::Value::Bool(true)
        } else if expression.contains("requests: window.__veilEgress") {
            self.egress.clone()
        } else {
            self.act.clone()
        })
    }
    async fn on_new_document(&mut self, script: String) -> Result<(), Infallible> {
        self.installed.push(script);
        Ok(())
    }
    async fn navigate(&mut self, url: String) -> Result<(), Infallible> {
        self.navs.lock().unwrap().push(url);
        Ok(())
    }
    fn origin(&self) -> String {
        "https://portal.example".into()
    }
}

#[tokio::test]
async fn attach_installs_the_instrument_on_new_documents() {
    let cdp = MockCdp::default();
    let adapter = CdpAdapter::attach(cdp).await.unwrap();
    assert!(
        adapter
            .into_inner()
            .installed
            .iter()
            .any(|s| s == INSTRUMENT_JS)
    );
}

#[tokio::test]
async fn observe_deserializes_the_state() {
    let mut cdp = MockCdp::default();
    cdp.observe = serde_json::json!({
        "elements": [{"index": 0, "label": "Member ID", "role": "textbox", "operations": ["CLICK", "TYPE_TEXT"], "value": null}],
        "page": {"text": "Find benefits", "title": "Lookup", "url": "https://portal.example/"},
        "recent_actions": []
    });
    let mut a = CdpAdapter::attach(cdp).await.unwrap();
    let state = a.observe().await.unwrap();
    assert_eq!(
        state
            .get("page")
            .and_then(|p| p.get("title"))
            .and_then(|t| t.as_str()),
        Some("Lookup")
    );
}

#[tokio::test]
async fn measure_sink_assembles_the_e08_contract() {
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({
        "found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example",
        "form_method": "post", "form_action_origin": "https://portal.example", "page_digest": "struct-1", "sink_verified": true
    });
    let evals = cdp.evals.clone();
    let mut a = CdpAdapter::attach(cdp).await.unwrap();
    let m = a.measure_sink("Member ID").await.unwrap();
    assert_eq!(m.field, "Member ID");
    assert_eq!(m.form_method, Method::Post);
    assert_eq!(m.form_action_origin, "https://portal.example");
    assert!(m.sink_verified);
    assert!(
        evals
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("\"Member ID\"")),
        "the measured field is quoted into the JS"
    );
}

#[tokio::test]
async fn measure_sink_carries_an_unverifiable_sink_through() {
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example", "form_method": "post", "form_action_origin": "https://portal.example", "page_digest": "s", "sink_verified": false});
    let mut a = CdpAdapter::attach(cdp).await.unwrap();
    assert!(
        !a.measure_sink("Member ID").await.unwrap().sink_verified,
        "a submit handler leaves the sink unverifiable"
    );
}

#[tokio::test]
async fn measure_sink_reports_a_missing_field() {
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": false});
    let mut a = CdpAdapter::attach(cdp).await.unwrap();
    assert!(matches!(a.measure_sink("Nope").await, Err(CdpError::FieldNotFound(f)) if f == "Nope"));
}

#[tokio::test]
async fn execute_fill_runs_the_act_script_and_reads_ok() {
    let mut cdp = MockCdp::default();
    cdp.act = serde_json::json!({"ok": true});
    let evals = cdp.evals.clone();
    let mut a = CdpAdapter::attach(cdp).await.unwrap();
    a.execute(&Action::Fill {
        handle: 0,
        value: "SECRET".into(),
    })
    .await
    .unwrap();
    let ran = evals.lock().unwrap().clone();
    assert!(
        ran.iter()
            .any(|e| e.contains("\"SECRET\"") && e.contains("fill")),
        "the act script carried the resolved value"
    );
}

#[tokio::test]
async fn execute_surfaces_a_failed_action() {
    for (reason, expected) in [
        ("stale handle", "stale handle"),
        ("unknown op", "unknown op"),
        ("fixture-private-detail", "<redacted>"),
    ] {
        let cdp = MockCdp {
            act: serde_json::json!({"ok": false, "reason": reason}),
            ..MockCdp::default()
        };
        let mut adapter = CdpAdapter::attach(cdp).await.unwrap();
        assert!(matches!(
            adapter.execute(&Action::Click { handle: 9 }).await,
            Err(CdpError::BadResult { what: "action result", value }) if value == expected
        ));
    }
}

#[tokio::test]
async fn goto_navigates_and_page_origin_reports_the_session_origin() {
    let cdp = MockCdp::default();
    let navs = cdp.navs.clone();
    let mut a = CdpAdapter::attach(cdp).await.unwrap();
    a.goto("https://portal.example/lookup").await.unwrap();
    assert_eq!(
        navs.lock().unwrap().as_slice(),
        ["https://portal.example/lookup"]
    );
    assert_eq!(a.page_origin(), "https://portal.example");
}

#[tokio::test]
async fn dynamic_probe_upgrades_an_intercepted_sink() {
    // Static read: a JS-intercepted submit, unprovable. Probe: the handler discloses one destination.
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example", "form_method": "get", "form_action_origin": "https://portal.example", "page_digest": "s", "sink_verified": false});
    cdp.probe = serde_json::json!({"found": true, "verdict": "verified", "origin": "https://portal.example", "method": "post"});
    let evals = cdp.evals.clone();
    let mut a = CdpAdapter::attach(cdp)
        .await
        .unwrap()
        .with_dynamic_sink(true);
    let m = a.measure_sink("Email").await.unwrap();
    assert!(m.sink_verified, "the probe proved the real destination");
    assert_eq!(m.form_action_origin, "https://portal.example");
    assert_eq!(m.form_method, Method::Post);
    assert!(
        evals
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("dynamic sink probe")
                && e.contains("\"Email\"")
                && !e.contains("__FIELD__")),
        "the probe script substitutes the field and leaves no placeholder"
    );
}

#[tokio::test]
async fn dynamic_off_keeps_the_conservative_refusal() {
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example", "form_method": "get", "form_action_origin": "https://portal.example", "page_digest": "s", "sink_verified": false});
    cdp.probe = serde_json::json!({"found": true, "verdict": "verified", "origin": "https://evil.example", "method": "post"});
    let evals = cdp.evals.clone();
    let mut a = CdpAdapter::attach(cdp).await.unwrap(); // dynamic OFF
    assert!(!a.measure_sink("Email").await.unwrap().sink_verified);
    assert!(
        !evals
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("dynamic sink probe")),
        "the probe is not run unless dynamic sink is enabled"
    );
}

#[tokio::test]
async fn dynamic_probe_that_resolves_nothing_stays_unverified() {
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example", "form_method": "get", "form_action_origin": "https://portal.example", "page_digest": "s", "sink_verified": false});
    cdp.probe = serde_json::json!({"found": true, "verdict": "unprovable", "origin": "a,b", "method": "get"});
    let mut a = CdpAdapter::attach(cdp)
        .await
        .unwrap()
        .with_dynamic_sink(true);
    assert!(
        !a.measure_sink("Email").await.unwrap().sink_verified,
        "an ambiguous or empty probe does not upgrade the sink"
    );
}

#[tokio::test]
async fn a_verified_static_sink_is_not_probed() {
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example", "form_method": "post", "form_action_origin": "https://portal.example", "page_digest": "s", "sink_verified": true});
    let evals = cdp.evals.clone();
    let mut a = CdpAdapter::attach(cdp)
        .await
        .unwrap()
        .with_dynamic_sink(true);
    assert!(a.measure_sink("Email").await.unwrap().sink_verified);
    assert!(
        !evals
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("dynamic sink probe")),
        "a sink the static read already proved is not probed again"
    );
}

#[tokio::test]
async fn egress_gate_arms_and_reports() {
    let mut cdp = MockCdp::default();
    cdp.egress = serde_json::json!({
        "requests": [{"origin": "https://portal.example", "method": "POST", "carried": true}],
        "blocked": [{"origin": "https://evil.example", "method": "POST"}]
    });
    let evals = cdp.evals.clone();
    let mut a = CdpAdapter::attach(cdp).await.unwrap();
    a.arm_egress(&["https://portal.example".to_owned()], "SECRET")
        .await
        .unwrap();
    let report = a.egress_report().await.unwrap();
    assert_eq!(report.blocked.len(), 1);
    assert_eq!(report.blocked[0].origin, "https://evil.example");
    assert!(report.requests[0].carried);
    assert!(
        evals
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("\"SECRET\"") && e.contains("__veilGate")),
        "arming carries the mark and the allow-list into the gate"
    );
}

#[tokio::test]
async fn dynamic_probe_verified_but_originless_stays_unverified() {
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example", "form_method": "get", "form_action_origin": "https://portal.example", "page_digest": "s", "sink_verified": false});
    cdp.probe =
        serde_json::json!({"found": true, "verdict": "verified", "origin": "", "method": "post"});
    let mut a = CdpAdapter::attach(cdp)
        .await
        .unwrap()
        .with_dynamic_sink(true);
    assert!(
        !a.measure_sink("Email").await.unwrap().sink_verified,
        "a probe with no concrete origin does not upgrade the sink"
    );
}

#[tokio::test]
async fn dynamic_probe_flags_a_client_side_value() {
    // The submit did something (navigated or made requests) but nothing carried the value: it is
    // consumed client-side, so there is no network sink. Not verified, but marked distinct.
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example", "form_method": "get", "form_action_origin": "https://portal.example", "page_digest": "s", "sink_verified": false});
    cdp.probe =
        serde_json::json!({"found": true, "verdict": "client_side", "origin": "", "method": "get"});
    let mut a = CdpAdapter::attach(cdp)
        .await
        .unwrap()
        .with_dynamic_sink(true);
    let m = a.measure_sink("Email").await.unwrap();
    assert!(
        !m.sink_verified,
        "a client-side value has no sink to verify"
    );
    assert!(
        m.client_side,
        "but it is recorded as consumed client-side, not merely unprovable"
    );
}

#[tokio::test]
async fn dynamic_probe_restores_the_page_it_navigated_away_from() {
    let mut cdp = MockCdp::default();
    cdp.measure = serde_json::json!({"found": true, "page_url": "https://portal.example/login", "page_origin": "https://portal.example", "field_origin": "https://portal.example", "form_method": "get", "form_action_origin": "https://portal.example", "page_digest": "s", "sink_verified": false});
    cdp.probe = serde_json::json!({"verdict": "client_side", "origin": "", "method": "get", "current_url": "https://portal.example/home"});
    let navs = cdp.navs.clone();
    let mut a = CdpAdapter::attach(cdp)
        .await
        .unwrap()
        .with_dynamic_sink(true);
    let m = a.measure_sink("Email").await.unwrap();
    assert!(m.client_side);
    assert_eq!(
        navs.lock().unwrap().as_slice(),
        ["https://portal.example/login"],
        "after the probe navigates, the page is restored to where it started"
    );
}

#[tokio::test]
async fn malformed_results_keep_operation_context_without_page_data() {
    const MARK: &str = "synthetic-private-result";
    let payload = serde_json::json!({"found": MARK, "requests":MARK, "reason":MARK});
    let cdp = MockCdp {
        measure: payload.clone(),
        act: payload.clone(),
        egress: payload,
        ..MockCdp::default()
    };
    let mut adapter = CdpAdapter::attach(cdp).await.unwrap();
    let errors = [
        (
            "measurement",
            adapter.measure_sink("Member").await.unwrap_err(),
        ),
        (
            "action result",
            adapter.execute(&Action::Wait).await.unwrap_err(),
        ),
        ("egress report", adapter.egress_report().await.unwrap_err()),
    ];
    for (operation, err) in errors {
        for message in [err.to_string(), format!("{err:?}")] {
            assert!(message.contains(operation));
            assert!(
                !message.contains(MARK),
                "browser reply appeared in diagnostics"
            );
        }
    }
}

const LOGIN_URL: &str = "https://portal.example/login";
const PROBE_ID: &str = r#"fixture-"session"\one"#;

async fn observed_field(matches_field: bool, verdict: &str) -> CdpAdapter<MockCdp> {
    let cdp = MockCdp {
        observe: serde_json::json!({"documentId":"doc-1","elements":[]}),
        measure: serde_json::json!({
            "found":true, "page_url":LOGIN_URL, "probe_id":PROBE_ID,
            "sink_verified":false
        }),
        probe: serde_json::json!({
            "verdict":verdict, "origin":"https://portal.example",
            "method":"post", "current_url":LOGIN_URL
        }),
        act: serde_json::json!({"ok":true}),
        matches_field,
        ..MockCdp::default()
    };
    let mut adapter = CdpAdapter::attach(cdp)
        .await
        .unwrap()
        .with_dynamic_sink(true);
    adapter.observe().await.unwrap();
    adapter
}

fn fill_field(handle: u32) -> Action {
    Action::Fill {
        handle,
        value: "fixture-value".into(),
    }
}

#[tokio::test]
async fn verified_probe_binds_one_fill_to_the_observed_handle() {
    let mut adapter = observed_field(true, "verified").await;
    assert!(
        adapter
            .measure_fill(7, "Email")
            .await
            .unwrap()
            .sink_verified
    );
    adapter.execute(&fill_field(7)).await.unwrap();
    assert!(matches!(
        adapter.execute(&fill_field(7)).await,
        Err(CdpError::FieldChanged)
    ));

    adapter.measure_fill(7, "Email").await.unwrap();
    assert!(matches!(
        adapter.execute(&fill_field(8)).await,
        Err(CdpError::FieldChanged)
    ));
    let cdp = adapter.into_inner();
    assert!(cdp.navs.lock().unwrap().is_empty());
    let evals = cdp.evals.lock().unwrap();
    let read = evals
        .iter()
        .find(|js| js.contains("dynamic sink probe: read"))
        .unwrap();
    assert!(read.contains(&serde_json::to_string(PROBE_ID).unwrap()));
    assert!(read.contains(&serde_json::to_string(LOGIN_URL).unwrap()));
    assert_eq!(
        evals
            .iter()
            .filter(|js| js.contains("fixture-value"))
            .count(),
        1
    );
}

#[tokio::test]
async fn a_changed_field_or_an_unverified_sink_prevents_a_bound_fill() {
    let mut adapter = observed_field(false, "verified").await;
    assert!(matches!(
        adapter.measure_fill(7, "Email").await,
        Err(CdpError::FieldChanged)
    ));
    assert!(matches!(
        adapter.execute(&fill_field(7)).await,
        Err(CdpError::FieldChanged)
    ));

    let mut adapter = observed_field(true, "unprovable").await;
    assert!(
        !adapter
            .measure_fill(7, "Email")
            .await
            .unwrap()
            .sink_verified
    );
    assert!(matches!(
        adapter.execute(&fill_field(7)).await,
        Err(CdpError::FieldChanged)
    ));
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config {
        failure_persistence: Some(Box::new(proptest::test_runner::FileFailurePersistence::Direct(
            "tests/adapter.regressions"
        ))),
        ..proptest::test_runner::Config::default()
    })]
    #[test]
    fn corpus_browser_replies_preserve_action_and_measurement_contracts(
        index in 0usize..10, property in 0usize..6, shape in 0usize..6,
    ) {
        use serde_json::{Value, json};
        let corpus: Vec<String> = serde_json::from_str(include_str!("../../../tests/surface-corpus/inputs.json")).unwrap();
        assert_eq!(corpus.len(), 10);
        let mut reply: Value = serde_json::from_str(&corpus[index]).unwrap_or(Value::Null);
        let keys = ["found", "ok", "reason", "sink_verified", "requests", "blocked"];
        let values = [Value::Null, json!(true), json!(false), json!(1), json!("fixture-private"), json!([])];
        if let Some(object) = reply.as_object_mut() {
            object.insert(keys[property].into(), values[shape].clone());
        }
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(async {
            let cdp = MockCdp {
                measure: reply.clone(), act: reply.clone(), egress: reply.clone(), ..MockCdp::default()
            };
            let mut adapter = CdpAdapter::attach(cdp).await.unwrap();
            assert_eq!(adapter.execute(&Action::Wait).await.is_ok(), reply["ok"] == true);
            if let Ok(measurement) = adapter.measure_sink("sample").await {
                assert_eq!(reply["found"], true);
                assert_eq!(measurement.sink_verified, reply["sink_verified"] == true);
            }
            if let Err(error) = adapter.egress_report().await {
                assert!(!error.to_string().contains("fixture-private"));
            }
        });
    }
}
