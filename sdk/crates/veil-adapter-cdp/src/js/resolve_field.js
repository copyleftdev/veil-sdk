// Used in the same JS evaluation as measurement, probe setup, or the final write.
(target) => {
  if (!target.field) return null;
  const matches = [...document.querySelectorAll("input, textarea, select")].filter(e =>
    controlName(e) === target.field || e.name === target.field || e.getAttribute("placeholder") === target.field);
  if (matches.length !== 1) return null;
  const el = matches[0];
  if (target.handle == null) return el;
  const cache = window.__veilObserve;
  if (el.isConnected && cache && cache.documentId === target.document &&
      cache.nodes.get(target.handle) === el) return el;
  return null;
}
