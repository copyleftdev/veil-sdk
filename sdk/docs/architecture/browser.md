---
search_title: "Browser adapter and sink measurement | VEIL architecture"
description: "Inspect how the CDP adapter observes a page and measures the effective form destination before the worker can fill a private value."
---

# Browser adapter

A fill crosses the browser boundary twice. First the worker asks where the value would go. Later it asks the adapter to write the released value. The adapter trait gives these operations different inputs and error paths.

## Observe a control

`CdpAdapter::attach` installs instrumentation for new documents. `observe` evaluates the observation script and deserializes its result into ordered JSON. The script assigns an element a numeric index and keeps a page-local association between that index and the DOM node. Reobserving a connected element can reuse its index. For password inputs, the observation reports whether the field contains a value.

Observation and lookup share one naming function for native fields. It reads ordered `aria-labelledby` references, then `aria-label`, then native labels. When a label contains another select, its selected option supplies the text. Lookup also accepts the field’s HTML name or placeholder. If two fields match, the adapter refuses the lookup.

## Measure the effective destination

`measure_sink(field)` looks up the named control and reads its owning form. The selected submit control can override the form’s method and action. The script resolves the effective URL against the document base and records page origin, field origin, method, action origin, and a structural page digest. A missing field yields `FieldNotFound`. A present field whose destination cannot be established can yield a measurement with `sink_verified = false`. These reach different branches in the worker. [Grant decisions](grant.md)

A saved Chromium approval stores a SHA-256 fingerprint of the form structure. For a native form, the fingerprint binds the submission route, method, target position, and ordered controls. A POST keeps the destination’s query. A GET replaces it with submitted controls, so a change to a hidden routing field invalidates the approval. An incidental page query or fragment can change under a stable native destination. For an intercepted submit, the handler can use the full page URL to choose a route, so a change to that URL requires fresh approval. The dynamic probe reports destination origin and method. Re-enroll approvals created with the previous Chromium digest format.

For a worker fill, `measure_fill(handle, field)` also verifies that the named field is the connected DOM node at the selected handle in the observed document. The worker uses this operation on both sides of an external provider read. A replacement field or a document change ends the attempt even if the form still has the approved structure. Custom adapters with replaceable targets should implement this method. The trait default calls their existing `measure_sink` implementation.

An optional dynamic measurement can supply additional evidence when the static measurement is inconclusive. It is off at attachment. A client-side result leaves the network sink unverified. Transport errors and malformed measurements propagate as adapter failures.

## Execute the chosen action

`execute` passes a serialized `Action` to the page. The action script resolves its numeric index in the observation cache. For a measured fill, the action script checks the document, field, and connected node again in the same JavaScript evaluation as the value assignment. A measured write uses its binding once. Retrying requires a fresh successful handle-aware measurement. A successful assignment dispatches input and change events. A missing cached node produces an unsuccessful action result. The worker has already received the released value at this point. Adapter implementers must preserve the association between the measured field and the indexed execution target. [Worker dispatch](worker.md#dispatch-a-fill)

## Observe the page after a fill

An input handler can copy a password into a visible row or another field before the worker’s next turn. The adapter masks the password input itself, but the copied text can still reach the worker in the raw observation. On each turn the worker applies the configured projection before calling the judge. In the gym’s fixture, the projection withholds the unfamiliar row text and reports only the presence of the preview value. The judge can still read the public rows and choose the next control. [Projection rules](projection.md) · [Chromium test and replay instructions](../testing-philosophy.md#delayed-browser-echoes)

A native form submission can replace the document entirely. Once the response renders, the next observation reads the new page, including any error banner. The post-submit gym compares the server’s receipt and the browser’s raw alert with the projected request for that new document. Subsequent clicks put the password into a computed accessibility description and canvas pixels independently. The gym reads both through a separate DevTools connection and checks the worker’s serialized requests across secret changes. [Follow a validation error through the worker](../testing-philosophy.md#a-validation-error-after-submission)

## Check the implementation

From `sdk/`, run `cargo test --locked -p veil-adapter-cdp --test adapter`. The mock transport covers missing fields, malformed or refused actions, and static and dynamic measurements. The [provider gym](../run-the-provider-gym.md) checks the resulting field through a second connection to Chrome.

## Read the source

<details id="adapter-boundary" class="source-file" data-symbols="trait Adapter|struct SinkMeasurement" markdown="1">
<summary>Adapter boundary · <code>lib.rs</code></summary>

[Open sdk/crates/veil-adapter/src/lib.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-adapter/src/lib.rs)

````rust
--8<-- "sdk/crates/veil-adapter/src/lib.rs"
````

</details>

<details id="chromium-implementation" class="source-file" data-symbols="fn attach|fn observe|fn measure_sink|fn execute" markdown="1">
<summary>Chromium implementation · <code>lib.rs</code></summary>

[Open sdk/crates/veil-adapter-cdp/src/lib.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-adapter-cdp/src/lib.rs)

````rust
--8<-- "sdk/crates/veil-adapter-cdp/src/lib.rs"
````

</details>

<details id="control-observation" class="source-file" data-symbols="const handle|const role|const elements" markdown="1">
<summary>Control observation · <code>observe.js</code></summary>

[Open sdk/crates/veil-adapter-cdp/src/js/observe.js on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-adapter-cdp/src/js/observe.js)

````javascript
--8<-- "sdk/crates/veil-adapter-cdp/src/js/observe.js"
````

</details>

<details id="destination-measurement" class="source-file" data-symbols="const el|const rawAction|const struct" markdown="1">
<summary>Destination measurement · <code>measure.js</code></summary>

[Open sdk/crates/veil-adapter-cdp/src/js/measure.js on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-adapter-cdp/src/js/measure.js)

````javascript
--8<-- "sdk/crates/veil-adapter-cdp/src/js/measure.js"
````

</details>

<details id="action-execution" class="source-file" data-symbols="const el|const setter" markdown="1">
<summary>Action execution · <code>act.js</code></summary>

[Open sdk/crates/veil-adapter-cdp/src/js/act.js on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-adapter-cdp/src/js/act.js)

````javascript
--8<-- "sdk/crates/veil-adapter-cdp/src/js/act.js"
````

</details>

<details id="devtools-transport" class="source-file" data-symbols="fn launch|fn connect" markdown="1">
<summary>DevTools transport · <code>ws.rs</code></summary>

[Open sdk/crates/veil-adapter-cdp/src/ws.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-adapter-cdp/src/ws.rs)

````rust
--8<-- "sdk/crates/veil-adapter-cdp/src/ws.rs"
````

</details>
