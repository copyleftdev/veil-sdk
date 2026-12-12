---
search_title: "Grant authorization checks | VEIL architecture"
description: "Inspect the grant kernel’s ordered checks and see how a browser worker and an MCP tool supply the destination, context, and lease state."
---

# Grant decisions

`Grant::authorize` is a synchronous comparison between an approved grant and one live observation. The function returns the first refusal in the order below. It performs no I/O and holds no mutable consumption state.

The Rust types use browser terms for destination and context. The [protocol gym](../run-the-protocol-gym.md#follow-one-invoice-lookup) maps the HTTP origin, method, account field, and path into those slots. In both integrations the host supplies the observation and enforces the decision.

| Order | Required condition | First refusal on failure |
| --- | --- | --- |
| 1 | The observed handle equals the grant handle | `UnknownHandle` |
| 2 | The session subject has the approved `tenant` and `member` identifiers | `WrongSubject` |
| 3 | The chosen field matches the approved field | `WrongField` |
| 4 | Both page origin and field origin match the approved origin | `WrongOrigin` |
| 5 | The form method matches | `WrongMethod` |
| 6 | The adapter verified the sink | `UnverifiableSink` |
| 7 | The effective form action origin matches | `RetargetedAction` |
| 8 | The measured page digest matches | `StalePage` |
| 9 | The current step is strictly earlier than the lease deadline | `LeaseExpired` |
| 10 | The observation marks the lease as unconsumed | `LeaseConsumed` |

## Who spends the lease

On success the kernel returns `Resolved { sink, consume }`. The consume flag equals the lease’s single-use flag. The vault owns the mutable spent bit and checks it before calling the kernel, so a worker replay can surface as `Denied::AlreadySpent`. The [MCP gateway](../mcp-gateway.md) checks and consumes its lease in a SQLite transaction shared by gateway processes. If several conditions fail, the first reported refusal describes this evaluation. [Vault state transitions](vault.md#when-a-grant-is-spent)

## Check the implementation

From `sdk/`, run `cargo test --locked -p veil-grant --test attacks` for the decision kernel and `cargo test --locked -p veil-vault --test vault` for the stateful wrapper.

## Read the source

<details id="authorization-kernel" class="source-file" data-symbols="struct Observation|enum Refusal|fn authorize" markdown="1">
<summary>Authorization kernel · <code>lib.rs</code></summary>

[Open sdk/crates/veil-grant/src/lib.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-grant/src/lib.rs)

````rust
--8<-- "sdk/crates/veil-grant/src/lib.rs"
````

</details>
