//! VEIL's projection: the state a decision model is shown. Tokenize the values VEIL holds to
//! handles, shape every number, admit page text only when a policy and a warmed vocabulary allow,
//! and (opt-in) address page-text value lines by the label above them. Pure: a function of an
//! ordered JSON request and a [`veil_policy::Policy`], independent of any model, judge or browser.

mod credentials;
mod message;
pub use message::{MessageReport, MessageRule, MessageVocabulary};
pub mod ordered;
pub mod projection;
mod schema;

pub use ordered::Json;
pub use projection::{HandleForm, Handles, Projection, Subject, Vocabulary, shape, vocabulary_key};
pub use veil_policy::{Generalize, Policy, Sensitivity, Treatment};
