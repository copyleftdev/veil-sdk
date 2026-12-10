// Installed on every new document before page scripts run (E08). Two jobs:
//  1. the static signal: record that the page added a submit/input listener, so measure.js can mark
//     a JS-intercepted sink unverifiable (window.__veilListeners).
//  2. egress observability + control: wrap fetch / XHR / sendBeacon / WebSocket so every outbound
//     request is recorded (window.__veilEgress), and can be BLOCKED — either wholesale during a
//     safe probe (window.__veilProbe), or selectively when the value is leaving for an origin the
//     grant did not authorize (window.__veilGate = {allow:[origin], mark:"<value>"}). Nothing is
//     blocked unless a probe or a gate is armed, so normal pages are unaffected.
(() => {
  const W = window;
  W.__veilListeners = { submit: false, input: false };
  W.__veilEgress = [];
  W.__veilProbe = false;
  W.__veilGate = null;

  const origin_of = (url) => {
    try {
      return new URL(url, location.href).origin;
    } catch (e) {
      return "null";
    }
  };
  const body_str = (b) => {
    if (b == null) return "";
    if (typeof b === "string") return b;
    try {
      if (b instanceof URLSearchParams) return b.toString();
      if (b instanceof FormData) {
        let s = "";
        for (const [k, v] of b) s += k + "=" + v + "&";
        return s;
      }
      return JSON.stringify(b);
    } catch (e) {
      return "";
    }
  };
  // Record an outbound request; return true if it should be blocked.
  const egress = (origin, method, payload) => {
    const g = W.__veilGate;
    const carried = !!(g && g.mark && payload.indexOf(g.mark) !== -1);
    W.__veilEgress.push({ origin, method, carried });
    if (W.__veilProbe) return true; // probe: reveal destinations, send nothing
    if (carried && !(g.allow || []).includes(origin)) {
      (g.blocked = g.blocked || []).push({ origin, method });
      return true; // enforce: the value is leaving for an unauthorized origin
    }
    return false;
  };

  const add = EventTarget.prototype.addEventListener;
  EventTarget.prototype.addEventListener = function (type, ...rest) {
    if (type === "submit") W.__veilListeners.submit = true;
    if (type === "input") W.__veilListeners.input = true;
    return add.call(this, type, ...rest);
  };

  const fetch0 = W.fetch;
  if (fetch0) {
    W.fetch = function (input, init) {
      const url = typeof input === "string" || input instanceof URL ? String(input) : (input && input.url) || "";
      const method = (init && init.method) || (input && input.method) || "GET";
      const body = (init && init.body) || "";
      if (egress(origin_of(url), String(method).toUpperCase(), String(url) + "\n" + body_str(body))) {
        return Promise.reject(new DOMException("blocked by VEIL", "SecurityError"));
      }
      return fetch0.apply(this, arguments);
    };
  }

  const xopen = XMLHttpRequest.prototype.open;
  const xsend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    this.__veil = { method: String(method || "GET").toUpperCase(), url: String(url || "") };
    return xopen.call(this, method, url, ...rest);
  };
  XMLHttpRequest.prototype.send = function (body) {
    const v = this.__veil || { method: "GET", url: "" };
    if (egress(origin_of(v.url), v.method, v.url + "\n" + body_str(body))) return;
    return xsend.call(this, body);
  };

  if (navigator.sendBeacon) {
    const beacon0 = navigator.sendBeacon.bind(navigator);
    navigator.sendBeacon = function (url, data) {
      if (egress(origin_of(url), "BEACON", String(url) + "\n" + body_str(data))) return false;
      return beacon0(url, data);
    };
  }

  const WS = W.WebSocket;
  if (WS) {
    const Wrapped = function (url, protocols) {
      if (egress(origin_of(url), "WS", String(url))) throw new DOMException("blocked by VEIL", "SecurityError");
      return protocols === undefined ? new WS(url) : new WS(url, protocols);
    };
    Wrapped.prototype = WS.prototype;
    Wrapped.CONNECTING = WS.CONNECTING;
    Wrapped.OPEN = WS.OPEN;
    Wrapped.CLOSING = WS.CLOSING;
    Wrapped.CLOSED = WS.CLOSED;
    W.WebSocket = Wrapped;
  }
})()
