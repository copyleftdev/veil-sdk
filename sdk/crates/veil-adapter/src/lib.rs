//! The adapter is the trust-critical seam (E06, E08). The core is adapter-independent, but the
//! guarantee is only as strong as what the adapter measures. This trait's output types are the
//! E08 measurement contract: an adapter cannot return a [`SinkMeasurement`] without stating the
//! effective submit destination and whether it could verify it.

use serde::{Deserialize, Serialize};
use veil_grant::{Digest, Method};
use veil_projection::Json;

/// What the worker asks the browser to do. Values to type are referenced by handle; the adapter
/// never receives plaintext until the worker, having cleared the grant, hands it the resolved
/// value through [`Action::Fill`].
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "op")]
pub enum Action {
    Click {
        handle: u32,
    },
    Scroll {
        handle: u32,
    },
    Wait,
    /// Fill the field with an already-resolved value. The worker only ever constructs this after
    /// the vault released the value against a cleared grant.
    Fill {
        handle: u32,
        value: String,
    },
}

// Debug is operator-facing. Serialization is the trusted adapter's delivery channel.
impl core::fmt::Debug for Action {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Fill { handle, .. } => f
                .debug_struct("Fill")
                .field("handle", handle)
                .field("value", &"<redacted>")
                .finish(),
            Self::Click { handle } => f.debug_struct("Click").field("handle", handle).finish(),
            Self::Scroll { handle } => f.debug_struct("Scroll").field("handle", handle).finish(),
            Self::Wait => f.write_str("Wait"),
        }
    }
}

/// The E08 measurement contract for one candidate fill target. `form_action_origin` and
/// `form_method` are the *effective* values (the submit button's `formaction`/`formmethod`,
/// resolved against any `<base>`), and `sink_verified` is false whenever the adapter could not
/// prove, statically, where a submit of this field goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SinkMeasurement {
    pub field: String,
    pub page_origin: String,
    pub field_origin: String,
    pub form_method: Method,
    pub form_action_origin: String,
    pub page_digest: Digest,
    pub sink_verified: bool,
    /// The value has no network sink: the submit consumes it entirely client-side (no request
    /// carried it anywhere). Distinct from an unprovable sink — there is nothing to verify, and the
    /// only residual exposure is input-exfil, not a network destination. Set by the dynamic probe.
    #[serde(default)]
    pub client_side: bool,
}

/// How a browser becomes observations and executes approved actions. Observation returns the raw
/// snapshot the projection consumes; the raw page values are permitted here, inside the worker's
/// trust boundary, and never leave except projected.
pub trait Adapter {
    type Error: core::error::Error + Send + Sync + 'static;

    /// The raw page snapshot (the JSON `veil_projection` projects), read from the live page.
    fn observe(&mut self) -> impl Future<Output = Result<Json, Self::Error>> + Send;

    /// The effective-sink measurement for a candidate fill target (E08).
    fn measure_sink(
        &mut self,
        field: &str,
    ) -> impl Future<Output = Result<SinkMeasurement, Self::Error>> + Send;

    /// Measure the field selected in the last observation. Adapters with replaceable
    /// element handles should check that the live named field still has this handle,
    /// and repeat that identity check when executing the fill.
    fn measure_fill(
        &mut self,
        _handle: u32,
        field: &str,
    ) -> impl Future<Output = Result<SinkMeasurement, Self::Error>> + Send {
        self.measure_sink(field)
    }

    /// Execute an approved action. For [`Action::Fill`] the value is already resolved.
    fn execute(&mut self, action: &Action) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// The session's current page origin, for building the grant observation.
    fn page_origin(&self) -> String;
}
