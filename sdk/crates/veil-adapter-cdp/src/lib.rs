//! A browser adapter over the Chrome DevTools Protocol. The CDP transport is a [`Cdp`] trait, so
//! the adapter logic (which JS to run, how its result becomes a [`SinkMeasurement`], how an
//! [`Action`] maps to CDP calls) is unit-tested against a mock; a real WebSocket transport and a
//! Chrome launcher live in [`ws`], exercised by an ignored live test.
//!
//! The adapter carries the hardened E08 measurement: `measure_sink` runs `measure.js`, which reads
//! the *effective* submit destination (button `formaction`/`formmethod`, resolved against `<base>`)
//! and reports `sink_verified = false` when a submit handler makes the destination unprovable.
//! `instrument.js` is installed on every new document so that handler is observable.

use serde::{Deserialize, Serialize};
use veil_adapter::{Action, Adapter, SinkMeasurement};
use veil_grant::{Digest, Method};
use veil_projection::Json;

pub mod ws;

// Keep the same naming function in observation, measurement, probes and final writes.
macro_rules! with_control_name {
    ($script:literal) => {
        concat!(
            "(() => { const controlName = ",
            include_str!("js/control_name.js"),
            "; return (",
            include_str!($script),
            "\n);})()"
        )
    };
}
pub const OBSERVE_JS: &str = with_control_name!("js/observe.js");
pub const MEASURE_JS: &str = include_str!("js/measure.js");
pub const INSTRUMENT_JS: &str = include_str!("js/instrument.js");
const RESOLVE_FIELD_JS: &str = with_control_name!("js/resolve_field.js");
pub const ACT_JS: &str = include_str!("js/act.js");
pub const PROBE_TRIGGER_JS: &str = include_str!("js/probe.js");
pub const PROBE_READ_JS: &str = include_str!("js/probe_read.js");

/// The slice of CDP the adapter needs. `eval` runs an expression in the page and returns its JSON
/// value; `on_new_document` installs a script before each navigation's scripts; `navigate` loads a
/// URL. Keeping it this small is what makes the adapter testable without a browser.
pub trait Cdp {
    type Error: core::error::Error + Send + Sync + 'static;
    fn eval(
        &mut self,
        expression: String,
    ) -> impl Future<Output = Result<serde_json::Value, Self::Error>> + Send;
    fn on_new_document(
        &mut self,
        script: String,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn navigate(&mut self, url: String) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn origin(&self) -> String;
}

#[derive(Debug, thiserror::Error)]
pub enum CdpError<E: core::error::Error> {
    #[error("cdp transport: {0}")]
    Transport(#[source] E),
    #[error("the page returned a result that is not a valid {what}: {value}")]
    BadResult { what: &'static str, value: String },
    #[error("the field {0:?} was not found on the page")]
    FieldNotFound(String),
    #[error("the selected field no longer matches the observed element")]
    FieldChanged,
}

/// A browser session, ready to observe, measure and act.
#[derive(Debug)]
pub struct CdpAdapter<C> {
    cdp: C,
    dynamic: bool,
    observed_document: Option<String>,
    fill_binding: FillBinding,
}

#[derive(Debug)]
enum FillBinding {
    // Compatibility for callers that use execute directly without handle-aware measurement.
    Direct,
    NeedsMeasurement,
    Measured(FillTarget),
}

#[derive(Debug, Serialize)]
struct FillTarget {
    field: String,
    handle: Option<u32>,
    document: Option<String>,
}

/// The dynamic probe's reading of a JS-intercepted submit's real destination.
#[derive(Deserialize)]
struct RawProbe {
    #[serde(default)]
    verdict: String,
    #[serde(default)]
    origin: String,
    #[serde(default)]
    method: String,
    #[serde(default)]
    current_url: String,
}

/// One outbound request the egress instrument recorded.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct EgressEntry {
    pub origin: String,
    pub method: String,
    #[serde(default)]
    pub carried: bool,
}

/// What left the page while an egress gate was armed: every request seen, and the marked ones that
/// were blocked because they targeted an origin the grant did not authorize.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct EgressReport {
    #[serde(default)]
    pub requests: Vec<EgressEntry>,
    #[serde(default)]
    pub blocked: Vec<EgressEntry>,
}

#[derive(Deserialize)]
struct RawSink {
    #[serde(default)]
    page_url: String,
    #[serde(default)]
    probe_id: String,
    found: bool,
    #[serde(default)]
    page_origin: String,
    #[serde(default)]
    field_origin: String,
    #[serde(default)]
    form_method: String,
    #[serde(default)]
    form_action_origin: String,
    #[serde(default)]
    page_digest: String,
    #[serde(default)]
    sink_verified: bool,
}

impl<C: Cdp> CdpAdapter<C> {
    /// Attach to a session and install the measurement instrumentation on every new document.
    ///
    /// # Errors
    /// Transport failure installing the instrument script.
    pub async fn attach(mut cdp: C) -> Result<Self, CdpError<C::Error>> {
        cdp.on_new_document(INSTRUMENT_JS.to_owned())
            .await
            .map_err(CdpError::Transport)?;
        Ok(Self {
            cdp,
            dynamic: false,
            observed_document: None,
            fill_binding: FillBinding::Direct,
        })
    }

    /// Enable the dynamic sink probe: when the static measurement cannot prove a JS-intercepted
    /// sink, `measure_sink` runs the probe to reveal the submit's real destination. Off by default,
    /// because the static read's refusal is the conservative stance.
    #[must_use]
    pub fn with_dynamic_sink(mut self, on: bool) -> Self {
        self.dynamic = on;
        self
    }

    /// Load a page (the instrument script runs before its scripts).
    ///
    /// # Errors
    /// Transport failure.
    pub async fn goto(&mut self, url: &str) -> Result<(), CdpError<C::Error>> {
        self.cdp
            .navigate(url.to_owned())
            .await
            .map_err(CdpError::Transport)
    }

    /// Arm the current document's page instrumentation. A wrapped request containing the literal
    /// `mark` is blocked and recorded when its destination origin is absent from `allow`.
    /// Callers supply the policy. Browser-wide network isolation requires a separate control.
    ///
    /// # Errors
    /// Transport failure.
    pub async fn arm_egress(
        &mut self,
        allow: &[String],
        mark: &str,
    ) -> Result<(), CdpError<C::Error>> {
        let gate = serde_json::json!({ "allow": allow, "mark": mark, "blocked": [] });
        let js = format!(
            "(() => {{ window.__veilGate = {gate}; window.__veilEgress = []; return true; }})()"
        );
        self.cdp.eval(js).await.map_err(CdpError::Transport)?;
        Ok(())
    }

    /// Read what left the page since the gate was armed, and what was blocked.
    ///
    /// # Errors
    /// Transport failure, or a malformed report.
    pub async fn egress_report(&mut self) -> Result<EgressReport, CdpError<C::Error>> {
        let js = "(() => ({ requests: window.__veilEgress || [], blocked: (window.__veilGate && window.__veilGate.blocked) || [] }))()".to_owned();
        let value = self.cdp.eval(js).await.map_err(CdpError::Transport)?;
        serde_json::from_value(value).map_err(|_| CdpError::BadResult {
            what: "egress report",
            value: "<redacted>".into(),
        })
    }

    #[must_use]
    pub fn into_inner(self) -> C {
        self.cdp
    }

    async fn measure(
        &mut self,
        field: &str,
        handle: Option<u32>,
    ) -> Result<SinkMeasurement, CdpError<C::Error>> {
        let target = FillTarget {
            field: field.into(),
            handle,
            document: self.observed_document.clone(),
        };
        if handle.is_some() {
            self.fill_binding = FillBinding::NeedsMeasurement;
            if target.document.is_none() {
                return Err(CdpError::FieldChanged);
            }
        }
        let args = serde_json::to_string(&target).expect("serializable fill target");
        let render = |script: &str| {
            script
                .replace("__RESOLVE_FIELD__", RESOLVE_FIELD_JS)
                .replacen("__TARGET__", &args, 1)
        };
        let js = render(MEASURE_JS);
        let value = self.cdp.eval(js).await.map_err(CdpError::Transport)?;
        let raw: RawSink = serde_json::from_value(value).map_err(|_| CdpError::BadResult {
            what: "measurement",
            value: "<redacted>".into(),
        })?;
        if !raw.found {
            return Err(if handle.is_some() {
                CdpError::FieldChanged
            } else {
                CdpError::FieldNotFound(field.to_owned())
            });
        }
        let mut m = SinkMeasurement {
            field: field.to_owned(),
            page_origin: raw.page_origin,
            field_origin: raw.field_origin,
            form_method: if raw.form_method == "post" {
                Method::Post
            } else {
                Method::Get
            },
            form_action_origin: raw.form_action_origin,
            page_digest: Digest(format!(
                "sha256:{:x}",
                <sha2::Sha256 as sha2::Digest>::digest(raw.page_digest.as_bytes())
            )),
            sink_verified: raw.sink_verified,
            client_side: false,
        };
        // When the static read cannot prove a JS-intercepted sink, the probe reveals the submit's
        // real destination: it fills the form with sentinels and triggers submit with egress blocked,
        // so the handler discloses where it would send without the real value and without anything
        // leaving. A single disclosed origin proves the sink the static read could not.
        if !m.sink_verified && self.dynamic && !raw.page_url.is_empty() {
            // Trigger the submit (sentinels, egress blocked). It may navigate and tear down the
            // context — so the result is ignored and the durable read (sessionStorage) is the truth.
            let tjs = render(&PROBE_TRIGGER_JS.replace("__PROBE_ID__", &json_arg(&raw.probe_id)));
            let _ = self.cdp.eval(tjs).await;
            let rv = self
                .cdp
                .eval(
                    PROBE_READ_JS
                        .replace("__PROBE_ID__", &json_arg(&raw.probe_id))
                        .replace("__START_URL__", &json_arg(&raw.page_url)),
                )
                .await
                .map_err(CdpError::Transport)?;
            if let Ok(p) = serde_json::from_value::<RawProbe>(rv) {
                if p.verdict == "verified" && !p.origin.is_empty() {
                    m.form_action_origin = p.origin;
                    m.form_method = if p.method == "post" {
                        Method::Post
                    } else {
                        Method::Get
                    };
                    m.sink_verified = true;
                } else if p.verdict == "client_side" {
                    // The value has no network sink; the submit consumes it locally. Nothing to
                    // verify, so sink_verified stays false, but the distinction is recorded.
                    m.client_side = true;
                }
                // Restore the page the probe may have navigated away from.
                if !p.current_url.is_empty() && p.current_url != raw.page_url {
                    self.cdp
                        .navigate(raw.page_url)
                        .await
                        .map_err(CdpError::Transport)?;
                }
            }
            // A probe can navigate or rerender the document while it awaits submit.
            if handle.is_some() && m.sink_verified {
                let matched = self
                    .cdp
                    .eval(format!("Boolean(({RESOLVE_FIELD_JS})({args}))"))
                    .await
                    .map_err(CdpError::Transport)?;
                if matched.as_bool() != Some(true) {
                    return Err(CdpError::FieldChanged);
                }
            }
        }
        if handle.is_some() && m.sink_verified {
            self.fill_binding = FillBinding::Measured(target);
        }
        Ok(m)
    }
}

fn json_arg(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

impl<C: Cdp + Send> Adapter for CdpAdapter<C> {
    type Error = CdpError<C::Error>;

    async fn observe(&mut self) -> Result<Json, Self::Error> {
        let mut value = self
            .cdp
            .eval(OBSERVE_JS.to_owned())
            .await
            .map_err(CdpError::Transport)?;
        // Keep the document identity internal to this adapter, outside the judge protocol.
        self.observed_document = value
            .as_object_mut()
            .and_then(|v| v.remove("documentId"))
            .and_then(|id| id.as_str().map(str::to_owned));
        serde_json::from_value(value).map_err(|_| CdpError::BadResult {
            what: "observation",
            value: "<redacted>".into(),
        })
    }

    async fn measure_sink(&mut self, field: &str) -> Result<SinkMeasurement, Self::Error> {
        self.measure(field, None).await
    }

    async fn measure_fill(
        &mut self,
        handle: u32,
        field: &str,
    ) -> Result<SinkMeasurement, Self::Error> {
        self.measure(field, Some(handle)).await
    }

    async fn execute(&mut self, action: &Action) -> Result<(), Self::Error> {
        let mut spec = serde_json::to_value(action).expect("serializable action");
        if let Action::Fill { handle, .. } = action {
            match &self.fill_binding {
                FillBinding::Direct => {}
                FillBinding::NeedsMeasurement => return Err(CdpError::FieldChanged),
                FillBinding::Measured(target) => {
                    let matches = target.handle == Some(*handle);
                    spec["target"] = serde_json::json!(target);
                    self.fill_binding = FillBinding::NeedsMeasurement;
                    if !matches {
                        return Err(CdpError::FieldChanged);
                    }
                }
            }
        }
        let js = ACT_JS
            .replace("__RESOLVE_FIELD__", RESOLVE_FIELD_JS)
            .replacen("__SPEC__", &spec.to_string(), 1);
        let value = self.cdp.eval(js).await.map_err(CdpError::Transport)?;
        if value.get("ok").and_then(serde_json::Value::as_bool) == Some(true) {
            Ok(())
        } else if value.get("reason").and_then(serde_json::Value::as_str) == Some("field changed") {
            Err(CdpError::FieldChanged)
        } else {
            Err(CdpError::BadResult {
                what: "action result",
                value: match value.get("reason").and_then(serde_json::Value::as_str) {
                    Some("stale handle") => "stale handle",
                    Some("unknown op") => "unknown op",
                    _ => "<redacted>",
                }
                .into(),
            })
        }
    }

    fn page_origin(&self) -> String {
        self.cdp.origin()
    }
}
