---
search_title: "Browser worker and judge decisions | VEIL architecture"
description: "Follow the worker loop from observation through a typed model decision, grant checks, and execution. Inspect the Rust implementation."
---

# Worker and judge

The worker holds the adapter, projection, vault, session subject, goal, field mapping, and step clock. A judge implements one asynchronous method. It receives a projected request and returns a typed decision or its own error.

## Build a step

Each iteration of `Worker::run` increments the clock, awaits a fresh observation, builds a request with the configured goal, projects it, and calls `Judge::decide`. `Goal::FillForm` uses the known vault handles declared in the field mappings. Public references and free-text goals supply caller-authored content to the projection. Observation and judge failures retain their distinct error categories.

## Interpret the decision

| Decision | Worker behavior |
| --- | --- |
| `Done` or `Blocked` | Return the corresponding outcome immediately. |
| `Wait`, `Click`, or `Scroll` | Construct the corresponding adapter action and await execution. |
| `Fill { handle, field }` | Resolve the field mapping and enter the grant-gated release path. |

If the loop completes its step budget without a terminal decision, the current implementation returns `Err(WorkerError::Budget)`. The clock belongs to the worker and continues across calls to `run`.

## Dispatch a fill

The decision carries two pieces of addressing information. `field` looks up a vault handle under the application’s `filling` mapping and selects the sink to measure. The worker passes the numeric `handle` and field name into both fill measurements. The final browser action uses that same handle. An unknown field mapping stops dispatch before measurement. The worker builds an `Observation` from the session, step, and live measurement. It supplies a second measurement callback to `Vault::release_for_fill`. Only a successful return is converted into plaintext for `Action::Fill`. [Browser execution](browser.md#execute-the-chosen-action) · [Vault release](vault.md)

## Check the implementation

From `sdk/`, run `cargo test --locked -p veil-worker --test end_to_end`. The suite follows an authorized fill and verifies refusal when a destination changes, a measurement cannot be verified, or a short lease expires.

## Read the source

<details id="judge-protocol-and-worker-loop" class="source-file" data-symbols="enum Decision|trait Judge|fn goal_text|fn observation|fn run(" markdown="1">
<summary>Judge protocol and worker loop · <code>lib.rs</code></summary>

[Open sdk/crates/veil-worker/src/lib.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-worker/src/lib.rs)

````rust
--8<-- "sdk/crates/veil-worker/src/lib.rs"
````

</details>
