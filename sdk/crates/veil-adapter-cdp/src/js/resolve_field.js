// Used in the same JS evaluation as measurement, probe setup, or the final write.
(target) => {
  const byName = (e) => e.getAttribute("aria-label") === target.field ||
    e.labels?.[0]?.textContent.trim() === target.field || e.name === target.field ||
    e.getAttribute("placeholder") === target.field;
  const el = [...document.querySelectorAll("input, textarea, select")].find(byName);
  if (target.handle == null) return el;
  const cache = window.__veilObserve;
  if (el && el.isConnected && cache && cache.documentId === target.document &&
      cache.nodes.get(target.handle) === el) return el;
  return null;
}
