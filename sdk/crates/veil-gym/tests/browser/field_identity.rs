//! Change the fixture at an explicit provider-read barrier, without timing sleeps.
use std::convert::Infallible;
use std::future::{Future, ready};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::Notify;
use veil_adapter::{Action, Adapter};
use veil_adapter_cdp::{
    Cdp, CdpAdapter, CdpError,
    ws::{Chrome, WsCdp},
};
use veil_grant::{Lease, Observation, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::{Denied, ProviderError, Secret, SecretSource, Vault};
use veil_worker::{Decision, Goal, Judge, Outcome, Worker, WorkerError};

const MARKER: &str = "fixture-only-value";

#[derive(Default)]
struct ReadBarrier {
    reads: AtomicUsize,
    started: Notify,
    resume: Notify,
}

struct Source(Arc<ReadBarrier>);

impl SecretSource for Source {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(async {
            self.0.reads.fetch_add(1, Ordering::Relaxed);
            self.0.started.notify_one();
            self.0.resume.notified().await;
            Ok(Secret::new(MARKER.into()))
        })
    }
}

struct JudgeOnce(Option<Decision>);

impl Judge for JudgeOnce {
    type Error = Infallible;
    fn decide(
        &mut self,
        request: &Json,
    ) -> impl Future<Output = Result<Decision, Infallible>> + Send {
        assert!(!serde_json::to_string(request).unwrap().contains(MARKER));
        ready(Ok(self.0.take().unwrap_or(Decision::Done)))
    }
}

async fn run_case(change: &str, should_release: bool) {
    let chrome = Chrome::launch(0).unwrap();
    let mut observer = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    adapter.goto("data:text/html,<form method=post><input type=password aria-label=Password><input type=search aria-label=Search></form><time>10:00</time>").await.unwrap();
    observer
        .eval(
            include_str!("../fixtures/field-writes.js")
                .replace("__MARKER__", &serde_json::to_string(MARKER).unwrap()),
        )
        .await
        .unwrap();
    let measured = adapter.measure_sink("Password").await.unwrap();
    let subject = Subject {
        tenant: "fixture".into(),
        member: "reader".into(),
    };
    let sink = Sink {
        origin: measured.page_origin.clone(),
        action_origin: measured.form_action_origin.clone(),
        method: measured.form_method,
        field: "Password".into(),
    };
    let barrier = Arc::new(ReadBarrier::default());
    let mut vault = Vault::new();
    let handle = vault.register_source(
        "PASSWORD",
        subject.clone(),
        Source(Arc::clone(&barrier)),
        sink,
        measured.page_digest.clone(),
        Lease {
            expires_at: 20,
            single_use: true,
        },
    );
    let approved = Observation {
        session_subject: subject.clone(),
        handle: handle.clone(),
        chosen_field: measured.field,
        field_origin: measured.field_origin,
        form_method: measured.form_method,
        form_action_origin: measured.form_action_origin,
        page_origin: measured.page_origin,
        page_digest: measured.page_digest,
        now: 1,
        consumed: false,
        sink_verified: measured.sink_verified,
    };
    let judge = JudgeOnce(Some(Decision::Fill {
        handle: 0,
        field: "Password".into(),
    }));
    let projection =
        Projection::with_tokens("gym", vec![], None, false, Vocabulary::default().into());
    let mut worker = Worker::new(adapter, judge, vault, projection, subject, Goal::FillForm)
        .filling("Password", handle.clone());
    let mutate = async {
        barrier.started.notified().await;
        observer.eval(change.into()).await.unwrap();
        barrier.resume.notify_one();
    };
    let (result, ()) = tokio::time::timeout(Duration::from_secs(20), async {
        tokio::join!(worker.run(2), mutate)
    })
    .await
    .expect("fixture must reach and exit the provider-read barrier");
    let writes = observer.eval("window.fixtureWrites".into()).await.unwrap();
    let expected =
        serde_json::json!({"original": u8::from(should_release), "replacement": 0, "search": 0});
    assert_eq!(writes, expected, "individual field writes");
    assert_eq!(barrier.reads.load(Ordering::Relaxed), 1);
    // This synchronous check cannot read an external provider. It distinguishes an
    // unspent external grant from one consumed by a successful worker release.
    let denied = worker.into_vault().release(&handle, &approved).unwrap_err();
    if should_release {
        assert_eq!(result.unwrap(), Outcome::Done);
        assert_eq!(denied, Denied::AlreadySpent);
    } else {
        assert!(matches!(
            result,
            Err(WorkerError::Adapter(CdpError::FieldChanged))
        ));
        assert_eq!(denied, Denied::ExternalSource);
    }
}

#[tokio::test]
async fn unchanged_input_receives_one_write() {
    run_case("true", true).await;
}

#[tokio::test]
async fn timestamp_change_preserves_the_approved_input() {
    run_case("document.querySelector('time').textContent='10:01'", true).await;
}

#[tokio::test]
async fn replacing_the_input_preserves_the_unspent_grant() {
    run_case(
        "const old = document.querySelector('input'); old.replaceWith(old.cloneNode(true)); true",
        false,
    )
    .await;
}

#[tokio::test]
async fn final_write_refuses_a_reused_handle_in_a_new_document() {
    let chrome = Chrome::launch(0).unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    let mut observer = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let url = "data:text/html,<form method=post><input aria-label=Password type=password></form>";
    adapter.goto(url).await.unwrap();
    adapter.observe().await.unwrap();
    assert!(
        adapter
            .measure_fill(0, "Password")
            .await
            .unwrap()
            .sink_verified
    );

    // Another observation in the replacement document maps the same numeric handle
    // to a live password field. Only the original document was measured for this fill.
    adapter
        .goto(&format!("{url}<time>10:01</time>"))
        .await
        .unwrap();
    observer
        .eval(veil_adapter_cdp::OBSERVE_JS.into())
        .await
        .unwrap();
    let fill = Action::Fill {
        handle: 0,
        value: MARKER.into(),
    };
    for attempt in ["initial write", "retry without a new measurement"] {
        assert!(
            matches!(adapter.execute(&fill).await, Err(CdpError::FieldChanged)),
            "{attempt}"
        );
    }
    assert_eq!(
        observer
            .eval("document.querySelector('input').value".into())
            .await
            .unwrap(),
        ""
    );
}
