// The dynamic sink probe: trigger. Fills the field's form with sentinels (never the real value) and
// triggers submit with egress blocked. On pagehide, save this probe's evidence for the
// same-origin read after navigation. Keep the original field values only in this document.
(async () => {
  const FIELD = __FIELD__;
  const MARK = "VEILPROBE";
  const byName = (n) =>
    [...document.querySelectorAll("input, textarea, select")].find((e) => {
      const a = e.getAttribute("aria-label");
      const l = e.labels && e.labels[0] ? e.labels[0].textContent.trim() : "";
      return a === n || l === n || e.name === n || (e.getAttribute("placeholder") || "") === n;
    });
  const el = byName(FIELD);
  if (!el) return { found: false };
  const form = el.form;
  if (!form) return { found: true, noform: true };

  const id = __PROBE_ID__;
  let finish;
  const settled = new Promise((resolve) => { finish = resolve; });
  const timeout = setTimeout(finish, 7000);
  const persist = () => {
    try {
      sessionStorage.setItem("__veilSnapshot", JSON.stringify({ id, egress: window.__veilEgress }));
    } catch (_) {}
    clearTimeout(timeout);
    finish();
  };
  window.addEventListener("pagehide", persist, { once: true });
  window.__veilGate = { allow: [], mark: MARK };
  window.__veilProbe = true;
  window.__veilEgress = [];

  const inputs = [...form.querySelectorAll("input, textarea")];
  const sentinel = (e) => {
    const t = (e.type || "").toLowerCase();
    if (t === "email") return MARK.toLowerCase() + "@probe.example";
    if (t === "tel") return "5555550100";
    if (t === "number") return "1";
    if (t === "url") return "https://probe.example/" + MARK;
    return MARK + "x1";
  };
  const set = (e, v) => {
    const proto = e.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const d = Object.getOwnPropertyDescriptor(proto, "value");
    if (d && d.set) d.set.call(e, v);
    else e.value = v;
    e.dispatchEvent(new Event("input", { bubbles: true }));
    e.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const saved = inputs.map((e) => e.value);
  window.__veilActiveProbe = { id, restore() {
    window.removeEventListener("pagehide", persist);
    inputs.forEach((e, i) => {
      if (e.value !== saved[i]) set(e, saved[i]);
    });
  }};
  for (const e of inputs) {
    if (e.type !== "submit" && e.type !== "button") {
      try {
        set(e, sentinel(e));
      } catch (_) {}
    }
  }
  const submit = form.querySelector("button[type=submit], button:not([type]), input[type=submit]");
  try {
    if (form.requestSubmit) form.requestSubmit(submit || undefined);
  } catch (_) {}
  try {
    if (submit) submit.click();
  } catch (_) {}
  try {
    form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
  } catch (_) {}

  await settled;
  return { found: true };
})()
