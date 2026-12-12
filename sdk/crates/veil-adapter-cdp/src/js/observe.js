// The observation producer: the projection-ready state read from the live page. Reports meaning,
// not markup. Every visible, enabled control gets a stable integer handle (cached on the page so
// it survives re-observation), its role, accessible name, offered operations and value-presence.
// Passwords are reported by presence, never by value. Evaluated via CDP Runtime.evaluate.
(() => {
  const cache = (window.__veilObserve ||= {
    ids: new WeakMap(),
    nodes: new Map(),
    next: 0,
    documentId: Array.from(crypto.getRandomValues(new Uint32Array(4))).join("-")
  });
  for (const [id, el] of cache.nodes) if (!el.isConnected) cache.nodes.delete(id);
  const handle = (el) => {
    if (!cache.ids.has(el)) cache.ids.set(el, cache.next++);
    const id = cache.ids.get(el);
    cache.nodes.set(id, el);
    return id;
  };
  const visible = (el) => {
    const r = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none";
  };
  const name = (el) => {
    const aria = el.getAttribute("aria-label");
    if (aria) return aria.trim();
    if (el.labels && el.labels[0]) return el.labels[0].textContent.trim();
    if (el.tagName === "BUTTON" || el.type === "submit" || el.type === "button") return (el.textContent || el.value || "").trim();
    if (el.tagName === "A") return el.textContent.trim();
    const ph = el.getAttribute("placeholder");
    return (ph || "").trim();
  };
  const role = (el) => {
    if (el.tagName === "A") return "link";
    if (el.tagName === "BUTTON" || ["submit", "button"].includes(el.type)) return "button";
    if (el.type === "password") return "password";
    if (el.tagName === "SELECT") return "combobox";
    return "textbox";
  };
  const editable = (el) => el.matches("input:not([type=button]):not([type=submit]):not([type=checkbox]):not([type=radio]), textarea, select");
  const elements = [];
  for (const el of document.querySelectorAll("input, textarea, select, button, a[href], [role=button]")) {
    if (!visible(el)) continue;
    const r = role(el);
    const ops = r === "textbox" || r === "password" ? ["CLICK", "TYPE_TEXT"] : ["CLICK"];
    let value = null;
    if (r === "password") value = el.value ? "•••••" : null;
    else if (editable(el) && "value" in el) value = el.value || null;
    elements.push({ index: handle(el), label: name(el), role: r, operations: ops, value });
  }
  const text = (document.body?.innerText || "").slice(0, 8000);
  return { documentId: cache.documentId, elements, page: { text, title: document.title, url: location.href }, recent_actions: [] };
})()
