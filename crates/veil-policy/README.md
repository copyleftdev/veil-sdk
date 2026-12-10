# veil-policy

The policy layer the VEIL experiments licensed: declare what is sensitive, derive the per-field
treatment, and test the combination the per-field types cannot see.

Two halves, one bridge.

## The DSL — one field at a time

A policy is one rule per line: a field name (or a `*` glob) bound to a sensitivity type, with the
parameters that type allows. Unmatched fields fail closed.

```text
default withhold
member_id        identifier
*_cents          measure
date_processed   quasi_identifier generalize=year
cdt_code         reference_code qi      # admitted, but counts toward re-identification
procedure_desc   reference_code qi
payer_name       label theta=0.1
```

```rust
let policy = veil_policy::Policy::parse(src)?;
let c = policy.classify("member_id");      // Identifier -> Handle
let c = policy.classify("some_unknown");   // fails closed -> Withhold, not sensitive-typed
```

Five types, each with a standard treatment (E07 showed they cover a dental-benefits domain with
nothing left over): `identifier` → session-random kind-labeled handle; `quasi_identifier` →
generalize, admit only at k; `measure` → shape digits to `#`; `reference_code` → admit;
`label` → admit if shared. Treatment follows from the type; the type follows from the
declaration, never from inspecting a value.

## The k-anonymity set check — the combination

E07's finding: after every field passes its type, a member's admitted *procedure set* still
singles them out. No per-field rule can see that; a cohort check can.

```rust
let cohort = veil_policy::Cohort::new(qi_attributes, one_record_per_subject);
let classes = cohort.classes();            // min_k, distinct, unique, total
classes.is_k_anonymous(2);                 // false: someone is alone in their class
let plan = cohort.suppress_to_reach(2);    // greedily drops whole attributes, reports which
```

The bridge is `Policy::qi_fields`: the policy names which fields enter the cohort, so a field can
be **admitted for utility yet still counted for re-identification** — the one thing E07 proved the
DSL must express. `suppress_to_reach` drops whole attributes (not coarsenings), because E07 showed
generalizing a high-cardinality attribute does not raise `k` while suppressing it does; it reports
the attributes it had to drop, so the utility cost is never hidden.

## What it does not do

- It does not execute the treatments on a live page; that is the projection's job, which this
  policy classifies *for*. This crate is the policy and the check, pure and offline.
- `suppress_to_reach` is greedy, not optimal; it is a diagnostic, and its honest message is often
  "only dropping the useful content reaches k" — which is the residual-risk signal, not a fix.
- k-anonymity over a cohort is necessary, not sufficient: it says nothing about an attacker's
  outside knowledge. The irreducible residue belongs to the trust model (send the model nothing it
  retains), as `docs/sensitivity-dsl.md` and E07 set out.

## Gate

`scripts/gate.sh`: fmt, clippy `-D warnings`, tests (including `tests/e07_reproduction.rs`, which
reruns E07's 60-member finding through this crate), and a bounded mutation sweep at 0 survivors.
