//! Compare the entire public transcript in two executions with identical public inputs.
#![cfg(feature = "browser")]

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio::sync::Mutex as AsyncMutex;
use veil_adapter::Adapter;
use veil_adapter_cdp::ws::{Chrome, WsCdp};
use veil_adapter_cdp::{Cdp, CdpAdapter};
use veil_grant::{Lease, Refusal, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::{Denied, ProviderError, Secret, SecretSource, Vault};
use veil_worker::{
    Decision, FillCheckStage, FillDiagnostic, FillRefusal, Goal, Judge, Outcome, Worker,
    WorkerError,
};

const CHANGE_FORM: &str = "(() => { const e = document.createElement('input'); e.type = 'hidden'; document.forms[0].append(e); return true; })()";

const INSTALL_OBSERVER: &str = r"(() => {
    const target = document.querySelector('input');
    const proto = HTMLInputElement.prototype;
    const value = Object.getOwnPropertyDescriptor(proto, 'value');
    window.reviewCounts = { writes: 0, inputs: 0 };
    Object.defineProperty(proto, 'value', { ...value, set(next) {
        value.set.call(this, next);
        if (this === target) window.reviewCounts.writes++;
    }});
    target.addEventListener('input', () => window.reviewCounts.inputs++);
    return true;
})()";

const RESET_TRIAL: &str = r"(() => {
    document.querySelector('input[type=hidden]')?.remove();
    document.querySelector('input').value = '';
    window.reviewCounts = { writes: 0, inputs: 0 };
    return true;
})()";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Schedule {
    Authorized,
    ChangeBeforeRead,
    ChangeDuringRead,
}

struct Trial {
    secret: String,
    schedule: Schedule,
    reads: usize,
    requests: Vec<Vec<u8>>,
}

struct Provider {
    trial: Arc<Mutex<Trial>>,
    observer: Arc<AsyncMutex<WsCdp>>,
}

impl SecretSource for Provider {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(async {
            let (change, value) = {
                let mut trial = self.trial.lock().unwrap();
                trial.reads += 1;
                (
                    trial.schedule == Schedule::ChangeDuringRead,
                    trial.secret.clone(),
                )
            };
            if change {
                self.observer
                    .lock()
                    .await
                    .eval(CHANGE_FORM.into())
                    .await
                    .unwrap();
            }
            Ok(Secret::new(value))
        })
    }
}

struct RecordingJudge(Arc<Mutex<Trial>>);

impl Judge for RecordingJudge {
    type Error = Infallible;
    async fn decide(&mut self, request: &Json) -> Result<Decision, Self::Error> {
        let mut trial = self.0.lock().unwrap();
        let bytes = serde_json::to_vec(request).unwrap();
        assert!(
            !bytes
                .windows(trial.secret.len())
                .any(|window| window == trial.secret.as_bytes())
        );
        trial.requests.push(bytes);
        if trial.requests.len() == 1 {
            Ok(Decision::Fill {
                handle: 0,
                field: "Reference".into(),
            })
        } else {
            Ok(Decision::Done)
        }
    }
}

#[tokio::test]
async fn paired_secrets_preserve_judge_requests_and_refusal_events() {
    tokio::time::timeout(std::time::Duration::from_secs(60), run_pairs())
        .await
        .expect("paired browser trials timed out");
}

async fn run_pairs() {
    let chrome = Chrome::launch(0).unwrap();
    let observer = Arc::new(AsyncMutex::new(
        WsCdp::connect(&chrome.ws_url).await.unwrap(),
    ));
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    adapter
        .goto("data:text/html,<form method=post><input aria-label=Reference></form>")
        .await
        .unwrap();
    observer
        .lock()
        .await
        .eval(INSTALL_OBSERVER.into())
        .await
        .unwrap();
    let measured = adapter.measure_sink("Reference").await.unwrap();
    let subject = Subject {
        tenant: "review".into(),
        member: "reader".into(),
    };
    let trial = Arc::new(Mutex::new(Trial {
        secret: String::new(),
        schedule: Schedule::Authorized,
        reads: 0,
        requests: Vec::new(),
    }));
    let mut vault = Vault::new();
    // Reuse this grant to keep even the opaque handle in the goal identical in each pair.
    let handle = vault.register_source(
        "REFERENCE",
        subject.clone(),
        Provider {
            trial: Arc::clone(&trial),
            observer: Arc::clone(&observer),
        },
        Sink {
            origin: measured.page_origin,
            action_origin: measured.form_action_origin,
            method: measured.form_method,
            field: "Reference".into(),
        },
        measured.page_digest,
        Lease {
            expires_at: 100,
            single_use: false,
        },
    );
    let projection =
        Projection::with_tokens("review", vec![], None, false, Vocabulary::default().into());
    let mut worker = Worker::new(
        adapter,
        RecordingJudge(Arc::clone(&trial)),
        vault,
        projection,
        subject,
        Goal::FillForm,
    )
    .filling("Reference", handle);
    let mut report = Vec::new();
    for (name, schedule, expected_reads, expected_stage) in [
        ("authorized", Schedule::Authorized, 1, None),
        (
            "form-changed-before-read",
            Schedule::ChangeBeforeRead,
            0,
            Some(FillCheckStage::BeforeRead),
        ),
        (
            "form-changed-during-read",
            Schedule::ChangeDuringRead,
            1,
            Some(FillCheckStage::AfterRead),
        ),
    ] {
        let mut baseline = None;
        for secret in [
            veil_vault::mint_handle("synthetic"),
            veil_vault::mint_handle("longer-synthetic-value"),
        ] {
            let authorized = expected_stage.is_none();
            let mut browser = observer.lock().await;
            browser.eval(RESET_TRIAL.into()).await.unwrap();
            if schedule == Schedule::ChangeBeforeRead {
                browser.eval(CHANGE_FORM.into()).await.unwrap();
            }
            drop(browser);
            *trial.lock().unwrap() = Trial {
                secret: secret.clone(),
                schedule,
                reads: 0,
                requests: Vec::new(),
            };
            let mut events = Vec::new();
            let mut artifacts = Vec::new();
            let result = worker
                .run_with_diagnostics(2, |event| {
                    if let FillDiagnostic::Refused { stage, reason } = event {
                        events.push((stage, reason));
                    }
                    artifacts.push((
                        event.json_line(),
                        event.snapshot_svg(),
                        event.snapshot_png(),
                    ));
                })
                .await;
            if let Some(stage) = expected_stage {
                assert!(matches!(
                    result,
                    Err(WorkerError::Denied {
                        denied: Denied::Refused(Refusal::StalePage),
                        ..
                    })
                ));
                assert_eq!(
                    events,
                    [(
                        stage,
                        FillRefusal::Grant(Denied::Refused(Refusal::StalePage))
                    )]
                );
                assert_eq!(worker.run(1).await.unwrap(), Outcome::Done);
            } else {
                assert_eq!(result.unwrap(), Outcome::Done);
                assert!(events.is_empty());
            }
            let observation = observer
                .lock()
                .await
                .eval("[window.reviewCounts.writes, window.reviewCounts.inputs, document.querySelector('input').value]".into())
                .await
                .unwrap();
            assert!(
                observation
                    == json!([
                        usize::from(authorized),
                        usize::from(authorized),
                        if authorized { &secret } else { "" }
                    ]),
                "unexpected browser receipt"
            );
            let mut completed = trial.lock().unwrap();
            assert_eq!(completed.reads, expected_reads);
            let requests = std::mem::take(&mut completed.requests);
            assert_eq!(requests.len(), 2);
            let last: Value = serde_json::from_slice(&requests[1]).unwrap();
            let field = &last["state"]["elements"][0];
            assert_eq!(field["role"], "textbox");
            assert!(
                field["value"]
                    == if authorized {
                        json!("[filled]")
                    } else {
                        Value::Null
                    }
            );
            assert_eq!(artifacts.len(), 1);
            let (line, image, png) = &artifacts[0];
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert_eq!(
                *png == FillDiagnostic::Acknowledged.snapshot_png(),
                authorized
            );
            let record: Value = serde_json::from_str(line).unwrap();
            let expected_event = if authorized {
                "fill_acknowledged"
            } else {
                "fill_refused"
            };
            assert_eq!(record, json!({"schema": 1, "event": expected_event}));
            assert!(image.contains(if authorized {
                "Field write acknowledged"
            } else {
                "Fill refused"
            }));
            assert!(!image.contains(&secret));
            let transcript = (requests, events, artifacts);
            if let Some(first) = &baseline {
                assert!(first == &transcript, "paired public transcripts differed");
                report.push(json!({"schedule": name, "trials": 2, "judge_requests_per_trial": transcript.0.len(),
                    "refusal_events": transcript.1.iter().map(|(stage, reason)|
                        json!({"stage": format!("{stage:?}"), "reason": format!("{reason:?}")})).collect::<Vec<_>>(), "provider_reads_per_trial": completed.reads,
                    "field_writes_per_trial": observation[0], "input_events_per_trial": observation[1], "public_transcripts_equal": true}));
            } else {
                baseline = Some(transcript);
            }
        }
    }
    if let Some(path) = std::env::var_os("VEIL_REVIEW_BROWSER_REPORT") {
        std::fs::write(path, serde_json::to_vec(&report).unwrap()).unwrap();
    }
}
