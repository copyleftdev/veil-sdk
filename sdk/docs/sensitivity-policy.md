---
search_title: "Define sensitive fields and redaction patterns | VEIL SDK"
description: "Declare private field labels and value patterns for your workflow. Test how VEIL handles a research alias, a lot number, and their echoes in a model request."
---

# Define what your application treats as sensitive

A research portal might keep a participant alias private. A logistics system might protect shipment references wherever they appear in text. VEIL lets each application supply its own field labels and value patterns when it constructs a projection. Choose the policy from trusted application configuration for the workflow or tenant.

Start with a task your agent performs. Decide what the model needs to recognize on the page, which values the application must hold, and where those values may appear again.

| Example workflow | Application decision |
| --- | --- |
| Customer support | The judge may see the label **Case reference**. Register the private reference and authorize a fill into the case lookup form. |
| Logistics | A lot number may appear in dispatch notes as well as a field. Match the integration’s lot-number format and test a similar public product code that should stay visible. |
| Research | Mark **Research alias** as sensitive. Check whether a copy of the input also appears in the projected task instructions. |
| Healthcare | Use the portal’s own identifier labels and formats. The [healthcare case study](medical-phi.md) walks through a synthetic medical record number and the limits of the dental fixtures. |

## Choose how to recognize a value

| What the application knows | Rule to use | Example |
| --- | --- | --- |
| A field label identifies a sensitive value | Declare the label `sensitive` in the field policy. Exact names and existing prefix or suffix globs are supported. Matching is case-sensitive. | `"Research alias" sensitive` |
| A distinctive format identifies a value even in prose | Supply a Rust regular expression. The entire nonempty match is the value to protect. | `\bLOT-[0-9]{3}\b` |
| The raw value is already known at registration | Supply the raw value and vault handle as a token pair when constructing the projection. | A case reference already held by the application |

For an editable textbox, ordinary filled text projects to `[filled]`. To display a value as a handle, the projection checks its registered handles. A handle-shaped identifier from the page receives the usual field treatment.

Discovery runs on the fields selected for the judge protocol. For a field marked `sensitive`, it reads the element’s string value and the current value of any target criterion for that element index. With page-text addressing enabled, a matching label on one line also identifies the next line as a value. Literal occurrences discovered this way are protected throughout the same request, including in caller-authored instructions. A registered value can retain its handle in an echo. Built-in credential checks also run.

## Configure the Rust worker

This function builds a projection for a synthetic workflow. Give the resulting projection to `Worker::new`. Compile patterns at setup so a malformed expression returns an error before a judge receives any request.

```rust
use std::{error::Error, sync::Arc};
use veil::{Policy, Projection, Vocabulary};

fn workflow_projection(vocabulary: Arc<Vocabulary>) -> Result<Projection, Box<dyn Error>> {
    let policy = Policy::parse(r#"
        default withhold
        "Research alias" sensitive
        internal_*       sensitive
    "#)?;
    let projection = Projection::with_tokens(
        "demo-portal", vec![], Some(policy), true, vocabulary,
    )
    .with_sensitive_patterns([r"\bLOT-[0-9]{3}\b"])?;
    Ok(projection)
}
```

The existing policy types still support field-specific display choices such as shaping a measure or substituting a handle for a known identifier. Use `sensitive` when a private field can also be repeated elsewhere in the request.

## Verify a custom rule with the Python binding

The Python binding and the C ABI accept the same `policy` text and optional `sensitive_patterns` list in the projection configuration. The JSON key `payer` names the portal whose vocabulary to use. Supply the same portal key used in the vocabulary crawl, such as `demo-portal`.

```python
import veil

config = {
    "payer": "demo-portal",
    "policy": '"Research alias" sensitive',
    "sensitive_patterns": [r"\bLOT-[0-9]{3}\b"],
}
request = {
    "state": {"elements": [{"label": "Research alias", "value": "Marigold"}]},
    "questions": {"operation": {"instructions": {
        "goal": "Find Marigold and LOT-947 in the public catalog"
    }}},
}
result = veil.project(request, config)
assert result["questions"]["operation"]["instructions"]["goal"] == (
    "Find [withheld] and [withheld] in the public catalog"
)
```

Test each rule with a private example, an echo in an instruction, and a similar public value that should survive. An unlabelled value with no matching format or registered token can remain visible in admitted text. If a later request contains only the echo, that request needs its own identifying context or a registered token. These rules govern the judge’s view. The vault grant separately controls release to a destination. [How a release works](release-model.md)

## Project a plaintext email

A payment classifier needs words such as *wire* and *balance*. It can make its decision without seeing the account number. Pass decoded plaintext in a top-level `message` object. The projector reads the string fields `subject` and `body`. Set `message_vocabulary.include_sender_name` to `true` to project the optional `sender_name` field with the same rules. Headers, address fields, attachments and other request properties are omitted.

```python
import veil

config = {
    "message_vocabulary": {
        "words": ["wire", "the", "balance", "account", "number", "today", "rose", "baker"],
        "exclusions": ["Rose Baker"],
    },
    "policy": '"Account number" sensitive',
    "include_report": True,
}
result = veil.project({"message": {
    "subject": "Wire the balance today",
    "body": "Rose Baker. Account number: 7620315498.",
}}, config)

assert result["request"]["message"]["body"] == "[withheld]. Account number: [withheld]."
assert result["report"] == {"exclusion": 2, "label": 1}
```

Load `words` from a trusted general word list, one word per entry. A name such as *Rose Baker* consists entirely of dictionary words. Supply personnel and place names in `exclusions`; each constituent word is excluded everywhere, case-insensitively. The dictionary alone cannot recognize a private name it admits. An empty effective vocabulary withholds each nonempty field in full.

Projection keeps admitted words in order, shapes runs of digits to `#`, and collapses consecutive withheld tokens separated by whitespace. Sensitive, identifier and quasi-identifier labels are matched case-insensitively inside prose. A label at line end also covers the value on the following line. Values end at a comma, semicolon, sentence boundary or line ending. The projector looks for plain email addresses, credential assignments, configured `sensitive_patterns`, and registered `tokens` across the selected fields before admitting any words. A literal echo in the subject receives the same protection as the original in the body. Registered handles are caller-supplied public strings.

By default `veil.project` and C's `veil_project` return just the projected request. With `include_report`, send only `result["request"]` to the judge. The host can log `result["report"]` or use it to block a send. Counts describe the selected substitutions before adjacent placeholders collapse. A registered handle takes priority for an identical discovered value. Overlapping protected spans are withheld as one span and counted under the first match. Use the total if any substitution should block a send. Missing counts are zero. A `limit` count records a field withheld in full. The input limit is 128 KiB of selected text per message, with at most 131,072 overlapping protected spans per field. An empty report means no counted rule fired. It provides no assurance about an unconfigured name or private meaning conveyed by ordinary words.

The [email projection regression](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/bindings/python/tests/test_email_projection.py) runs synthetic payment requests and routine mail through the binding. It checks planted values, expected verdicts, and an absolute probability tolerance of 0.05 against the same offline classifier on the original text. Repeat the comparison on held-out mail with your own classifier before setting a deployment threshold.
