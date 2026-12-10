---
search_title: "Rust, C, and Python entry points | VEIL architecture"
description: "Choose the Rust facade for a browser worker or call the privacy core through the C ABI and Python wrapper. Inspect memory ownership at the boundary."
---

# SDK and host integrations

A Rust application can assemble a worker. A C or Python process can call the pure core over JSON.

## Rust facade

The `veil` crate re-exports the policy, projection, adapter, grant, vault, worker, and judge types. The application constructs the subject, projection and grant, maps a field with `Worker::filling`, and supplies its adapter and judge. The `provider-cli` and `cloudflare-workers` features forward to the vault crate. The facade example uses an in-memory portal and records both judge requests and executed actions. [Follow a local fill](../quickstart.md)

## C ABI and Python ownership

The ABI accepts UTF-8 C strings. `veil_project` parses the request and config, compiles the supplied policy and patterns, constructs a projection, and serializes the result. The grant, classification, and cohort entry points expose their respective pure decisions. Parsing or configuration failures become JSON error objects. The guard catches unwinding Rust panics. Callers must supply valid pointers and free each returned string once with `veil_string_free`.

The Python binding loads the native library, checks the ABI version, and declares the ctypes signatures. Its call wrapper decodes the returned JSON, frees the native allocation, and converts an error response to `VeilError`. Custody, the worker loop, and browser I/O remain the host’s responsibility when it uses this interface.

## Check the implementation

From `sdk/`, run `cargo run --locked -p veil --example 05_worker` and `cargo test --locked -p veil-ffi --test abi`. The ABI suite covers valid projections, malformed input, null arguments, and ownership of returned strings.

## Read the source

<details id="facade-exports" class="source-file" data-symbols="pub use veil_adapter|pub use veil_vault" markdown="1">
<summary>Facade exports · <code>lib.rs</code></summary>

[Open sdk/crates/veil/src/lib.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil/src/lib.rs)

````rust
--8<-- "sdk/crates/veil/src/lib.rs"
````

</details>

<details id="c-abi-implementation" class="source-file" data-symbols="fn veil_string_free|fn guard|fn veil_project|fn veil_kanon_classes" markdown="1">
<summary>C ABI implementation · <code>lib.rs</code></summary>

[Open sdk/crates/veil-ffi/src/lib.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-ffi/src/lib.rs)

````rust
--8<-- "sdk/crates/veil-ffi/src/lib.rs"
````

</details>

<details id="python-binding" class="source-file" data-symbols="def _call|def project|def authorize" markdown="1">
<summary>Python binding · <code>__init__.py</code></summary>

[Open sdk/bindings/python/veil/__init__.py on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/bindings/python/veil/__init__.py)

````python
--8<-- "sdk/bindings/python/veil/__init__.py"
````

</details>
