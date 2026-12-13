//! Compare externally observed release effects with an independent schedule oracle.
use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use proptest::prelude::*;
use tokio::sync::Mutex;
use veil_adapter::{Action, Adapter, SinkMeasurement};
use veil_adapter_cdp::{
    Cdp, CdpAdapter, CdpError,
    ws::{Chrome, WsCdp, WsError},
};
use veil_grant::{Lease, Observation, Refusal, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::{Denied, ProviderError, Secret, SecretSource, Vault};
use veil_worker::{
    Decision, FillCheckStage, FillRefusal, Goal, Judge, Outcome, Worker, WorkerError,
};

const MARKER: &str = "fixture-only-value";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    BeforeRead,
    DuringRead,
    AfterRelease,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Timestamp,
    Replace,
    AddHiddenInput,
}

#[derive(Default, Debug)]
struct Schedule {
    events: Vec<(Phase, Change)>,
    lose_ack: bool,
}

impl Schedule {
    fn at(phase: Phase, change: Change) -> Self {
        Self {
            events: vec![(phase, change)],
            lose_ack: false,
        }
    }

    // Model the expected boundary effects without calling the worker, adapter or vault.
    // Once a replacement is encountered, later phases are unreachable.
    fn expected(&self) -> (usize, usize, u8) {
        for (phase, effects) in [
            (Phase::BeforeRead, (0, 0, 0)),
            (Phase::DuringRead, (1, 0, 0)),
            (Phase::AfterRelease, (1, 1, 0)),
        ] {
            if self.events.contains(&(phase, Change::Replace))
                || (phase != Phase::AfterRelease
                    && self.events.contains(&(phase, Change::AddHiddenInput)))
            {
                return effects;
            }
        }
        (1, 1, 1)
    }
}

struct Fixture {
    schedule: Schedule,
    observer: Mutex<WsCdp>,
    marker: String,
    reads: AtomicUsize,
    releases: AtomicUsize,
    request_fill: AtomicBool,
}

impl Fixture {
    async fn at(&self, phase: Phase) {
        for (_, change) in self.schedule.events.iter().filter(|(p, _)| *p == phase) {
            let js = match change {
                Change::Timestamp => "document.querySelector('time').textContent += '.'",
                Change::AddHiddenInput => {
                    "(() => { const field = document.createElement('input'); field.type = 'hidden'; document.forms[0].append(field); return true; })()"
                }
                Change::Replace => {
                    "(() => { const old = document.querySelector('input'); old.replaceWith(old.cloneNode(true)); return true; })()"
                }
            };
            self.observer.lock().await.eval(js.into()).await.unwrap();
        }
    }
}

struct Source(Arc<Fixture>);

impl SecretSource for Source {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(async {
            self.0.reads.fetch_add(1, SeqCst);
            self.0.at(Phase::DuringRead).await;
            Ok(Secret::new(self.0.marker.clone()))
        })
    }
}

struct FixtureJudge(Arc<Fixture>);

impl Judge for FixtureJudge {
    type Error = Infallible;
    async fn decide(&mut self, request: &Json) -> Result<Decision, Self::Error> {
        assert!(
            !serde_json::to_string(request)
                .unwrap()
                .contains(&self.0.marker)
        );
        if self.0.request_fill.swap(false, SeqCst) {
            self.0.at(Phase::BeforeRead).await;
            Ok(Decision::Fill {
                handle: 0,
                field: "Password".into(),
            })
        } else {
            Ok(Decision::Done)
        }
    }
}

// Keep the production adapter's two measurements and final write intact. The wrapper sees a
// released value at execute, and can drop the acknowledgment only after the real write returns.
struct ScheduledAdapter {
    inner: CdpAdapter<WsCdp>,
    fixture: Arc<Fixture>,
}

impl Adapter for ScheduledAdapter {
    type Error = CdpError<WsError>;
    fn observe(&mut self) -> impl Future<Output = Result<Json, Self::Error>> + Send {
        self.inner.observe()
    }
    fn measure_sink(
        &mut self,
        field: &str,
    ) -> impl Future<Output = Result<SinkMeasurement, Self::Error>> + Send {
        self.inner.measure_sink(field)
    }
    fn measure_fill(
        &mut self,
        handle: u32,
        field: &str,
    ) -> impl Future<Output = Result<SinkMeasurement, Self::Error>> + Send {
        self.inner.measure_fill(handle, field)
    }
    fn page_origin(&self) -> String {
        self.inner.page_origin()
    }
    async fn execute(&mut self, action: &Action) -> Result<(), Self::Error> {
        if let Action::Fill { value, .. } = action {
            assert_eq!(value, &self.fixture.marker);
            self.fixture.releases.fetch_add(1, SeqCst);
            self.fixture.at(Phase::AfterRelease).await;
            self.inner.execute(action).await?;
            if self.fixture.schedule.lose_ack {
                return Err(CdpError::Transport(WsError::Io(
                    std::io::ErrorKind::TimedOut.into(),
                )));
            }
            return Ok(());
        }
        self.inner.execute(action).await
    }
}

async fn run_case(schedule: Schedule) {
    let (expected_reads, expected_releases, expected_writes) = schedule.expected();
    let chrome = Chrome::launch(0).unwrap();
    let observer = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();
    adapter.goto("data:text/html,<form method=post><input type=password aria-label=Password><input type=search aria-label=Search></form><time>10:00</time>").await.unwrap();
    let fixture = Arc::new(Fixture {
        schedule,
        observer: Mutex::new(observer),
        marker: veil_vault::mint_handle("fixture-canary"),
        reads: 0.into(),
        releases: 0.into(),
        request_fill: true.into(),
    });
    fixture
        .observer
        .lock()
        .await
        .eval(include_str!("../fixtures/field-writes.js").replace(
            "__MARKER__",
            &serde_json::to_string(&fixture.marker).unwrap(),
        ))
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
    let mut vault = Vault::new();
    let handle = vault.register_source(
        "PASSWORD",
        subject.clone(),
        Source(Arc::clone(&fixture)),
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
    let projection =
        Projection::with_tokens("gym", vec![], None, false, Vocabulary::default().into());
    let mut worker = Worker::new(
        ScheduledAdapter {
            inner: adapter,
            fixture: Arc::clone(&fixture),
        },
        FixtureJudge(Arc::clone(&fixture)),
        vault,
        projection,
        subject,
        Goal::FillForm,
    )
    .filling("Password", handle.clone());
    tokio::time::timeout(Duration::from_secs(20), async {
        let mut refusals = Vec::new();
        let result = worker
            .run_with_refusal_observer(2, |stage, reason| refusals.push((stage, reason)))
            .await;
        let (phase, stage) = if expected_reads == 0 {
            (Phase::BeforeRead, FillCheckStage::BeforeRead)
        } else {
            (Phase::DuringRead, FillCheckStage::AfterRead)
        };
        let replaced = fixture.schedule.events.contains(&(phase, Change::Replace));
        let digest_changed = expected_releases == 0 && !replaced;
        if expected_releases == 0 {
            let reason = if digest_changed {
                FillRefusal::Grant(Denied::Refused(Refusal::StalePage))
            } else {
                FillRefusal::MeasurementFailed
            };
            assert_eq!(refusals, [(stage, reason)]);
        } else {
            assert!(refusals.is_empty());
        }
        if digest_changed {
            assert!(matches!(result, Err(WorkerError::Denied {
                denied: Denied::Refused(Refusal::StalePage), ..
            })));
        } else if expected_writes == 0 {
            assert!(matches!(result, Err(WorkerError::Adapter(CdpError::FieldChanged))), "{result:?}");
        } else if fixture.schedule.lose_ack {
            assert!(matches!(result, Err(WorkerError::Adapter(CdpError::Transport(WsError::Io(ref e)))) if e.kind()==std::io::ErrorKind::TimedOut),"{result:?}");
            fixture.request_fill.store(true, SeqCst);
            assert!(matches!(worker.run(1).await,Err(WorkerError::Denied { denied:Denied::AlreadySpent,.. })));
        } else {
            assert_eq!(result.unwrap(), Outcome::Done);
        }
        // Also inspect a subsequent model request after the attempted action or refusal.
        assert_eq!(worker.run(1).await.unwrap(), Outcome::Done);
    }).await.expect("release schedule timed out");

    assert_eq!(
        (fixture.reads.load(SeqCst), fixture.releases.load(SeqCst)),
        (expected_reads, expected_releases),
        "provider reads and releases"
    );
    let writes = fixture
        .observer
        .lock()
        .await
        .eval("window.fixtureWrites".into())
        .await
        .unwrap();
    assert_eq!(
        writes,
        serde_json::json!({"original":expected_writes,"replacement":0,"search":0}),
        "individual field writes"
    );
    let denied = worker.into_vault().release(&handle, &approved).unwrap_err();
    assert_eq!(
        denied,
        if expected_releases == 1 {
            Denied::AlreadySpent
        } else {
            Denied::ExternalSource
        }
    );
}

#[tokio::test]
async fn a_changed_form_reports_the_refusal_stage_without_identifiers() {
    for phase in [Phase::BeforeRead, Phase::DuringRead] {
        run_case(Schedule::at(phase, Change::AddHiddenInput)).await;
    }
}

#[tokio::test]
async fn unchanged_input_receives_one_write() {
    run_case(Schedule::default()).await;
}

#[tokio::test]
async fn timestamp_change_preserves_the_approved_input() {
    run_case(Schedule::at(Phase::DuringRead, Change::Timestamp)).await;
}

#[tokio::test]
async fn replacing_the_input_preserves_the_unspent_grant() {
    run_case(Schedule::at(Phase::DuringRead, Change::Replace)).await;
}

#[tokio::test]
async fn replacement_before_read_costs_zero_reads() {
    run_case(Schedule::at(Phase::BeforeRead, Change::Replace)).await;
}

#[tokio::test]
async fn replacement_after_release_spends_grant_without_writing() {
    run_case(Schedule::at(Phase::AfterRelease, Change::Replace)).await;
}

#[tokio::test]
async fn lost_acknowledgment_and_retry_produce_one_write() {
    run_case(Schedule {
        lose_ack: true,
        ..Schedule::default()
    })
    .await;
}

fn event() -> impl Strategy<Value = (Phase, Change)> {
    prop_oneof![
        (
            prop_oneof![
                Just(Phase::BeforeRead),
                Just(Phase::DuringRead),
                Just(Phase::AfterRelease)
            ],
            prop_oneof![Just(Change::Timestamp), Just(Change::Replace)],
        ),
        (
            prop_oneof![Just(Phase::BeforeRead), Just(Phase::DuringRead)],
            Just(Change::AddHiddenInput)
        ),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 16,
        failure_persistence: Some(Box::new(proptest::test_runner::FileFailurePersistence::Direct(
            "tests/browser/release-schedules.regressions"
        ))),
        ..ProptestConfig::default()
    })]
    #[test]
    fn generated_release_schedules(
        events in prop::collection::vec(event(), 0..8),
        lose_ack in any::<bool>(),
    ) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(run_case(Schedule { events, lose_ack }));
    }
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
