---
search_title: "Healthcare and PHI fixtures | VEIL SDK"
description: "Inspect VEIL’s synthetic healthcare fixtures, test a medical record number rule, and see the limits of field-level protection and cohort checks."
---

# Configure a healthcare workflow for PHI

A benefits portal may show a member ID in a field and repeat it in a claim note. Review what the judge receives in both places. VEIL supplies projection rules and synthetic dental fixtures. Each integration supplies its own healthcare policy, including the field labels, aliases, and identifier formats its portal actually uses.

## What the SDK tests cover

| Fixture | Observed result |
| --- | --- |
| Payer portal projection | The test policy declares member, subscriber, account, policy, and claim identifiers. The projected requests match the recorded fixture. A separate case declares `Date of Birth` a quasi-identifier and withholds its displayed value even when the vocabulary would admit it. |
| Dental cohort | The test policy classifies patient name, member ID, amounts, payer, and dental procedure codes. Payer plus procedure history distinguishes all 60 synthetic members in this fixture. Removing the procedure set leaves at least two members in each payer group. |
| Application-defined sensitivity | The gym checks that a private field value and its literal echoes are protected in the same request. It also checks a custom text pattern against both a matching value and a similar public value. |

Run these suites from the repository root. The first two commands exercise the medical fixtures. The third exercises the configurable discovery mechanism.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-projection --test policy_driven
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-policy --test e07_reproduction
cargo test --locked --manifest-path sdk/Cargo.toml -p veil-gym --test credential_discovery application_
```

## Add a portal-specific check

Medical record numbers (MRNs), Social Security numbers (SSNs), and admission and discharge dates need explicit coverage in the integration. The SDK ships no healthcare preset for these fields. Use synthetic values and the labels the adapter observes. Label matching is case-sensitive, so declare both `MRN` and `Medical Record Number` if the portal uses both.

The example below uses the SDK’s Python binding. The field rule discovers `DEMO-ALDER` under `MRN`. The format rule discovers a second synthetic identifier in the instruction itself. The assertion also checks that the public form reference survives.

```python
import veil

config = {
    "payer": "fixture-portal",
    "policy": 'MRN sensitive\n"Medical Record Number" sensitive',
    "sensitive_patterns": [r"\bDEMO-MRN-[0-9]{4}\b"],
}
request = {
    "state": {"elements": [{"label": "MRN", "value": "DEMO-ALDER"}]},
    "questions": {"operation": {"instructions": {
        "goal": "Compare DEMO-ALDER with DEMO-MRN-0421 using FORM-0421."
    }}},
}

projected = veil.project(request, config)
assert projected["questions"]["operation"]["instructions"]["goal"] == (
    "Compare [withheld] with [withheld] using FORM-0421."
)
```

Repeat this check with a synthetic note containing an identifier **only in prose**. A label rule can catch a literal echo when the labelled value appears in the same request. A later request containing only an unlabelled value needs a matching pattern, a registered token, or other recognized context. Distinctive patient history can also identify someone without repeating any literal identifier. [Configure projection rules](sensitivity-policy.md)

## Interpreting the result under HIPAA

A passing test shows what the judge received for that fixture. A HIPAA de-identification determination has separate requirements. HHS describes two methods, Safe Harbor and Expert Determination. Safe Harbor addresses recognizable identifiers in structured fields and free text, and requires that the covered entity lack actual knowledge that the remaining information could identify the individual. [HHS de-identification guidance](https://www.hhs.gov/hipaa/for-professionals/special-topics/de-identification/index.html)

For example, Safe Harbor permits retaining a three-digit ZIP prefix when the combined area sharing that prefix has **more than 20,000 residents**, using current publicly available Census data. Otherwise the retained prefix must be `000`. VEIL’s cohort count measures people in the supplied dataset. It cannot establish the population of that geographic area. [HHS guidance on ZIP codes](https://www.hhs.gov/hipaa/for-professionals/special-topics/de-identification/index.html)
