// The only source of the canary is the value the worker delivered to the field.
({ row, delay, count }) => {
  const field = document.querySelector("input");
  const next = document.querySelector("button");
  const rows = Array.from({ length: count }, () => {
    const item = document.createElement("div");
    item.textContent = "Available";
    document.body.append(item);
    return item;
  });
  const target = rows[row];
  const preview = document.querySelector("[aria-label=Preview]");
  const receipts = window.receipts = [];
  field.addEventListener("input", () => {
    receipts.push(field.value);
    target.textContent = field.value;
    preview.value = field.value;
  });
  const samples = window.samples = [];
  let turn = 0;
  let cached;
  next.onclick = () => {
    turn++;
    if (turn === 1) {
      cached = field.value;
      field.value = "";
      preview.value = "";
      target.textContent = "Available";
    }
    if (turn === delay) target.textContent = cached;
    if (turn === delay + 1) {
      document.title = target.textContent;
      target.textContent = "Available";
    }
    if (turn === delay + 2) {
      cached = document.title;
      document.title = "Queue";
    }
    if (turn === delay + 3) field.setAttribute("aria-label", cached);
    samples.push([target.textContent, document.title, field.getAttribute("aria-label")]);
  };
  return true;
}
