# VEIL Charter

VEIL lets the model decide what happens next without receiving the sensitive values needed to
carry it out. The model chooses; ordinary code holds the values, checks the choice, and acts.

This charter states what VEIL claims, the boundaries those claims rest on, and the places
where the claims are deliberately narrower than "the model never sees sensitive information".
Every claim here is backed by a test in this repository, or kept deliberately narrow where it cannot be.

## Components

| Component | Holds plaintext | Responsibility |
|---|---|---|
| **Vault** | yes | Holds protected values; releases one only to a worker presenting a grant bound to that value's permitted sinks. |
| **Worker** | yes, transiently | Drives the browser, resolves grants, executes approved actions, and builds every observation that leaves it. |
| **VEIL core** | no | Owns policy: what may be disclosed, which sinks a value may enter, how handles are scoped, and the audit of every egress. Adapter independent. |
| **Adapter** | no (passes through) | Browser-specific execution and observation (Playwright first). Supplies raw observations to the core; never decides disclosure. |
| **the model** | **never** | Receives the projected state and a set of options; returns a choice index, a score, or a probability. |

## Three facts that shape the design

**1. The model's output channel cannot carry a secret or mint authority.** the model returns an index into
options VEIL offered, a level, or a probability. It cannot emit plaintext and cannot name an
option VEIL did not offer. So the handoff question reduces to: *is every option VEIL offers
one it would execute if chosen?* If the offered set contains only actions that policy already
permits, a prompt-injected page can at worst steer the model to the worst permitted option. Possessing
a handle authorises nothing. Authorisation is checked at execution against the grant's binding.
E04 proved this: the execution check (`crates/veil-grant`, invariant in
`experiments/E04-handoff/specs/Grant.tla`) refuses a value bound for one sink at any other
sink, subject, method, action, origin, page or lease — so even a prompt-injected option on the
wrong field is refused at execution, not trusted to the model's judgment. E08 then showed that guarantee
is conditional on the adapter measuring the *effective* submit destination (button `formaction`,
base-resolved action) and setting `sink_verified = false` when a submit handler makes it
unprovable; with that, misdirected submits cannot leak. A field that exfiltrates the value as it
is typed is the destination misbehaving (the same limit as the combination residue), caught by
cross-origin request monitoring but not un-sendable.

**2. The model accepts text only.** Screenshots, video and trace snapshots never reach the model directly.
They remain leak surfaces of the *worker* (artifacts, CI uploads, crash reports, any helper
model that does take images), so they are governed as worker egress, not the model egress.

**3. The protected data splits into three classes, and only one is easy.**

| Class | Example | VEIL knows the plaintext? | Enforceable by |
|---|---|---|---|
| **P1 injected** | member ID VEIL typed into a form | yes, it put it there | construction, plus exact taint audit over known values |
| **P2 ambient** | patient DOB the payer portal displays | no, the destination produced it | structural allow-list projection only; value matching is impossible without the value |
| **P3 derived** | "oncology prior-auth" inferred from page title + task | no, it is a fact, not a string | the projection's schema alone; content scanning cannot see it |

P1 is the direct case. P2 is larger: most sensitive data a worker sees, it never held. P3 is a
ceiling: a model derivation can leak PHI semantics while carrying zero literal tokens. VEIL makes
no content-based claim about P3. It controls P3 only by controlling which fields the projection
admits.

## The invariant, stated so it can be tested

> **I-VEIL.** Every byte VEIL sends to the model is produced by an allow-list projection whose every
> field carries a declared disclosure class, and an independent audit over the serialized
> request finds no P1 value, under any encoding the audit is validated against, and no P2
> value present in the lab's ground truth.

Consequences:

- **Page text is addressable by the policy (opt-in).** A value line after a label the policy
  classifies takes that field's treatment (E03c). It drives residual structure to zero but costs
  ~3 decision points (CI to −5.5), so it is off unless the policy's author turns it on.
- **Allow-list, not redaction.** State is built up from typed, admitted fields. Text a
  projection cannot classify is withheld or replaced with a typed placeholder. A redactor that
  scrubs a free-form page fails open on the first encoding it does not know. E03 licensed the
  form: tokenize P1, shape numbers, and admit a unit only when at least 10% of the origin's
  distinct members were shown it. A frequency count is not enough; it admits common names.
- **The audit is a backstop, not the enforcement.** It exists to detect a projection bug. Its
  "clean" means something only for the encodings an experiment has shown it catches.
- **Fail closed.** When an observation cannot be classified, the worker withholds it and
  reports `withheld(reason)` in its place. The cost of that is measured, not assumed.
- **Values become predicates.** Where a decision depends on a value ("does the member ID on the
  EOB match ours?"), the worker computes the predicate locally and discloses only its result.
  The predicate set is fixed by policy; the model cannot choose predicates, so it cannot binary-search a
  value one bit at a time.
- **Handles carry no information, but do carry their kind.** A handle is random per session
  (E02a: a value-derived handle links sessions and, over a ~2.6e9 identifier domain, precomputes),
  and carries a kind prefix such as `MEMBER-` (E02b/E02c: an opaque token in a member-ID field
  cost 2 of 60 live walks; the labeled token recovers them at zero leak cost).

## Trust boundaries

```
 vault ──grant──▶ worker ──fill──▶ destination origin        (plaintext allowed)
                    │
                    ├──raw observation──▶ core projection ──▶ audit ──▶ the model   (no P1, no P2)
                    │
                    └──trace / screenshot / error / log ──▶ quarantine        (worker-local)
```

Plaintext may exist in the vault, the worker's memory, and the authorised destination.
Everything else is either projected (to the model) or quarantined (worker artifacts).

## What VEIL does not claim

- Nothing about what the authorised destination does with a value it legitimately received.
- Nothing about P3 beyond the schema of the projection.
- Nothing about a compromised worker. The worker is trusted to hold plaintext; VEIL bounds
  where plaintext travels from it, not whether it is honest.
- Nothing about the hosted model provider's retention or training policy. VEIL's job is to make
  that question moot by never sending protected data. E07/E07b sharpen this:
  the admitted clinical content (procedure set) re-identifies every member, flat from N=60 to
  N=400 in the test corpus, so the combination residue cannot be projected into k-anonymity and
  the retention posture is the whole defense for it — an upper bound under synthetic entropy,
  but a population-independent mechanism. E07c refines this for realistic data: under skewed
  dental frequencies the specific-code exposure is a shrinking minority (~12% at 100k, 4% at 1M)
  and generalizing procedures to ADA category reaches near-full k-anonymity, so the projection
  carries the majority and the trust model covers the complex-patient tail.
