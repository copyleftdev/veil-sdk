//! The beholder's declaration: a field, or a glob over field names, bound to a sensitivity type,
//! with the parameters that type allows. Unmatched fields fail closed. The format is one rule per
//! line, so a policy diffs cleanly in review.
//!
//! ```text
//! default withhold
//! "Research alias" sensitive
//! member_id        identifier
//! *_cents          measure
//! date_processed   quasi_identifier generalize=year
//! procedure_desc   reference_code qi          # admitted, but counts toward re-identification
//! payer_name       label theta=0.1
//! ```

use serde::{Deserialize, Serialize};

use crate::types::{Generalize, Sensitivity, Treatment};

/// A field name to classify, or a glob with a single leading or trailing `*`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pattern {
    Exact(String),
    Prefix(String),
    Suffix(String),
}

impl Pattern {
    fn parse(text: &str) -> Self {
        if let Some(rest) = text.strip_prefix('*') {
            Self::Suffix(rest.to_owned())
        } else if let Some(rest) = text.strip_suffix('*') {
            Self::Prefix(rest.to_owned())
        } else {
            Self::Exact(text.to_owned())
        }
    }

    #[must_use]
    pub fn matches(&self, field: &str) -> bool {
        match self {
            Self::Exact(s) => field == s,
            Self::Prefix(s) => field.starts_with(s),
            Self::Suffix(s) => field.ends_with(s),
        }
    }

    /// Ordering key for rule precedence: an exact name outranks any glob, and among same-kind
    /// patterns the longer literal wins. A tuple, so there is no arithmetic to get wrong.
    fn specificity(&self) -> (u8, usize) {
        match self {
            Self::Exact(s) => (1, s.len()),
            Self::Prefix(s) | Self::Suffix(s) => (0, s.len()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub pattern: Pattern,
    pub sensitivity: Sensitivity,
    pub treatment: Treatment,
    pub in_qi_set: bool,
    pub generalize: Generalize,
}

/// How a field is classified: either by a rule, or by the fail-closed default.
#[derive(Clone, Debug, PartialEq)]
pub struct Classification {
    pub sensitivity: Option<Sensitivity>,
    pub treatment: Treatment,
    pub in_qi_set: bool,
    pub generalize: Generalize,
    pub matched: bool,
}

#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
pub enum ParseError {
    #[error("line {line}: expected `<pattern> <type> [params…]`, found {text:?}")]
    Shape { line: usize, text: String },
    #[error("line {line}: unknown sensitivity type {ty:?}")]
    UnknownType { line: usize, ty: String },
    #[error("line {line}: unknown parameter {param:?}")]
    UnknownParam { line: usize, param: String },
    #[error("line {line}: {param} = {value:?} is not valid for a {ty}")]
    BadParam {
        line: usize,
        param: String,
        value: String,
        ty: &'static str,
    },
    #[error("line {line}: default must be `withhold` or `admit`, found {text:?}")]
    BadDefault { line: usize, text: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    rules: Vec<Rule>,
    default: Treatment,
}

impl Policy {
    /// Parse the line format. Rules are stored most-specific-first, so the first match wins and an
    /// exact name beats a glob regardless of declaration order.
    ///
    /// # Errors
    /// Returns the first line that does not parse.
    ///
    /// # Panics
    /// Does not panic: every `unwrap` here follows a guard that establishes the invariant.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut rules = Vec::new();
        let mut default = Treatment::Withhold;
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let content = raw.split('#').next().unwrap_or("").trim();
            if content.is_empty() {
                continue;
            }
            let (head, remainder) = split_head(content);
            let mut tokens = remainder.split_whitespace();
            if head == "default" {
                default = match tokens.next() {
                    Some("withhold") => Treatment::Withhold,
                    Some("admit") => Treatment::Admit,
                    other => {
                        return Err(ParseError::BadDefault {
                            line,
                            text: other.unwrap_or("").to_owned(),
                        });
                    }
                };
                continue;
            }
            let ty_name = tokens.next().ok_or_else(|| ParseError::Shape {
                line,
                text: content.to_owned(),
            })?;
            let sensitivity =
                Sensitivity::parse(ty_name).ok_or_else(|| ParseError::UnknownType {
                    line,
                    ty: ty_name.to_owned(),
                })?;
            let mut rule = Rule {
                pattern: Pattern::parse(&head),
                sensitivity,
                treatment: sensitivity.default_treatment(),
                in_qi_set: sensitivity.default_in_qi_set(),
                generalize: Generalize::None,
            };
            for token in tokens {
                parse_param(token, &mut rule, line)?;
            }
            if let Treatment::Generalize { spec } = &mut rule.treatment {
                *spec = rule.generalize.clone();
            }
            rules.push(rule);
        }
        rules.sort_by_key(|r| core::cmp::Reverse(r.pattern.specificity()));
        Ok(Self { rules, default })
    }

    /// Classify one field. The first matching rule wins; an unmatched field gets the default
    /// treatment, is not sensitive-typed, and is never in the QI set.
    #[must_use]
    pub fn classify(&self, field: &str) -> Classification {
        for rule in &self.rules {
            if rule.pattern.matches(field) {
                return Classification {
                    sensitivity: Some(rule.sensitivity),
                    treatment: rule.treatment.clone(),
                    in_qi_set: rule.in_qi_set,
                    generalize: rule.generalize.clone(),
                    matched: true,
                };
            }
        }
        Classification {
            sensitivity: None,
            treatment: self.default.clone(),
            in_qi_set: false,
            generalize: Generalize::None,
            matched: false,
        }
    }

    /// The subset of `fields` that form the quasi-identifier set — what the cohort check reasons
    /// over. This is the bridge from the DSL to [`crate::kanon`].
    #[must_use]
    pub fn qi_fields<'a>(&self, fields: &'a [String]) -> Vec<&'a String> {
        fields
            .iter()
            .filter(|f| self.classify(f).in_qi_set)
            .collect()
    }

    #[must_use]
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    #[must_use]
    pub fn default_treatment(&self) -> &Treatment {
        &self.default
    }
}

/// Split a rule line into its field pattern and the rest. A pattern with spaces is double-quoted
/// (`"Date of Birth" quasi_identifier`); an unquoted pattern is the first whitespace token.
fn split_head(content: &str) -> (String, &str) {
    if let Some(rest) = content.strip_prefix('"')
        && let Some(end) = rest.find('"')
    {
        return (rest[..end].to_owned(), rest[end + 1..].trim_start());
    }
    let head = content.split_whitespace().next().unwrap_or("");
    (head.to_owned(), content[head.len()..].trim_start())
}

fn parse_param(token: &str, rule: &mut Rule, line: usize) -> Result<(), ParseError> {
    if token == "qi" {
        rule.in_qi_set = true;
        return Ok(());
    }
    if token == "no-qi" {
        rule.in_qi_set = false;
        return Ok(());
    }
    let (key, value) = token
        .split_once('=')
        .ok_or_else(|| ParseError::UnknownParam {
            line,
            param: token.to_owned(),
        })?;
    if rule.sensitivity == Sensitivity::Sensitive {
        return Err(ParseError::BadParam {
            line,
            param: key.to_owned(),
            value: value.to_owned(),
            ty: "sensitive",
        });
    }
    match key {
        "theta" => {
            let theta: f64 = value.parse().map_err(|_| ParseError::BadParam {
                line,
                param: key.to_owned(),
                value: value.to_owned(),
                ty: "float in 0..=1",
            })?;
            if !(0.0..=1.0).contains(&theta) {
                return Err(ParseError::BadParam {
                    line,
                    param: key.to_owned(),
                    value: value.to_owned(),
                    ty: "float in 0..=1",
                });
            }
            rule.treatment = Treatment::AdmitIfShared { theta };
        }
        "generalize" => {
            let bad = || ParseError::BadParam {
                line,
                param: key.to_owned(),
                value: value.to_owned(),
                ty: "year|prefix<N>|bucket|none",
            };
            rule.generalize = match value {
                "year" => Generalize::Year,
                "bucket" => Generalize::Bucket,
                "none" => Generalize::None,
                _ => Generalize::Prefix(
                    value
                        .strip_prefix("prefix")
                        .ok_or_else(bad)?
                        .parse()
                        .map_err(|_| bad())?,
                ),
            };
            rule.treatment = Treatment::Generalize {
                spec: rule.generalize.clone(),
            };
        }
        _ => {
            return Err(ParseError::UnknownParam {
                line,
                param: key.to_owned(),
            });
        }
    }
    Ok(())
}
