//! Project the selected plaintext fields of one message. Discover spans before splitting words.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::LazyLock;

use aho_corasick::AhoCorasick;
use regex::Regex;
use serde::{Deserialize, Serialize};
use veil_policy::{Pattern, Policy, Sensitivity};

use crate::{Json, projection::WITHHELD};

/// Host-supplied words and exclusions for plaintext mail. Sender names are opt-in.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MessageVocabulary {
    pub words: Vec<String>,
    pub exclusions: Vec<String>,
    pub include_sender_name: bool,
}

impl std::fmt::Debug for MessageVocabulary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MessageVocabulary").finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
pub(crate) struct MessagePolicy {
    words: HashSet<String>,
    exclusions: HashSet<String>,
    sender: bool,
    labels: Option<Regex>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageRule {
    Credential,
    Pattern,
    Address,
    Label,
    Registered,
    Exclusion,
    Vocabulary,
    Limit,
}

/// Counts of protected spans or rejected tokens before adjacent markers are collapsed.
pub type MessageReport = BTreeMap<MessageRule, usize>;

static PIECES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\pL\pM\pN_]+|\s+|(?s:.)").unwrap());
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\pL\pM\pN_]+$").unwrap());
static PUNCTUATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\pP=]$").unwrap());
static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\pN+").unwrap());
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)[\pL\pN_.%+'-]+@[\pL\pN_-]+(?:\.[\pL\pN_-]+)*").unwrap());
const MAX_BYTES: usize = 128 * 1024;
const MAX_MATCHES: usize = 131_072;

impl MessagePolicy {
    pub(crate) fn new(
        config: &MessageVocabulary,
        policy: Option<&Policy>,
    ) -> Result<Self, regex::Error> {
        let labels: Vec<_> = policy
            .into_iter()
            .flat_map(Policy::rules)
            .filter(|r| {
                matches!(
                    r.sensitivity,
                    Sensitivity::Identifier | Sensitivity::QuasiIdentifier | Sensitivity::Sensitive
                )
            })
            .map(|r| match &r.pattern {
                Pattern::Exact(s) => regex::escape(s),
                Pattern::Prefix(s) => format!(r"{}[\pL\pN_]*", regex::escape(s)),
                Pattern::Suffix(s) => format!(r"[\pL\pN_]*{}", regex::escape(s)),
            })
            .collect();
        let labels = if labels.is_empty() {
            None
        } else {
            Some(Regex::new(&format!(
                r"(?i)\b{{start-half}}(?:{})\b{{end-half}}[ \t]*(?:[:=][ \t]*|is\b[ \t]+)?(?:\r?\n[ \t]*)?(?P<value>(?:[^\r\n,;.!?]|\.[\pL\pN])+)",
                labels.join("|")
            ))?)
        };
        let exclusions: HashSet<_> = config
            .exclusions
            .iter()
            .flat_map(|s| PIECES.find_iter(s))
            .filter(|m| WORD.is_match(m.as_str()))
            .map(|m| m.as_str().to_lowercase())
            .collect();
        let words = config
            .words
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| WORD.is_match(s) && !exclusions.contains(s))
            .collect();
        Ok(Self {
            words,
            exclusions,
            sender: config.include_sender_name,
            labels,
        })
    }

    pub(crate) fn project(
        &self,
        message: &Json,
        tokens: &[(String, String)],
        patterns: &[Regex],
    ) -> (Json, MessageReport) {
        let mut report = MessageReport::new();
        let mut fields = Vec::new();
        for name in ["subject", "body", "sender_name"] {
            if (name != "sender_name" || self.sender)
                && let Some(text) = message.get(name).and_then(Json::as_str)
            {
                fields.push((name, text));
            }
        }
        let blocked = |rule| {
            let mut counts = MessageReport::new();
            let out = fields
                .iter()
                .map(|&(name, text)| {
                    let value = if text.is_empty() {
                        ""
                    } else {
                        *counts.entry(rule).or_default() += 1;
                        WITHHELD
                    };
                    (name.to_owned(), Json::String(value.to_owned()))
                })
                .collect();
            (envelope(out), counts)
        };
        if fields.iter().map(|(_, text)| text.len()).sum::<usize>() > MAX_BYTES {
            return blocked(MessageRule::Limit);
        }
        if self.words.is_empty() {
            return blocked(MessageRule::Vocabulary);
        }
        let mut private = BTreeMap::new();
        for (_, text) in &fields {
            let mut credentials = BTreeSet::new();
            crate::credentials::discover_text(text, &mut credentials, patterns);
            for value in credentials {
                // An unquoted assignment at sentence end can include its terminator.
                let bare = value.trim_end_matches(['.', ',', ';', '!', '?']);
                if !bare.is_empty() {
                    private.insert(bare.to_owned(), (MessageRule::Credential, WITHHELD));
                }
                private.insert(value, (MessageRule::Credential, WITHHELD));
            }
            for (rule, regex) in patterns
                .iter()
                .map(|r| (MessageRule::Pattern, r))
                .chain(std::iter::once((MessageRule::Address, &*ADDRESS)))
            {
                for m in regex.find_iter(text).filter(|m| !m.is_empty()) {
                    private.insert(m.as_str().to_owned(), (rule, WITHHELD));
                }
            }
            if let Some(labels) = &self.labels {
                for c in labels.captures_iter(text) {
                    let value = c["value"].trim();
                    if !value.is_empty() {
                        private.insert(value.to_owned(), (MessageRule::Label, WITHHELD));
                    }
                }
            }
        }
        for (value, handle) in tokens {
            private.insert(value.clone(), (MessageRule::Registered, handle.as_str()));
        }
        let Ok(matcher) = AhoCorasick::new(private.keys()) else {
            return blocked(MessageRule::Limit);
        };
        let replacements: Vec<_> = private.into_values().collect();
        let out = fields
            .into_iter()
            .map(|(name, text)| {
                let value = self.render(text, &matcher, &replacements, &mut report);
                (name.to_owned(), Json::String(value))
            })
            .collect();
        (envelope(out), report)
    }

    fn render(
        &self,
        text: &str,
        matcher: &AhoCorasick,
        replacements: &[(MessageRule, &str)],
        report: &mut MessageReport,
    ) -> String {
        let mut ranges = Vec::new();
        for m in matcher.find_overlapping_iter(text) {
            if ranges.len() == MAX_MATCHES {
                *report.entry(MessageRule::Limit).or_default() += 1;
                return WITHHELD.into();
            }
            ranges.push((m.start(), m.end(), m.pattern().as_usize()));
        }
        ranges.sort_unstable();
        let mut output = Output::default();
        let mut offset = 0;
        let mut pending = ranges.into_iter().peekable();
        while let Some((start, mut end, index)) = pending.next() {
            self.prose(&text[offset..start], &mut output, report);
            let (rule, mut replacement) = replacements[index];
            while let Some((_, next_end, _)) = pending.next_if(|m| m.0 < end) {
                end = end.max(next_end);
                // A union of overlapping secrets has no single registered handle.
                replacement = WITHHELD;
            }
            *report.entry(rule).or_default() += 1;
            output.push(replacement);
            offset = end;
        }
        self.prose(&text[offset..], &mut output, report);
        output.text
    }

    fn prose(&self, text: &str, output: &mut Output, report: &mut MessageReport) {
        for m in PIECES.find_iter(text) {
            let token = m.as_str();
            let key = token.to_lowercase();
            let rule = if self.exclusions.contains(&key) {
                Some(MessageRule::Exclusion)
            } else if token.chars().all(char::is_whitespace) || PUNCTUATION.is_match(token) {
                output.push(token);
                None
            } else if token.chars().all(char::is_numeric) {
                output.push("#");
                None
            } else if self.words.contains(&key) {
                output.push(&DIGITS.replace_all(token, "#"));
                None
            } else {
                Some(MessageRule::Vocabulary)
            };
            if let Some(rule) = rule {
                *report.entry(rule).or_default() += 1;
                output.push(WITHHELD);
            }
        }
    }
}

fn envelope(fields: Vec<(String, Json)>) -> Json {
    Json::Object(vec![("message".into(), Json::Object(fields))])
}

#[derive(Default)]
struct Output {
    text: String,
    last_hidden_end: Option<usize>,
}

impl Output {
    fn push(&mut self, value: &str) {
        if value == WITHHELD {
            if let Some(end) = self.last_hidden_end {
                self.text.truncate(end);
                return;
            }
            self.text.push_str(value);
            self.last_hidden_end = Some(self.text.len());
        } else {
            self.text.push_str(value);
            if !value.chars().all(char::is_whitespace) {
                self.last_hidden_end = None;
            }
        }
    }
}
