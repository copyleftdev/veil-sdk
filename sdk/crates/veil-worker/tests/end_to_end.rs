//! The whole SDK loop, headless: a mock adapter stands in for the browser, a scripted judge for
//! The model. The value reaches the field only through the vault's grant check; a mismatched sink is
//! refused even though the judge chose the fill.

use std::convert::Infallible;

use veil_adapter::{Action, Adapter, SinkMeasurement};
use veil_grant::{Digest, Lease, Method, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::Vault;
use veil_worker::{Decision, FillDiagnostic, Judge, Outcome, Worker};

const PORTAL: &str = "https://portal.example";

fn state() -> Json {
    // one textbox "Member ID" (handle 0) and one button "Search" (handle 1)
    Json::Object(vec![
        (
            "elements".into(),
            Json::Array(vec![
                Json::Object(vec![
                    ("index".into(), Json::Number(0.into())),
                    ("label".into(), Json::String("Member ID".into())),
                    ("role".into(), Json::String("textbox".into())),
                    (
                        "operations".into(),
                        Json::Array(vec![Json::String("TYPE_TEXT".into())]),
                    ),
                    ("value".into(), Json::Null),
                ]),
                Json::Object(vec![
                    ("index".into(), Json::Number(1.into())),
                    ("label".into(), Json::String("Search".into())),
                    ("role".into(), Json::String("button".into())),
                    (
                        "operations".into(),
                        Json::Array(vec![Json::String("CLICK".into())]),
                    ),
                    ("value".into(), Json::Null),
                ]),
            ]),
        ),
        (
            "page".into(),
            Json::Object(vec![
                ("text".into(), Json::String("Find your benefits".into())),
                ("title".into(), Json::Null),
                ("url".into(), Json::Null),
            ]),
        ),
        ("recent_actions".into(), Json::Array(vec![])),
    ])
}

struct MockAdapter {
    action_origin: String, // where the measured sink claims to submit
    verified: bool,
    log: std::sync::Arc<std::sync::Mutex<Vec<Action>>>,
}
impl Adapter for MockAdapter {
    type Error = Infallible;
    async fn observe(&mut self) -> Result<Json, Infallible> {
        Ok(state())
    }
    async fn measure_sink(&mut self, field: &str) -> Result<SinkMeasurement, Infallible> {
        Ok(SinkMeasurement {
            field: field.to_owned(),
            page_origin: PORTAL.into(),
            field_origin: PORTAL.into(),
            form_method: Method::Post,
            form_action_origin: self.action_origin.clone(),
            page_digest: Digest("page-1".into()),
            sink_verified: self.verified,
            client_side: false,
        })
    }
    async fn execute(&mut self, action: &Action) -> Result<(), Infallible> {
        self.log.lock().unwrap().push(action.clone());
        Ok(())
    }
    fn page_origin(&self) -> String {
        PORTAL.into()
    }
}

// Scripted: fill Member ID, click Search, done.
struct Script(Vec<Decision>);
impl Judge for Script {
    type Error = Infallible;
    async fn decide(&mut self, _: &Json) -> Result<Decision, Infallible> {
        Ok(if self.0.is_empty() {
            Decision::Done
        } else {
            self.0.remove(0)
        })
    }
}

fn subject() -> Subject {
    Subject {
        tenant: "acme".into(),
        member: "M-1".into(),
    }
}
fn vocab() -> std::sync::Arc<Vocabulary> {
    std::sync::Arc::new(Vocabulary::from_crawl(r#"{"sessions":[]}"#, 0.1, 20).unwrap())
}
fn script() -> Vec<Decision> {
    vec![
        Decision::Fill {
            handle: 0,
            field: "Member ID".into(),
        },
        Decision::Click { handle: 1 },
        Decision::Done,
    ]
}

fn worker(
    action_origin: &str,
    verified: bool,
    log: &std::sync::Arc<std::sync::Mutex<Vec<Action>>>,
) -> Worker<MockAdapter, Script> {
    let mut vault = Vault::new();
    let sink = Sink {
        origin: PORTAL.into(),
        field: "Member ID".into(),
        method: Method::Post,
        action_origin: PORTAL.into(),
    };
    let handle = vault.register(
        "MEMBER",
        subject(),
        "SECRET-MEMBER-VALUE".into(),
        sink,
        Digest("page-1".into()),
        Lease {
            expires_at: 1000,
            single_use: true,
        },
    );
    let adapter = MockAdapter {
        action_origin: action_origin.into(),
        verified,
        log: log.clone(),
    };
    // the projection tokenizes the held value to the exact handle the vault minted (E02).
    let projection = Projection::with_tokens(
        PORTAL,
        vec![("SECRET-MEMBER-VALUE".into(), handle.clone())],
        None,
        false,
        vocab(),
    );
    Worker::new(
        adapter,
        Script(script()),
        vault,
        projection,
        subject(),
        veil_worker::Goal::FreeText("find the member".into()),
    )
    .filling("Member ID", handle)
}

#[tokio::test]
async fn the_value_reaches_the_field_only_through_a_cleared_grant() {
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut w = worker(PORTAL, true, &log);
    let mut events = Vec::new();
    let outcome = w
        .run_with_diagnostics(10, |event| events.push(event))
        .await
        .expect("the authorized run completes");
    assert_eq!(events, [FillDiagnostic::Acknowledged]);
    assert_eq!(outcome, Outcome::Done);
    let actions = log.lock().unwrap();
    let fill = actions.iter().find_map(|a| {
        if let Action::Fill { value, .. } = a {
            Some(value.clone())
        } else {
            None
        }
    });
    assert_eq!(
        fill.as_deref(),
        Some("SECRET-MEMBER-VALUE"),
        "the real value reached the fill only after the grant cleared"
    );
}

#[tokio::test]
async fn a_retargeted_sink_is_refused_though_the_judge_chose_the_fill() {
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut w = worker("https://evil.example", true, &log);
    let err = w
        .run(10)
        .await
        .expect_err("a retargeted action origin must be refused");
    assert!(format!("{err}").contains("Member ID"), "{err}");
    assert!(
        !log.lock()
            .unwrap()
            .iter()
            .any(|a| matches!(a, Action::Fill { .. })),
        "no fill executed when the sink is unauthorized"
    );
}

#[tokio::test]
async fn an_unverifiable_sink_is_refused() {
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut w = worker(PORTAL, false, &log);
    assert!(
        w.run(10).await.is_err(),
        "sink_verified = false must stop the release"
    );
    assert!(
        !log.lock()
            .unwrap()
            .iter()
            .any(|a| matches!(a, Action::Fill { .. }))
    );
}

#[tokio::test]
async fn the_step_clock_advances_so_a_short_lease_expires() {
    // A lease good only through now < 1 is expired by the first fill (clock reaches 1), so the
    // release is refused. If the clock did not advance, the fill would wrongly succeed.
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut vault = Vault::new();
    let sink = Sink {
        origin: PORTAL.into(),
        field: "Member ID".into(),
        method: Method::Post,
        action_origin: PORTAL.into(),
    };
    let handle = vault.register(
        "MEMBER",
        subject(),
        "SECRET".into(),
        sink,
        Digest("page-1".into()),
        Lease {
            expires_at: 1,
            single_use: true,
        },
    );
    let projection = Projection::with_tokens(
        PORTAL,
        vec![("SECRET".into(), handle.clone())],
        None,
        false,
        vocab(),
    );
    let adapter = MockAdapter {
        action_origin: PORTAL.into(),
        verified: true,
        log: log.clone(),
    };
    let mut w = Worker::new(
        adapter,
        Script(script()),
        vault,
        projection,
        subject(),
        veil_worker::Goal::FreeText("find the member".into()),
    )
    .filling("Member ID", handle);
    assert!(
        w.run(10).await.is_err(),
        "the lease expired by the time the clock reached the fill step"
    );
    assert!(
        !log.lock()
            .unwrap()
            .iter()
            .any(|a| matches!(a, Action::Fill { .. }))
    );
}

#[tokio::test]
async fn the_worker_is_debuggable_and_yields_its_real_vault() {
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut vault = Vault::new();
    let sink = Sink {
        origin: PORTAL.into(),
        field: "Member ID".into(),
        method: Method::Post,
        action_origin: PORTAL.into(),
    };
    let handle = vault.register(
        "MEMBER",
        subject(),
        "SECRET".into(),
        sink,
        Digest("page-1".into()),
        Lease {
            expires_at: 1000,
            single_use: true,
        },
    );
    let projection = Projection::with_tokens(
        PORTAL,
        vec![("SECRET".into(), handle.clone())],
        None,
        false,
        vocab(),
    );
    let adapter = MockAdapter {
        action_origin: PORTAL.into(),
        verified: true,
        log,
    };
    let w = Worker::new(
        adapter,
        Script(script()),
        vault,
        projection,
        subject(),
        veil_worker::Goal::FreeText("find the member".into()),
    )
    .filling("Member ID", handle.clone());
    assert!(
        format!("{w:?}").contains("Worker"),
        "the manual Debug names the type"
    );
    let returned = w.into_vault();
    assert!(
        returned.knows(&handle),
        "into_vault returns the real vault, not a default empty one"
    );
}
