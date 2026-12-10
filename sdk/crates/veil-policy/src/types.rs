//! The sensitivity types E07 showed cover a domain, and the treatment each one carries.

use serde::{Deserialize, Serialize};

/// What kind of thing a field holds, in the beholder's judgement. The treatment follows from the
/// type; the type follows from a declaration, never from inspecting a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    /// Application-defined private field whose value and literal request echoes are protected.
    Sensitive,
    /// A direct identifier (member id, claim number, NPI). Removed and replaced by a handle.
    Identifier,
    /// A value that identifies in combination (name, date, ZIP, tooth). Generalized, and admitted
    /// only when the cohort stays k-anonymous.
    QuasiIdentifier,
    /// A magnitude whose digits carry no navigation signal (amounts, counts). Shaped away.
    Measure,
    /// Shared domain vocabulary (procedure codes, adjustment reasons). Admitted — but E07 shows it
    /// can still re-identify in combination, so a rule may still mark it into the QI set.
    ReferenceCode,
    /// Static interface language (payer name, headings, button text). Admitted when shared.
    Label,
}

/// How a field is rendered into the model's view. One per [`Sensitivity`], with the parameters a
/// rule may set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "treatment")]
pub enum Treatment {
    /// Replace with a session-random, kind-labeled handle (E02).
    Handle,
    /// Generalize per the spec, then leave to the cohort's k-anon check.
    Generalize { spec: Generalize },
    /// Replace every digit run with `#` (E03).
    Shape,
    /// Pass through.
    Admit,
    /// Pass through only if shown to at least `theta` of the origin's distinct subjects (E03).
    AdmitIfShared { theta: f64 },
    /// Withhold, in place, as a typed placeholder. The fail-closed default.
    Withhold,
}

/// A generalization of a quasi-identifier: the standard de-identification coarsenings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Generalize {
    /// A date down to its year (Safe Harbor).
    Year,
    /// A string down to its first `n` characters (ZIP → prefix).
    Prefix(usize),
    /// A code down to a named bucket the caller supplies (CDT → ADA category).
    Bucket,
    /// No coarsening; the value stands.
    None,
}

impl Sensitivity {
    /// The treatment this type carries by default. A rule may override only within what the type
    /// permits (e.g. a `Label` may be `Admit` or `AdmitIfShared`, never `Handle`).
    #[must_use]
    pub fn default_treatment(self) -> Treatment {
        match self {
            Self::Sensitive => Treatment::Withhold,
            Self::Identifier => Treatment::Handle,
            Self::QuasiIdentifier => Treatment::Generalize {
                spec: Generalize::None,
            },
            Self::Measure => Treatment::Shape,
            Self::ReferenceCode => Treatment::Admit,
            Self::Label => Treatment::AdmitIfShared { theta: 0.1 },
        }
    }

    /// Whether a field of this type is, by default, part of the quasi-identifier set the cohort
    /// check reasons over. Quasi-identifiers are; a reference code is not until a rule says so
    /// (E07's lesson: the admitted procedure set is the re-identifier).
    #[must_use]
    pub fn default_in_qi_set(self) -> bool {
        matches!(self, Self::QuasiIdentifier)
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "sensitive" => Self::Sensitive,
            "identifier" => Self::Identifier,
            "quasi_identifier" => Self::QuasiIdentifier,
            "measure" => Self::Measure,
            "reference_code" => Self::ReferenceCode,
            "label" => Self::Label,
            _ => return None,
        })
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sensitive => "sensitive",
            Self::Identifier => "identifier",
            Self::QuasiIdentifier => "quasi_identifier",
            Self::Measure => "measure",
            Self::ReferenceCode => "reference_code",
            Self::Label => "label",
        }
    }
}
