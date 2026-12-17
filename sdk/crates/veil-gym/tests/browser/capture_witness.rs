//! Raw captures are test witnesses only. Keep them in memory and out of reports and failure logs.
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use veil_adapter_cdp::{
    Cdp,
    ws::{Chrome, WsCdp},
};

// Each one-shot connection has one outstanding request. Chromium may emit events before its reply.
async fn capture(ws_url: &str, method: &str, params: Value) -> Value {
    let (mut socket, _) = connect_async(ws_url)
        .await
        .expect("connect capture witness");
    let command = json!({"id":1, "method":method, "params":params});
    socket
        .send(Message::Text(command.to_string()))
        .await
        .unwrap();
    while let Some(message) = socket.next().await {
        if let Message::Text(text) = message.unwrap() {
            let reply: Value = serde_json::from_str(&text).unwrap();
            if reply["id"] == 1 {
                assert!(
                    reply["result"].is_object(),
                    "capture command failed: {method}"
                );
                return reply["result"].clone();
            }
        }
    }
    panic!("capture witness disconnected during {method}");
}

pub async fn check_description(ws_url: &str, marker: &str, present: bool) {
    let tree = capture(ws_url, "Accessibility.getFullAXTree", json!({})).await;
    let button = tree["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["role"]["value"] == "button" && node["name"]["value"] == "Next")
        .expect("Next button missing from the accessibility tree");
    if present {
        assert!(
            button["description"]["value"] == marker,
            "missing synthetic description"
        );
    } else {
        assert!(
            !tree.to_string().contains(marker),
            "unexpected synthetic description"
        );
    }
}

pub async fn check_pixels(
    ws_url: &str,
    witness: &mut WsCdp,
    marker: &str,
    present: bool,
) -> String {
    let capture = capture(
        ws_url,
        "Page.captureScreenshot",
        json!({
            "format":"png", "clip":{"x":16,"y":80,"width":480,"height":28,"scale":1}
        }),
    )
    .await;
    let png = capture["data"].as_str().expect("empty screenshot");
    // Decode the compositor's screenshot and compare every RGBA byte with an independently
    // rendered reference. Comparing PNG strings alone could mistake metadata for a pixel change.
    let script = include_str!("../fixtures/check-capture-pixels.js");
    let expected = if present { marker } else { "" };
    let args = json!([png, expected]);
    let digest = witness
        .eval(format!("({script})(...{args})"))
        .await
        .unwrap();
    digest
        .as_str()
        .expect("composited pixels differed from the expected fixture")
        .to_owned()
}

/// A sample host owns this separate document and supplies only projected strings.
/// It records the attachments in memory at the point where a host would send them.
#[derive(PartialEq)]
pub struct Attachments {
    pub accessibility: Vec<(String, String)>,
    pub png: String,
}

pub async fn projected_attachments(requests: &[String]) -> Vec<Attachments> {
    let chrome = Chrome::launch(0).unwrap();
    let mut client = WsCdp::connect(&chrome.ws_url).await.unwrap();
    client
        .navigate("data:text/html,<pre></pre><button></button>".into())
        .await
        .unwrap();
    let mut attachments = Vec::new();
    for request in requests {
        let request: Value = serde_json::from_str(request).unwrap();
        let state = &request["state"];
        let args = json!([state["page"]["text"], state["elements"][0]["label"]]);
        client.eval(format!("((text, label) => {{ document.querySelector('pre').textContent = text; document.querySelector('button').textContent = label; return true; }})(...{args})")).await.unwrap();
        let tree = capture(&chrome.ws_url, "Accessibility.getFullAXTree", json!({})).await;
        // The host exports role/name pairs for text and controls, without Chromium's session IDs.
        let accessibility = tree["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|node| node["ignored"] == false)
            .filter_map(|node| {
                let role = node["role"]["value"].as_str()?;
                if !matches!(role, "StaticText" | "button") {
                    return None;
                }
                Some((role.to_owned(), node["name"]["value"].as_str()?.to_owned()))
            })
            .collect();
        let shot = capture(
            &chrome.ws_url,
            "Page.captureScreenshot",
            json!({
                "format":"png", "clip":{"x":0,"y":0,"width":480,"height":140,"scale":1}
            }),
        )
        .await;
        attachments.push(Attachments {
            accessibility,
            png: shot["data"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap()
                .to_owned(),
        });
    }
    attachments
}
