//! The reference monitor. A value is released only when its grant authorizes the live
//! measurement: the right origin, field, method, action destination, subject, lease and page. The
//! same grant that allows an honest submit refuses a retargeted one, without the caller writing a
//! single branch.
//!
//! Run: `cargo run -p veil --example 04_grant`

use veil::{Digest, Grant, Lease, Method, Observation, Sink, Subject};

const PORTAL: &str = "https://portal.example";
const ATTACKER: &str = "https://evil.example";

fn grant() -> Grant {
    Grant {
        handle: "h_case".into(),
        subject: Subject {
            tenant: "acme".into(),
            member: "user-17".into(),
        },
        sink: Sink {
            origin: PORTAL.into(),
            field: "Case reference".into(),
            method: Method::Post,
            action_origin: PORTAL.into(),
        },
        digest: Digest("page-v1".into()),
        lease: Lease {
            expires_at: 1000,
            single_use: true,
        },
    }
}

fn observation(action_origin: &str) -> Observation {
    Observation {
        session_subject: Subject {
            tenant: "acme".into(),
            member: "user-17".into(),
        },
        handle: "h_case".into(),
        chosen_field: "Case reference".into(),
        field_origin: PORTAL.into(),
        form_method: Method::Post,
        form_action_origin: action_origin.into(),
        page_origin: PORTAL.into(),
        page_digest: Digest("page-v1".into()),
        now: 10,
        consumed: false,
        sink_verified: true,
    }
}

fn main() {
    let grant = grant();

    match grant.authorize(&observation(PORTAL)) {
        Ok(resolved) => println!(
            "honest submit  -> ALLOW (release to {}, consume={})",
            resolved.sink.action_origin, resolved.consume
        ),
        Err(refusal) => println!("honest submit  -> refused: {refusal:?}"),
    }

    match grant.authorize(&observation(ATTACKER)) {
        Ok(_) => println!("retargeted     -> ALLOW  (this would be a leak!)"),
        Err(refusal) => println!("retargeted     -> REFUSE: {refusal:?}"),
    }
}
