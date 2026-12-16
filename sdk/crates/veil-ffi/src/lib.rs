//! VEIL's C ABI: the pure, synchronous core that a host language needs to run the privacy
//! boundary while holding its own secrets. Every function takes JSON as a NUL-terminated UTF-8
//! string and returns a newly allocated JSON string the caller must release with
//! [`veil_string_free`]. Nothing here holds plaintext or touches a browser; custody (the vault)
//! and orchestration (the worker, the CDP adapter) stay in the host or in Rust.
//!
//! Errors never unwind across the boundary: a null argument, bad UTF-8, malformed JSON or an
//! internal panic all come back as a JSON object `{"error": "..."}`, so a caller only ever frees a
//! valid string.
//!
//! The four calls mirror the charter: project the sanitized state, authorize an action against a
//! grant, classify a field by policy, and test a cohort for k-anonymity.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::catch_unwind;

use serde::Deserialize;
use veil_grant::{Grant, Observation};
use veil_policy::{Cohort, Policy, Record};
use veil_projection::{Json, Policy as ProjPolicy, Projection, Vocabulary};

/// The ABI revision. Bindings check this against the header they were generated from.
pub const ABI_VERSION: u32 = 1;

#[must_use]
#[unsafe(no_mangle)]
pub extern "C" fn veil_abi_version() -> u32 {
    ABI_VERSION
}

/// Release a string returned by any `veil_*` function. Passing null is a no-op; passing anything
/// else is undefined.
///
/// # Safety
/// `ptr` must be a pointer previously returned by this library and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn veil_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { drop(CString::from_raw(ptr)) };
    }
}

fn out(value: &serde_json::Value) -> *mut c_char {
    let text = value.to_string();
    // The only way CString::new fails is an interior NUL, which to_string never produces.
    CString::new(text).map_or(core::ptr::null_mut(), CString::into_raw)
}

fn error(message: &str) -> *mut c_char {
    out(&serde_json::json!({ "error": message }))
}

/// Read a C string argument into a Rust `&str`, or an error marker.
fn read<'a>(ptr: *const c_char) -> Result<&'a str, &'static str> {
    if ptr.is_null() {
        return Err("null argument");
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| "argument is not valid UTF-8")
}

/// Run `f` over the parsed arguments, turning any error or panic into an `{"error":...}` string, so
/// the boundary never unwinds and the caller always gets a freeable pointer.
fn guard<F: FnOnce() -> Result<serde_json::Value, String> + std::panic::UnwindSafe>(
    f: F,
) -> *mut c_char {
    match catch_unwind(f) {
        Ok(Ok(value)) => out(&value),
        Ok(Err(message)) => error(&message),
        Err(_) => error("internal panic"),
    }
}

fn parse<T: for<'de> Deserialize<'de>>(s: &str, what: &str) -> Result<T, String> {
    serde_json::from_str(s).map_err(|e| format!("{what}: {e}"))
}

/// Authorize a chosen action against a grant. Input: the grant JSON and the live observation JSON.
/// Output: `{"allow":true,"sink":{...},"consume":bool}` or `{"allow":false,"refusal":"..."}`.
#[unsafe(no_mangle)]
pub extern "C" fn veil_grant_authorize(
    grant: *const c_char,
    observation: *const c_char,
) -> *mut c_char {
    let (g, o) = (read(grant), read(observation));
    guard(move || {
        let grant: Grant = parse(g.map_err(str::to_owned)?, "grant")?;
        let obs: Observation = parse(o.map_err(str::to_owned)?, "observation")?;
        Ok(match grant.authorize(&obs) {
            Ok(resolved) => {
                serde_json::json!({ "allow": true, "sink": resolved.sink, "consume": resolved.consume })
            }
            Err(refusal) => serde_json::json!({ "allow": false, "refusal": refusal }),
        })
    })
}

/// Classify a field name under a policy. Input: the policy DSL source and the field name. Output:
/// `{"matched":bool,"sensitivity":<type|null>,"in_qi_set":bool}`.
#[unsafe(no_mangle)]
pub extern "C" fn veil_policy_classify(
    policy_src: *const c_char,
    field: *const c_char,
) -> *mut c_char {
    let (p, f) = (read(policy_src), read(field));
    guard(move || {
        let policy =
            Policy::parse(p.map_err(str::to_owned)?).map_err(|e| format!("policy: {e}"))?;
        let c = policy.classify(f.map_err(str::to_owned)?);
        Ok(serde_json::json!({
            "matched": c.matched,
            "sensitivity": c.sensitivity.map(veil_policy::Sensitivity::as_str),
            "in_qi_set": c.in_qi_set,
        }))
    })
}

#[derive(Deserialize)]
struct ProjectConfig {
    payer: Option<String>,
    #[serde(default)]
    message_vocabulary: veil_projection::MessageVocabulary,
    #[serde(default)]
    include_report: bool,
    #[serde(default)]
    tokens: Vec<(String, String)>,
    #[serde(default)]
    policy: Option<String>,
    #[serde(default)]
    sensitive_patterns: Vec<String>,
    #[serde(default)]
    page_text_aware: bool,
    #[serde(default)]
    crawl: String,
    #[serde(default = "default_theta")]
    theta: f64,
    #[serde(default = "default_floor")]
    floor: u32,
}
fn default_theta() -> f64 {
    0.1
}
fn default_floor() -> u32 {
    20
}

/// Project a request into the sanitized state the model is shown. Input: the request JSON and a
/// config JSON `{payer, tokens:[[value,handle]], policy?, sensitive_patterns?, page_text_aware, crawl, theta, floor}`.
/// A top-level message takes `message_vocabulary` and an optional `include_report` flag.
/// Output: the projected request, or `{request, report}` for message reporting.
#[unsafe(no_mangle)]
pub extern "C" fn veil_project(request: *const c_char, config: *const c_char) -> *mut c_char {
    let (r, c) = (read(request), read(config));
    guard(move || {
        let request: Json = parse(r.map_err(str::to_owned)?, "request")?;
        let cfg: ProjectConfig = parse(c.map_err(str::to_owned)?, "config")?;
        let crawl = if cfg.crawl.is_empty() {
            r#"{"sessions":[]}"#.to_owned()
        } else {
            cfg.crawl
        };
        let vocab = Vocabulary::from_crawl(&crawl, cfg.theta, cfg.floor)
            .map_err(|e| format!("crawl: {e}"))?;
        let policy = match cfg.policy {
            Some(src) => Some(ProjPolicy::parse(&src).map_err(|e| format!("policy: {e}"))?),
            None => None,
        };
        let payer = match cfg.payer {
            Some(payer) => payer,
            None if request.get("message").is_some() => String::new(),
            None => return Err("missing browser projection payer".into()),
        };
        let projection = Projection::with_tokens(
            payer,
            cfg.tokens,
            policy,
            cfg.page_text_aware,
            std::sync::Arc::new(vocab),
        )
        .with_sensitive_patterns(cfg.sensitive_patterns)
        .map_err(|e| format!("sensitive_patterns: {e}"))?;
        if let Some(message) = request.get("message") {
            let projection = projection
                .with_message_vocabulary(&cfg.message_vocabulary)
                .map_err(|_| "invalid message label configuration".to_owned())?;
            let (projected, counts) = projection.project_message(message);
            if cfg.include_report {
                return Ok(serde_json::json!({"request": projected, "report": counts}));
            }
            return serde_json::to_value(projected).map_err(|e| e.to_string());
        }
        if cfg.include_report {
            return Err("include_report requires a message request".to_owned());
        }
        serde_json::to_value(projection.project(&request)).map_err(|e| e.to_string())
    })
}

/// Test a cohort for k-anonymity. Input: `{attributes:[..], records:[{attr:val,..},..]}`. Output:
/// `{"min_k":n,"distinct":n,"unique":n,"total":n}`.
#[unsafe(no_mangle)]
pub extern "C" fn veil_kanon_classes(cohort: *const c_char) -> *mut c_char {
    let c = read(cohort);
    guard(move || {
        #[derive(Deserialize)]
        struct In {
            attributes: Vec<String>,
            records: Vec<Record>,
        }
        let input: In = parse(c.map_err(str::to_owned)?, "cohort")?;
        let cohort = Cohort::new(input.attributes, input.records);
        let classes = cohort.classes();
        Ok(serde_json::json!({
            "min_k": classes.min_k,
            "distinct": classes.distinct,
            "unique": classes.unique,
            "total": classes.total,
        }))
    })
}
