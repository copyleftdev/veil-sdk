//! A real CDP transport over the DevTools WebSocket, and a Chrome launcher. Behind the off-by-
//! default `live` feature: the gated adapter logic needs only the [`crate::Cdp`] trait, so the
//! default build (and the gate) pulls in no browser and no async socket. Exercised by the ignored
//! `tests/live.rs`.
#![cfg(feature = "live")]

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

use crate::Cdp;

#[derive(Debug, thiserror::Error)]
pub enum WsError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("websocket: {0}")]
    Ws(#[from] tokio_tungstenite::tungstenite::Error),
    #[error("cdp: {0}")]
    Cdp(String),
    #[error("could not find a Chromium binary; set VEIL_CHROME")]
    NoChrome,
}

/// A launched headless Chrome, shut down on drop.
#[derive(Debug)]
pub struct Chrome {
    child: Child,
    profile: tempfile::TempDir,
    pub ws_url: String,
}

impl Drop for Chrome {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn chrome_binary() -> Option<String> {
    if let Ok(p) = std::env::var("VEIL_CHROME") {
        return Some(p);
    }
    let home = std::env::var("HOME").ok()?;
    let root = std::path::Path::new(&home).join(".cache/ms-playwright");
    let mut candidates: Vec<_> = std::fs::read_dir(&root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("chromium"))
        })
        .collect();
    candidates.sort();
    candidates.into_iter().rev().find_map(|dir| {
        for rel in [
            "chrome-linux64/chrome",
            "chrome-linux/chrome",
            "chrome-headless-shell-linux64/chrome-headless-shell",
        ] {
            let p = dir.join(rel);
            if p.exists() {
                return Some(p.to_string_lossy().into_owned());
            }
        }
        None
    })
}

impl Chrome {
    /// Launch headless Chrome and resolve a page target's ws URL.
    /// Pass zero to discover a browser-assigned port from the private profile.
    ///
    /// # Errors
    /// No binary found, launch failure, or the endpoint not coming up in time.
    pub fn launch(port: u16) -> Result<Self, WsError> {
        let bin = chrome_binary().ok_or(WsError::NoChrome)?;
        let profile = tempfile::Builder::new().prefix("veil-chrome-").tempdir()?;
        if port != 0 {
            // Fail early if a caller explicitly requested an occupied debugging endpoint.
            std::net::TcpListener::bind(("127.0.0.1", port))?;
        }
        let child = Command::new(bin)
            .args([
                "--headless=new",
                "--no-sandbox",
                &format!("--remote-debugging-port={port}"),
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-gpu",
                &format!("--user-data-dir={}", profile.path().display()),
                "about:blank",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // Own the process and profile before discovery so every error path tears them down.
        let mut chrome = Self {
            child,
            profile,
            ws_url: String::new(),
        };
        let port_file = chrome.profile.path().join("DevToolsActivePort");
        for _ in 0..100 {
            if chrome.child.try_wait()?.is_some() {
                return Err(WsError::Cdp(
                    "Chrome exited before the debugging endpoint was ready".into(),
                ));
            }
            let active_port = if port == 0 {
                std::fs::read_to_string(&port_file)
                    .ok()
                    .and_then(|s| s.lines().next()?.parse::<u16>().ok())
            } else {
                Some(port)
            };
            if let Some(active_port) = active_port
                && let Ok(body) = minreq_get(&format!("http://127.0.0.1:{active_port}/json/list"))
            {
                if let Ok(targets) = serde_json::from_str::<Vec<Value>>(&body) {
                    if let Some(url) = targets.iter().find_map(|t| {
                        (t.get("type").and_then(Value::as_str) == Some("page"))
                            .then(|| t.get("webSocketDebuggerUrl").and_then(Value::as_str))
                            .flatten()
                    }) {
                        chrome.ws_url = url.to_owned();
                        return Ok(chrome);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(WsError::Cdp(
            "Chrome DevTools endpoint did not come up".into(),
        ))
    }
}

/// A blocking GET with no dependency, for reading `/json/list` during launch.
fn minreq_get(url: &str) -> Result<String, WsError> {
    use std::io::{BufRead, BufReader, Read, Write};
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| WsError::Cdp("bad url".into()))?;
    let (host, path) = rest
        .split_once('/')
        .map(|(h, p)| (h, format!("/{p}")))
        .unwrap_or((rest, "/".into()));
    let mut stream = std::net::TcpStream::connect(host)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    )?;
    let mut reader = BufReader::new(stream);
    let mut length = None;
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<u64>().ok();
        }
    }
    let length = length.ok_or_else(|| WsError::Cdp("missing discovery response length".into()))?;
    let mut body = String::new();
    reader.take(length).read_to_string(&mut body)?;
    Ok(body)
}

/// A CDP session over one page target's WebSocket.
pub struct WsCdp {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    origin: String,
}

impl core::fmt::Debug for WsCdp {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WsCdp")
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

impl WsCdp {
    /// Connect to a page target and enable the Page domain.
    ///
    /// # Errors
    /// Connection or protocol failure.
    pub async fn connect(ws_url: &str) -> Result<Self, WsError> {
        let (socket, _) = connect_async(ws_url).await?;
        let mut cdp = Self {
            socket,
            next_id: 1,
            origin: "null".into(),
        };
        cdp.send("Page.enable", json!({})).await?;
        cdp.send("Runtime.enable", json!({})).await?;
        Ok(cdp)
    }

    async fn send(&mut self, method: &str, params: Value) -> Result<Value, WsError> {
        let id = self.next_id;
        self.next_id += 1;
        self.socket
            .send(Message::Text(
                json!({"id": id, "method": method, "params": params})
                    .to_string()
                    .into(),
            ))
            .await?;
        loop {
            let msg = self
                .socket
                .next()
                .await
                .ok_or_else(|| WsError::Cdp("socket closed".into()))??;
            let Message::Text(text) = msg else { continue };
            let v: Value = serde_json::from_str(&text).map_err(|e| WsError::Cdp(e.to_string()))?;
            if v.get("id").and_then(Value::as_u64) == Some(id) {
                if let Some(err) = v.get("error") {
                    let code = err.get("code").and_then(Value::as_i64);
                    return Err(WsError::Cdp(match code {
                        Some(code) => format!("{method} failed (code {code})"),
                        None => format!("{method} failed"),
                    }));
                }
                return Ok(v.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }
}

impl Cdp for WsCdp {
    type Error = WsError;

    async fn eval(&mut self, expression: String) -> Result<Value, WsError> {
        let result = self
            .send(
                "Runtime.evaluate",
                json!({"expression": expression, "returnByValue": true, "awaitPromise": true}),
            )
            .await?;
        if result.get("exceptionDetails").is_some() {
            return Err(WsError::Cdp("Runtime.evaluate raised an exception".into()));
        }
        Ok(result
            .get("result")
            .and_then(|r| r.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    async fn on_new_document(&mut self, script: String) -> Result<(), WsError> {
        self.send(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": script}),
        )
        .await?;
        Ok(())
    }

    async fn navigate(&mut self, url: String) -> Result<(), WsError> {
        self.send("Page.navigate", json!({"url": url})).await?;
        // settle: poll readyState rather than wiring the loadEventFired event
        for _ in 0..100 {
            let ready = self
                .eval("document.readyState".into())
                .await
                .unwrap_or(Value::Null);
            if ready.as_str() == Some("complete") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.origin = self
            .eval("location.origin".into())
            .await?
            .as_str()
            .unwrap_or("null")
            .to_owned();
        Ok(())
    }

    fn origin(&self) -> String {
        self.origin.clone()
    }
}
