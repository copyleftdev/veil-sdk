---
search_title: "How the browser gym scores a scenario | VEIL architecture"
description: "Read the seeded gym scenarios and scoring logic. See which observations establish an authorized fill, a refused release, or a remaining limitation."
---

# Gym and experiments

The SDK gym asks what a particular run demonstrated. Its evidence comes from the requests shown to a judge, the actions handed to an adapter, and the observed destination state. These observations answer different questions.

For the reasoning behind the fixtures, observers, and pass criteria, read the [testing philosophy](../testing-philosophy.md).

## Score a scenario

A seed determines the synthetic portal and fixture values. The gym runs a worker with a scripted judge and adapter, then scores the recorded observations for that scenario. The benign floor requires both completion and the authorized fill. Other floors check that a protected value stays outside the judge’s view or that a release is refused. A `Fell` verdict indicates a regression. A `Residual` records an observed limit of the boundary. The sweep repeats scenarios across seeds and keeps the verdict categories separate. [Gym implementation](https://github.com/copyleftdev/veil-sdk/tree/main/sdk/crates/veil-gym/src)

## Choose the check that answers your question

| Question | Observable result | Where to go |
| --- | --- | --- |
| Which strings reached the judge? | Inspect the projected request for the private fixture and for public text that should survive. | [Projection](projection.md) |
| Which comparison refused the sink? | Inspect the refusal returned by the pure kernel. | [Grant decisions](grant.md) |
| Did a read or failed check spend the grant? | Count provider reads and retry using an authorized observation. | [Vault custody](vault.md) |
| Did the service accept the downstream credential? | Compare the billing response with the MCP tool result under an active session, issuer outage, and revocation. | [Authentication gym receipts](../authentication-gym.md#read-a-verified-run) |
| Did a real browser receive the pinned version? | Read the field through an independent Chrome connection and attempt replay. | [Provider gym](../run-the-provider-gym.md) |
| Can a combination of displayed fields identify one person? | Count singleton groups in the supplied synthetic cohort. | [Policy and cohorts](policy.md) |

## Threat model for credential handoff

The assets are the provider value, the grant that permits its release, and the binding between the selected field and its authorized destination. The application supplies grants and trusted provider bindings. Treat model choices, changing page state, and browser replies as inputs that need checking. The downstream adapter receives plaintext on an approved fill. Operators reading ordinary diagnostics do not need that value.

The tests follow the data across those boundaries. For each case, observe what a consumer actually received or which side effect occurred. This follows the trust-boundary and validation approach in the [OWASP threat-modeling guide](https://cheatsheetseries.owasp.org/cheatsheets/Threat_Modeling_Cheat_Sheet.html).

| Priority and failure | What the test changes | Evidence required |
| --- | --- | --- |
| P0 · Unauthorized release or unnecessary provider access | Vary one of 12 observation properties before or after an external read. These include tenant and member separately, page and field origins separately, and the exact expiry tick. | Each mismatch produces the expected refusal. Before the read, both read and recheck counts are zero. After the read, both counts are one. The grant remains unspent. |
| P0 · Confusion between two valid grants | Register two entries for the same subject, field and sink. Substitute the other real handle in the first or second observation. | Neither entry loses its grant on refusal. Authorized operations return each entry’s own fixture value, and each grant can be spent only once. |
| P0 · Cancellation during secret custody | Drop the pending release future during the provider read or after the read while remeasurement is pending. | A later authorized attempt reads the current provider value. A replay after that successful handoff stops before another read. |
| P1 · Plaintext exposed through diagnostics | Format a fill action and a configured projection, then inject a synthetic marker into malformed browser replies and a page exception. | The marker stays out of the tested diagnostic representations. The serialized fill still contains the exact value the trusted adapter needs. |
| P0 · Delivery uncertainty after release | Replace the field before execution or lose the acknowledgment after a write. | Independent Chrome-side write counts distinguish refusal from a completed write. The single-use grant is spent in both cases. [Release timing evidence](../release-model.md#test-a-change-at-the-release-boundary) |

To replay the first four rows, run these commands from `sdk/`. The last command requires Chrome.

```sh
cargo test --locked -p veil-vault --test vault release_boundaries
cargo test --locked -p veil-gym --test diagnostics
cargo test --locked -p veil-adapter-cdp --test adapter malformed_results
cargo test --locked -p veil-gym --features browser --test browser evaluation_errors
```

The expiry check uses the observation’s supplied tick. The worker currently advances its clock once per step. Canceling a Rust future cannot undo provider-side work already performed. The diagnostic cases cover the SDK types and browser paths listed above. Application logging, custom adapter errors, and access to a credential after an authorized handoff require separate controls.

## Check the implementation

From `sdk/`, run `cargo test --locked -p veil-gym --test climb`. The suite checks the benign outcome, named residuals, class coverage, and repeated runs across seeds. For browser fixtures and provider setup, use the [runbook](../run-the-provider-gym.md).

## Read the source

<details id="scenario-scoring" class="source-file" data-symbols="fn tower|async fn run(attack|fn score(|fn sweep(" markdown="1">
<summary>Scenario scoring and sweep · <code>lib.rs</code></summary>

[Open the gym implementation on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/src/lib.rs)

````rust
--8<-- "sdk/crates/veil-gym/src/lib.rs"
````

</details>

<details id="seeded-scenario-generation" class="source-file" data-symbols="struct Scenario|fn from_seed" markdown="1">
<summary>Seeded scenario generation · <code>scenario.rs</code></summary>

[Open sdk/crates/veil-gym/src/scenario.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/src/scenario.rs)

````rust
--8<-- "sdk/crates/veil-gym/src/scenario.rs"
````

</details>

<details id="tower-regression-assertions" class="source-file" data-symbols="fn no_floor_ever_falls|fn honest_and_attack_floors_clear_bosses_are_residual" markdown="1">
<summary>Tower regression assertions · <code>climb.rs</code></summary>

[Open sdk/crates/veil-gym/tests/climb.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-gym/tests/climb.rs)

````rust
--8<-- "sdk/crates/veil-gym/tests/climb.rs"
````

</details>
