"""VEIL: a decision model chooses a browser action without receiving the sensitive values needed
to carry it out. This is a thin, dependency-free ctypes binding over the `veil-ffi` C ABI: the
pure privacy core. Your code holds its own secrets and calls these to sanitize the state you show
the model and to check the action it chose.

    import veil
    veil.project(request, config)      # the sanitized state the model sees
    veil.authorize(grant, observation) # the reference monitor: may this action's value be released?
    veil.classify(policy_src, field)   # a field's sensitivity, per a declared policy
    veil.kanon(cohort)                 # does the admitted combination keep k-anonymity?
"""
from __future__ import annotations

import ctypes
import json
import os
import sys
from typing import Any

ABI_VERSION = 1

__all__ = ["abi_version", "authorize", "classify", "project", "kanon", "VeilError", "load"]


class VeilError(RuntimeError):
    """The core returned an {"error": ...} object (bad input, or a malformed request)."""


def _lib_name() -> str:
    if sys.platform == "darwin":
        return "libveil_ffi.dylib"
    if sys.platform.startswith("win"):
        return "veil_ffi.dll"
    return "libveil_ffi.so"


def _find_library() -> str:
    override = os.environ.get("VEIL_FFI_LIB")
    if override:
        return override
    name = _lib_name()
    here = os.path.dirname(os.path.abspath(__file__))
    candidates = [
        os.path.join(here, name),  # vendored next to the package (a wheel)
        os.path.join(here, "..", "..", "..", "..", ".cargo-target", "release", name),
    ]
    target = os.environ.get("CARGO_TARGET_DIR")
    if target:
        candidates.append(os.path.join(target, "release", name))
    candidates.append(os.path.expanduser(os.path.join("~", ".cargo-target", "release", name)))
    for path in candidates:
        if os.path.exists(path):
            return path
    raise OSError(f"could not find {name}; build `cargo build -p veil-ffi --release` or set VEIL_FFI_LIB")


def load(path: str | None = None) -> ctypes.CDLL:
    lib = ctypes.CDLL(path or _find_library())
    lib.veil_abi_version.restype = ctypes.c_uint32
    lib.veil_abi_version.argtypes = []
    lib.veil_string_free.restype = None
    lib.veil_string_free.argtypes = [ctypes.c_void_p]
    for name, argc in (("veil_grant_authorize", 2), ("veil_policy_classify", 2), ("veil_project", 2), ("veil_kanon_classes", 1)):
        fn = getattr(lib, name)
        fn.restype = ctypes.c_void_p  # keep the raw pointer so we can free exactly what we got
        fn.argtypes = [ctypes.c_char_p] * argc
    got = lib.veil_abi_version()
    if got != ABI_VERSION:
        raise OSError(f"veil-ffi ABI version {got}, expected {ABI_VERSION}")
    return lib


_LIB = None


def _lib() -> ctypes.CDLL:
    global _LIB
    if _LIB is None:
        _LIB = load()
    return _LIB


def _call(fn_name: str, *json_args: str) -> Any:
    lib = _lib()
    fn = getattr(lib, fn_name)
    ptr = fn(*[a.encode("utf-8") for a in json_args])
    if not ptr:
        raise VeilError("the core returned a null pointer")
    try:
        text = ctypes.cast(ptr, ctypes.c_char_p).value.decode("utf-8")
    finally:
        lib.veil_string_free(ptr)
    value = json.loads(text)
    if isinstance(value, dict) and "error" in value and len(value) == 1:
        raise VeilError(value["error"])
    return value


def abi_version() -> int:
    return _lib().veil_abi_version()


def authorize(grant: dict, observation: dict) -> dict:
    """The reference monitor. Returns {'allow': True, 'sink': {...}, 'consume': bool} or
    {'allow': False, 'refusal': '...'}."""
    return _call("veil_grant_authorize", json.dumps(grant), json.dumps(observation))


def classify(policy_src: str, field: str) -> dict:
    """Classify a field name under a policy DSL source."""
    return _call("veil_policy_classify", policy_src, field)


def project(request: dict, config: dict) -> dict:
    """Project browser state or a plaintext message. For email, include_report returns
    separate request and report keys. Send only the request to the judge.
    """
    return _call("veil_project", json.dumps(request), json.dumps(config))


def kanon(cohort: dict) -> dict:
    """Size a cohort's equivalence classes: {'min_k', 'distinct', 'unique', 'total'}."""
    return _call("veil_kanon_classes", json.dumps(cohort))
