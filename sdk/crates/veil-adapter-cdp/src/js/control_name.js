// Names for native form controls in the current document. Normalize label whitespace
// and use the selected option when another select is embedded in a label.
(el) => {
  const clean = text => (text || "").trim().replace(/\s+/g, " ");
  const content = node => {
    if (node.nodeType === Node.TEXT_NODE) return node.textContent;
    if (node === el || node.nodeType !== Node.ELEMENT_NODE) return "";
    if (node.tagName === "SELECT") return [...node.selectedOptions].map(o => o.label).join(" ");
    if (node.matches("script,style,input,textarea")) return "";
    return [...node.childNodes].map(content).join("");
  };
  const references = (el.getAttribute("aria-labelledby") || "").split(/\s+/)
    .map(id => id && el.ownerDocument.getElementById(id)).filter(Boolean);
  const referenced = clean(references.map(node => node.getAttribute("aria-label") || content(node)).join(" "));
  if (referenced) return referenced;
  const aria = clean(el.getAttribute("aria-label"));
  if (aria) return aria;
  const labels = clean([...(el.labels || [])].map(content).join(" "));
  if (labels) return labels;
  if (el.matches("button,a,[role=button]")) return clean(el.textContent || el.value);
  if (el.matches("input[type=submit],input[type=button]")) return clean(el.value);
  return clean(el.getAttribute("placeholder") || el.title || el.name);
}
