---
search_title: "Vault custody and single-use grants | VEIL architecture"
description: "Trace handle registration, grant validation, provider reads, and the moment a single-use secret release is consumed in the Rust vault."
---

# Vault custody

Each entry binds a random kind-prefixed handle to three things: a locally held secret or external source, a grant, and a spent bit. The application supplies the subject, sink, page digest, and lease at registration. The handle allows the worker to find the entry.

## Register and resolve

`register` wraps an owned string in `Secret`. `register_source` stores the source for a later asynchronous read. Both call `insert` to mint a handle and initialize the entry. The synchronous `release` method handles local entries. It reports `ExternalSource` if the entry requires an asynchronous read.

## When a grant is spent

1. `authorized` looks up the entry, checks its spent bit, and asks the grant to authorize the first observation.
2. For a local entry, `release_for_fill` copies the held value into a new `Secret`. For an external entry, it awaits `SecretSource::read`, awaits the caller’s fresh measurement, and passes that observation through the grant again.
3. After these operations succeed, the vault records the consumption decision and returns the secret. Provider, measurement, and authorization failures before this point leave a single-use grant available.
4. The worker calls `Secret::into_plaintext` and dispatches the action. The wrapper zeroizes its owned string on drop. After ownership moves into an action, the action holds an ordinary string. An adapter failure at this stage leaves a single-use grant spent.

## Check the implementation

From `sdk/`, run `cargo test --locked -p veil-vault --test vault external_release_authorizes_on_both_sides_of_the_read`. The test counts provider reads, changes the second observation, permits a subsequent authorized attempt, and checks that replay stops before another read. [Grant refusal order](grant.md) · [Provider implementations](providers.md)

## Read the source

<details id="entry-storage-and-release" class="source-file" data-symbols="trait SecretSource|fn mint_handle|fn register_source|fn authorized|fn release_for_fill" markdown="1">
<summary>Entry storage and release · <code>lib.rs</code></summary>

[Open sdk/crates/veil-vault/src/lib.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-vault/src/lib.rs)

````rust
--8<-- "sdk/crates/veil-vault/src/lib.rs"
````

</details>
