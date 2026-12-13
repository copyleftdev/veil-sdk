// Each diagram is a complete static image until its interactive version is ready.
const motionPreference = matchMedia("(prefers-reduced-motion: reduce)");
const bound = number => Math.max(0, Math.min(number, 1));

async function loadDrawing(figure) {
  const image = figure.querySelector("img");
  const response = await fetch(image.currentSrc || image.src);
  if (!response.ok) throw new Error("Diagram unavailable");
  const doc = new DOMParser().parseFromString(await response.text(), "image/svg+xml");
  if (doc.documentElement.localName !== "svg") throw new Error("Invalid diagram");
  const drawing = document.importNode(doc.documentElement, true);
  image.replaceWith(drawing);
  return drawing;
}

async function animateHandoff(figure) {
  const drawing = await loadDrawing(figure);
  const slider = figure.querySelector("input[type=range]");
  const caption = figure.querySelector("[data-phase]");
  const planes = drawing.querySelectorAll("[data-plane]");
  const labels = drawing.querySelectorAll("[data-labels], [data-guides]");
  const value = drawing.querySelector("[data-value]");
  const gate = drawing.querySelector("[data-gate]");
  const runs = {
    invoice: {
      caller: "MCP handle", recipient: "Billing API",
      phases: ["The agent calls invoice_status with a handle", "The gateway checks the billing contract", "Billing receives the credential. The agent sees paid."]
    },
    shipment: {
      caller: "MCP handle", recipient: "Shipping API",
      phases: ["The agent calls shipment_status with a handle", "The gateway checks the shipping contract", "Shipping receives the credential. The agent sees shipped."]
    },
    browser: {
      caller: "Model handle", recipient: "Browser field",
      phases: ["The model selects the case reference field", "The worker checks the form against the grant", "The field receives the private case reference."]
    }
  };
  const picker = figure.querySelector(".run-picker");
  const runTitle = figure.querySelector("[data-run-title]");
  const offsets = {model: 91, grant: 0, destination: -91};
  let run;

  function selectRun(input) {
    run = runs[input.value];
    runTitle.textContent = input.labels[0].textContent.trim();
    drawing.querySelector("[data-caller]").textContent = run.caller;
    drawing.querySelector("[data-recipient]").textContent = run.recipient;
    for (const symbol of drawing.querySelectorAll("[data-symbol]")) {
      symbol.style.display = symbol.dataset.symbol === input.value ? "inline" : "none";
    }
  }
  let frame = 0;
  let scrollFrame = 0;
  let progress = 1;
  let separation = 0;

  function positionLayers() {
    const opening = 1 - Math.pow(1 - bound(progress / 0.73), 3);
    for (const plane of planes) {
      const offset = offsets[plane.dataset.plane];
      plane.setAttribute("transform", "translate(0 " + offset * (1 - opening - separation) + ")");
    }
    for (const label of labels) label.style.opacity = bound((opening - 0.66) / 0.34);
    for (const group of drawing.querySelectorAll("[data-labels]")) {
      Array.from(group.children).forEach((item, i) => {
        item.setAttribute("transform", "translate(0 " + (i - 1) * 91 * separation + ")");
      });
    }
  }

  function render(next) {
    progress = next;
    positionLayers();
    gate.style.stroke = progress > 0.38 ? "#784987" : "#846a91";
    gate.style.strokeWidth = progress > 0.38 && progress < 0.76 ? "4" : "1.5";
    value.style.opacity = bound((progress - 0.73) / 0.16);
    const phase = progress < 0.38 ? 0 : progress < 0.76 ? 1 : 2;
    caption.textContent = run.phases[phase];
    slider.value = Math.round(progress * 100);
    slider.setAttribute("aria-valuetext", slider.value + "%, " + run.phases[phase]);
  }

  function play() {
    cancelAnimationFrame(frame);
    if (motionPreference.matches) {
      render(1);
      return;
    }
    const start = performance.now();
    function tick(now) {
      const progress = bound((now - start) / 3100);
      render(progress);
      if (progress < 1) frame = requestAnimationFrame(tick);
    }
    frame = requestAnimationFrame(tick);
  }

  picker.addEventListener("change", event => {
    observer.disconnect();
    selectRun(event.target);
    play();
  });
  slider.addEventListener("input", () => {
    observer.disconnect();
    cancelAnimationFrame(frame);
    render(Number(slider.value) / 100);
  });
  figure.querySelector("[data-replay]").addEventListener("click", play);
  selectRun(picker.querySelector(":checked"));
  picker.hidden = false;
  figure.querySelector(".film-controls").hidden = false;
  render(1);
  // Mobile readers reach the plate after the introduction. Start when it comes into view.
  const observer = new IntersectionObserver(entries => {
    if (entries[0].isIntersecting) {
      play();
      observer.disconnect();
    }
  }, {threshold: 0.35});
  observer.observe(figure);
  function trackScroll() {
    scrollFrame = 0;
    const box = figure.getBoundingClientRect();
    if (box.bottom < 0 || box.top > innerHeight) return;
    separation = motionPreference.matches ? 0 : 0.22 * bound(-box.top / box.height);
    positionLayers();
  }
  window.addEventListener("scroll", () => {
    if (!motionPreference.matches && !scrollFrame) scrollFrame = requestAnimationFrame(trackScroll);
  }, {passive:true});
  motionPreference.addEventListener("change", () => {
    if (motionPreference.matches) {
      cancelAnimationFrame(frame);
      separation = 0;
      render(1);
    }
  });
}

async function animateWalk(walk) {
  const figure = walk.querySelector(".signal");
  const drawing = await loadDrawing(figure);
  const headings = Array.from(walk.querySelectorAll(".chapter h2"));
  const frames = drawing.querySelectorAll("[data-frame]");
  const buttons = figure.querySelector(".signal-controls");
  const back = buttons.querySelector("[data-back]");
  const forward = buttons.querySelector("[data-forward]");
  const title = figure.querySelector("[data-title]");
  const counter = figure.querySelector("[data-counter]");
  const mobile = matchMedia("(max-width: 52rem)");
  let current = -1;
  let pendingFrame = 0;

  const links = headings.map((heading, index) => {
    const link = document.createElement("a");
    link.href = "#" + heading.id;
    link.textContent = String(index + 1);
    link.ariaLabel = "Chapter " + (index + 1) + ". " + heading.textContent;
    buttons.querySelector(".step-links").append(link);
    return link;
  });
  for (const path of drawing.querySelectorAll("defs > path")) path.setAttribute("pathLength", "1");
  for (const group of frames) {
    Array.from(group.children).forEach((line, index) => {
      line.style.setProperty("--delay", index * 330 + "ms");
    });
  }

  function select(index) {
    if (index === current) return;
    current = index;
    frames.forEach((group, i) => group.classList.toggle("active", i === index));
    links.forEach((link, i) => {
      if (i === index) link.setAttribute("aria-current", "step");
      else link.removeAttribute("aria-current");
    });
    title.textContent = headings[index].textContent;
    counter.textContent = "Chapter " + (index + 1) + " / " + headings.length;
    back.disabled = index === 0;
    forward.disabled = index === headings.length - 1;
  }

  function syncToReadingPosition() {
    pendingFrame = 0;
    const pinnedOnMobile = mobile.matches && getComputedStyle(figure).position === "sticky";
    const line = pinnedOnMobile ? figure.getBoundingClientRect().height + 42 : innerHeight * 0.36;
    let step = 0;
    headings.forEach((heading, i) => {
      if (heading.getBoundingClientRect().top <= line) step = i;
    });
    select(step);
  }
  function scheduleUpdate() {
    if (!pendingFrame) pendingFrame = requestAnimationFrame(syncToReadingPosition);
  }

  back.addEventListener("click", () => links[current - 1]?.click());
  forward.addEventListener("click", () => links[current + 1]?.click());
  buttons.hidden = false;
  walk.classList.add("kinetic");
  const resize = new ResizeObserver(() => {
    walk.style.setProperty("--stage-height", figure.offsetHeight + "px");
    scheduleUpdate();
  });
  resize.observe(figure);
  window.addEventListener("scroll", scheduleUpdate, {passive:true});
  window.addEventListener("resize", scheduleUpdate);
  // A deep link may have been positioned before the diagram finished loading.
  const anchor = headings.find(heading => "#" + heading.id === location.hash);
  if (anchor) {
    walk.style.setProperty("--stage-height", figure.offsetHeight + "px");
    anchor.scrollIntoView();
  }
  syncToReadingPosition();
}

const plate = document.querySelector(".plate");
const walk = document.querySelector(".walk");
if (plate) animateHandoff(plate).catch(() => {});
if (walk) animateWalk(walk).catch(() => {});
