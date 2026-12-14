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
  const fields = [...form.elements];
  const submit = fields.find(e => e.type === "submit" && !e.matches(":disabled"));
  const rawAction = submit?.getAttribute("formaction") ?? form.getAttribute("action");
  const declaredMethod = submit?.getAttribute("formmethod") ?? form.getAttribute("method") ?? "get";
  const method = declaredMethod.toLowerCase();
  const action = new URL(rawAction || location.href, document.baseURI);
  const intercepted = !!window.__veilListeners?.submit;
  const baseRoute = new URL(document.baseURI);
  baseRoute.search = "";
  baseRoute.hash = "";
  action.hash = "";
  // Only native GET replaces the action query with submitted control values.
  // Read properties directly so measurement never dispatches a formdata event.
  const getFields = [];
  if (!intercepted && method !== "post") {
    action.search = "";
    for (const field of fields) {
      if (!field.name || field.matches(":disabled") || field.closest("datalist")) continue;
      if (["button", "reset", "submit"].includes(field.type) && field !== submit) continue;
      if (["radio", "checkbox"].includes(field.type) && !field.checked) continue;
      let values;
      if (field.tagName === "SELECT") {
        values = [...field.selectedOptions].filter(o => !o.matches(":disabled")).map(o => o.value);
      } else if (field.type === "file") {
        values = [...field.files].map(file => file.name);
      } else {
        values = field.value;
      }
      getFields.push([field.name, values]);
      if (field.getAttribute("dirname")) getFields.push([field.dirName, getComputedStyle(field).direction]);
    }
  }
  const controls = [...document.querySelectorAll("input,button,select,textarea")];
  const owners = new Map([...document.forms].map((f, index) => [f, index]));
  // A submit handler can use any part of the current URL for routing. The probe
  // verifies its origin and method, so retain full URL context in the hash input.
  const struct = JSON.stringify([baseRoute.href, intercepted ? location.href : location.pathname,
    action.href, method, controls.indexOf(el), getFields,
    controls.map(e => [e.name, e.type, owners.get(e.form) ?? null])]);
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
