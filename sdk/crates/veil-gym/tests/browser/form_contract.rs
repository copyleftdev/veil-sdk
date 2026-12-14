//! Synthetic native forms exercised through the production observation and fill paths.
use axum::{Router, response::Html, routing::get};
use tokio::net::TcpListener;
use veil_adapter::{Action, Adapter, SinkMeasurement};
use veil_adapter_cdp::{
    Cdp, CdpAdapter, CdpError,
    ws::{Chrome, WsCdp},
};
use veil_grant::{Grant, Lease, Observation, Refusal, Sink, Subject};

const FORM: &str = r#"<form method="post" action="/save?queue=primary">
    <span id="prefix">Order</span><span id="suffix">reference</span>
    <input id="target" aria-label="Fallback" aria-labelledby="prefix suffix" required>
    <label for="secondary">Dispatch via <select aria-label="Carrier">
      <option>East</option><option selected>West</option></select></label>
    <input id="secondary">
    <label>Priority <select><option>Low</option><option>High</option></select></label>
    <label><input type="checkbox" checked>Notify</label><button>Save</button>
    </form>"#;

async fn fixture() -> (Chrome, CdpAdapter<WsCdp>, WsCdp) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/form?session=query-canary#fragment-canary",
        listener.local_addr().unwrap()
    );
    tokio::spawn(async move {
        let app = Router::new().route("/form", get(|| async { Html(FORM) }));
        axum::serve(listener, app).await.unwrap();
    });
    let chrome = Chrome::launch(0).unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    let observer = WsCdp::connect(&chrome.ws_url).await.unwrap();
    adapter.goto(&url).await.unwrap();
    (chrome, adapter, observer)
}

#[tokio::test]
async fn observed_names_drive_measured_writes_and_ambiguity_refuses() {
    let (_chrome, mut adapter, mut observer) = fixture().await;
    let state = serde_json::to_value(adapter.observe().await.unwrap()).unwrap();
    let elements = state["elements"].as_array().unwrap();
    let by_name = |name: &str| elements.iter().find(|e| e["label"] == name).unwrap();
    let field = by_name("Order reference");
    assert_eq!(field["form_state"]["value_missing"], true);
    assert_eq!(by_name("Notify")["checked"], true);
    for name in [
        "Order reference",
        "Dispatch via West",
        "Priority",
        "Carrier",
    ] {
        assert!(adapter.measure_sink(name).await.unwrap().sink_verified);
    }
    let handle = u32::try_from(field["index"].as_u64().unwrap()).unwrap();
    let action = Action::Fill {
        handle,
        value: "first".into(),
    };
    adapter
        .measure_fill(handle, "Order reference")
        .await
        .unwrap();
    adapter.execute(&action).await.unwrap();
    assert_eq!(
        observer
            .eval("[target.value,secondary.value]".into())
            .await
            .unwrap(),
        serde_json::json!(["first", ""])
    );
    adapter
        .measure_fill(handle, "Order reference")
        .await
        .unwrap();
    observer
        .eval("secondary.setAttribute('aria-label','Order reference')".into())
        .await
        .unwrap();
    assert!(matches!(
        adapter
            .execute(&Action::Fill {
                handle,
                value: "second".into()
            })
            .await,
        Err(CdpError::FieldChanged)
    ));
    assert!(matches!(
        adapter.measure_sink("Order reference").await,
        Err(CdpError::FieldNotFound(_))
    ));
    assert_eq!(
        observer
            .eval("[target.value,secondary.value]".into())
            .await
            .unwrap(),
        serde_json::json!(["first", ""])
    );
}

#[tokio::test]
async fn persisted_approval_survives_page_parameters_but_binds_the_submission_route() {
    let (_chrome, mut adapter, mut observer) = fixture().await;
    let name = "Order reference";
    observer
        .eval("target.value = 'form-value-canary'".into())
        .await
        .unwrap();
    let first = adapter.measure_sink(name).await.unwrap();
    let subject = Subject {
        tenant: "example".into(),
        member: "operator".into(),
    };
    let grant = Grant {
        handle: "fixture".into(),
        subject: subject.clone(),
        sink: Sink {
            origin: first.page_origin.clone(),
            field: name.into(),
            method: first.form_method,
            action_origin: first.form_action_origin.clone(),
        },
        digest: first.page_digest,
        lease: Lease {
            expires_at: 10,
            single_use: true,
        },
    };
    let saved = serde_json::to_string(&grant).unwrap();
    for marker in [
        "query-canary",
        "fragment-canary",
        "queue=primary",
        "/save",
        "form-value-canary",
    ] {
        assert!(!saved.contains(marker));
    }
    let grant: Grant = serde_json::from_str(&saved).unwrap();
    let digest = grant.digest.0.strip_prefix("sha256:").unwrap();
    assert_eq!(digest.len(), 64);
    assert!(
        digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    let check = |m: SinkMeasurement| {
        grant.authorize(&Observation {
            session_subject: subject.clone(),
            handle: grant.handle.clone(),
            chosen_field: name.into(),
            field_origin: m.field_origin,
            form_method: m.form_method,
            form_action_origin: m.form_action_origin,
            page_origin: m.page_origin,
            page_digest: m.page_digest,
            now: 1,
            consumed: false,
            sink_verified: m.sink_verified,
        })
    };
    observer
        .eval("history.replaceState(null,'','/form?session=next#step')".into())
        .await
        .unwrap();
    assert!(check(adapter.measure_sink(name).await.unwrap()).is_ok());
    for (change, expected) in [
        (
            "document.querySelector('button').setAttribute('formaction','/save?queue=secondary')",
            Refusal::StalePage,
        ),
        (
            "document.querySelector('button').setAttribute('formaction','/archive?queue=primary')",
            Refusal::StalePage,
        ),
        (
            "document.querySelector('button').setAttribute('formmethod','get')",
            Refusal::WrongMethod,
        ),
        (
            "document.forms[0].append(document.createElement('input'))",
            Refusal::StalePage,
        ),
    ] {
        adapter
            .goto(&format!("{}/form", grant.sink.origin))
            .await
            .unwrap();
        observer.eval(change.into()).await.unwrap();
        assert_eq!(
            check(adapter.measure_sink(name).await.unwrap()),
            Err(expected)
        );
    }
}

#[tokio::test]
async fn native_routes_follow_the_method_and_ignore_http_fragments() {
    let (_chrome, mut adapter, mut observer) = fixture().await;
    let name = "Order reference";
    let post = adapter.measure_sink(name).await.unwrap().page_digest;
    observer
        .eval("document.forms[0].action += '#step'".into())
        .await
        .unwrap();
    assert_eq!(adapter.measure_sink(name).await.unwrap().page_digest, post);
    observer
        .eval(
            r#"
        const form = document.forms[0];
        form.method = 'get';
        form.insertAdjacentHTML('beforeend','<input type="hidden" name="queue" value="primary">');
        form.removeAttribute('action')
    "#
            .into(),
        )
        .await
        .unwrap();
    let get = adapter.measure_sink(name).await.unwrap().page_digest;
    observer
        .eval("history.replaceState(null,'','?session=other#next')".into())
        .await
        .unwrap();
    assert_eq!(adapter.measure_sink(name).await.unwrap().page_digest, get);
    observer
        .eval("document.forms[0].elements.queue.value = 'secondary'".into())
        .await
        .unwrap();
    assert_ne!(adapter.measure_sink(name).await.unwrap().page_digest, get);
}

#[tokio::test]
async fn intercepted_submit_binds_the_full_page_url() {
    let (_chrome, adapter, mut observer) = fixture().await;
    let mut adapter = adapter.with_dynamic_sink(true);
    observer
        .eval(
            r#"
        document.forms[0].addEventListener('submit', event => {
          event.preventDefault();
          fetch('/save' + location.search, {method:'POST',body:target.value}).catch(() => {});
        });
        target.name = 'reference';
        target.required = false;
    "#
            .into(),
        )
        .await
        .unwrap();
    let initial = adapter.measure_sink("Order reference").await.unwrap();
    assert!(initial.sink_verified);
    observer
        .eval("history.replaceState(null,'','?queue=other#next')".into())
        .await
        .unwrap();
    let changed = adapter.measure_sink("Order reference").await.unwrap();
    assert!(changed.sink_verified);
    assert_ne!(initial.page_digest, changed.page_digest);
}
