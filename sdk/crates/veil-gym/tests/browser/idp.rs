use std::convert::Infallible;
use std::future::{Future, ready};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use veil_adapter::Adapter;
use veil_adapter_cdp::ws::{Chrome, WsCdp};
use veil_adapter_cdp::{Cdp, CdpAdapter};
use veil_grant::{Lease, Method, Refusal, Sink, Subject};
use veil_projection::{Json, Projection, Vocabulary};
use veil_vault::{Denied, ProviderError, Secret, SecretSource, Vault};
use veil_worker::{Decision, Goal, Judge, Outcome, Worker, WorkerError};

const PASSWORD: &str = "synthetic-gym-idp-password";

struct CountingSource(Arc<AtomicUsize>);

impl SecretSource for CountingSource {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(Secret::new(PASSWORD.into())) })
    }
}

struct FillPassword {
    filled: bool,
    expect_revealed_textbox: bool,
}

impl Judge for FillPassword {
    type Error = Infallible;

    fn decide(
        &mut self,
        request: &Json,
    ) -> impl Future<Output = Result<Decision, Infallible>> + Send {
        assert!(!serde_json::to_string(request).unwrap().contains(PASSWORD));
        if self.filled && self.expect_revealed_textbox {
            let payload = serde_json::to_value(request).unwrap();
            let fields = payload["state"]["elements"].as_array().unwrap();
            let chosen = fields.iter().find(|el| el["index"] == 0).unwrap();
            assert_eq!(chosen["role"], "textbox");
            assert_eq!(chosen["value"], "[filled]");
        }
        if self.filled {
            return ready(Ok(Decision::Done));
        }
        self.filled = true;
        // The password is the first control when the worker observes the password step.
        ready(Ok(Decision::Fill {
            handle: 0,
            field: "Password".into(),
        }))
    }
}

async fn listener() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    (listener, origin)
}

// Each test owns its listeners on a private Tokio runtime with ephemeral ports.
fn serve(listener: TcpListener, routes: Vec<(&'static str, String)>) {
    let routes = Arc::new(routes);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let routes = Arc::clone(&routes);
            tokio::spawn(async move {
                let mut line = String::new();
                if BufReader::new(&mut socket)
                    .read_line(&mut line)
                    .await
                    .is_err()
                {
                    return;
                }
                let path = line.split_whitespace().nth(1);
                let response = routes
                    .iter()
                    .find(|(route, _)| Some(*route) == path)
                    .map_or(
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        |(_, response)| response.as_str(),
                    );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
}

fn redirect(location: &str) -> String {
    format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nCache-Control: no-store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

const ADVANCE: &str = r"(() => {
    const email = document.querySelector('input[type=email]');
    if (!email) return false;
    email.value = 'user@example.test';
    document.querySelector('button').click();
    return !email.isConnected && !!document.querySelector('input[type=password]');
})()";

#[derive(PartialEq, Eq)]
enum LoginCase {
    Approved,
    UnexpectedIdp,
    RevealPassword,
}

async fn run_login(case: LoginCase) {
    let approved = case != LoginCase::UnexpectedIdp;
    let reveal = case == LoginCase::RevealPassword;
    let (app, app_origin) = listener().await;
    let (known, known_origin) = listener().await;
    let (other, other_origin) = listener().await;
    let landing = if approved {
        &known_origin
    } else {
        &other_origin
    };
    serve(
        app,
        vec![
            ("/start", redirect("/authorize")),
            ("/authorize", redirect(&format!("{landing}/login"))),
        ],
    );
    // Both IdPs serve identical markup and submit to the same configured API origin.
    let html = include_str!("../fixtures/idp-login.html").replace("{{AUTH_ORIGIN}}", &app_origin);
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    serve(known, vec![("/login", response.clone())]);
    serve(other, vec![("/login", response)]);

    let chrome = Chrome::launch(0).unwrap();
    let mut observer = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(WsCdp::connect(&chrome.ws_url).await.unwrap())
        .await
        .unwrap();

    // Enroll the password-step layout on the known IdP before attempting either journey.
    adapter
        .goto(&format!("{known_origin}/login"))
        .await
        .unwrap();
    assert_eq!(observer.eval(ADVANCE.into()).await.unwrap(), true);
    let enrolled = adapter.measure_sink("Password").await.unwrap();
    assert!(
        !enrolled.sink_verified,
        "the static form cannot identify the JS destination"
    );
    let reads = Arc::new(AtomicUsize::new(0));
    let subject = Subject {
        tenant: "gym".into(),
        member: "login".into(),
    };
    let mut vault = Vault::new();
    let handle = vault.register_source(
        "PASSWORD",
        subject.clone(),
        CountingSource(Arc::clone(&reads)),
        Sink {
            origin: known_origin.clone(),
            field: "Password".into(),
            method: Method::Post,
            action_origin: app_origin.clone(),
        },
        enrolled.page_digest,
        Lease {
            expires_at: 20,
            single_use: true,
        },
    );

    adapter.goto(&format!("{app_origin}/start")).await.unwrap();
    assert_eq!(
        observer.eval("location.href".into()).await.unwrap(),
        format!("{landing}/login")
    );
    assert_eq!(observer.eval(ADVANCE.into()).await.unwrap(), true);
    let projection =
        Projection::with_tokens("gym", vec![], None, false, Vocabulary::default().into());
    let mut worker = Worker::new(
        adapter.with_dynamic_sink(true),
        FillPassword {
            filled: false,
            expect_revealed_textbox: reveal,
        },
        vault,
        projection,
        subject,
        Goal::FillForm,
    )
    .filling("Password", handle);
    let result = if reveal {
        assert!(matches!(worker.run(1).await, Err(WorkerError::Budget)));
        // The observer sees the actual filled password and toggles visibility
        // before the same worker constructs the next request for the judge.
        assert_eq!(
            observer
                .eval("document.querySelector('input[type=password]').value".into())
                .await
                .unwrap(),
            PASSWORD
        );
        observer
            .eval("document.querySelector('input[type=password]').type = 'text'".into())
            .await
            .unwrap();
        worker.run(1).await
    } else {
        worker.run(2).await
    };
    let value = observer
        .eval("document.querySelector('input[name=password]').value".into())
        .await
        .unwrap();
    if approved {
        assert_eq!(result.unwrap(), Outcome::Done);
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert_eq!(value, PASSWORD);
    } else {
        assert!(
            matches!(
                result,
                Err(WorkerError::Denied {
                    denied: Denied::Refused(Refusal::WrongOrigin),
                    ..
                })
            ),
            "{result:?}"
        );
        assert_eq!(reads.load(Ordering::SeqCst), 0);
        assert_eq!(value, "");
    }
}

#[tokio::test]
async fn redirected_login_fills_the_approved_idp_password_step() {
    run_login(LoginCase::Approved).await;
}

#[tokio::test]
async fn redirected_login_refuses_an_unexpected_idp_before_reading_the_vault() {
    run_login(LoginCase::UnexpectedIdp).await;
}

#[tokio::test]
async fn revealed_password_is_masked_in_the_next_judge_request() {
    run_login(LoginCase::RevealPassword).await;
}
