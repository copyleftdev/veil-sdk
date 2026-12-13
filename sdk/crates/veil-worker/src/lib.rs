//! The worker turns a judge's choice into a checked, executed action. It constructs the sanitized
//! state (projection), lets the judge decide over it, and for any fill resolves the value through
//! the vault's grant check against the live measurement (E04/E08). The judge never sees plaintext;
//! the adapter receives a value only after the grant cleared.

mod diagnostic;

pub use diagnostic::FillDiagnostic;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use veil_adapter::{Action, Adapter, SinkMeasurement};
use veil_grant::{Digest, Observation, Subject};
use veil_projection::{Json, Projection};
use veil_vault::{Denied, ProviderError, ReleaseError, Vault};

/// What the judge decided over the projected state: an operation on an element, or a terminal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "op")]
pub enum Decision {
    Click {
        handle: u32,
    },
    Scroll {
        handle: u32,
    },
    /// Fill the element; the worker, not the judge, supplies the value from the vault.
    Fill {
        handle: u32,
        field: String,
    },
    Wait,
    Done,
    Blocked,
}

/// The decision model, behind a boundary (a hosted model, an LLM, an open reimplementation). It is handed the
/// already-projected request and returns a choice; it never receives raw page values.
pub trait Judge {
    type Error: core::error::Error + Send + Sync + 'static;
    fn decide(
        &mut self,
        projected_request: &Json,
    ) -> impl Future<Output = Result<Decision, Self::Error>> + Send;
}

#[derive(Debug, thiserror::Error)]
pub enum WorkerError<A: core::error::Error, J: core::error::Error> {
    #[error("adapter: {0}")]
    Adapter(#[source] A),
    #[error("secret provider: {0:?}")]
    Provider(ProviderError),
    #[error("judge: {0}")]
    Judge(#[source] J),
    #[error("the vault refused to release the value for field {field:?}: {denied:?}")]
    Denied { field: String, denied: Denied },
    #[error("the step budget was exhausted before the goal was reached")]
    Budget,
}

/// Position of the failed fill check relative to an external provider read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillCheckStage {
    BeforeRead,
    AfterRead,
}

/// Bounded diagnostics suitable for counting refusals without recording request data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRefusal {
    Grant(Denied),
    MeasurementFailed,
}

/// How the run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Blocked,
    BudgetExhausted,
}

/// The caller explicitly selects the text the judge may receive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goal {
    /// Fill the form using the vault handles declared with `Worker::filling`.
    FillForm,
    /// The caller has approved this reference for display to the judge.
    OpenPublicReference(String),
    /// Send caller-authored instructions through the normal credential projection.
    FreeText(String),
}

pub struct Worker<A, J> {
    adapter: A,
    judge: J,
    vault: Vault,
    projection: Projection,
    subject: Subject,
    goal: Goal,
    /// field name -> the vault handle whose value fills it.
    fills: HashMap<String, String>,
    clock: u64,
}

impl<A, J> core::fmt::Debug for Worker<A, J> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Worker")
            .field("subject", &self.subject)
            .field("fills", &self.fills.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl<A: Adapter, J: Judge> Worker<A, J> {
    pub fn new(
        adapter: A,
        judge: J,
        vault: Vault,
        projection: Projection,
        subject: Subject,
        goal: Goal,
    ) -> Self {
        Self {
            adapter,
            judge,
            vault,
            projection,
            subject,
            goal,
            fills: HashMap::new(),
            clock: 0,
        }
    }

    /// Declare that `field` is filled from `handle` (a value already registered in the vault).
    #[must_use]
    pub fn filling(mut self, field: impl Into<String>, handle: impl Into<String>) -> Self {
        self.fills.insert(field.into(), handle.into());
        self
    }

    fn goal_text(&self) -> String {
        match &self.goal {
            Goal::FillForm => {
                let mut handles: Vec<_> = self
                    .fills
                    .values()
                    .filter(|handle| self.vault.knows(handle))
                    .map(String::as_str)
                    .collect();
                handles.sort_unstable();
                handles.dedup();
                format!(
                    "Fill the form using the registered handles [{}].",
                    handles.join(", ")
                )
            }
            Goal::OpenPublicReference(reference) => format!("Open public reference {reference}."),
            Goal::FreeText(text) => text.clone(),
        }
    }

    fn request(&self, state: &Json) -> Json {
        Json::Object(vec![
            ("model".into(), Json::String("jev-latest".into())),
            ("state".into(), state.clone()),
            (
                "questions".into(),
                Json::Object(vec![(
                    "operation".into(),
                    Json::Object(vec![
                        (
                            "instructions".into(),
                            Json::Object(vec![("goal".into(), Json::String(self.goal_text()))]),
                        ),
                        ("criteria".into(), Json::Object(vec![])),
                    ]),
                )]),
            ),
        ])
    }

    /// Build the grant observation for a fill from the live sink measurement.
    fn observation(subject: &Subject, now: u64, handle: &str, m: &SinkMeasurement) -> Observation {
        Observation {
            session_subject: subject.clone(),
            handle: handle.to_owned(),
            chosen_field: m.field.clone(),
            field_origin: m.field_origin.clone(),
            form_method: m.form_method,
            form_action_origin: m.form_action_origin.clone(),
            page_origin: m.page_origin.clone(),
            page_digest: m.page_digest.clone(),
            now,
            consumed: false,
            sink_verified: m.sink_verified,
        }
    }

    /// Run the loop until the judge says done or blocked, or the budget runs out.
    ///
    /// # Errors
    /// Adapter or judge failure, a refused release, or budget exhaustion.
    pub async fn run(
        &mut self,
        max_steps: u32,
    ) -> Result<Outcome, WorkerError<A::Error, J::Error>> {
        self.run_with_refusal_observer(max_steps, |_, _| {}).await
    }

    /// Run the worker and notify the host when a fill measurement or grant check refuses.
    /// Both callback arguments contain only enum variants. Provider and execution errors
    /// retain their ordinary error paths; neither is a refusal by a fill check.
    ///
    /// # Errors
    /// Returns the same errors as [`Self::run`].
    pub async fn run_with_refusal_observer(
        &mut self,
        max_steps: u32,
        mut on_refusal: impl FnMut(FillCheckStage, FillRefusal),
    ) -> Result<Outcome, WorkerError<A::Error, J::Error>> {
        self.run_with_diagnostics(max_steps, |event| {
            if let FillDiagnostic::Refused { stage, reason } = event {
                on_refusal(stage, reason);
            }
        })
        .await
    }

    /// Report fill acknowledgments and check refusals as bounded diagnostic events.
    /// An execution error can have an unknown delivery outcome and emits neither.
    ///
    /// # Errors
    /// Returns the same errors as [`Self::run`].
    pub async fn run_with_diagnostics(
        &mut self,
        max_steps: u32,
        mut observe: impl FnMut(FillDiagnostic),
    ) -> Result<Outcome, WorkerError<A::Error, J::Error>> {
        for _ in 0..max_steps {
            self.clock += 1;
            let state = self.adapter.observe().await.map_err(WorkerError::Adapter)?;
            let projected = self.projection.project(&self.request(&state));
            let decision = self
                .judge
                .decide(&projected)
                .await
                .map_err(WorkerError::Judge)?;
            let action = match decision {
                Decision::Done => return Ok(Outcome::Done),
                Decision::Blocked => return Ok(Outcome::Blocked),
                Decision::Wait => Action::Wait,
                Decision::Click { handle } => Action::Click { handle },
                Decision::Scroll { handle } => Action::Scroll { handle },
                Decision::Fill { handle, field } => {
                    let mut check_stage = FillCheckStage::BeforeRead;
                    let value = self
                        .fill_value(handle, &field, &mut check_stage)
                        .await
                        .inspect_err(|err| match err {
                            WorkerError::Denied { denied, .. } => {
                                observe(FillDiagnostic::Refused {
                                    stage: check_stage,
                                    reason: FillRefusal::Grant(*denied),
                                });
                            }
                            WorkerError::Adapter(_) => {
                                observe(FillDiagnostic::Refused {
                                    stage: check_stage,
                                    reason: FillRefusal::MeasurementFailed,
                                });
                            }
                            _ => {}
                        })?;
                    Action::Fill { handle, value }
                }
            };
            self.adapter
                .execute(&action)
                .await
                .map_err(WorkerError::Adapter)?;
            if matches!(action, Action::Fill { .. }) {
                observe(FillDiagnostic::Acknowledged);
            }
        }
        Err(WorkerError::Budget)
    }

    async fn fill_value(
        &mut self,
        handle: u32,
        field: &str,
        stage: &mut FillCheckStage,
    ) -> Result<String, WorkerError<A::Error, J::Error>> {
        let vault_handle = self
            .fills
            .get(field)
            .cloned()
            .ok_or_else(|| WorkerError::Denied {
                field: field.to_owned(),
                denied: Denied::UnknownHandle,
            })?;
        let measurement = self
            .adapter
            .measure_fill(handle, field)
            .await
            .map_err(WorkerError::Adapter)?;
        let observation = Self::observation(&self.subject, self.clock, &vault_handle, &measurement);
        let value = self
            .vault
            .release_for_fill(&vault_handle, &observation, || async {
                *stage = FillCheckStage::AfterRead;
                let live = self.adapter.measure_fill(handle, field).await?;
                Ok(Self::observation(
                    &self.subject,
                    self.clock,
                    &vault_handle,
                    &live,
                ))
            })
            .await
            .map_err(|e| match e {
                ReleaseError::Observation(err) => WorkerError::Adapter(err),
                ReleaseError::Provider(err) => WorkerError::Provider(err),
                ReleaseError::Denied(denied) => WorkerError::Denied {
                    field: field.to_owned(),
                    denied,
                },
            })?
            .into_plaintext();
        Ok(value)
    }

    #[must_use]
    pub fn into_vault(self) -> Vault {
        self.vault
    }
}

/// A page digest over the worker's view, so a grant can be registered against the same value the
/// adapter will measure.
#[must_use]
pub fn digest_of(state: &Json) -> Digest {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(state)
        .unwrap_or_default()
        .hash(&mut h);
    Digest(format!("{:016x}", h.finish()))
}
