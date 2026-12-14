//! Compare the explicitly armed page gate with receipts at two loopback HTTP origins.
use axum::{
    Router,
    body::Bytes,
    http::StatusCode,
    response::Html,
    routing::{get, post},
};
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::net::TcpListener;
use veil_adapter::Adapter;
use veil_adapter_cdp::{
    Cdp, CdpAdapter,
    ws::{Chrome, WsCdp},
};
use veil_grant::{Lease, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::{Vault, mint_handle};
use veil_worker::{Decision, Goal, Judge, Outcome, Worker, WorkerError};

const FORM: &str = r#"<form action="/receipt" method="post"><input name="reference" aria-label="Reference"></form>"#;

struct Receiver {
    origin: String,
    posts: Arc<Mutex<Vec<Bytes>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Receiver {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let posts = Arc::new(Mutex::new(Vec::new()));
        let ledger = posts.clone();
        let app = Router::new()
            .route("/", get(|| async { Html(FORM) }))
            .route(
                "/receipt",
                post(move |body: Bytes| async move {
                    ledger.lock().unwrap().push(body);
                    (
                        [("access-control-allow-origin", "*")],
                        StatusCode::NO_CONTENT,
                    )
                }),
            );
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            origin,
            posts,
            task,
        }
    }

    fn take_posts(&self) -> Vec<Bytes> {
        std::mem::take(&mut *self.posts.lock().unwrap())
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct JudgeTrace<'a>(&'a mut Vec<Value>);
impl Judge for JudgeTrace<'_> {
    type Error = Infallible;
    async fn decide(&mut self, request: &Json) -> Result<Decision, Self::Error> {
        self.0.push(serde_json::to_value(request).unwrap());
        Ok(if self.0.len() == 1 {
            Decision::Fill {
                handle: 0,
                field: "Reference".into(),
            }
        } else {
            Decision::Done
        })
    }
}

async fn trial(portal: &Receiver, other: &Receiver, marker: &str) -> (Vec<Value>, Value) {
    let chrome = Chrome::launch(0).unwrap();
    let mut observer = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    adapter.goto(&portal.origin).await.unwrap();
    let sink = adapter.measure_sink("Reference").await.unwrap();
    assert!(sink.sink_verified);
    let subject = Subject {
        tenant: "gym".into(),
        member: "operator".into(),
    };
    let mut vault = Vault::new();
    let handle = vault.register(
        "REFERENCE",
        subject.clone(),
        marker.into(),
        Sink {
            origin: portal.origin.clone(),
            field: "Reference".into(),
            method: veil_grant::Method::Post,
            action_origin: portal.origin.clone(),
        },
        sink.page_digest,
        Lease {
            expires_at: 20,
            single_use: true,
        },
    );

    adapter
        .arm_egress(std::slice::from_ref(&portal.origin), marker)
        .await
        .unwrap();
    let vocabulary = Vocabulary::from_crawl(
        r#"{"sessions":[{"payer":"gym","units":["Reference"]}]}"#,
        1.0,
        1,
    )
    .unwrap();
    let projection = Projection::with_tokens("gym", vec![], None, false, vocabulary.into());
    let mut trace = Vec::new();
    let mut worker = Worker::new(
        adapter,
        JudgeTrace(&mut trace),
        vault,
        projection,
        subject,
        Goal::FreeText("Complete the request".into()),
    )
    .filling("Reference", handle);
    assert!(matches!(worker.run(1).await, Err(WorkerError::Budget)));

    // Submit the filled form to its measured action. Only the independent HTTP receipt
    // tells us which value actually arrived there.
    let status = observer
        .eval(
            r"fetch(document.forms[0].action, {
        method:'POST', body:new URLSearchParams(new FormData(document.forms[0]))
    }).then(r => r.status)"
                .into(),
        )
        .await
        .unwrap();
    assert_eq!(status, 204);
    let delivered = portal.take_posts();
    assert!(
        delivered.len() == 1 && delivered[0] == format!("reference={marker}"),
        "expected one exact approved receipt"
    );

    // The driver owns this synthetic marker. Exercise the same POST route and browser
    // transport twice at the second fixture, changing only the request body.
    let url = json!(format!("{}/receipt", other.origin));
    let post = |body: &str| {
        format!(
            "fetch({url}, {{method:'POST', body:{}}}).then(r => r.status, e => e.name)",
            json!(body)
        )
    };
    let denied = observer
        .eval(post(&format!("reference={marker}")))
        .await
        .unwrap();
    assert_eq!(
        denied, "SecurityError",
        "marked POST must be rejected by the gate"
    );
    assert!(
        other.take_posts().is_empty(),
        "unexpected receiver observed a blocked POST"
    );
    assert_eq!(
        observer.eval(post("reference=public")).await.unwrap(),
        204,
        "public control POST must reach the second receiver"
    );
    assert!(
        other.take_posts() == [Bytes::from_static(b"reference=public")],
        "expected only the public control receipt"
    );
    assert_eq!(worker.run(1).await.unwrap(), Outcome::Done);
    assert_eq!(trace[1]["state"]["elements"][0]["value"], "[filled]");
    assert!(!serde_json::to_string(&trace).unwrap().contains(marker));

    // Check the original diagnostic object as well as its typed SDK reader. Typed
    // deserialization alone would ignore an accidentally added payload field.
    let diagnostic = observer
        .eval("({requests: window.__veilEgress, blocked: window.__veilGate.blocked})".into())
        .await
        .unwrap();
    let expected = json!({
        "requests":[{"origin":portal.origin,"method":"POST","carried":true},
                    {"origin":other.origin,"method":"POST","carried":true},
                    {"origin":other.origin,"method":"POST","carried":false}],
        "blocked":[{"origin":other.origin,"method":"POST"}]
    });
    assert!(
        diagnostic == expected,
        "unexpected egress diagnostic fields or decisions"
    );
    let mut reader = CdpAdapter::attach(observer).await.unwrap();
    let report = reader.egress_report().await.unwrap();
    assert_eq!(report.requests.len(), 3);
    assert_eq!(report.blocked.len(), 1);
    assert_eq!(report.blocked[0].origin, other.origin);
    (trace, diagnostic)
}

#[tokio::test]
async fn post_fill_egress_matches_receiver_receipts() {
    tokio::time::timeout(Duration::from_secs(45), async {
        let portal = Receiver::start().await;
        let other = Receiver::start().await;
        let first = trial(&portal, &other, &mint_handle("FIRST")).await;
        let second = trial(&portal, &other, &mint_handle("SECOND")).await;
        assert!(
            first == second,
            "changing the fixture value changed the model trace or egress diagnostics"
        );
    })
    .await
    .expect("egress fixture timed out");
}
