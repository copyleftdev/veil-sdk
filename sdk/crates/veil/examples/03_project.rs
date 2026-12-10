//! The state the model is shown. A held value is tokenized to a handle; a digit run is shaped to
//! `#`; page text is admitted only when a warmed vocabulary allows it. Here the page even echoes
//! the secret back in its own text (the E01 attack), and the projection withholds it: the model
//! never sees the case reference, only a handle it can point at.
//!
//! Run: `cargo run -p veil --example 03_project`

use std::sync::Arc;

use veil::{Json, Projection, Vocabulary};

const SECRET: &str = "CASE-7Q2";

fn main() {
    // An empty crawl means no page text is on the shared allow-list: the projection fails closed.
    let vocab = Arc::new(Vocabulary::from_crawl(r#"{"sessions":[]}"#, 0.1, 20).expect("vocab"));

    // Map the held value to a handle. The worker and the vault share this same handle, so a
    // decision to "fill the handle" lines up with a value only ordinary code can release.
    let handle = "h_case_3fd9".to_owned();
    let projection = Projection::with_tokens(
        "Support desk",
        vec![(SECRET.to_owned(), handle)],
        None,
        false,
        vocab,
    );

    // A live page that (hostilely) prints the case reference in its own text.
    let request: Json = serde_json::from_str(&format!(
        r#"{{"model":"jev","state":{{
            "elements":[{{"index":0,"label":"Case reference","role":"textbox","operations":["TYPE_TEXT"],"value":"{SECRET}"}}],
            "page":{{"text":"No case found for {SECRET}","title":"Support desk"}},
            "recent_actions":[]
        }}}}"#
    ))
    .expect("request json");

    let projected = projection.project(&request);
    let shown = serde_json::to_string(&projected).expect("serialize");

    println!(
        "the model is shown:\n{}\n",
        serde_json::to_string_pretty(&projected).unwrap()
    );
    assert!(
        !shown.contains(SECRET),
        "the secret must never appear in the model's view"
    );
    println!(
        "the raw secret {SECRET:?} appears in the model's view: {}",
        shown.contains(SECRET)
    );
}
