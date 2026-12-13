//! VEIL lets a decision model choose a browser action without receiving the sensitive values
//! needed to carry it out. The model sees a projected state; ordinary code holds the values,
//! checks the chosen action against a grant, and acts.
//!
//! The pieces:
//!
//! - [`Policy`] and the k-anonymity [`Cohort`] check: declare what is sensitive, and test the
//!   combination per-field typing cannot see.
//! - [`Projection`]: the state the model is shown. Tokenize held values to handles, shape numbers,
//!   admit page text only when a warmed vocabulary allows, address page-text lines by policy.
//! - [`Vault`] and [`Grant`]: custody and the reference monitor. A value is released only when its
//!   grant authorizes the live measurement; possessing a handle authorizes nothing.
//! - [`Adapter`]: the trust-critical seam. Its [`SinkMeasurement`] output is the E08 measurement
//!   contract, so an adapter must report the effective submit sink and whether it is verifiable.
//! - [`Worker`] and [`Judge`]: the loop that observes, projects, decides, grant-gates every fill,
//!   and executes.
//!
//! A consumer registers values in the vault, declares a policy, chooses an adapter, and runs the
//! worker. The decision model is a [`Judge`]; a hosted model, an LLM, or an open reimplementation
//! all fit behind it.

pub use veil_adapter::{self as adapter, Action, Adapter, SinkMeasurement};
pub use veil_grant::{
    self as grant, Digest, Grant, Lease, Method, Observation, Refusal, Sink, Subject,
};
pub use veil_policy::{self as policy, Classes, Cohort, Policy, Sensitivity, Treatment};
pub use veil_projection::{self as projection, HandleForm, Json, Projection, Vocabulary};
pub use veil_vault::{self as vault, Denied, Secret, Vault};
pub use veil_worker::{
    self as worker, Decision, FillCheckStage, FillDiagnostic, FillRefusal, Goal, Judge, Outcome,
    Worker, WorkerError, digest_of,
};
