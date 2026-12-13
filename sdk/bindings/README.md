# Use the VEIL Linux bundle

This archive contains the shared library, C header, and Python wrapper for the VEIL privacy core on x86-64 GNU/Linux. To try the same sensitivity rule from a separate application directory, start in the extracted bundle and run the commands below.

```sh
bundle="$PWD"
mkdir -p /tmp/veil-example
cd /tmp/veil-example
PYTHONPATH="$bundle" python3 -c 'import veil; print(veil.classify("default withhold\n\"Case reference\" identifier", "Case reference"))'
```

Python 3.9 or later can load the wrapper and its adjacent shared library. Set `PYTHONPATH` to the directory **containing** the `veil/` package when starting your application.

To call the same function from C, compile the included sample and run it with the shared library on the loader path.

```sh
cc "$bundle/examples/classify.c" -I"$bundle/include" -L"$bundle/veil" -lveil_ffi -o classify
LD_LIBRARY_PATH="$bundle/veil" ./classify
```

Both calls report that the label matched the `identifier` rule. The C caller passes the policy and label as UTF-8 strings, prints the JSON result, and releases it with `veil_string_free`.

If your loader reports `failed to map segment from shared object`, check whether the extraction directory is on a `noexec` mount. Move the bundle to a filesystem that permits executable mappings and retry.

For local TXT and CSV files the bundle also includes `python -m veil.documents`.
Office inputs (DOCX and XLSX) require the optional `defusedxml` package.
[Configure the public-value list and inspect a projected file](https://copyleftdev.github.io/veil-sdk/private-outputs/).
