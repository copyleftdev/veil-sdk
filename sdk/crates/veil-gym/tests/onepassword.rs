//! Run with scripts/onepassword_gym.py against a disposable synthetic item.
#![cfg(feature = "onepassword-connect")]
use serde_json::{Value, json};
use std::{convert::Infallible, env, fs};
use veil_adapter::Adapter;
use veil_adapter_cdp::{
    Cdp, CdpAdapter,
    ws::{Chrome, WsCdp},
};
use veil_grant::{Lease, Refusal, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::{
    Denied, ProviderError, Secret, SecretSource, Vault, onepassword::OnePasswordConnectSecret,
};
use veil_worker::{Decision, Goal, Judge, Outcome, Worker, WorkerError};

#[path = "support/count_reads.rs"]
mod count_reads;
use count_reads::CountReads;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn setting(name: &str) -> String {
    env::var(name).expect("use scripts/onepassword_gym.py")
}

fn source() -> OnePasswordConnectSecret {
    OnePasswordConnectSecret::new(
        &setting("VEIL_CONNECT_ORIGIN"),
        Secret::new(setting("VEIL_CONNECT_TOKEN")),
        &setting("VEIL_CONNECT_VAULT"),
        &setting("VEIL_CONNECT_ITEM"),
        &setting("VEIL_CONNECT_FIELD"),
    )
    .unwrap()
}

#[tokio::test]
#[ignore = "requires the Connect gym's fault fixture"]
async fn failed_read() {
    let expected = match setting("VEIL_CONNECT_EXPECT_ERROR").as_str() {
        "unavailable" => ProviderError::Unavailable,
        "invalid" => ProviderError::InvalidValue,
        "timeout" => ProviderError::Timeout,
        _ => panic!("unknown fixture case"),
    };
    assert_eq!(source().read().await.unwrap_err(), expected);
}

struct Recorder(Vec<Value>);
impl Judge for &mut Recorder {
    type Error = Infallible;
    async fn decide(&mut self, request: &Json) -> Result<Decision, Self::Error> {
        let request = serde_json::to_value(request).unwrap();
        let elements = request["state"]["elements"].as_array().unwrap();
        let handle = |label: &str| {
            let element = elements
                .iter()
                .find(|e| e["label"] == label)
                .expect("expected public portal control");
            u32::try_from(element["index"].as_u64().unwrap()).unwrap()
        };
        let decision = match self.0.len() {
            0 => Decision::Fill {
                handle: handle("Password"),
                field: "Password".into(),
            },
            1 => Decision::Click {
                handle: handle("Sign in"),
            },
            2 => Decision::Click {
                handle: handle("Open request"),
            },
            3 => Decision::Click {
                handle: handle("Confirm"),
            },
            4 => Decision::Done,
            _ => panic!("unexpected portal turn"),
        };
        self.0.push(request);
        Ok(decision)
    }
}

#[tokio::test]
#[ignore = "requires a disposable item and Chromium"]
async fn portal_walk() {
    let chrome = Chrome::launch(0).unwrap();
    let mut witness = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    adapter.goto("data:text/html,<form method=post><input aria-label=Password type=password><button type=button>Sign in</button></form><main></main>").await.unwrap();
    witness
        .eval(include_str!("fixtures/onepassword-walk.js").into())
        .await
        .unwrap();
    let target = adapter.measure_sink("Password").await.unwrap();
    let sink = Sink {
        field: "Password".into(),
        origin: target.page_origin,
        method: target.form_method,
        action_origin: target.form_action_origin,
    };
    let subject = Subject {
        tenant: "gym".into(),
        member: "operator".into(),
    };
    let vocab: std::sync::Arc<Vocabulary> = Vocabulary::from_crawl(r#"{"sessions":[{"payer":"gym","units":["Password","Sign in","Open request","Review","Confirm","Complete"]}]}"#,1.0,1).unwrap().into();
    let expected = setting("VEIL_CONNECT_EXPECT");
    let neighbor = setting("VEIL_CONNECT_NEIGHBOR");
    for allowed in [false, true] {
        let mut vault = Vault::new();
        let mut owner = subject.clone();
        if !allowed {
            owner.member = "other".into();
        }
        let reads = Arc::new(AtomicUsize::new(0));
        let handle = vault.register_source(
            "PASSWORD",
            owner,
            CountReads {
                source: source(),
                count: reads.clone(),
            },
            sink.clone(),
            target.page_digest.clone(),
            Lease {
                expires_at: 30,
                single_use: true,
            },
        );
        let projection = Projection::with_tokens("gym", vec![], None, false, vocab.clone());
        let mut recorder = Recorder(Vec::new());
        let mut worker = Worker::new(
            adapter,
            &mut recorder,
            vault,
            projection,
            subject.clone(),
            Goal::FreeText("Complete the request".into()),
        )
        .filling("Password", handle.clone());
        let result = worker.run(5).await;
        assert_eq!(reads.load(Ordering::Relaxed), usize::from(allowed));
        if allowed {
            assert_eq!(result.unwrap(), Outcome::Done);
            let evidence = witness.eval("[window.receipts, window.reviewed, document.querySelector('main').textContent]".into()).await.unwrap();
            assert!(
                evidence == json!([[expected], expected, "Complete"]),
                "portal receipt, review, or confirmation differed"
            );
            let mut spent = worker.into_vault();
            let retry = veil_grant::Observation {
                session_subject: subject.clone(),
                handle: handle.clone(),
                chosen_field: sink.field.clone(),
                field_origin: sink.origin.clone(),
                form_method: sink.method,
                form_action_origin: sink.action_origin.clone(),
                page_origin: sink.origin.clone(),
                page_digest: target.page_digest.clone(),
                now: 6,
                consumed: false,
                sink_verified: true,
            };
            assert_eq!(
                spent.release(&handle, &retry).unwrap_err(),
                Denied::AlreadySpent
            );
            assert_eq!(reads.load(Ordering::Relaxed), 1);
            let transcript = serde_json::to_string(&recorder.0).unwrap();
            for private in [&expected, &neighbor, &setting("VEIL_CONNECT_TOKEN")] {
                assert!(
                    !transcript.contains(private),
                    "private marker reached model"
                );
            }
            assert!(
                recorder.0[3]["state"]["page"]["text"]
                    .as_str()
                    .unwrap()
                    .lines()
                    .any(|line| line == "[withheld]")
            );
            assert!(
                recorder.0[3]["state"]["page"]["text"]
                    .as_str()
                    .unwrap()
                    .lines()
                    .any(|line| line == "Review")
            );
            fs::write(setting("VEIL_CONNECT_TRACE"), transcript).unwrap();
            return;
        }
        assert!(matches!(
            result,
            Err(WorkerError::Denied {
                denied: Denied::Refused(Refusal::WrongSubject),
                ..
            })
        ));
        assert_eq!(
            witness.eval("window.receipts.length".into()).await.unwrap(),
            0
        );
        adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
            .await
            .unwrap();
    }
}
