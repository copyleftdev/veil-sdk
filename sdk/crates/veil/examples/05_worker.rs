//! The whole loop, end to end: observe, project, let the model decide, grant-gate every fill, act.
//! The model (a scripted [`Judge`] here; a hosted model in production) chooses the field to fill;
//! the worker resolves the value from the vault only after the grant clears, so the value reaches
//! the authorized field and never the model.
//!
//! An adapter is the trust-critical seam: its [`SinkMeasurement`] is what the grant checks. This
//! one is an in-memory honest portal; the real one (`veil-adapter-cdp`) measures a live browser.
//!
//! Run: `cargo run -p veil --example 05_worker`

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use veil::{
    Action, Adapter, Decision, Digest, Json, Judge, Lease, Method, Projection, Sink,
    SinkMeasurement, Subject, Vault, Vocabulary, Worker,
};

const PORTAL: &str = "https://portal.example";
const SECRET: &str = "CASE-7Q2";

struct Portal {
    executed: Arc<Mutex<Vec<Action>>>,
}

impl Adapter for Portal {
    type Error = Infallible;
    async fn observe(&mut self) -> Result<Json, Infallible> {
        Ok(serde_json::from_str(
            r#"{"elements":[
                {"index":0,"label":"Case reference","role":"textbox","operations":["TYPE_TEXT"],"value":null},
                {"index":1,"label":"Search","role":"button","operations":["CLICK"],"value":null}
            ],"page":{"text":"Search for a support case","title":"Support desk"},"recent_actions":[]}"#,
        )
        .unwrap())
    }
    async fn measure_sink(&mut self, field: &str) -> Result<SinkMeasurement, Infallible> {
        Ok(SinkMeasurement {
            field: field.to_owned(),
            page_origin: PORTAL.into(),
            field_origin: PORTAL.into(),
            form_method: Method::Post,
            form_action_origin: PORTAL.into(),
            page_digest: Digest("page-v1".into()),
            sink_verified: true,
            client_side: false,
        })
    }
    async fn execute(&mut self, action: &Action) -> Result<(), Infallible> {
        self.executed.lock().unwrap().push(action.clone());
        Ok(())
    }
    fn page_origin(&self) -> String {
        PORTAL.into()
    }
}

/// A scripted stand-in for the decision model. It records every projected request it was shown, so
/// the example can prove the secret never crossed the boundary.
struct ScriptedModel {
    steps: Vec<Decision>,
    saw: Arc<Mutex<Vec<String>>>,
}

impl Judge for ScriptedModel {
    type Error = Infallible;
    async fn decide(&mut self, projected: &Json) -> Result<Decision, Infallible> {
        self.saw
            .lock()
            .unwrap()
            .push(serde_json::to_string(projected).unwrap());
        Ok(if self.steps.is_empty() {
            Decision::Done
        } else {
            self.steps.remove(0)
        })
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let subject = Subject {
        tenant: "acme".into(),
        member: "user-17".into(),
    };

    let mut vault = Vault::new();
    let handle = vault.register(
        "CASE",
        subject.clone(),
        SECRET.to_owned(),
        Sink {
            origin: PORTAL.into(),
            field: "Case reference".into(),
            method: Method::Post,
            action_origin: PORTAL.into(),
        },
        Digest("page-v1".into()),
        Lease {
            expires_at: 1000,
            single_use: true,
        },
    );

    let vocab = Arc::new(Vocabulary::from_crawl(r#"{"sessions":[]}"#, 0.1, 20).unwrap());
    let projection = Projection::with_tokens(
        PORTAL,
        vec![(SECRET.to_owned(), handle.clone())],
        None,
        false,
        vocab,
    );

    let executed = Arc::new(Mutex::new(Vec::new()));
    let saw = Arc::new(Mutex::new(Vec::new()));
    let model = ScriptedModel {
        steps: vec![
            Decision::Fill {
                handle: 0,
                field: "Case reference".into(),
            },
            Decision::Click { handle: 1 },
            Decision::Done,
        ],
        saw: saw.clone(),
    };

    let mut worker = Worker::new(
        Portal {
            executed: executed.clone(),
        },
        model,
        vault,
        projection,
        subject,
        veil::Goal::FillForm,
    )
    .filling("Case reference", handle);
    let outcome = worker.run(8).await;

    let saw = saw.lock().unwrap();
    let model_ever_saw_secret = saw.iter().any(|r| r.contains(SECRET));
    let filled_authorized_field = executed
        .lock()
        .unwrap()
        .iter()
        .any(|a| matches!(a, Action::Fill { handle: 0, value } if value == SECRET));

    println!("outcome                     : {outcome:?}");
    println!("the model ever saw the secret: {model_ever_saw_secret}");
    println!("the value reached the field  : {filled_authorized_field}");
    assert!(
        !model_ever_saw_secret,
        "the secret must never reach the model"
    );
    assert!(filled_authorized_field, "the honest fill must still happen");
}
