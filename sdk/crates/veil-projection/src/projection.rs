//! The projection E03 licensed: tokenize what VEIL holds, shape every number, and admit a unit
//! of text only when enough of the portal's members were shown it.
//!
//! A port of `experiments/E03-projection-quality/harness/project.mjs` (arm `template-10`).
//! `tests/parity.rs` holds it to that file's output, request for request.

use std::collections::HashMap;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use veil_policy::{Policy, Sensitivity, Treatment};

use crate::ordered::Json;

const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
pub(super) const WITHHELD: &str = "[withheld]";
const FILLED: &str = "[filled]";

/// Who a walk is about, as far as the projection needs to know.
#[derive(Clone, Debug)]
pub struct Subject {
    pub seed: String,
    pub member: String,
    pub claim: String,
    pub payer: String,
}

/// How a handle reads to the model. E02b found `Opaque` can lose a walk when a bare token sits
/// in a member-ID field; `Typed` names the kind in the token, `Declared` names it in the goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HandleForm {
    #[default]
    Opaque,
    Typed,
    Declared,
}

impl HandleForm {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "opaque" => Some(Self::Opaque),
            "typed" => Some(Self::Typed),
            "declared" => Some(Self::Declared),
            _ => None,
        }
    }
}

/// Stand-ins for the values VEIL holds. Letters only, so shaping can never touch one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handles {
    pub member: String,
    pub claim: String,
}

impl Handles {
    #[must_use]
    pub fn derive(seed: &str) -> Self {
        Self::derive_as(seed, HandleForm::Opaque)
    }

    #[must_use]
    pub fn derive_as(seed: &str, form: HandleForm) -> Self {
        // Opaque and Declared share E03's exact tokens (`REF-…`, salt-free); only Typed differs.
        let word = |salt: &str, prefix: &str| {
            let h = Sha256::digest(format!("veil-e03:{seed}{salt}"));
            let letters = (0..5).map(|i| char::from(LETTERS[usize::from(h[i]) % LETTERS.len()]));
            format!("{prefix}{}", letters.collect::<String>())
        };
        let legacy = |o: usize| {
            let h = Sha256::digest(format!("veil-e03:{seed}"));
            let letters =
                (0..5).map(|i| char::from(LETTERS[usize::from(h[o + i]) % LETTERS.len()]));
            format!("REF-{}", letters.collect::<String>())
        };
        match form {
            HandleForm::Opaque | HandleForm::Declared => Self {
                member: legacy(0),
                claim: legacy(8),
            },
            HandleForm::Typed => Self {
                member: word(":member", "MEMBER-"),
                claim: word(":claim", "CLAIM-"),
            },
        }
    }
}

/// What a crawl of other members' sessions showed, per portal.
#[derive(Debug, Default)]
pub struct Vocabulary {
    portals: HashMap<String, Portal>,
    theta: f64,
    floor: u32,
}

#[derive(Debug, Default)]
struct Portal {
    sessions: u32,
    shown: HashMap<String, u32>,
}

#[derive(Deserialize)]
struct Crawl {
    sessions: Vec<Session>,
}

#[derive(Deserialize)]
struct Session {
    payer: String,
    units: Vec<String>,
}

impl Vocabulary {
    /// The licensed rule: shown to at least `theta` of a portal's crawled sessions, and the
    /// portal crawled at least `floor` times.
    ///
    /// # Errors
    /// Returns the deserialization error if `json` is not a valid crawl document.
    pub fn from_crawl(json: &str, theta: f64, floor: u32) -> Result<Self, serde_json::Error> {
        let crawl: Crawl = serde_json::from_str(json)?;
        let mut portals: HashMap<String, Portal> = HashMap::new();
        for session in crawl.sessions {
            let portal = portals.entry(session.payer).or_default();
            portal.sessions += 1;
            for unit in session.units {
                *portal.shown.entry(unit).or_default() += 1;
            }
        }
        Ok(Self {
            portals,
            theta,
            floor,
        })
    }

    fn admits(&self, payer: &str, key: &str) -> bool {
        self.portals.get(payer).is_some_and(|p| {
            p.sessions >= self.floor
                && f64::from(p.shown.get(key).copied().unwrap_or(0)) / f64::from(p.sessions)
                    >= self.theta
        })
    }
}

/// ECMAScript's `String.prototype.trim` set, which is not Rust's `char::is_whitespace`.
fn js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(js_space)
}

#[must_use]
pub fn shape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut digits = false;
    for c in s.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('#');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out
}

const HANDLE_PREFIXES: [&str; 3] = ["REF-", "MEMBER-", "CLAIM-"];

/// The length of a handle starting at the front of `s`, matching `(REF|MEMBER|CLAIM)-[A-Z]{5}`.
fn handle_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    HANDLE_PREFIXES.iter().find_map(|p| {
        let end = p.len() + 5;
        (s.len() >= end
            && s.starts_with(p)
            && bytes[p.len()..end].iter().all(u8::is_ascii_uppercase))
        .then_some(end)
    })
}

/// # Panics
/// Does not panic: `chars().next()` is only unwrapped while the slice is non-empty.
#[must_use]
pub fn vocabulary_key(shaped: &str) -> String {
    let mut out = String::with_capacity(shaped.len());
    let mut rest = shaped;
    while !rest.is_empty() {
        if let Some(len) = handle_len(rest).filter(|&n| n != 0) {
            out.push_str("[ref]");
            rest = &rest[len..];
        } else {
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    js_trim(&out).to_owned()
}

pub struct Projection {
    subject: Subject,
    handles: Handles,
    form: HandleForm,
    vocabulary: std::sync::Arc<Vocabulary>,
    policy: Option<Policy>,
    sensitive_patterns: Vec<regex::Regex>,
    message: crate::message::MessagePolicy,
    page_text_aware: bool,
    /// (raw value, handle) pairs applied by `tokenize`, longest value first so a value that is a
    /// substring of another cannot shadow it.
    tokens: Vec<(String, String)>,
}

impl core::fmt::Debug for Projection {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Projection")
            .field("form", &self.form)
            .field("registered_tokens", &self.tokens.len())
            .field("page_text_aware", &self.page_text_aware)
            .finish_non_exhaustive()
    }
}

fn tokens_from(subject: &Subject, handles: &Handles) -> Vec<(String, String)> {
    let mut t = vec![
        (subject.member.clone(), handles.member.clone()),
        (subject.claim.clone(), handles.claim.clone()),
    ];
    t.retain(|(v, _)| !v.is_empty());
    t.sort_by_key(|(v, _)| core::cmp::Reverse(v.len()));
    t
}

impl Projection {
    #[must_use]
    pub fn new(subject: Subject, vocabulary: std::sync::Arc<Vocabulary>) -> Self {
        Self::with_form(subject, HandleForm::Opaque, vocabulary)
    }

    #[must_use]
    pub fn with_form(
        subject: Subject,
        form: HandleForm,
        vocabulary: std::sync::Arc<Vocabulary>,
    ) -> Self {
        let handles = Handles::derive_as(&subject.seed, form);
        let tokens = tokens_from(&subject, &handles);
        Self {
            subject,
            handles,
            form,
            vocabulary,
            sensitive_patterns: Vec::new(),
            message: crate::message::MessagePolicy::default(),
            policy: None,
            page_text_aware: false,
            tokens,
        }
    }

    /// The SDK constructor: tokenize each held raw value to the exact handle the vault minted for
    /// it, for any number of values, with no seed. `payer` is the origin the warmed vocabulary is
    /// keyed by. This is how the projection and the vault agree on a handle (E02).
    #[must_use]
    pub fn with_tokens(
        payer: impl Into<String>,
        tokens: Vec<(String, String)>,
        policy: Option<Policy>,
        page_text_aware: bool,
        vocabulary: std::sync::Arc<Vocabulary>,
    ) -> Self {
        let mut tokens = tokens;
        tokens.retain(|(v, _)| !v.is_empty());
        tokens.sort_by_key(|(v, _)| core::cmp::Reverse(v.len()));
        let subject = Subject {
            seed: String::new(),
            member: String::new(),
            claim: String::new(),
            payer: payer.into(),
        };
        Self {
            subject,
            handles: Handles {
                member: String::new(),
                claim: String::new(),
            },
            form: HandleForm::Typed,
            vocabulary,
            sensitive_patterns: Vec::new(),
            message: crate::message::MessagePolicy::default(),
            policy,
            page_text_aware,
            tokens,
        }
    }

    /// Drive a named field's displayed value by a declared [`Policy`] rather than by the blanket
    /// text rule. The policy governs only a *non-editable* element whose label it classifies;
    /// page text, editable values and passwords keep the licensed treatment, so a policy that
    /// classifies nothing extra reproduces [`with_form`] exactly. The policy is how the projection
    /// generalizes past the two values VEIL happens to hold to any field a beholder declares.
    #[must_use]
    pub fn with_policy(
        subject: Subject,
        form: HandleForm,
        policy: Policy,
        vocabulary: std::sync::Arc<Vocabulary>,
    ) -> Self {
        let handles = Handles::derive_as(&subject.seed, form);
        let tokens = tokens_from(&subject, &handles);
        Self {
            subject,
            handles,
            form,
            vocabulary,
            sensitive_patterns: Vec::new(),
            message: crate::message::MessagePolicy::default(),
            policy: Some(policy),
            page_text_aware: false,
            tokens,
        }
    }

    /// Add application-defined value patterns to the built-in credential checks. Compile them
    /// once when configuring this projection. Each nonempty full match is protected throughout
    /// the selected request, including in caller-authored instructions.
    ///
    /// # Errors
    /// Returns a regex compilation error if any pattern is invalid.
    pub fn with_sensitive_patterns(
        mut self,
        patterns: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Self, regex::Error> {
        for pattern in patterns {
            self.sensitive_patterns
                .push(regex::Regex::new(pattern.as_ref())?);
        }
        Ok(self)
    }

    /// Opt in to policy-addressable page text (E03c): a page-text value line whose preceding line
    /// is a label the policy classifies as an identifier, quasi-identifier or measure is given
    /// that treatment, instead of the blunt shared-vocabulary rule. This tightens residual
    /// structure to nothing but costs decision quality at the margin's edge, so it is off unless
    /// the policy's author turns it on. Without a policy it has no effect.
    #[must_use]
    pub fn addressing_page_text(mut self, on: bool) -> Self {
        self.page_text_aware = on;
        self
    }

    /// Treatment for a page-text value line, given the raw text of the line above it. Only the
    /// three value-bearing types act; a label, a reference code, or a label the policy does not
    /// classify leaves the line to the blunt rule.
    fn page_line(&self, policy: &Policy, label_above: &str, line: &str) -> Json {
        match policy.classify(label_above).sensitivity {
            Some(Sensitivity::Identifier) => {
                let t = self.tokenize(line);
                Json::String(if self.registered_handle(&t) {
                    t
                } else {
                    WITHHELD.to_owned()
                })
            }
            Some(Sensitivity::Sensitive | Sensitivity::QuasiIdentifier) => {
                Json::String(WITHHELD.to_owned())
            }
            Some(Sensitivity::Measure) => Json::String(shape(&self.tokenize(line))),
            _ => Json::String(self.unit_str(line)),
        }
    }

    /// The displayed value of a named, non-editable field, under the policy. A field the policy
    /// does not classify, or classifies as withheld, is withheld (fail closed); an identifier is
    /// a handle only when its value is one VEIL holds, otherwise withheld; a measure is shaped; a
    /// quasi-identifier is withheld, because its k-anonymity cannot be judged from one request;
    /// a reference code or label falls through to the shared-vocabulary rule.
    fn policy_value(&self, policy: &Policy, label: &str, value: &Json) -> Json {
        let Some(s) = value.as_str() else {
            return value.clone();
        };
        match policy.classify(label).sensitivity {
            Some(Sensitivity::Identifier) => {
                let t = self.tokenize(s);
                Json::String(if self.registered_handle(&t) {
                    t
                } else {
                    WITHHELD.to_owned()
                })
            }
            Some(Sensitivity::Measure) => Json::String(shape(&self.tokenize(s))),
            Some(Sensitivity::Sensitive | Sensitivity::QuasiIdentifier) => {
                Json::String(WITHHELD.to_owned())
            }
            Some(Sensitivity::ReferenceCode | Sensitivity::Label) => self.unit(value),
            None => match policy.default_treatment() {
                Treatment::Admit => self.unit(value),
                _ => Json::String(WITHHELD.to_owned()),
            },
        }
    }

    /// The goal sentence `Declared` prepends, naming each handle's kind; empty for the others.
    fn goal_preface(&self) -> String {
        if self.form == HandleForm::Declared {
            format!(
                "The member's ID to enter is {}. The claim to open is numbered {}. ",
                self.handles.member, self.handles.claim
            )
        } else {
            String::new()
        }
    }

    fn registered_handle(&self, text: &str) -> bool {
        self.tokens.iter().any(|(_, handle)| handle == text)
    }

    fn tokenize(&self, s: &str) -> String {
        let mut out = s.to_owned();
        for (value, handle) in &self.tokens {
            out = out.replace(value, handle);
        }
        out
    }

    fn unit_str(&self, s: &str) -> String {
        let shaped = shape(&self.tokenize(s));
        if js_trim(&shaped).is_empty()
            || self
                .vocabulary
                .admits(&self.subject.payer, &vocabulary_key(&shaped))
        {
            shaped
        } else {
            WITHHELD.to_owned()
        }
    }

    fn unit(&self, v: &Json) -> Json {
        v.as_str()
            .map_or_else(|| v.clone(), |s| Json::String(self.unit_str(s)))
    }

    fn typed(&self, v: &Json) -> Json {
        match v.as_str() {
            Some(s)
                if s != "<secret>" && !(s.chars().count() > 0 && s.chars().all(|c| c == '•')) =>
            {
                let t = self.tokenize(s);
                Json::String(if self.registered_handle(&t) {
                    t
                } else {
                    FILLED.to_owned()
                })
            }
            _ => v.clone(),
        }
    }

    fn value_of(&self, element: &Json, value: &Json) -> Json {
        let role = element.get("role").and_then(Json::as_str);
        let editable = matches!(element.get("operations"), Some(Json::Array(ops)) if ops.iter().any(|o| o.as_str() == Some("TYPE_TEXT")));
        if role == Some("password") {
            match value.as_str() {
                Some(s)
                    if !matches!(s, "<secret>" | "[withheld]")
                        && !s.chars().all(|c| c == '•')
                        && !self.registered_handle(s) =>
                {
                    Json::String(WITHHELD.into())
                }
                _ => value.clone(),
            }
        } else if editable {
            self.typed(value)
        } else if let Some(policy) = &self.policy {
            let label = element
                .get("label")
                .and_then(Json::as_str)
                .unwrap_or_default();
            self.policy_value(policy, label, value)
        } else {
            self.unit(value)
        }
    }

    fn element(&self, e: &Json) -> Json {
        let mut out = e.clone();
        out.update("label", |v| self.unit(v));
        let value = e.get("value").cloned();
        if let Some(value) = value {
            out.update("value", |_| self.value_of(e, &value));
        }
        out
    }

    /// Only text, title and URL survive: a page key the projection does not know is not sent.
    fn page(&self, page: &Json) -> Json {
        let aware = self.policy.as_ref().filter(|_| self.page_text_aware);
        let text = match page.get("text").and_then(Json::as_str) {
            Some(text) => {
                let lines: Vec<&str> = text.split('\n').collect();
                let projected: Vec<Json> = lines
                    .iter()
                    .enumerate()
                    .map(|(i, line)| match aware {
                        Some(policy) if i > 0 => self.page_line(policy, lines[i - 1].trim(), line),
                        _ => Json::String(self.unit_str(line)),
                    })
                    .collect();
                Json::String(
                    projected
                        .iter()
                        .map(|j| j.as_str().unwrap_or_default())
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            }
            None => Json::Null,
        };
        let field = |k: &str| page.get(k).map_or(Json::Null, |v| self.unit(v));
        Json::Object(vec![
            ("text".into(), text),
            ("title".into(), field("title")),
            ("url".into(), field("url")),
        ])
    }

    fn criterion(&self, index: &str, element: &Json, c: &Json) -> Json {
        let mut out = c.clone();
        out.update("element", |v| match v.as_str() {
            Some(s) => Json::String(match indexed(s) {
                Some((_, label)) => format!("[{index}] {}", self.unit_str(label)),
                None => self.unit_str(s),
            }),
            None => v.clone(),
        });
        out.update("current_value", |v| self.value_of(element, v));
        out
    }

    /// Configure the independent plaintext message vocabulary and compile prose label rules.
    ///
    /// # Errors
    /// Returns an error if the combined label expression exceeds the regex engine limits.
    pub fn with_message_vocabulary(
        mut self,
        config: &crate::MessageVocabulary,
    ) -> Result<Self, regex::Error> {
        self.message = crate::message::MessagePolicy::new(config, self.policy.as_ref())?;
        Ok(self)
    }

    /// Project an email and return content-free rule counts for the host.
    #[must_use]
    pub fn project_message(&self, message: &Json) -> (Json, crate::MessageReport) {
        self.message
            .project(message, &self.tokens, &self.sensitive_patterns)
    }

    /// Project one request, given as JSON in the engine's own key order.
    #[must_use]
    pub fn project(&self, request: &Json) -> Json {
        if let Some(message) = request.get("message") {
            return self.project_message(message).0;
        }
        let selected = crate::schema::request(request);
        let sanitized = crate::credentials::sanitize(
            &selected,
            &self.tokens,
            self.policy.as_ref(),
            self.page_text_aware,
            &self.sensitive_patterns,
        );
        let request = sanitized.as_ref().unwrap_or(&selected);
        let Json::Object(pairs) = request else {
            return request.clone();
        };
        let state = request.get("state");
        let elements: Vec<Json> = match state.and_then(|s| s.get("elements")) {
            Some(Json::Array(items)) => items.clone(),
            _ => Vec::new(),
        };
        let by_index: HashMap<String, &Json> = elements
            .iter()
            .filter_map(|e| match e.get("index") {
                Some(Json::Number(n)) => Some((n.to_string(), e)),
                _ => None,
            })
            .collect();

        let project_state = |s: &Json| {
            let actions = match s.get("recent_actions") {
                Some(Json::Array(items)) => items
                    .iter()
                    .map(|a| {
                        let mut out = a.clone();
                        out.update("action", |v| self.unit(v));
                        out.update("text", |v| self.typed(v));
                        out
                    })
                    .collect(),
                _ => Vec::new(),
            };
            Json::Object(vec![
                (
                    "elements".into(),
                    Json::Array(elements.iter().map(|e| self.element(e)).collect()),
                ),
                (
                    "page".into(),
                    s.get("page").map_or(Json::Null, |p| self.page(p)),
                ),
                ("recent_actions".into(), Json::Array(actions)),
            ])
        };

        let project_questions = |q: &Json| {
            let Json::Object(heads) = q else {
                return q.clone();
            };
            Json::Object(
                heads
                    .iter()
                    .map(|(head, question)| {
                        let mut out = question.clone();
                        let preface = self.goal_preface();
                        out.update("instructions", |v| match v {
                            Json::Object(fields) => Json::Object(
                                fields
                                    .iter()
                                    .map(|(k, f)| {
                                        let v = f.as_str().map_or_else(
                                            || f.clone(),
                                            |s| {
                                                Json::String(if k == "goal" {
                                                    format!("{preface}{}", self.tokenize(s))
                                                } else {
                                                    self.tokenize(s)
                                                })
                                            },
                                        );
                                        (k.clone(), v)
                                    })
                                    .collect(),
                            ),
                            Json::String(s) => {
                                Json::String(format!("{preface}{}", self.tokenize(s)))
                            }
                            other => other.clone(),
                        });
                        if head != "operation" {
                            out.update("criteria", |v| match v {
                                Json::Object(options) => Json::Object(
                                    options
                                        .iter()
                                        .filter_map(|(k, c)| {
                                            Some((
                                                k.clone(),
                                                self.criterion(k, by_index.get(k)?, c),
                                            ))
                                        })
                                        .collect(),
                                ),
                                other => other.clone(),
                            });
                        }
                        (head.clone(), out)
                    })
                    .collect(),
            )
        };

        Json::Object(
            pairs
                .iter()
                .map(|(k, v)| {
                    let projected = match k.as_str() {
                        "state" => project_state(v),
                        "questions" => project_questions(v),
                        _ => v.clone(),
                    };
                    (k.clone(), projected)
                })
                .collect(),
        )
    }
}

fn indexed(s: &str) -> Option<(&str, &str)> {
    let body = s.strip_prefix('[')?;
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let (index, rest) = body.split_at(digits);
    Some((index, rest.strip_prefix("] ")?))
}
