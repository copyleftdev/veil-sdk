//! Exercise the production dynamic probe in Chrome against loopback fixtures.
#![cfg(feature = "browser")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use veil_adapter::Adapter;
use veil_adapter_cdp::ws::{Chrome, WsCdp};
use veil_adapter_cdp::{Cdp, CdpAdapter};

async fn serve(listener: TcpListener, landing: String, visited: Arc<AtomicBool>) {
    while let Ok((mut socket, _)) = listener.accept().await {
        let landing = landing.clone();
        let visited = Arc::clone(&visited);
        tokio::spawn(async move {
            let mut line = String::new();
            let mut reader = BufReader::new(&mut socket);
            if reader.read_line(&mut line).await.is_err() {
                return;
            }
            let path = line.split_whitespace().nth(1).unwrap_or("/");
            let body = match path {
                "/landing" => {
                    visited.store(true, Ordering::Relaxed);
                    "<script>fetch('/noise')</script>".to_owned()
                }
                "/noise" => String::new(),
                _ => {
                    let action = match path {
                        "/stay" => "",
                        "/same" => "location.assign('/landing')",
                        _ => "location.assign(landing)",
                    };
                    format!(
                        r#"<form><input name="member"><button>Go</button></form>
                        <textarea id="notes"></textarea><script>
                        const landing = '{landing}/landing';
                        document.addEventListener('submit', e => {{
                            e.preventDefault();
                            fetch('/submit', {{method:'POST', body:e.target.member.value}}).catch(() => {{}});
                            {action};
                        }});
                        </script>"#
                    )
                }
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        });
    }
}

async fn run_case(path: &str) {
    let start = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", start.local_addr().unwrap());
    let landing = format!("http://{}", other.local_addr().unwrap());
    let same_landing = Arc::new(AtomicBool::new(false));
    let cross_landing = Arc::new(AtomicBool::new(false));
    tokio::spawn(serve(start, landing.clone(), Arc::clone(&same_landing)));
    tokio::spawn(serve(other, landing, Arc::clone(&cross_landing)));

    let chrome = Chrome::launch(0).unwrap();
    let cdp = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut observer = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let mut adapter = CdpAdapter::attach(cdp)
        .await
        .unwrap()
        .with_dynamic_sink(true);
    let url = format!("{origin}{path}");
    adapter.goto(&url).await.unwrap();
    observer
        .eval("document.forms[0].member.value='edited'; notes.value='draft'".into())
        .await
        .unwrap();
    let result = adapter.measure_sink("member").await.unwrap();
    assert_eq!(
        result.sink_verified,
        path != "/cross",
        "sink verification for {path}"
    );
    assert!(!result.client_side, "{path}");
    assert_eq!(same_landing.load(Ordering::Relaxed), path == "/same");
    assert_eq!(cross_landing.load(Ordering::Relaxed), path == "/cross");
    if result.sink_verified {
        assert_eq!(result.form_action_origin, origin);
        assert_eq!(result.form_method, veil_grant::Method::Post);
    }
    assert_eq!(
        observer.eval("location.href".into()).await.unwrap(),
        url,
        "return URL for {path}"
    );
    if path == "/stay" {
        assert_eq!(
            observer
                .eval("[document.forms[0].member.value, notes.value]".into())
                .await
                .unwrap(),
            serde_json::json!(["edited", "draft"]),
            "preserved draft values"
        );
    }
}

#[tokio::test]
async fn landing_page_traffic_preserves_the_measured_post() {
    run_case("/same").await;
}

#[tokio::test]
async fn cross_origin_navigation_returns_to_the_starting_form() {
    run_case("/cross").await;
}

#[tokio::test]
async fn a_submit_that_stays_put_preserves_unsaved_edits() {
    run_case("/stay").await;
}

#[path = "browser/form_contract.rs"]
mod form_contract;

#[path = "browser/idp.rs"]
mod idp;

#[path = "browser/field_identity.rs"]
mod field_identity;

#[tokio::test]
async fn evaluation_errors_keep_the_page_exception_out_of_diagnostics() {
    let chrome = Chrome::launch(0).unwrap();
    let mut cdp = WsCdp::connect(&chrome.ws_url).await.unwrap();
    let marker = veil_vault::mint_handle("fixture");
    let script = format!(
        "throw new Error({})",
        serde_json::to_string(&marker).unwrap()
    );
    let err = cdp.eval(script).await.unwrap_err();
    for message in [err.to_string(), format!("{err:?}")] {
        assert!(
            !message.contains(&marker),
            "page exception appeared in diagnostics"
        );
    }
    let protocol_error = cdp
        .navigate(format!("invalid fixture URL {marker}"))
        .await
        .unwrap_err();
    for message in [protocol_error.to_string(), format!("{protocol_error:?}")] {
        assert!(message.contains("Page.navigate"));
        assert!(
            !message.contains(&marker),
            "protocol error repeated its private argument"
        );
    }
    assert_eq!(cdp.eval("2+2".into()).await.unwrap(), 4);
}

#[path = "support/cascade_seed.rs"]
mod cascade_seed;

#[path = "browser/delayed_echo.rs"]
mod delayed_echo;

#[path = "browser/egress.rs"]
mod egress;

#[path = "browser/post_submit.rs"]
mod post_submit;
