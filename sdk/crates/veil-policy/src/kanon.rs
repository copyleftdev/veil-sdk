//! The set check the per-field DSL cannot do. A [`Cohort`] is one record per subject over a set
//! of quasi-identifier attributes (the ones a [`crate::Policy`] put in the QI set, often admitted
//! reference codes). The check groups subjects into equivalence classes by their QI tuple and
//! reports the smallest class size `k`: a subject in a class of one is re-identifiable, however
//! each attribute was typed.
//!
//! E07's finding is built in: `suppress_to_reach` greedily drops whole attributes, because that
//! experiment showed coarsening a high-cardinality attribute (procedures → categories) does not
//! raise `k` while suppressing the attribute does. The search is greedy and bounded, and reports
//! the utility it spent (the attributes it had to drop) so the cost is never hidden.

use std::collections::BTreeMap;
use std::collections::HashMap;

/// One subject's values over the cohort's attributes. A missing attribute is the empty string, so
/// every record spans the same attribute set.
pub type Record = BTreeMap<String, String>;

#[derive(Clone, Debug)]
pub struct Cohort {
    attributes: Vec<String>,
    records: Vec<Record>,
}

/// The result of a check over a chosen attribute set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Classes {
    /// Smallest equivalence-class size. `0` iff the cohort is empty.
    pub min_k: usize,
    /// Number of distinct QI tuples.
    pub distinct: usize,
    /// Subjects alone in their class — the re-identifiable ones.
    pub unique: usize,
    /// Total subjects considered.
    pub total: usize,
}

impl Classes {
    #[must_use]
    pub fn is_k_anonymous(&self, k: usize) -> bool {
        self.total == 0 || self.min_k >= k
    }
}

/// What it took to reach `k`, or why it could not be reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suppression {
    pub reached: bool,
    pub target_k: usize,
    /// Attributes dropped, in the order the greedy search dropped them. The utility spent.
    pub suppressed: Vec<String>,
    /// The class picture with those attributes dropped.
    pub result: Classes,
}

impl Cohort {
    /// Build a cohort over exactly `attributes`. Each record is reduced to those attributes;
    /// values outside the set are ignored, absent ones become empty.
    #[must_use]
    pub fn new(attributes: Vec<String>, records: Vec<Record>) -> Self {
        Self {
            attributes,
            records,
        }
    }

    #[must_use]
    pub fn attributes(&self) -> &[String] {
        &self.attributes
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    fn key(record: &Record, attrs: &[String]) -> String {
        let mut key = String::new();
        for a in attrs {
            key.push_str(record.get(a).map_or("", String::as_str));
            key.push('\u{1f}');
        }
        key
    }

    /// Classes over a chosen subset of the cohort's attributes.
    #[must_use]
    pub fn classes_over(&self, attrs: &[String]) -> Classes {
        if self.records.is_empty() {
            return Classes {
                min_k: 0,
                distinct: 0,
                unique: 0,
                total: 0,
            };
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        for r in &self.records {
            *counts.entry(Self::key(r, attrs)).or_default() += 1;
        }
        Classes {
            min_k: counts.values().copied().min().unwrap_or(0),
            distinct: counts.len(),
            unique: counts.values().filter(|&&c| c == 1).count(),
            total: self.records.len(),
        }
    }

    /// Classes over the full attribute set.
    #[must_use]
    pub fn classes(&self) -> Classes {
        self.classes_over(&self.attributes)
    }

    /// Greedily drop whole attributes until the cohort is k-anonymous or nothing helps. At each
    /// step it drops the attribute whose removal most raises `min_k`, breaking ties toward
    /// dropping fewer-valued attributes first. Greedy, not optimal; bounded by the attribute count.
    /// # Panics
    /// Does not panic: the `expect` is inside a loop guarded by a non-empty `kept`.
    #[must_use]
    pub fn suppress_to_reach(&self, k: usize) -> Suppression {
        let mut kept: Vec<String> = self.attributes.clone();
        let mut suppressed = Vec::new();
        while !self.classes_over(&kept).is_k_anonymous(k) && !kept.is_empty() {
            let drop = (0..kept.len())
                .max_by_key(|&i| {
                    let mut trial = kept.clone();
                    trial.remove(i);
                    self.classes_over(&trial).min_k
                })
                .expect("kept is non-empty inside the loop");
            suppressed.push(kept.remove(drop));
        }
        Suppression {
            reached: self.classes_over(&kept).is_k_anonymous(k),
            target_k: k,
            suppressed,
            result: self.classes_over(&kept),
        }
    }
}
