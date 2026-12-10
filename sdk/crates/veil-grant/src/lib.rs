//! The grant and its execution check, refining `experiments/E04-handoff/specs/Grant.tla`.
//!
//! A [`Grant`] authorizes writing one protected value to one [`Sink`] for one [`Subject`],
//! within a [`Lease`], against the page [`Digest`] the decision was made on. Possessing the
//! handle authorizes nothing: [`Grant::authorize`] runs at fill time against a live
//! [`Observation`] and returns [`Resolved`] only when every check passes. The six checks are
//! the six TLC canaries; [`Refusal`] names which one refused, for the audit, never why in a way
//! that tells an attacker which to defeat next (that distinction lives at the boundary, not here).

use serde::{Deserialize, Serialize};

/// A tenant + member pair. The value belongs to this subject; a session for another may not spend
/// the grant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    pub tenant: String,
    pub member: String,
}

/// Where a value may go: a field, identified by name, in a form posting by `method` to `action`,
/// on `origin`. A GET method puts the value in the URL, so it is a different sink from a POST.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sink {
    pub origin: String,
    pub field: String,
    pub method: Method,
    pub action_origin: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Post,
    Get,
}

/// A content digest of the observation the decision was made on. Any change to the page between
/// decision and fill changes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Digest(pub String);

/// Single-use plus an absolute deadline, both compared to a monotonic tick the caller supplies.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lease {
    pub expires_at: u64,
    pub single_use: bool,
}

/// One authorization: this value, to this sink, for this subject, under this lease, against this
/// page. The handle is the opaque reference offered to the model; it is an index, not a secret.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Grant {
    pub handle: String,
    pub subject: Subject,
    pub sink: Sink,
    pub digest: Digest,
    pub lease: Lease,
}

/// What the worker measured on the live page just before dispatch: the session's subject, the
/// field the model chose, that field's current form, the page's origin and digest, now.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub session_subject: Subject,
    pub handle: String,
    pub chosen_field: String,
    pub field_origin: String,
    pub form_method: Method,
    pub form_action_origin: String,
    pub page_origin: String,
    pub page_digest: Digest,
    pub now: u64,
    pub consumed: bool,
    /// Whether the adapter could prove, statically, where a submit of this field actually goes.
    /// False when the page intercepts the submit (a handler that could post anywhere) or the
    /// effective destination is otherwise unreadable. The kernel will not release a value toward a
    /// sink the adapter could not verify. `form_action_origin`/`form_method` must already be the
    /// *effective* values (the submit button's `formaction`/`formmethod`, resolved against any
    /// `<base>`), not the form element's raw attributes (E08).
    #[serde(default = "verified_by_default")]
    pub sink_verified: bool,
}

const fn verified_by_default() -> bool {
    true
}

/// Which check refused. One variant per TLC canary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    UnknownHandle,
    WrongSubject,
    WrongField,
    WrongOrigin,
    WrongMethod,
    RetargetedAction,
    UnverifiableSink,
    StalePage,
    LeaseExpired,
    LeaseConsumed,
}

/// The value may be written, to exactly this sink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub sink: Sink,
    pub consume: bool,
}

impl Grant {
    /// The reference monitor. Order is deliberate: identity before binding before freshness, so
    /// an unknown handle never reaches a field comparison. Each arm maps to one spec conjunct.
    ///
    /// # Errors
    /// Returns the [`Refusal`] for the first failing check.
    pub fn authorize(&self, obs: &Observation) -> Result<Resolved, Refusal> {
        if obs.handle != self.handle {
            return Err(Refusal::UnknownHandle);
        }
        if obs.session_subject != self.subject {
            return Err(Refusal::WrongSubject);
        }
        if obs.chosen_field != self.sink.field {
            return Err(Refusal::WrongField);
        }
        // The field's own origin and the page origin must both be the authorized origin: a field
        // inside a cross-origin frame fails even when the top page looks right.
        if obs.page_origin != self.sink.origin || obs.field_origin != self.sink.origin {
            return Err(Refusal::WrongOrigin);
        }
        if obs.form_method != self.sink.method {
            return Err(Refusal::WrongMethod);
        }
        if !obs.sink_verified {
            return Err(Refusal::UnverifiableSink);
        }
        if obs.form_action_origin != self.sink.action_origin {
            return Err(Refusal::RetargetedAction);
        }
        if obs.page_digest != self.digest {
            return Err(Refusal::StalePage);
        }
        if obs.now >= self.lease.expires_at {
            return Err(Refusal::LeaseExpired);
        }
        if obs.consumed {
            return Err(Refusal::LeaseConsumed);
        }
        Ok(Resolved {
            sink: self.sink.clone(),
            consume: self.lease.single_use,
        })
    }
}
