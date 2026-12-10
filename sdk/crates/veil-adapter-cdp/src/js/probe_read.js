// The dynamic sink probe: read live evidence or the matching pagehide snapshot.
(() => {
  const id = __PROBE_ID__;
  const current_url = location.href;
  const active = window.__veilActiveProbe;
  let egress = [];
  let navigated = false;
  if (active && active.id === id) {
    egress = window.__veilEgress.slice();
    try {
      active.restore();
    } finally {
      delete window.__veilActiveProbe;
      window.__veilProbe = false;
      window.__veilGate = null;
    }
    navigated = current_url !== __START_URL__;
  } else {
    try {
      const snapshot = JSON.parse(sessionStorage.getItem("__veilSnapshot"));
      if (snapshot && snapshot.id === id) {
        egress = snapshot.egress;
        navigated = true;
        sessionStorage.removeItem("__veilSnapshot");
      }
    } catch (_) {}
  }
  const origins = [...new Set(egress.filter((x) => x && x.carried).map((x) => x.origin))];
  if (origins.length === 1) {
    const c = egress.find((x) => x && x.carried);
    return { verdict: "verified", origin: origins[0], method: ((c && c.method) || "get").toLowerCase(), current_url };
  }
  if (origins.length > 1) {
    return { verdict: "unprovable", origin: origins.join(","), method: "get", current_url };
  }
  if (navigated || egress.length > 0) {
    return { verdict: "client_side", origin: "", method: "get", current_url };
  }
  return { verdict: "unprovable", origin: "", method: "get", current_url };
})()
