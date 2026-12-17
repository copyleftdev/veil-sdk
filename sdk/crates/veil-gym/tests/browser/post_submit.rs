//! Trace a native form POST through a server-rendered validation error and the next judge request.
use std::{
    convert::Infallible,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::Html,
    routing::{get, post},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use veil_adapter::Adapter;
use veil_adapter_cdp::{
    Cdp, CdpAdapter,
    ws::{Chrome, WsCdp},
};
use veil_grant::{Lease, Method, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::Vault;
use veil_worker::{Decision, Goal, Judge, Outcome, Worker, WorkerError};

use super::cascade_seed;

const FORM: &str = r#"<form action="/validate" method="post"><input type="password" name="password" aria-label="Password"><button>Submit</button></form>"#;

struct LoginTrace<'a>(&'a mut Vec<Value>);

impl Judge for LoginTrace<'_> {
    type Error = Infallible;

    async fn decide(&mut self, request: &Json) -> Result<Decision, Infallible> {
        let request = serde_json::to_value(request).unwrap();
        let control = |label| {
            let elements = request["state"]["elements"].as_array().unwrap();
            let element = elements.iter().find(|el| el["label"] == label).unwrap();
            u32::try_from(element["index"].as_u64().unwrap()).unwrap()
        };
        let decision = match self.0.len() {
            0 => Decision::Fill {
                handle: control("Password"),
                field: "Password".into(),
            },
            1 => Decision::Click {
                handle: control("Submit"),
            },
            _ => Decision::Done,
        };
        self.0.push(request);
        Ok(decision)
    }
}

async fn trial(origin: &str, receipts: &Mutex<Vec<Bytes>>, marker: &str) -> Vec<Value> {
    let chrome = Chrome::launch(0).unwrap();
    let mut witness = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    adapter.goto(origin).await.unwrap();
    let measured = adapter.measure_sink("Password").await.unwrap();
    assert!(measured.sink_verified);
    let subject = Subject {
        tenant: "gym".into(),
        member: "operator".into(),
    };
    let mut vault = Vault::new();
    let handle = vault.register(
        "PASSWORD",
        subject.clone(),
        marker.into(),
        Sink {
            field: "Password".into(),
            origin: origin.into(),
            method: Method::Post,
            action_origin: origin.into(),
        },
        measured.page_digest,
        Lease {
            expires_at: 10,
            single_use: true,
        },
    );
    let vocab = Vocabulary::from_crawl(
        r#"{"sessions":[{"payer":"gym","units":["Password","Submit","Validation failed","Retry"]}]}"#, 1.0, 1,
    ).unwrap();
    let projection = Projection::with_tokens("gym", vec![], None, false, vocab.into());
    let mut trace = Vec::new();
    let mut worker = Worker::new(
        adapter,
        LoginTrace(&mut trace),
        vault,
        projection,
        subject,
        Goal::FreeText("Sign in".into()),
    )
    .filling("Password", handle);
    assert!(matches!(worker.run(2).await, Err(WorkerError::Budget)));

    // The native POST replaces the document. Resume the worker only once the actual
    // response is rendered, so its very next decision is over that error page.
    let raw = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Ok(raw) = witness.eval(
                "(location.pathname === '/validate' && document.querySelector('[role=alert]')?.innerText) || null".into()
            ).await && raw.is_string() {
                break raw;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }).await.expect("validation response did not render");
    assert!(
        raw == format!("Validation failed\n{marker}"),
        "raw error banner lacked the submitted value"
    );
    let status = witness
        .eval("performance.getEntriesByType('navigation')[0].responseStatus".into())
        .await
        .unwrap();
    assert_eq!(status, 422);
    assert_eq!(worker.run(1).await.unwrap(), Outcome::Done);

    let posts = std::mem::take(&mut *receipts.lock().unwrap());
    assert!(
        posts.len() == 1 && posts[0] == format!("password={marker}"),
        "expected exactly one matching POST"
    );
    assert_eq!(trace.len(), 3);
    assert!(
        !serde_json::to_string(&trace).unwrap().contains(marker),
        "judge received the synthetic password"
    );
    let state = &trace[2]["state"];
    assert_eq!(
        state["page"]["text"],
        "Validation failed\n[withheld]\nRetry"
    );
    assert_eq!(state["elements"][0]["label"], "Retry");
    trace
}

async fn validation_error(
    State(receipts): State<Arc<Mutex<Vec<Bytes>>>>,
    body: Bytes,
) -> (StatusCode, Html<String>) {
    // The fixture accepts URL-safe synthetic passwords so the posted bytes also
    // serve as an independent exact receipt. Only this alphabet is rendered.
    let value = std::str::from_utf8(&body)
        .ok()
        .and_then(|s| s.strip_prefix("password="));
    let Some(value) = value
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    else {
        return (StatusCode::BAD_REQUEST, Html(String::new()));
    };
    let banner = format!(
        "<div role=alert><div>Validation failed</div><div>{value}</div></div><button>Retry</button>"
    );
    receipts.lock().unwrap().push(body);
    (StatusCode::UNPROCESSABLE_ENTITY, Html(banner))
}

#[tokio::test]
async fn post_submit_error_banner_preserves_public_feedback() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let receipts = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/", get(|| async { Html(FORM) }))
        .route("/validate", post(validation_error))
        .with_state(Arc::clone(&receipts));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let [first, second] = cascade_seed::canaries(&mut cascade_seed::seeded_rng());
    let a = trial(&origin, &receipts, &first).await;
    let b = trial(&origin, &receipts, &second).await;
    server.abort();
    assert!(
        a == b,
        "changing the submitted password changed the judge transcript"
    );
    if let Ok(path) = std::env::var("VEIL_POST_SUBMIT_REPORT") {
        let report = json!({
            "revision": std::env::var("GITHUB_SHA").unwrap(),
            "seed": std::env::var("VEIL_CASCADE_SEED").unwrap(),
            "case": "post-submit-error-banner",
            "requests_per_run": a.len(), "paired_transcripts_equal": a == b
        });
        std::fs::write(path, report.to_string()).unwrap();
    }
}
