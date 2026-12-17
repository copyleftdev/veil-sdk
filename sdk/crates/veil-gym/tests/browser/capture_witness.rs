//! Raw captures are test witnesses only. Keep them in memory and out of reports and failure logs.
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use veil_adapter_cdp::{Cdp, ws::WsCdp};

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
