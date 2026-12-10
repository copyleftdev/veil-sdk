# VEIL examples

These programs use the `veil` facade. Follow a case reference from a support portal into an authorized search field, or use the staff directory example to check which combinations of attributes identify one person.

| example | teaches | shape |
|---|---|---|
| `01_classify` | declare a sensitivity policy and type a field | pure, sync |
| `02_kanon` | the re-identification check a per-field policy cannot see; omitting the shift raises `k` in a four-person cohort | pure, sync |
| `03_project` | the state the model is shown; a secret echoed in page text is withheld | pure, sync |
| `04_grant` | the reference monitor: one grant allows the honest submit and refuses the retargeted one | pure, sync |
| `05_worker` | the whole loop: observe, project, decide, grant-gate, act; the model never sees the value | async |

From the `sdk/` directory, run an example with Cargo.

```sh
cargo run -p veil --example 01_classify
```

The core (01–04) is pure and synchronous. Only `05_worker` is async, because it drives an adapter
and a judge; it uses an in-memory honest portal in place of the CDP browser adapter.
