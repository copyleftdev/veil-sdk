---
search_title: "How model request filtering works | VEIL architecture"
description: "Follow the Rust projection code as it selects browser data, recognizes private values, shapes text, and builds the request a judge receives."
---

# Projection

`Projection::project` accepts the worker’s ordered JSON request and returns the JSON a judge may receive. Order matters when a model is choosing between offered options. The projection’s `Json::Object` stores key/value pairs in sequence.

Use `Projection::with_tokens` to pair your application’s private values with their vault handles. The earlier member and claim examples in the source come from the benefits-portal experiments. The token list accepts pairs for any field in your workflow. [Define sensitive fields and formats](../sensitivity-policy.md)

## Select before scanning

For a browser observation, `schema::request` reconstructs the supported request shape. It selects fields from elements, page state, recent actions, instructions, and criteria. Roles and operations come from explicit lists. Incorrectly typed fields drop out. A target option must have a numeric key and later resolve to an observed element. Arbitrary adapter metadata stays outside the selected request.

An integration can offer `SELECT` and a `select_target` question. Each target must refer to an element in the observation, and its `current_value` follows that element’s privacy rules. The projection accepts booleans for `checked`, `selected`, and `focused`. Only `checked` also accepts `"mixed"`. Inside `form_state`, the allowed keys are `required`, `valid`, and `value_missing`, each a boolean. The integration supplying the operation is responsible for executing it.

## Discover before shaping

`credentials::sanitize` collects candidate strings from the selected request. Context can come from a password field, a recognized credential assignment, an application-defined sensitive label, or a configured pattern. A labelled target criterion can contribute its current value. Discovery precedes digit shaping so the original bytes still match literal echoes in other fields. Replacement uses leftmost-longest matching. A registered value can map to its supplied handle. Otherwise the replacement is `[withheld]`. [Sensitivity policy](policy.md)

A radio button or checkbox can have a credential-like label and the HTML default value `on`. That combination alone does not register `on` as a secret throughout the request. A private value on that same control, a password input, or a credential detected independently still goes through the usual discovery rules.

## Render the model view

`value_of` treats password, editable, and displayed fields separately. For ordinary page text, `unit_str` tokenizes known values, shapes digit runs, and queries the origin’s vocabulary. Admission depends on both the minimum number of sessions and the observed share for that unit. Page-text addressing optionally lets the previous line supply a label. Instructions have a different admission rule, so an unrecognized identifier in caller-approved prose can remain visible.

## Project a message across fields

A top-level `message` selects the email path. The projector collects protected values from every selected field before rendering the first one. A credential discovered in the body can therefore be withheld from the subject. It merges overlapping matches, then applies the caller’s vocabulary and exclusions to the remaining words. The host can request rule counts alongside the model view. [Configure email projection](../sensitivity-policy.md#project-a-plaintext-email)

## Check the implementation

From `sdk/`, run `cargo test --locked -p veil-projection --test parity` for recorded request parity and `cargo test --locked -p veil-gym --test credential_discovery` for redaction, public controls, and application-defined patterns. Run `cargo test --locked -p veil-projection --test message` for the email schema, cross-field echoes, overlapping matches and input limits. [Configure a projection](../sensitivity-policy.md)

## Read the source

<details id="protocol-field-selection" class="source-file" data-symbols="fn element|fn instructions|fn question|fn request" markdown="1">
<summary>Protocol field selection · <code>schema.rs</code></summary>

[Open sdk/crates/veil-projection/src/schema.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-projection/src/schema.rs)

````rust
--8<-- "sdk/crates/veil-projection/src/schema.rs"
````

</details>

<details id="sensitive-value-discovery" class="source-file" data-symbols="fn discover_text|fn discover_fields|fn sanitize|fn redact" markdown="1">
<summary>Sensitive value discovery · <code>credentials.rs</code></summary>

[Open sdk/crates/veil-projection/src/credentials.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-projection/src/credentials.rs)

````rust
--8<-- "sdk/crates/veil-projection/src/credentials.rs"
````

</details>

<details id="projection-pipeline" class="source-file" data-symbols="fn project(&amp;self|fn value_of|fn unit_str|fn page_line|fn criterion" markdown="1">
<summary>Projection pipeline · <code>projection.rs</code></summary>

[Open sdk/crates/veil-projection/src/projection.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-projection/src/projection.rs)

````rust
--8<-- "sdk/crates/veil-projection/src/projection.rs"
````

</details>

<details id="ordered-json-representation" class="source-file" data-symbols="enum Json|fn update" markdown="1">
<summary>Ordered JSON representation · <code>ordered.rs</code></summary>

[Open sdk/crates/veil-projection/src/ordered.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-projection/src/ordered.rs)

````rust
--8<-- "sdk/crates/veil-projection/src/ordered.rs"
````

</details>

<details id="message-projection" class="source-file" data-symbols="struct MessageVocabulary|fn project(|fn render(|fn prose(" markdown="1">
<summary>Plaintext email projection · <code>message.rs</code></summary>

[Open sdk/crates/veil-projection/src/message.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-projection/src/message.rs)

````rust
--8<-- "sdk/crates/veil-projection/src/message.rs"
````

</details>
