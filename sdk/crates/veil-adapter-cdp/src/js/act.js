// Execute an action by element handle. For a fill the value is already resolved by the worker
// (the grant cleared). Uses the native value setter so frameworks see the change.
(() => {
  const spec = __SPEC__;
  const el = (window.__veilObserve && window.__veilObserve.nodes.get(spec.handle)) || null;
  if (spec.op === "fill" && spec.target &&
      (!el?.isConnected || (__RESOLVE_FIELD__)(spec.target) !== el)) {
    return { ok: false, reason: "field changed" };
  }
  if (spec.op !== "wait" && !el?.isConnected) return { ok: false, reason: "stale handle" };
  if (spec.op === "wait") return { ok: true };
  if (spec.op === "click") { el.click(); return { ok: true }; }
  if (spec.op === "scroll") { el.scrollIntoView({ block: "center" }); return { ok: true }; }
  if (spec.op === "fill") {
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(el, spec.value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return { ok: true };
  }
  return { ok: false, reason: "unknown op" };
})()
