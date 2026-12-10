# veil (Python)

A dependency-free `ctypes` binding over the `veil-ffi` C ABI. Build the library once and the
package finds it:

```sh
cargo build -p veil-ffi --release      # produces libveil_ffi.so
python -m pytest bindings/python/tests  # or: VEIL_FFI_LIB=/path/to/libveil_ffi.so python ...
```

```python
import veil
veil.project(request, config)       # the sanitized state the model sees
veil.authorize(grant, observation)  # may this action's value be released?
veil.classify("default withhold\n\"Case reference\" identifier", "Case reference")
veil.kanon({"attributes": ["office", "shift"], "records": [...]})
```

Your process holds its own secrets; these calls sanitize what the model sees and check what it
chose. Custody and browser orchestration stay in Rust (see `../../crates/veil-worker`).

Configure private field labels and value patterns per application in the [sensitivity policy guide](../../docs/sensitivity-policy.md).
