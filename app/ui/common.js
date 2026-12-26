// Shared by the window and the tray panel: talking to the app, the tone curve, icons.
const { invoke } = window.__TAURI__.core, { listen } = window.__TAURI__.event;
const $ = id => document.getElementById(id);
const act = (what, args = {}) => invoke("act", { what, ...args }).catch(e => console.error(e));
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

const NAMES = { music: "Music", movie: "Movie", game: "Game", voice: "Voice" };
const TONES = { music: ["Detailed", "Balanced", "Warm", "Off"], movie: ["Balanced"], game: ["Footsteps", "Original"], voice: ["Clear", "Original"] };
const titleOf = (profile, tone) => NAMES[profile] + (profile === "movie" || tone === "Off" || tone === "Original" ? "" : ", " + tone);
const ICONS = {
  music: "M9 18V6l11-2v12M9 18a3 3 0 1 1-3-3 3 3 0 0 1 3 3zM20 16a3 3 0 1 1-3-3 3 3 0 0 1 3 3z",
  movie: "M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM8 5v14M16 5v14M3 12h5M16 12h5",
  game: "M7 8h10a5 5 0 0 1 5 5.5c-.3 3.5-3.5 4.5-5.5 2L15 14H9l-1.5 1.5c-2 2.5-5.2 1.5-5.5-2A5 5 0 0 1 7 8zM7 10.5v2M6 11.5h2M16.5 11.5h.01",
  voice: "M12 4a3 3 0 0 1 3 3v4a3 3 0 0 1-6 0V7a3 3 0 0 1 3-3zM6 11a6 6 0 0 0 12 0M12 17v3",
  headphones: "M4 15v-3a8 8 0 0 1 16 0v3M5 14h.5a2 2 0 0 1 2 2v2.5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V16a2 2 0 0 1 2-2zM18.5 14h.5a2 2 0 0 1 2 2v2.5a2 2 0 0 1-2 2h-.5a2 2 0 0 1-2-2V16a2 2 0 0 1 2-2z",
  speakers: "M7 3h10a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM12 7h.01M12 18a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z",
};
ICONS.other = ICONS.speakers;
const SVG = "http://www.w3.org/2000/svg";
const LOGO = '<path d="M4.5 7 14.2 24.4a2 2 0 0 0 3.6 0L27.5 7" stroke-width="4"/><path d="M12.2 7 15.2 12.8a.9.9 0 0 0 1.6 0L19.8 7" stroke-width="3.4"/>';

function icon(name, size) {
  const s = document.createElementNS(SVG, "svg"), p = document.createElementNS(SVG, "path");
  for (const [k, v] of Object.entries({ class: "ic", width: size, height: size, viewBox: "0 0 24 24", "aria-hidden": "true" })) s.setAttribute(k, v);
  p.setAttribute("d", ICONS[name] || ICONS.other); s.append(p);
  return s;
}
/** el("button", {class, onclick, aria-…}, child, child…); text children are never read as HTML */
function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) if (k.startsWith("on")) e.addEventListener(k.slice(2), v); else if (v !== undefined && v !== null) e.setAttribute(k, v);
  e.append(...kids.filter(k => k !== null && k !== undefined));
  return e;
}
document.querySelectorAll("svg[data-logo]").forEach(s => { s.innerHTML = LOGO; });

const F = [25, 40, 63, 100, 160, 250, 400, 630, 1000, 1600, 2500, 4000, 6300, 10000, 16000], ZERO = F.map(() => 0);
const XS = [0, ...F.map(f => Math.log(f / 20) / Math.log(1000) * 1000), 1000];
let CURVES = {};
const ready = invoke("curves").then(l => { for (const c of l) CURVES[c.profile + "/" + c.tone] = c.db; });
const curveOf = (profile, tone) => CURVES[profile + "/" + tone] || CURVES[profile + "/" + TONES[profile]?.[0]] || ZERO;

// deep cuts are drawn less deep, so that they stay in the picture
const depth = d => d > -3 ? d : -3 - 2.2 * (1 - Math.exp((d + 3) / 2.2));
function path(v, k) {
  const y = [v[0], ...v, v[v.length - 1]].map(d => 90 - depth(d) * k * 24);
  let d = "M0 " + y[0].toFixed(1);
  for (let i = 0; i < XS.length - 1; i++) {
    const a = Math.max(0, i - 1), b = Math.min(XS.length - 1, i + 2);
    d += "C" + [XS[i] + (XS[i + 1] - XS[a]) / 6, y[i] + (y[i + 1] - y[a]) / 6, XS[i + 1] - (XS[b] - XS[i]) / 6, y[i + 1] - (y[b] - y[i]) / 6, XS[i + 1], y[i + 1]].map(n => n.toFixed(1)).join(" ");
  }
  return d;
}
/** Draws the tone curve into an <svg class="curve"> and glides to new values. `onstep` gets the values of every frame. */
class Curve {
  constructor(svg, onstep) {
    svg.setAttribute("viewBox", "0 0 1000 220"); svg.setAttribute("preserveAspectRatio", "none"); svg.setAttribute("role", "img");
    svg.innerHTML = '<path class="zero" d="M0 90H1000"/><path class="c3"/><path class="c2"/><path class="c1"/>';
    [this.c3, this.c2, this.c1] = svg.querySelectorAll("path:not(.zero)");
    this.svg = svg; this.onstep = onstep; this.now = ZERO; this.to = null; this.draw();
  }
  draw() { this.c1.setAttribute("d", path(this.now, 1)); this.c2.setAttribute("d", path(this.now, .62)); this.c3.setAttribute("d", path(this.now, .3)); this.onstep?.(this.now); }
  show(to, active) {
    this.svg.classList.toggle("idle", !active);
    if (this.to && to.every((v, i) => v === this.to[i])) return;
    const first = !this.to, from = this.now, t0 = performance.now();
    this.to = to; cancelAnimationFrame(this.raf);
    if (first || calm() || document.hidden) { this.now = to; return this.draw(); }
    const step = t => { const p = Math.min(1, (t - t0) / 460), e = 1 - (1 - p) ** 3; this.now = from.map((v, i) => v + (to[i] - v) * e); this.draw(); if (p < 1) this.raf = requestAnimationFrame(step); };
    this.raf = requestAnimationFrame(step);
  }
}

let theme = "system";
const lightSystem = matchMedia("(prefers-color-scheme: light)");
function paint(t) { theme = t || "system"; document.documentElement.classList.toggle("light", theme === "light" || (theme === "system" && lightSystem.matches)); }
lightSystem.addEventListener("change", () => paint(theme));
document.addEventListener("contextmenu", e => e.preventDefault());
