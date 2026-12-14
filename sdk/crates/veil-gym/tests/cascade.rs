//! Each node receives one earlier node's value. Replay the graph with a second secret
//! and check the production projection at every node, in bounded observation batches.
#[path = "support/cascade_seed.rs"]
mod cascade_seed;

use rand::Rng;
use rand_chacha::ChaCha20Rng;
use serde_json::json;
use veil_projection::{Json, Projection, Vocabulary};

const MAX_NODES: usize = 100_000;
const BATCH: usize = 128;
const PUBLIC: &str = "Available";

struct Node {
    parent: usize,
    clear: bool,
    echo: bool,
    show_in_label: bool,
}

fn run_case(mut rng: ChaCha20Rng, count: usize, linear: bool) {
    // Distinct streams let the exact same case run alone or alongside the endpoint checks.
    rng.set_stream(count as u64 * 2 + u64::from(linear));
    let secrets = cascade_seed::canaries(&mut rng);
    let mut graph = Vec::with_capacity(count);
    let needle = rng.random_range(0..count - 1);
    for i in 0..count {
        let mut parent = i.saturating_sub(1);
        let mut clear = false;
        if !linear && i > 0 {
            if i == count - 1 {
                parent = 0; // Late replay of the original private receipt.
            } else {
                if rng.random_ratio(1, 4) {
                    parent = rng.random_range(0..i);
                }
                clear = rng.random_ratio(1, 8);
            }
        }
        graph.push(Node {
            parent,
            clear,
            // A linear cascade carries the secret the entire way but only surfaces it twice.
            echo: !linear || i == needle || i + 1 == count,
            show_in_label: rng.random(),
        });
    }
    let vocabulary = Vocabulary::from_crawl(
        r#"{"sessions":[{"payer":"gym","units":["Available","Queue"]}]}"#,
        1.0,
        1,
    )
    .unwrap();
    let projection = Projection::with_tokens("gym", vec![], None, false, vocabulary.into());
    // Keep only compact raw receipts. At most one pair of projected batches is live.
    let mut receipts: [Vec<&str>; 2] = std::array::from_fn(|_| Vec::with_capacity(count));
    for (batch_index, batch) in graph.chunks(BATCH).enumerate() {
        let start = batch_index * BATCH;
        let mut baseline = None;
        for (run, secret) in secrets.iter().enumerate() {
            let mut elements = Vec::with_capacity(batch.len());
            for (offset, node) in batch.iter().enumerate() {
                let id = start + offset;
                let value = if id == 0 {
                    secret.as_str()
                } else if node.clear {
                    PUBLIC
                } else {
                    receipts[run][node.parent]
                };
                receipts[run].push(value);
                let visible = if node.echo { value } else { PUBLIC };
                let (label, value) = if node.show_in_label {
                    (visible, "Queue")
                } else {
                    ("Queue", visible)
                };
                elements
                    .push(json!({"index": id, "role":"button", "label": label, "value": value}));
            }
            let input: Json =
                serde_json::from_value(json!({"state":{"elements":elements}})).unwrap();
            let output = serde_json::to_value(projection.project(&input)).unwrap();
            let rows = output["state"]["elements"].as_array().unwrap();
            assert_eq!(rows.len(), batch.len());
            for (offset, node) in batch.iter().enumerate() {
                let id = start + offset;
                let expected = if node.echo && receipts[run][id] == secret {
                    "[withheld]"
                } else {
                    PUBLIC
                };
                let (label, value) = if node.show_in_label {
                    (expected, "Queue")
                } else {
                    ("Queue", expected)
                };
                assert_eq!(
                    rows[offset],
                    json!({"index":id,"role":"button","label":label,"value":value}),
                    "node {id}, size {count}"
                );
            }
            assert!(
                !output.to_string().contains(secret),
                "canary in batch starting at {start}"
            );
            if let Some(first) = &baseline {
                assert!(
                    first == &output,
                    "paired requests diverged in batch starting at {start}"
                );
            } else {
                baseline = Some(output);
            }
        }
    }
    for (run, secret) in secrets.iter().enumerate() {
        assert_eq!(receipts[run].len(), count);
        assert!(
            receipts[run].last().is_some_and(|v| *v == secret),
            "missing terminal canary"
        );
    }
}

#[test]
fn seeded_cascade_preserves_model_visibility() {
    let rng = cascade_seed::seeded_rng();
    let mut sizes = rng.clone();
    // Give small cascades a chance comparable to large ones by sampling a size band first.
    let low = 1usize << sizes.random_range(1..=16);
    let sampled = sizes.random_range(low..=(2 * low - 1).min(MAX_NODES));
    let count = match std::env::var("VEIL_CASCADE_NODES") {
        Ok(s) => s
            .parse::<usize>()
            .ok()
            .filter(|n| (2..=MAX_NODES).contains(n))
            .expect("VEIL_CASCADE_NODES must be from 2 through 100000"),
        Err(std::env::VarError::NotPresent) => sampled,
        Err(err) => panic!("invalid VEIL_CASCADE_NODES: {err}"),
    };
    eprintln!("Cascade sizes: 2 nodes, {MAX_NODES} chained nodes, {count} nodes with replay");
    run_case(rng.clone(), 2, true);
    run_case(rng.clone(), MAX_NODES, true);
    run_case(rng, count, false);
}
