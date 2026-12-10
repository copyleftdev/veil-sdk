---
search_title: "Field classification and cohort checks | VEIL architecture"
description: "Inspect rule precedence, per-field treatments, and how the SDK measures whether a combination of displayed attributes identifies a subject."
---

# Sensitivity policy and cohort checks

The policy answers two different questions. How should VEIL display this field? Could a combination of displayed attributes distinguish a subject in this population? The application supplies the field declaration and, for the second question, a cohort of records.

## Match a declaration

`Policy::parse` reads one field pattern, sensitivity type, and optional parameters per rule. Quoted labels can contain spaces. Exact names outrank globs, then longer literals outrank shorter ones. `classify` takes the first matching rule. It returns the sensitivity, treatment, generalization, and membership of the quasi-identifier set. An unmatched label gets the configured default treatment. Invalid declarations return a parse error with a line number.

## Apply the result

Projection uses this classification when handling displayed values. For example, a measure can retain text with digit runs shaped, while a quasi-identifier in a single observation is withheld. The `sensitive` type additionally identifies values for same-request echo protection. `qi_fields` selects the fields the caller marked for combination analysis. [Projection pipeline](projection.md)

## Count the population

`Cohort::classes_over` groups records by their values on the requested attributes, then reports the smallest group, distinct groups, singleton subjects, and total subjects. `suppress_to_reach` tries removing one attribute at a time and chooses the removal that maximizes the next minimum group size. This is a greedy search on the supplied records. The empty cohort reports zero subjects and zero minimum group size. Its `is_k_anonymous` predicate returns true, so callers evaluating actual coverage should inspect `total` too.

## Check the implementation

From `sdk/`, run `cargo test --locked -p veil-policy`. The E07 fixture checks how a procedure history changes uniqueness across 60 synthetic members. [Healthcare fixture and PHI limits](../medical-phi.md)

## Read the source

<details id="rule-precedence-and-classification" class="source-file" data-symbols="fn specificity|fn parse(text: &amp;str) -&gt; Result|fn classify|fn qi_fields" markdown="1">
<summary>Rule precedence and classification · <code>policy.rs</code></summary>

[Open sdk/crates/veil-policy/src/policy.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-policy/src/policy.rs)

````rust
--8<-- "sdk/crates/veil-policy/src/policy.rs"
````

</details>

<details id="sensitivity-types-and-treatments" class="source-file" data-symbols="enum Sensitivity|enum Treatment|fn default_treatment" markdown="1">
<summary>Sensitivity types and treatments · <code>types.rs</code></summary>

[Open sdk/crates/veil-policy/src/types.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-policy/src/types.rs)

````rust
--8<-- "sdk/crates/veil-policy/src/types.rs"
````

</details>

<details id="cohort-calculation" class="source-file" data-symbols="fn classes_over|fn suppress_to_reach" markdown="1">
<summary>Cohort calculation · <code>kanon.rs</code></summary>

[Open sdk/crates/veil-policy/src/kanon.rs on GitHub](https://github.com/copyleftdev/veil-sdk/blob/main/sdk/crates/veil-policy/src/kanon.rs)

````rust
--8<-- "sdk/crates/veil-policy/src/kanon.rs"
````

</details>
