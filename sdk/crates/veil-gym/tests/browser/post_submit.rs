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

#[path = "capture_witness.rs"]
mod capture_witness;

const PHASES: [&str; 6] = ["clear", "description", "pixels", "both", "clear", "both"];

struct Evidence {
    requests: Vec<String>,
    diagnostic: veil_worker::FillDiagnostic,
    painted: String,
    attachments: Vec<capture_witness::Attachments>,
}

const FORM: &str = r#"<form action="/validate" method="post"><input type="password" name="password" aria-label="Password"><button>Submit</button></form>"#;

struct LoginTrace<'a>(&'a mut Vec<String>);

impl Judge for LoginTrace<'_> {
    type Error = Infallible;

    async fn decide(&mut self, request: &Json) -> Result<Decision, Infallible> {
        let encoded = serde_json::to_string(request).unwrap();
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
            2 => Decision::Click {
                handle: control("Retry"),
            },
            n if n < 2 + PHASES.len() => Decision::Click {
                handle: control("Next"),
            },
            _ => Decision::Done,
        };
        self.0.push(encoded);
        Ok(decision)
    }
}

async fn trial(origin: &str, receipts: &Mutex<Vec<Bytes>>, marker: &str) -> Evidence {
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
        r#"{"sessions":[{"payer":"gym","units":["Password","Submit","Validation failed","Retry","Review details","Next"]}]}"#, 1.0, 1,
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
    let mut events = Vec::new();
    assert!(matches!(
        worker
            .run_with_diagnostics(2, |event| events.push(event))
            .await,
        Err(WorkerError::Budget)
    ));
    assert_eq!(events, [veil_worker::FillDiagnostic::Acknowledged]);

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
    assert!(matches!(worker.run(1).await, Err(WorkerError::Budget))); // Retry opens the review.
    let mut painted = None;
    for (i, phase) in PHASES.iter().enumerate() {
        let ax = matches!(*phase, "description" | "both");
        let pixels = matches!(*phase, "pixels" | "both");
        capture_witness::check_description(&chrome.ws_url, marker, ax).await;
        let digest =
            capture_witness::check_pixels(&chrome.ws_url, &mut witness, marker, pixels).await;
        if pixels && painted.is_none() {
            painted = Some(digest);
        }
        let outcome = worker.run(1).await;
        if i + 1 == PHASES.len() {
            assert_eq!(outcome.unwrap(), Outcome::Done);
        } else {
            assert!(matches!(outcome, Err(WorkerError::Budget)));
        }
    }

    let posts = std::mem::take(&mut *receipts.lock().unwrap());
    assert!(
        posts.len() == 1 && posts[0] == format!("password={marker}"),
        "expected exactly one matching POST"
    );
    assert_eq!(trace.len(), 3 + PHASES.len());
    assert!(
        trace.iter().all(|request| !request.contains(marker)),
        "judge received the synthetic password"
    );
    let response: Value = serde_json::from_str(&trace[2]).unwrap();
    let state = &response["state"];
    assert_eq!(
        state["page"]["text"],
        "Validation failed\n[withheld]\nRetry"
    );
    assert_eq!(state["elements"][0]["label"], "Retry");
    for encoded in &trace[3..] {
        let request: Value = serde_json::from_str(encoded).unwrap();
        assert_eq!(request["state"]["page"]["text"], "Review details\nNext");
        assert_eq!(request["state"]["elements"][0]["label"], "Next");
    }
    let attachments = capture_witness::projected_attachments(&trace[2..]).await;
    for (i, attachment) in attachments.iter().enumerate() {
        let (message, label) = if i == 0 {
            ("Validation failed", "Retry")
        } else {
            ("Review details", "Next")
        };
        assert!(
            attachment
                .accessibility
                .iter()
                .any(|(role, text)| role == "StaticText" && text.contains(message))
        );
        assert!(
            attachment
                .accessibility
                .contains(&("button".into(), label.into()))
        );
    }
    assert!(
        attachments[0].png != attachments[1].png,
        "public screen change missing from projected screenshot"
    );
    assert!(
        attachments[1..].windows(2).all(|pair| pair[0] == pair[1]),
        "private capture phase changed a projected attachment"
    );
    Evidence {
        attachments,
        requests: trace,
        diagnostic: events[0],
        painted: painted.unwrap(),
    }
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
    let banner = include_str!("../fixtures/capture-review.html").replace("{{ECHO}}", value);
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
    // A single changed glyph isolates value disclosure from a length or layout change.
    let mut near = first.clone();
    near.pop();
    near.push('Z'); // first ends in a lowercase hexadecimal digit
    let run =
        |secret| tokio::time::timeout(Duration::from_secs(45), trial(&origin, &receipts, secret));
    let a = run(&first).await.expect("first capture trial timed out");
    for other in [&near, &second] {
        let b = run(other).await.expect("variant capture trial timed out");
        assert!(
            a.requests == b.requests,
            "changing the submitted password changed the judge transcript"
        );
        assert!(
            a.painted != b.painted,
            "different canaries produced identical pixels"
        );
        assert!(
            a.attachments == b.attachments,
            "changing the password changed projected attachments"
        );
        assert_eq!(a.diagnostic.json_line(), b.diagnostic.json_line());
        assert_eq!(a.diagnostic.snapshot_png(), b.diagnostic.snapshot_png());
        assert_eq!(a.diagnostic.snapshot_svg(), b.diagnostic.snapshot_svg());
    }
    server.abort();
    if let Ok(path) = std::env::var("VEIL_POST_SUBMIT_REPORT") {
        let report = json!({
            "revision": std::env::var("GITHUB_SHA").unwrap(),
            "seed": std::env::var("VEIL_CASCADE_SEED").unwrap(),
            "case": "post-submit-error-banner",
            "projected_capture_turns": a.attachments.len(), "capture_phases": PHASES, "runs": 3, "requests_per_run": a.requests.len(), "paired_transcripts_equal": true
        });
        std::fs::write(path, report.to_string()).unwrap();
    }
}
