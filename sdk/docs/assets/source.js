// The source is included by MkDocs. Native disclosure and ordinary code work without JS.
const sources = new Map();

for (const file of document.querySelectorAll(".source-file")) {
  const code = file.querySelector("pre code");
  const pre = code.parentElement;
  const lines = code.textContent.split("\n");
  const toolbar = document.createElement("div");
  toolbar.className = "source-tools";
  const label = document.createElement("label");
  label.append("Jump to definition ");
  const select = document.createElement("select");
  select.add(new Option("Choose a symbol", ""));
  for (const symbol of file.dataset.symbols.split("|")) {
    const index = lines.findIndex(line => line.includes(symbol));
    if (index >= 0) select.add(new Option(symbol.split("(")[0], String(index + 1)));
  }
  label.append(select);
  const permalink = document.createElement("a");
  permalink.hidden = true;
  toolbar.append(label, permalink);
  pre.before(toolbar);
  pre.tabIndex = 0;
  pre.setAttribute("aria-label", file.querySelector("summary").textContent);

  function showLine(lineNumber) {
    const index = lineNumber - 1;
    if (!lines[index]) return;
    file.open = true;
    const mark = document.createElement("mark");
    mark.textContent = lines[index];
    mark.id = file.id + "-L" + lineNumber;
    code.replaceChildren(lines.slice(0, index).join("\n") + (index ? "\n" : ""), mark,
      "\n" + lines.slice(index + 1).join("\n"));
    pre.scrollTop += mark.getBoundingClientRect().top - pre.getBoundingClientRect().top - 35;
    select.value = String(lineNumber);
    permalink.href = "#" + mark.id;
    permalink.textContent = "Line " + lineNumber;
    permalink.hidden = false;
  }
  select.addEventListener("change", () => {
    if (select.value) showLine(Number(select.value));
    else {
      code.textContent = lines.join("\n");
      permalink.hidden = true;
      pre.scrollTop = 0;
    }
  });
  sources.set(file.id, showLine);
}

function openSourceLink() {
  const match = /^#([\w-]+)-L(\d+)$/.exec(location.hash);
  if (!match || !sources.has(match[1])) return;
  sources.get(match[1])(Number(match[2]));
  document.getElementById(match[1]).scrollIntoView({block:"start"});
}
openSourceLink();
window.addEventListener("hashchange", openSourceLink);
