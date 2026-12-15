# VEIL SDK

VEIL lets a decision model choose a browser action while a Rust worker keeps custody of the values needed to carry it out. The application supplies the model, the sensitivity rules, and the destination each grant allows. A support team can protect case references with the same SDK a research team uses to withhold participant aliases. [Define a sensitivity policy](docs/sensitivity-policy.md)

The SDK workspace contains the worker, policy, vault, adapters, and language bindings. [SDK design](DESIGN.md)

## Layout

| crate | role | status |
|---|---|---|
| `veil-policy` | the sensitivity DSL and the k-anonymity set check | ported, gated |
| `veil-grant` | the grant and execution check (the reference monitor) | ported, gated |
| `veil-projection` | the projection: tokenize, shape, admit by policy, page-text addressing | ported from `veil-live`, judge-decoupled |
| `veil-vault` | grant-gated custody of protected values | new |
| `veil-adapter` | the `Adapter` trait and the observation contract an adapter must meet (E08) | new |
| `veil-worker` | async orchestration: observe, project, judge, check, act | new |
| `veil` | the facade: the one crate a consumer depends on | new |
| `veil-adapter-cdp` | a real browser adapter over CDP | done |
| `veil-gym` | a gamified adversarial tower: escalating floors (the E01/E04/E07/E08 attacks) the SDK must climb | done |

## External secret stores

Use a grant to bind a provider reference to a subject, browser destination, and lease.
Start with the [SDK documentation](docs/index.md), [register a Google secret](docs/register-a-provider.md),
[compare the supported providers](docs/provider-reference.md), or [run the provider gym](docs/run-the-provider-gym.md).

## Judge requests and goals

The worker projects adapter observations into a fixed request schema. Elements carry a local
index, a recognized role and operations, and projected labels and values. Recent actions and
target choices have their own allowed fields. Unknown metadata is dropped before text processing.

`Worker::new` takes a `Goal`. Use `Goal::FillForm` with `.filling(field, handle)` for a
templated instruction that includes registered handles. Use `Goal::OpenPublicReference(reference)`
when the caller approves that identifier for model display. To migrate an existing free-text
caller, explicitly pass `Goal::FreeText(instructions.into())`. Credential discovery applies to
all three. Unlabelled text inside a caller-approved instruction can be visible to the judge.

## Golden fixtures

The [secret corpus](crates/veil-gym/tests/fixtures/published_secrets.json) records the publisher's
example value, source URL, and location for each credential. The gym supplies the expected VEIL
behavior. Run `cargo test -p veil-gym` from this directory to check authorized fills, page echoes,
tenant isolation, and single-use replay for each example.

The projection also scans the selected request fields for **unregistered credentials** before shaping
text. It recognizes credential assignments, labelled values, bearer authorization headers, private
JWK members in objects or pasted JSON, and PEM private-key blocks. A discovered value and its
literal echoes in that request are redacted. A registered value keeps its existing handle.
Discovery requires identifying context somewhere in the request. A bare opaque token on its own
can look identical to a public identifier. Run `cargo test -p veil-gym --test credential_discovery`
to exercise this path against the published corpus and public-data controls.

The [cryptographic vectors](crates/veil-gym/tests/fixtures/known_answers.tsv)
pair exact ASCII inputs with published hexadecimal outputs. Run
`cargo test -p veil-gym --test crypto_vectors` to verify the published SHA-256 and HMAC-SHA-256 digests. Both suites use local copies of the fixtures.

## Ticket-note tool gym

Run `cargo test --locked -p veil-gym --test ticket_note` from `sdk/`. A scripted model
requests a support-ticket note. A gym-only adapter uses the SDK vault to authorize the
prepared HTTP request, then sends it to a loopback service. Two tenants share ticket
number 42. The service accepts writes to either tenant with the same synthetic credential.

The approved call reads the credential once and adds exactly one note. Changing just the
tenant, ticket number, or note text must leave every ticket unchanged, with zero credential
reads and zero HTTP requests. Each test records the model's inputs and checks that the
credential stays out of them. [Runnable cases](crates/veil-gym/tests/ticket_note.rs)

## Authentication gym

From the repository root, use the authentication gym to exercise sign-in, token rotation, and revocation with disposable Keycloak and Vault instances. The CI job **Authentication lifecycle contracts** saves its observations in `auth-replay.json`. [Prerequisites and local command](docs/authentication-gym.md#reproduce-the-evidence) · [Verified gateway outcomes](docs/authentication-gym.md#read-a-verified-run)

## Browser gym

Run `cargo test -p veil-gym --features browser --test browser` from `sdk/` to exercise
the dynamic sink probe against local fixtures in headless Chrome. The cases check
same-origin navigation with landing-page traffic, cross-origin restoration, and preservation
of unsaved edits. The identity-provider cases follow two HTTP redirects, advance from email
to password in place, and exercise a JavaScript submit handler. The approved provider's
field receives the synthetic password after one vault read. On an unexpected origin, the
same form stays empty and the vault read count stays at zero.

The [field-identity schedules](docs/release-model.md#test-a-change-at-the-release-boundary)
check exactly when field replacement stops a fill. The suite also drops a write acknowledgment,
retries with the spent grant, and counts the actual field assignments. Named and generated
schedules run in the existing browser job.
A single-use grant permits one release through VEIL. The issuer controls the lifetime
and reusability of the underlying credential.

Set `VEIL_CHROME` to your Chrome executable or use a Playwright Chromium
installation. The default `cargo test -p veil-gym` runs the scripted Tower and seed sweep.

Run `python3 scripts/browser_canary.py` from `sdk/` to check the gym itself. The runner
copies the current SDK sources into a temporary directory and requires a clean browser run.
It then plants one regression at a time. Each seed must fail its designated browser assertion.

| Planted regression | Expected observation |
|---|---|
| Save an empty request log during navigation | The same-origin case loses its verified POST |
| Drop the return URL from an unprovable reading | The cross-origin case ends on the landing page |
| Drop the acknowledgment before execution | The receiver records zero writes where the retry case requires exactly one |
| Block a public request while the egress gate is armed | The second receiver loses its expected public control POST |
| Restore the form defaults | The in-page case loses the edited field value |
| Forward an extra element metadata field | The judge receives a different request |
| Suppress an approved public reference | The judge cannot complete the reference task |

A surviving seed, a stale source match, or an unrelated failure exits nonzero. The browser
canary runs in CI alongside the grant sweep. Scheduled and release campaigns sweep seven crates. [Release gates and exclusions](docs/sdk-releases.md#mutation-and-candidate-evidence)

## Design commitments

- **Core is pure and sync; the worker is async.** Projection, grant check and policy are pure
  functions of owned data; only the worker (which drives a browser and an HTTP judge) is async.
- **FFI-friendly surface.** The public types are owned data with stable, serializable error enums
  and no lifetimes or generics in the facade, so C / WASM / Python bindings are a thin later layer.
- **The adapter is the trust-critical seam.** E06 proved the core is adapter-independent; E08
  proved the guarantee is only as strong as the adapter's measurement. The `Adapter` trait's output
  type *is* the E08 measurement contract, so an adapter cannot satisfy the type without reporting
  the effective submit destination and whether it is verifiable.

## Bindings

- `bindings/python/` - a dependency-free ctypes binding over `veil-ffi` (the C ABI). Build the cdylib (`cargo build -p veil-ffi --release`) and `import veil`. Proves the privacy core is callable from another language; WASM is the same crate plus wasm-bindgen, later.

## Examples

Five runnable programs in `crates/veil/examples/` walk the API from the pure core to the full
loop: `cargo run -p veil --example 01_classify` (then `02_kanon`, `03_project`, `04_grant`,
`05_worker`). See `crates/veil/examples/README.md`.
