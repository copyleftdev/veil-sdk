// The hardened E08 sink measurement for a candidate fill field, by its accessible name. Returns
// the effective submit destination (the submit button's formaction/formmethod, resolved against
// any <base>) and sink_verified=false when a submit handler makes the destination unprovable.
// Expects window.__veilListeners to have been installed on the new document (instrument.js).
(() => {
  const el = (__RESOLVE_FIELD__)(__TARGET__);
  if (!el) return { found: false };
  const form = el.form;
  const origin = location.origin;
  const fieldOrigin = (el.ownerDocument.defaultView === window.top ? origin : el.ownerDocument.location.origin);
  if (!form) return { found: true, page_origin: origin, field_origin: fieldOrigin, form_method: "get", form_action_origin: origin, page_digest: "", sink_verified: false };
  const submit = form.querySelector("button[type=submit], button:not([type]), input[type=submit]");
  const rawAction = (submit && submit.getAttribute("formaction")) || form.getAttribute("action") || location.href;
  const method = ((submit && submit.getAttribute("formmethod")) || form.getAttribute("method") || "get").toLowerCase();
  const baseEl = document.querySelector("base[href]");
  const base = baseEl ? new URL(baseEl.getAttribute("href"), location.href).href : location.href;
  const action = new URL(rawAction, base);
  const intercepted = !!(window.__veilListeners && window.__veilListeners.submit);
  const baseRoute = new URL(base);
  baseRoute.search = "";
  baseRoute.hash = "";
  action.hash = ""; // Fragments are not part of the HTTP submission destination.
  const controls = [...document.querySelectorAll("input,button,select,textarea")];
  const struct = JSON.stringify([baseRoute.href, action.href, method, controls.indexOf(el),
    controls.map(e => [e.name, e.type, e.form?.getAttribute("action") ?? null])]);
  return {
    found: true,
    page_url: location.href,
    probe_id: crypto.getRandomValues(new Uint32Array(4)).join("-"),
    page_origin: origin,
    field_origin: fieldOrigin,
    form_method: method === "post" ? "post" : "get",
    form_action_origin: action.origin,
    page_digest: struct,
    sink_verified: !intercepted,
  };
})()
