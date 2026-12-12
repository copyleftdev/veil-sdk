---
search_title: "VEIL SDK quickstart | Run a protected browser fill"
description: "Run a Rust browser-worker example and inspect what the model saw and which value the field received. Try the privacy core from Python or C."
---

# Use VEIL to fill a field with a protected value

VEIL lets a decision model choose a browser field while your application keeps custody of the value. A **handle** names a registered value in the model’s request. A **grant** specifies the subject, destination, and lease under which the worker may release that value.

## Try one fill locally

From the repository root, run the example with Rust and Cargo installed. The SDK requires Rust 1.90 or later. This example uses an in-memory support portal. A scripted judge chooses the **Case reference** field and clicks **Search**. The worker supplies a synthetic reference from its vault.

```sh
cd sdk
cargo run --locked -p veil --example 05_worker
```

Read the last three lines together.

```text
outcome                     : Ok(Done)
the model ever saw the secret: false
the value reached the field  : true
```

The first line records the judge’s decision to finish. The second comes from inspecting the requests the judge actually received. The third comes from checking the action executed by the adapter. Together they show that this run completed the fill and kept the case reference out of the judge’s view.

To adapt this to a shipment lookup, register a synthetic shipment reference and use the portal’s actual field label in the grant and in `Worker::filling`. Set the grant’s origin, submit method, and destination for the approved form. Run the example’s two checks against your adapter to verify what the judge saw and which value the field received.

## Use VEIL in your application

**Rust.** Add the facade crate from a VEIL checkout to your application's dependencies. From the application directory, set the path to the checkout on your machine.

```sh
veil_checkout=/absolute/path/to/veil
cargo add --path "$veil_checkout/sdk/crates/veil"
```

The facade includes the worker, vault, grant, and policy interfaces. Choose a published tag from [GitHub Releases](https://github.com/copyleftdev/veil-sdk/releases). For version 0.1.3, pin the Git dependency with `cargo add veil --git https://github.com/copyleftdev/veil-sdk.git --tag v0.1.3`. [Versioned dependency and release assets](sdk-releases.md#use-the-published-files)

**Python and C.** The x86-64 GNU/Linux bundle contains the shared library, Python wrapper, C header, and a C example. Obtain the archive and `SHA256SUMS` from the same release, or [build the bundle locally](sdk-releases.md#rehearse-before-tagging). From the directory containing the two files, verify and extract them. The following commands use version 0.1.3.

```sh
sha256sum --check SHA256SUMS
tar -xzf veil-ffi-0.1.3-x86_64-unknown-linux-gnu.tar.gz
bundle="$PWD/veil-ffi-0.1.3-x86_64-unknown-linux-gnu"
```

Python 3.9 or later can load the wrapper directly. This prints the C ABI version, `1`.

```sh
PYTHONPATH="$bundle" python3 -c 'import veil; print(veil.abi_version())'
```

To try C, compile the included example against the extracted header and library. It classifies **Case reference** as an identifier.

```sh
cc "$bundle/examples/classify.c" -I"$bundle/include" -L"$bundle/veil" -lveil_ffi -o classify
LD_LIBRARY_PATH="$bundle/veil" ./classify
```

## Choose your next task

| If you need to… | Read |
| --- | --- |
| Decide which identity can read a secret and which field may receive it | [How a release works](release-model.md) |
| Declare which fields and text formats are private in your workflow | [Define a sensitivity policy](sensitivity-policy.md) |
| Wire a versioned secret into an application | [Fill a password field from Google Secret Manager](register-a-provider.md) |
| Check a provider’s runtime, version selector, or error behavior | [Secret provider reference](provider-reference.md) |
| Verify browser fills, rotation, and single-use replay locally | [Run the provider gym](run-the-provider-gym.md) |
| Add documentation for a new provider or behavior | [Write and review a guide](writing-guide.md) |
