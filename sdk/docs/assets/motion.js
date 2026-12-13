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
// The source stays in reading order when scripting is unavailable or the viewport is short.
async function animateGatewayTrace(trace) {
  const stage = trace.querySelector(".trace-stage");
  const diagram = await loadDrawing(trace.querySelector(".trace-map"));
  const steps = Array.from(trace.querySelectorAll(".trace-steps li"));
  const controls = trace.querySelector(".trace-controls");
  const registers = trace.querySelector(".trace-registers");
  const labels = ["Calls", "Lock", "Read", "Commit", "Send"];
  const units = Array.from(diagram.querySelectorAll("[data-unit]"));
  const wire = diagram.querySelector("[data-trace-wire]");
  const bit = diagram.querySelector("[data-spent]");
  const waitTrack = diagram.querySelector("[data-wait-track]");
  const markers = diagram.querySelector("[data-processes]");
  const calls = [wire, waitTrack].map((path, i) => ({
    path, length: path.getTotalLength(), marker: markers.children[i]
  }));
  let pending = 0;
  let active = -1;

  function scrollStep(index) {
    const top = scrollY + trace.getBoundingClientRect().top;
    window.scrollTo(0, top + (trace.offsetHeight - stage.offsetHeight) * index / (steps.length - 1));
  }

  const buttons = steps.map((step, i) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = labels[i];
    button.setAttribute("aria-label", labels[i] + ". " + step.querySelector("h3").textContent);
    button.addEventListener("click", () => scrollStep(i));
    controls.append(button);
    return button;
  });

  function render() {
    pending = 0;
    if (!trace.classList.contains("is-pinned")) return;
    const distance = trace.offsetHeight - stage.offsetHeight;
    const progress = bound(-trace.getBoundingClientRect().top / distance) * (steps.length - 1);
    const index = Math.round(progress);
    const camera = motionPreference.matches ? index : progress;
    const width = Math.min(870, 244 * diagram.clientWidth / diagram.clientHeight);
    const start = -20;
    const end = 1320 - width;
    diagram.setAttribute("viewBox", [start + (end - start) * camera / (steps.length - 1), 0, width, 244].join(" "));
    const advance = camera / (steps.length - 1);
    // B reaches the writer at step 1 and cannot inspect the row until A commits.
    const waiting = .30 * bound(camera) + .70 * bound(camera - 3);
    calls.forEach(({path, length, marker}, i) => {
      const point = path.getPointAtLength(length * (i === 0 ? advance : waiting));
      marker.setAttribute("transform", "translate(" + point.x + " " + point.y + ")");
    });
    wire.style.strokeDasharray = advance + " 1";
    units.forEach((unit, i) => {
      const lift = 13 * Math.max(0, 1 - Math.abs(camera - i));
      unit.querySelector(".tx-lift").setAttribute("transform", "translate(0 " + -lift + ")");
    });
    if (index === active) return;
    active = index;
    diagram.classList.toggle("writer-held", index === 1 || index === 2);
    registers.classList.toggle("grant-spent", index >= 3);
    units.forEach((unit, i) => unit.classList.toggle("current-unit", i === index));
    steps.forEach((step, i) => { step.hidden = i !== index; });
    buttons.forEach((button, i) => {
      if (i === index) button.setAttribute("aria-current", "step");
      else button.removeAttribute("aria-current");
    });
    registers.querySelector("[data-a]").textContent = steps[index].dataset.a;
    registers.querySelector("[data-b]").textContent = steps[index].dataset.b;
    registers.querySelector("[data-bit]").textContent = bit.textContent = index >= 3 ? "1" : "0";
  }

  function schedule() {
    if (!pending) pending = requestAnimationFrame(render);
  }

  function layout() {
    // Reserve room for the longest caption so changing steps never moves the camera.
    steps.forEach(step => { step.hidden = false; });
    const list = trace.querySelector(".trace-steps");
    trace.classList.add("is-pinned");
    controls.hidden = registers.hidden = false;
    list.style.minHeight = "";
    const height = Math.max(...steps.map(step => step.offsetHeight));
    list.style.minHeight = height + "px";
    steps.forEach((step, i) => { step.hidden = i !== 0; });
    const fits = stage.offsetHeight <= innerHeight - 8;
    trace.classList.toggle("is-pinned", fits);
    controls.hidden = registers.hidden = !fits;
    markers.style.display = fits ? "inline" : "none";
    active = -1;
    if (fits) {
      trace.style.setProperty("--trace-height", stage.offsetHeight + "px");
      render();
    } else {
      steps.forEach(step => { step.hidden = false; });
      list.style.minHeight = "";
      diagram.setAttribute("viewBox", "0 0 1300 244");
      wire.style.strokeDasharray = "";
      bit.textContent = "1";
      units.forEach(unit => unit.querySelector(".tx-lift").removeAttribute("transform"));
    }
  }

  layout();
  document.fonts.ready.then(layout);
  window.addEventListener("resize", layout);
  window.addEventListener("scroll", schedule, {passive:true});
  motionPreference.addEventListener("change", schedule);
}

const trace = document.querySelector(".execution-trace");
if (trace) animateGatewayTrace(trace).catch(() => {});
