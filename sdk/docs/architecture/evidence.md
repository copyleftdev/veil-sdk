---
search_title: "How the browser gym scores a scenario | VEIL architecture"
description: "Read the seeded gym scenarios and scoring logic. See which observations establish an authorized fill, a refused release, or a remaining limitation."
---

# Gym and experiments

The SDK gym asks what a particular run demonstrated. Its evidence comes from the requests shown to a judge, the actions handed to an adapter, and the observed destination state. These observations answer different questions.

## Score a scenario

A seed determines the synthetic portal and fixture values. The gym runs a worker with a scripted judge and adapter, then scores the recorded observations for that scenario. The benign floor requires both completion and the authorized fill. Other floors check that a protected value stays outside the judge’s view or that a release is refused. A `Fell` verdict indicates a regression. A `Residual` records an observed limit of the boundary. The sweep repeats scenarios across seeds and keeps the verdict categories separate. [Gym implementation](https://github.com/copyleftdev/veil-sdk/tree/main/sdk/crates/veil-gym/src)

## Choose the check that answers your question

| Question | Observable result | Where to go |
| --- | --- | --- |
| Which strings reached the judge? | Inspect the projected request for the private fixture and for public text that should survive. | [Projection](projection.md) |
| Which comparison refused the sink? | Inspect the refusal returned by the pure kernel. | [Grant decisions](grant.md) |
| Did a read or failed check spend the grant? | Count provider reads and retry using an authorized observation. | [Vault custody](vault.md) |
| Did a real browser receive the pinned version? | Read the field through an independent Chrome connection and attempt replay. | [Provider gym](../run-the-provider-gym.md) |
| Can a combination of displayed fields identify one person? | Count singleton groups in the supplied synthetic cohort. | [Policy and cohorts](policy.md) |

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
