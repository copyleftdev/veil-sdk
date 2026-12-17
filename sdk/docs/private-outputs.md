---
search_title: "Export fill diagnostics and private document views | VEIL SDK"
description: "Create content-free fill logs and status images from the Rust worker. Export approved lines and cell values from local DOCX, TXT, CSV, and XLSX files."
---

# Share a fill outcome or a document view

A support engineer investigating a fill usually needs the outcome. An analyst reading a spreadsheet might need approved status values. VEIL gives these audiences different outputs.

These APIs are available from a source checkout on `main`. The v0.1.3 download predates both features. [Get a compatible checkout](https://github.com/copyleftdev/veil-sdk/tree/23772a3d717d3efe88d1edaa11356fbba35673b3)

## Record a browser fill outcome

Use the Rust worker’s `run_with_diagnostics` callback wherever you run the browser loop. The callback receives a `FillDiagnostic` after the adapter acknowledges a fill or a measurement or grant check refuses it. Here the host keeps the artifacts in memory and can route them to its own sinks.

```rust
let mut records = Vec::new();
let outcome = worker.run_with_diagnostics(8, |event| {
    records.push((event.json_line(), event.snapshot_png()));
}).await;
```

The log record contains the schema version and either `fill_acknowledged` or `fill_refused`. Each outcome has a fixed PNG and SVG (`snapshot_svg()`). The images depict the event. Their creation requires no access to a browser frame buffer. An adapter failure after a write can leave delivery uncertain and emits no acknowledgment. Handle the returned worker result separately. The Chromium gym changes one password glyph, verifies that a captured region of the page changes, and compares the acknowledgment log and both status images across runs. Application console streams, raw screenshots, and arbitrary exception text still need controls in the host. [Inspect the capture trial](testing-philosophy.md#a-validation-error-after-submission)

The [paired Chromium trial](boundary-review.md#what-changes-when-the-secret-changes) changes the synthetic secret and compares the complete model requests, callback events, and output bytes.

## Read local documents with an exact-value policy

From the repository root, create a trusted JSON list of public values and run the Python module. The file tool works independently of the native library. TXT and CSV use the Python standard library. For Office files install the optional `documents` extra when installing the Python package, or use the isolated command below.

```sh
printf '%s\n' '["Status", "paid", "pending"]' > public-values.json
printf '%s\n' 'Status,Account' 'paid,synthetic-account' > example.csv
PYTHONPATH=sdk/bindings/python uv run --isolated --with defusedxml==0.7.1 \
  python -m veil.documents example.csv --public-values public-values.json
```

The view contains `[["Status", "[withheld]"], ["paid", "[withheld]"]]` inside its first table. The same policy can be used from Python with `from veil.documents import project_document` and `project_document(path, ["Status", "paid", "pending"])`. Generate the policy separately from the untrusted input. Every nonempty line or cell must match an approved string in full. Approving a name or identifier explicitly permits it in the output.

| Source | Units in the JSON view |
| --- | --- |
| TXT | One UTF-8 text line per row. |
| CSV | UTF-8 comma-delimited rows, including quoted multiline cells. |
| DOCX | Main-body paragraphs and top-level tables. Text runs are joined before the whole paragraph or cell is checked. Images, headers, comments and document properties are omitted. |
| XLSX | Visible worksheets in workbook order, without sheet names. The reader handles shared and inline strings and stored numeric values. Hidden rows are skipped. Hidden cells in explicitly hidden columns, formulas and cached formula results are withheld. |

The input file stays untouched. Output is a **new JSON view**. It preserves row order, cell positions within exported rows, empty cells, and the occurrence of approved values. Those facts can themselves be sensitive. Use this mode only where sharing that structure is appropriate. A mixed paragraph containing one private identifier is withheld as a whole. The tool does not reconstruct an edited Office document or extract text from images.

The reader accepts inputs up to 8 MiB, with limits on expanded archives, cells, and projected text. Malformed or oversized input fails before the CLI writes a view. Keep parser diagnostics and the original file inside your application’s private boundary.
