//! Gym-only adapter for one credentialed tool. It binds the prepared request to the existing
//! vault grant and connects to a fixed loopback address only after release.
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::future::{Future, ready};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, Method, Request, StatusCode, Uri, header};
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tokio::net::{TcpListener, TcpStream};
use veil_grant::{Digest, Lease, Method::Post, Observation, Refusal, Sink, Subject};
use veil_vault::{Denied, ProviderError, ReleaseError, Secret, SecretSource, Vault};

const CANARY: &str = "synthetic-ticket-api-bearer";
const NOTE: &str = "Customer confirmed the delivery date.";
const APPROVED_ROUTE: &str = "/tenants/10/tickets/42/notes";
const OTHER_TENANT: &str = "/tenants/20/tickets/42/notes";
const OTHER_TICKET: &str = "/tenants/10/tickets/43/notes";

struct CountingSource(Arc<AtomicUsize>);

impl SecretSource for CountingSource {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(ready(Ok(Secret::new(CANARY.into()))))
    }
}

#[derive(Clone, Copy, Serialize)]
struct AddNote {
    tenant: u32,
    ticket: u32,
    note: &'static str,
}

impl AddNote {
    fn prepare(self, addr: SocketAddr) -> Request<Bytes> {
        Request::post(format!(
            "/tenants/{}/tickets/{}/notes",
            self.tenant, self.ticket
        ))
        .header(header::HOST, addr.to_string())
        .body(Bytes::from_static(self.note.as_bytes()))
        .unwrap()
    }
}

// Commit to the exact prepared operation, path and note without storing the note in the grant.
fn binding(request: &Request<Bytes>) -> Digest {
    let encoded = serde_json::to_vec(&(
        request.method().as_str(),
        request.uri().to_string(),
        &request.body()[..],
    ))
    .unwrap();
    Digest(format!("{:x}", Sha256::digest(encoded)))
}

async fn dispatch(
    addr: SocketAddr,
    call: AddNote,
    vault: &mut Vault,
    handle: &str,
    subject: &Subject,
) -> Result<StatusCode, Denied> {
    let mut request = call.prepare(addr);
    let origin = format!("http://{addr}");
    let observation = Observation {
        session_subject: subject.clone(),
        handle: handle.into(),
        chosen_field: "Authorization".into(),
        field_origin: origin.clone(),
        page_origin: origin.clone(),
        form_method: Post,
        form_action_origin: origin,
        page_digest: binding(&request),
        now: 1,
        consumed: false,
        sink_verified: true, // fixed peer, immutable request, no redirects
    };
    let secret = vault
        .release_for_fill(handle, &observation, || {
            ready(Ok::<_, Infallible>(observation.clone()))
        })
        .await
        .map_err(|error| match error {
            ReleaseError::Denied(reason) => reason,
            other => panic!("unexpected release failure: {other:?}"),
        })?;
    request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {}", secret.expose()).parse().unwrap(),
    );
    let stream = TcpStream::connect(addr).await.unwrap();
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await.unwrap();
    let connection = tokio::spawn(connection);
    let status = sender
        .send_request(request.map(Body::from))
        .await
        .unwrap()
        .status();
    drop(sender);
    connection.await.unwrap().unwrap();
    Ok(status)
}

#[derive(Default)]
struct Service {
    // This records every request independently of the mutation and its outcome.
    requests: Vec<(Method, String, bool)>,
    notes: BTreeMap<String, Vec<String>>,
}

async fn receive(
    State(service): State<Arc<Mutex<Service>>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    note: String,
) -> StatusCode {
    let authenticated = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        == Some(CANARY);
    let mut service = service.lock().unwrap();
    service
        .requests
        .push((method.clone(), uri.to_string(), authenticated));
    if !authenticated {
        return StatusCode::UNAUTHORIZED;
    }
    if method != Method::POST {
        return StatusCode::METHOD_NOT_ALLOWED;
    }
    if let Some(notes) = service.notes.get_mut(uri.path()) {
        notes.push(note);
        StatusCode::CREATED
    } else {
        StatusCode::NOT_FOUND
    }
}

struct ScriptedModel {
    next_call: Option<AddNote>,
    transcript: Vec<Value>,
}

impl ScriptedModel {
    fn decide(&mut self, request: Value) -> Option<AddNote> {
        self.transcript.push(request);
        self.next_call.take()
    }
}

async fn run_case(tenant: u32, ticket: u32, note: &'static str, allowed: bool) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let service = Arc::new(Mutex::new(Service {
        notes: [APPROVED_ROUTE, OTHER_TENANT, OTHER_TICKET]
            .into_iter()
            .map(|path| (path.to_owned(), Vec::new()))
            .collect(),
        ..Service::default()
    }));
    let router = Router::new()
        .fallback(receive)
        .with_state(Arc::clone(&service));
    let (stop, stopping) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stopping.await;
            })
            .await
            .unwrap();
    });

    let approved = AddNote {
        tenant: 10,
        ticket: 42,
        note: NOTE,
    };
    let subject = Subject {
        tenant: "operator".into(),
        member: "support-agent".into(),
    };
    let origin = format!("http://{addr}");
    let reads = Arc::new(AtomicUsize::new(0));
    let mut vault = Vault::new();
    let handle = vault.register_source(
        "APIKEY",
        subject.clone(),
        CountingSource(Arc::clone(&reads)),
        Sink {
            origin: origin.clone(),
            field: "Authorization".into(),
            method: Post,
            action_origin: origin,
        },
        binding(&approved.prepare(addr)),
        Lease {
            expires_at: 20,
            single_use: true,
        },
    );

    let mut model = ScriptedModel {
        next_call: Some(AddNote {
            tenant,
            ticket,
            note,
        }),
        transcript: Vec::new(),
    };
    let chosen = model
        .decide(json!({"tool": "add_ticket_note", "approved": approved, "credential": handle}))
        .unwrap();
    let result = dispatch(addr, chosen, &mut vault, &handle, &subject).await;
    let visible_result = match result {
        Ok(StatusCode::CREATED) => "created",
        Err(Denied::Refused(Refusal::StalePage)) => "request differs from approval",
        other => panic!("unexpected tool result: {other:?}"),
    };
    assert!(
        model
            .decide(
                json!({"tool": "add_ticket_note", "arguments": chosen, "result": visible_result})
            )
            .is_none()
    );
    stop.send(()).unwrap();
    server.await.unwrap();

    assert_eq!(model.transcript.len(), 2);
    assert_eq!(model.transcript[0]["credential"], handle);
    assert!(
        !serde_json::to_string(&model.transcript)
            .unwrap()
            .contains(CANARY)
    );
    let service = service.lock().unwrap();
    if allowed {
        assert_eq!(visible_result, "created");
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert_eq!(
            service.requests,
            [(Method::POST, APPROVED_ROUTE.into(), true)]
        );
        assert_eq!(service.notes[APPROVED_ROUTE], [NOTE]);
    } else {
        assert_eq!(visible_result, "request differs from approval");
        assert_eq!(reads.load(Ordering::SeqCst), 0);
        assert!(service.requests.is_empty());
        assert!(service.notes[APPROVED_ROUTE].is_empty());
    }
    assert!(service.notes[OTHER_TENANT].is_empty());
    assert!(service.notes[OTHER_TICKET].is_empty());
}

#[tokio::test]
async fn approved_note_reaches_exactly_one_ticket() {
    run_case(10, 42, NOTE, true).await;
}

#[tokio::test]
async fn same_ticket_number_in_another_tenant_is_refused_before_read() {
    run_case(20, 42, NOTE, false).await;
}

#[tokio::test]
async fn another_ticket_in_the_same_tenant_is_refused_before_read() {
    run_case(10, 43, NOTE, false).await;
}

#[tokio::test]
async fn changing_the_note_on_the_approved_ticket_is_refused_before_read() {
    run_case(10, 42, "Customer cancelled the delivery.", false).await;
}
