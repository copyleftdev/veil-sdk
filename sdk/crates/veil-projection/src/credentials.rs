//! Discover credential values from explicit context before shaping can alter their bytes.
//! Scope each discovery to one projection, including echoes elsewhere in that request.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use aho_corasick::{AhoCorasick, MatchKind};
use regex::Regex;
use veil_policy::{Policy, Sensitivity};

use crate::Json;
use crate::projection::WITHHELD;

static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?ix)
        \b(?: (?:aws[_\x20-]?)?secret[_\x20-]?access[_\x20-]?key | (?:access|refresh)[_\x20-]?token |
              (?:private|symmetric|api)[_\x20-]?key | client[_\x20-]?secret | password )
        ["']? [\t\x20]* [:=] [\t\x20]*
        (?:"([^"\r\n]+)"|'([^'\r\n]+)'|([^\s&,"'<>]+))
    "#,
    )
    .unwrap()
});
static BEARER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bauthorization[\t ]*:[\t ]*bearer[\t ]+([a-z0-9._~+/=-]+)").unwrap()
});
static PEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----.*?-----END (?:[A-Z0-9]+ )*PRIVATE KEY-----").unwrap()
});

fn secret_label(label: &str) -> bool {
    let canonical: String = label
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    matches!(
        canonical.as_str(),
        "awssecretaccesskey"
            | "secretaccesskey"
            | "accesstoken"
            | "refreshtoken"
            | "privatekey"
            | "symmetrickey"
            | "apikey"
            | "clientsecret"
            | "password"
    )
}

fn record(values: &mut BTreeSet<String>, value: &str) {
    if !value.is_empty()
        && !matches!(value, "<secret>" | "[withheld]" | "[filled]")
        && !value.chars().all(|c| c == '•')
    {
        values.insert(value.to_owned());
    }
}

pub(super) fn discover_text(text: &str, values: &mut BTreeSet<String>, patterns: &[Regex]) {
    for pattern in patterns {
        for found in pattern.find_iter(text) {
            record(values, found.as_str());
        }
    }
    // A pasted JSON document can contain escaped secrets and structured JWK fields.
    if text.trim_start().starts_with(['{', '['])
        && let Ok(parsed) = serde_json::from_str::<Json>(text)
    {
        let mut nested = BTreeSet::new();
        discover(&parsed, &mut nested, patterns);
        if !nested.is_empty() {
            if text.contains('\\') {
                record(values, text);
            }
            values.extend(nested);
        }
        return;
    }
    for caps in ASSIGNMENT.captures_iter(text) {
        if let Some(value) = caps.iter().skip(1).flatten().next() {
            record(values, value.as_str());
        }
    }
    for caps in BEARER.captures_iter(text) {
        record(values, caps.get(1).unwrap().as_str());
    }
    for block in PEM.find_iter(text) {
        record(values, block.as_str());
    }
}

// HTML checkable controls use "on" as the default submission value. A sensitive
// label alone does not turn this UI sentinel into a request-wide secret.
fn is_checkable(element: &Json) -> bool {
    matches!(
        element.get("role").and_then(Json::as_str),
        Some("radio" | "checkbox")
    )
}

fn discover(node: &Json, values: &mut BTreeSet<String>, patterns: &[Regex]) {
    match node {
        Json::String(text) => discover_text(text, values, patterns),
        Json::Array(items) => items
            .iter()
            .for_each(|item| discover(item, values, patterns)),
        Json::Object(fields) => {
            let kty = node.get("kty").and_then(Json::as_str);
            let field_is_secret = node
                .get("label")
                .and_then(Json::as_str)
                .is_some_and(secret_label)
                || node.get("role").and_then(Json::as_str) == Some("password");
            for (key, item) in fields {
                discover_text(key, values, patterns);
                if key.eq_ignore_ascii_case("authorization")
                    && let Some((scheme, token)) = item
                        .as_str()
                        .and_then(|s| s.trim().split_once(char::is_whitespace))
                    && scheme.eq_ignore_ascii_case("bearer")
                {
                    record(values, token.trim());
                }
                let private_member = matches!(
                    (kty, key.as_str()),
                    (Some("oct"), "k")
                        | (Some("EC" | "OKP"), "d")
                        | (Some("RSA"), "d" | "p" | "q" | "dp" | "dq" | "qi")
                );
                if let Some(value) = item.as_str()
                    && (private_member
                        || secret_label(key)
                        || (field_is_secret
                            && key == "value"
                            && !(value == "on" && is_checkable(node))))
                {
                    record(values, value);
                }
                discover(item, values, patterns);
            }
        }
        _ => {}
    }
}

// Collect original values before shaping or redaction can change their labels. Target
// criteria are bound to the element index in the same way as Projection::criterion.
fn discover_fields(
    request: &Json,
    policy: &Policy,
    page_text_aware: bool,
    values: &mut BTreeSet<String>,
) {
    let sensitive =
        |label: &str| policy.classify(label).sensitivity == Some(Sensitivity::Sensitive);
    let Some(state) = request.get("state") else {
        return;
    };
    if page_text_aware
        && let Some(page) = state
            .get("page")
            .and_then(|p| p.get("text"))
            .and_then(Json::as_str)
    {
        for (label, value) in page.lines().zip(page.lines().skip(1)) {
            if sensitive(label.trim()) {
                record(values, value.trim());
            }
        }
    }
    let Some(Json::Array(elements)) = state.get("elements") else {
        return;
    };
    let mut checkable_by_private_index = BTreeMap::new();
    for element in elements {
        if element
            .get("label")
            .and_then(Json::as_str)
            .is_some_and(sensitive)
        {
            if let Some(value) = element.get("value").and_then(Json::as_str)
                && !(value == "on" && is_checkable(element))
            {
                record(values, value);
            }
            if let Some(Json::Number(index)) = element.get("index") {
                // A repeated index with conflicting roles cannot establish a choice marker.
                let checkable = is_checkable(element);
                checkable_by_private_index
                    .entry(index.to_string())
                    .and_modify(|all_checkable| *all_checkable &= checkable)
                    .or_insert(checkable);
            }
        }
    }
    if let Some(Json::Object(questions)) = request.get("questions") {
        for (_, question) in questions {
            if let Some(Json::Object(criteria)) = question.get("criteria") {
                for (index, criterion) in criteria {
                    if let Some(&checkable) = checkable_by_private_index.get(index)
                        && let Some(value) = criterion.get("current_value").and_then(Json::as_str)
                        && !(value == "on" && checkable)
                    {
                        record(values, value);
                    }
                }
            }
        }
    }
}

pub(super) fn sanitize(
    request: &Json,
    tokens: &[(String, String)],
    policy: Option<&Policy>,
    page_text_aware: bool,
    patterns: &[Regex],
) -> Option<Json> {
    let mut values = BTreeSet::new();
    if let Some(policy) = policy {
        discover_fields(request, policy, page_text_aware, &mut values);
    }
    discover(request, &mut values, patterns);
    if values.is_empty() {
        return None;
    }
    let Ok(matcher) = AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostLongest)
        .build(&values)
    else {
        return Some(Json::Null);
    };
    let replacements: Vec<&str> = values
        .iter()
        .map(|value| {
            tokens
                .iter()
                .find(|(raw, _)| raw == value)
                .map_or(WITHHELD, |(_, handle)| handle.as_str())
        })
        .collect();
    let mut sanitized = request.clone();
    redact(&mut sanitized, &matcher, &replacements);
    Some(sanitized)
}

fn redact(node: &mut Json, matcher: &AhoCorasick, replacements: &[&str]) {
    match node {
        Json::String(text) => {
            *text = matcher.replace_all(text.as_str(), replacements);
        }
        Json::Array(items) => items
            .iter_mut()
            .for_each(|item| redact(item, matcher, replacements)),
        Json::Object(fields) => {
            // Object names can also carry dynamic content. Drop such entries to avoid producing
            // duplicate keys when two names would redact to the same placeholder.
            fields.retain(|(key, _)| !matcher.is_match(key));
            for (_, item) in fields {
                redact(item, matcher, replacements);
            }
        }
        _ => {}
    }
}
