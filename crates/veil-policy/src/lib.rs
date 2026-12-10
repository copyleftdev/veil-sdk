//! VEIL's policy layer: declare what is sensitive (the DSL), derive the per-field treatment, and
//! test the combination the per-field types cannot see (the k-anonymity set check).
//!
//! The DSL ([`Policy`]) answers "how is this one field handled". The cohort check ([`kanon`])
//! answers "do the admitted fields, together, still single a subject out" — the ceiling E07
//! measured. The bridge between them is [`Policy::qi_fields`]: the policy names which fields the
//! cohort reasons over, so a field can be admitted for utility yet still counted for
//! re-identification.

pub mod kanon;
pub mod policy;
pub mod types;

pub use kanon::{Classes, Cohort, Record, Suppression};
pub use policy::{Classification, ParseError, Pattern, Policy, Rule};
pub use types::{Generalize, Sensitivity, Treatment};
