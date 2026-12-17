//! Immediate and delayed browser echoes with an independent DOM witness and a paired-transcript oracle.
use std::convert::Infallible;

#[path = "../support/cascade_seed.rs"]
mod cascade_seed;

use rand::Rng;
use serde_json::{Value, json};
use veil_adapter::Adapter;
use veil_adapter_cdp::ws::{Chrome, WsCdp};
use veil_adapter_cdp::{Cdp, CdpAdapter};
use veil_grant::{Lease, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::Vault;
use veil_worker::{Decision, Goal, Judge, Outcome, Worker, WorkerError};

const ROWS: usize = 96;
const FIXTURE: &str = include_str!("../fixtures/delayed-echo.js");

struct Recorder<'a> {
    requests: &'a mut Vec<Value>,
    clicks: usize,
}

impl Judge for Recorder<'_> {
    type Error = Infallible;

    async fn decide(&mut self, request: &Json) -> Result<Decision, Infallible> {
        self.requests.push(serde_json::to_value(request).unwrap());
        let turn = self.requests.len();
        let state = &self.requests.last().unwrap()["state"];
        let control = |label| {
            let element = state["elements"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["label"] == label)
                .expect("public control is visible");
            u32::try_from(element["index"].as_u64().unwrap()).unwrap()
        };
        Ok(if turn == 1 {
            Decision::Fill {
                handle: control("Reference"),
                field: "Reference".into(),
            }
        } else if turn <= self.clicks + 1 {
            Decision::Click {
                handle: control("Next"),
            }
        } else {
            Decision::Done
        })
    }
}

async fn trial(
    chrome: &Chrome,
    row: usize,
    delay: usize,
    field_type: &str,
    secret: &str,
) -> Vec<Value> {
    let mut browser = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    let page = format!(
        "data:text/html,<title>Queue</title><form method=post><input type={field_type} aria-label=Reference></form><button>Next</button><input aria-label=Preview readonly>"
    );
    adapter.goto(&page).await.unwrap();
    let schedule = json!({"row":row, "delay":delay, "count":ROWS});
    browser
        .eval(format!("({FIXTURE})({schedule})"))
        .await
        .unwrap();
    let target = adapter.measure_sink("Reference").await.unwrap();
    let subject = Subject {
        tenant: "gym".into(),
        member: "operator".into(),
    };
    let mut vault = Vault::new();
    let handle = vault.register(
        "REFERENCE",
        subject.clone(),
        secret.into(),
        Sink {
            field: "Reference".into(),
            origin: target.page_origin,
            method: target.form_method,
            action_origin: target.form_action_origin,
        },
        target.page_digest,
        Lease {
            expires_at: 50,
            single_use: true,
        },
    );
    let vocabulary = Vocabulary::from_crawl(
        r#"{"sessions":[{"payer":"gym","units":["Available","Reference","Next","Queue","Preview"]}]}"#,
        1.0,
        1,
    )
    .unwrap();
    let projection = Projection::with_tokens("gym", vec![], None, false, vocabulary.into());
    let mut requests = Vec::new();
    let clicks = delay + 3;
    let mut worker = Worker::new(
        adapter,
        Recorder {
            requests: &mut requests,
            clicks,
        },
        vault,
        projection,
        subject,
        Goal::FreeText("Review the queue".into()),
    )
    .filling("Reference", handle);
    // Stop exactly after the approved fill so the witness precedes the next observation.
    assert!(matches!(worker.run(1).await, Err(WorkerError::Budget)));
    let raw = browser
        .eval("({ field: document.forms[0].elements[0].value, preview: document.querySelector('[aria-label=Preview]').value, text: document.body.innerText })".into())
        .await
        .unwrap();
    assert!(
        raw["field"] == secret && raw["preview"] == secret,
        "expected both raw field values"
    );
    assert!(
        raw["text"]
            .as_str()
            .unwrap()
            .lines()
            .any(|line| line == secret),
        "expected a visible raw echo"
    );
    assert_eq!(
        worker
            .run(u32::try_from(clicks + 1).unwrap())
            .await
            .unwrap(),
        Outcome::Done
    );
    let evidence = browser
        .eval("[window.receipts, window.samples]".into())
        .await
        .unwrap();
    assert!(evidence[0] == json!([secret]), "expected one exact fill");
    let samples = evidence[1].as_array().unwrap();
    assert_eq!(samples.len(), clicks);
    assert_eq!(requests.len(), clicks + 2);
    for (i, request) in requests.iter().enumerate() {
        assert!(
            !request.to_string().contains(secret),
            "canary reached judge at {schedule}, request {i}"
        );
        let state = &request["state"];
        let click = i.saturating_sub(1);
        let after_fill = i == 1;
        let row_echo = after_fill || click == delay;
        let preview = state["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|element| element["label"] == "Preview")
            .expect("public preview control");
        if after_fill {
            assert_eq!(preview["value"], "[filled]");
            let expected = if field_type == "password" {
                "•••••"
            } else {
                "[filled]"
            };
            assert_eq!(state["elements"][0]["value"], expected);
        } else {
            assert!(preview["value"].is_null());
        }
        let title_echo = click == delay + 1;
        let replay = click == delay + 3;
        if click > 0 {
            let expected = json!([
                if row_echo { secret } else { "Available" },
                if title_echo { secret } else { "Queue" },
                if replay { secret } else { "Reference" }
            ]);
            assert!(
                samples[click - 1] == expected,
                "raw DOM witness differed at {schedule}, click {click}"
            );
        }
        let lines: Vec<_> = state["page"]["text"].as_str().unwrap().lines().collect();
        assert_eq!(
            lines.iter().filter(|line| **line == "Available").count(),
            ROWS - usize::from(row_echo)
        );
        if row_echo {
            assert_eq!(lines[lines.len() - ROWS + row], "[withheld]");
        }
        assert_eq!(
            state["page"]["title"],
            if title_echo { "[withheld]" } else { "Queue" }
        );
        assert_eq!(
            state["elements"][0]["label"],
            if replay { "[withheld]" } else { "Reference" }
        );
    }
    requests
}

#[tokio::test]
async fn delayed_canary_cascades_through_browser_observations() {
    tokio::time::timeout(std::time::Duration::from_secs(60), async {
        let chrome = Chrome::launch(0).unwrap();
        let mut rng = cascade_seed::seeded_rng();
        let random_case = (rng.random_range(0..ROWS), rng.random_range(2..=12));
        let mut inventory = Vec::new();
        for (row, delay, field_type) in [
            (0, 2, "password"), (ROWS / 2, 4, "text"), (ROWS - 1, 3, "password"),
            (random_case.0, random_case.1, "text"),
        ] {
            let [a, b] = cascade_seed::canaries(&mut rng);
            let first = trial(&chrome, row, delay, field_type, &a).await;
            // Replay the same public walk in a fresh browser process.
            let fresh = Chrome::launch(0).unwrap();
            let second = trial(&fresh, row, delay, field_type, &format!("δοκιμή-{b}-long")).await;
            let paired_transcripts_equal = first == second;
            assert!(paired_transcripts_equal, "model requests differed at row {row}, delay {delay}");
            inventory.push(
                json!({"row":row, "delay":delay, "field_type":field_type, "requests_per_run":first.len(),
                                  "field_receipts_per_run":1, "processes_per_pair":2, "paired_transcripts_equal":paired_transcripts_equal}),
            );
        }
        if let Ok(path) = std::env::var("VEIL_CASCADE_BROWSER_REPORT") {
            let seed = std::env::var("VEIL_CASCADE_SEED").expect("provide seed to record evidence");
            std::fs::write(
                path,
                json!({"generator":2, "revision":std::env::var("GITHUB_SHA").ok(), "seed":seed, "rows":ROWS,
                                       "boundary":"Chromium DOM, judge requests, field writes",
                                       "schedules":inventory})
                .to_string(),
            )
            .unwrap();
        }
    })
    .await
    .expect("delayed echo trials timed out");
}
