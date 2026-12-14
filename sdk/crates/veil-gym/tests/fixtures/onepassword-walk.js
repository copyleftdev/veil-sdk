(() => {
  const form = document.querySelector("form");
  const field = form.querySelector("input");
  const main = document.querySelector("main");
  window.receipts = [];
  field.oninput = () => window.receipts.push(field.value);
  form.querySelector("button").onclick = () => {
    const received = field.value;
    form.remove();
    const open = document.createElement("button");
    open.textContent = "Open request";
    main.replaceChildren(open);
    open.onclick = () => {
      const heading = document.createElement("h1");
      const echo = document.createElement("p");
      const confirm = document.createElement("button");
      heading.textContent = "Review";
      echo.textContent = received;
      confirm.textContent = "Confirm";
      main.replaceChildren(heading, echo, confirm);
      window.reviewed = echo.textContent;
      confirm.onclick = () => main.replaceChildren("Complete");
    };
  };
  return true;
})()
