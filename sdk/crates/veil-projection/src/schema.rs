//! Select the judge protocol's fields before credential discovery or projection.
//! Iterating the input pairs preserves the order of choices presented to the judge.
use crate::Json;

fn fields(input: &Json, select: impl Fn(&str, &Json) -> Option<Json>) -> Option<Json> {
    let Json::Object(pairs) = input else {
        return None;
    };
    Some(Json::Object(
        pairs
            .iter()
            .filter_map(|(key, value)| select(key, value).map(|selected| (key.clone(), selected)))
            .collect(),
    ))
}

fn list(input: &Json, select: impl Fn(&Json) -> Option<Json>) -> Option<Json> {
    let Json::Array(items) = input else {
        return None;
    };
    Some(Json::Array(items.iter().filter_map(select).collect()))
}

fn text(input: &Json) -> Option<Json> {
    matches!(input, Json::String(_) | Json::Null).then(|| input.clone())
}

fn choice(input: &Json, allowed: &[&str]) -> Option<Json> {
    allowed.contains(&input.as_str()?).then(|| input.clone())
}

fn boolean(input: &Json) -> Option<Json> {
    matches!(input, Json::Bool(_)).then(|| input.clone())
}

const ACTIONS: &[&str] = &[
    "CLICK",
    "TYPE_TEXT",
    "SELECT",
    "SCROLL",
    "WAIT",
    "DONE",
    "BLOCKED",
];
const CONTROLS: &[&str] = &["CLICK", "TYPE_TEXT", "SELECT", "SCROLL"];
const ROLES: &[&str] = &[
    "textbox", "text", "password", "button", "link", "combobox", "checkbox", "radio", "option",
    "listbox",
];

fn element(input: &Json) -> Option<Json> {
    fields(input, |key, value| match key {
        "index" if matches!(value, Json::Number(n) if n.as_u64().is_some_and(|v| u32::try_from(v).is_ok())) => {
            Some(value.clone())
        }
        "checked" => boolean(value).or_else(|| choice(value, &["mixed"])),
        "selected" | "focused" => boolean(value),
        "form_state" => fields(value, |key, state| match key {
            "required" | "valid" | "value_missing" => boolean(state),
            _ => None,
        }),
        "role" => choice(value, ROLES),
        "operations" => list(value, |v| choice(v, CONTROLS)),
        "label" | "value" => text(value),
        _ => None,
    })
}

fn state(input: &Json) -> Option<Json> {
    fields(input, |key, value| match key {
        "elements" => list(value, element),
        "page" => fields(value, |k, v| match k {
            "text" | "title" | "url" => text(v),
            _ => None,
        }),
        "recent_actions" => list(value, |action| {
            fields(action, |k, v| match k {
                "operation" => choice(v, ACTIONS),
                "action" | "text" => text(v),
                "page_changed" if matches!(v, Json::Bool(_)) => Some(v.clone()),
                _ => None,
            })
        }),
        _ => None,
    })
}

// Instructions and operation descriptions are authored by the caller, outside adapter state.
fn instructions(input: &Json) -> Option<Json> {
    if input.as_str().is_some() {
        return text(input);
    }
    fields(input, |key, value| match key {
        "goal" => text(value),
        "operation" => choice(value, ACTIONS),
        "rules" => text(value).or_else(|| list(value, text)),
        _ => None,
    })
}

fn question(head: &str, input: &Json) -> Option<Json> {
    if !matches!(
        head,
        "operation" | "click_target" | "type_text_target" | "scroll_target" | "select_target"
    ) {
        return None;
    }
    fields(input, |key, value| match key {
        "type" => choice(value, &["choice"]),
        "instructions" => instructions(value),
        "criteria" => fields(value, |option, criterion| {
            if head == "operation" {
                return ACTIONS.contains(&option).then(|| text(criterion)).flatten();
            }
            option.parse::<u32>().ok()?;
            fields(criterion, |k, v| match k {
                "element" | "current_value" => text(v),
                _ => None,
            })
        }),
        _ => None,
    })
}

pub(super) fn request(input: &Json) -> Json {
    fields(input, |key, value| match key {
        "model" => text(value),
        "state" => state(value),
        "questions" => fields(value, question),
        _ => None,
    })
    .unwrap_or_else(|| Json::Object(Vec::new()))
}
