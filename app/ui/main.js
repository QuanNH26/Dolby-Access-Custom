const SUB = {
  music: { Warm: "Fuller bass and softer treble.", Balanced: "A gentle bass lift and relaxed treble.", Detailed: "Close to the original, a little softer on top.", Off: "Original tone with steadier loudness." },
  movie: { Balanced: "Steadier loudness between quiet and loud scenes." },
  game: { Footsteps: "Steps and small details come forward, explosions step back.", Original: "Stereo stays as it is. Use it with 7.1 surround for direction only." },
  voice: { Clear: "Clearer speech with less rumble, boom and hiss.", Original: "Voices stay as they are, only loud peaks are caught." },
};
const db = v => { const r = Math.round(v * 10) / 10; return r === 0 ? "0 dB" : (r > 0 ? "+" : "\u2212") + Math.abs(r).toFixed(1) + " dB"; };
const avg = (v, a, b) => { const c = v.slice(a, b); return c.reduce((x, y) => x + y, 0) / c.length; };

let s = null, up = { stage: "", version: "", percent: 0 }, page = "sound", first = null, picked = null, toastTimer, shown = false;
const curve = new Curve($("curve"), v => { $("lo").textContent = db(avg(v, 0, 5)); $("md").textContent = db(avg(v, 6, 10)); $("hi").textContent = db(avg(v, 11, 15)); });
const curve2 = new Curve($("curve2"));

// ---- fixed parts
const win = window.__TAURI__.window.getCurrentWindow();
$("wmin").onclick = () => win.minimize(); $("wmax").onclick = () => win.toggleMaximize(); $("wclose").onclick = () => win.close();
for (const [id, label] of [["sound", "Sound"], ["devices", "Devices"], ["settings", "Settings"]]) $("tabs").append(el("button", { "data-id": id, onclick: () => go(id) }, label));
for (const id of Object.keys(NAMES)) $("modes").append(el("button", { class: "pick", "data-id": id, onclick: () => act("mode", { id }) }, icon(id, 22), NAMES[id]));
for (const [id, label] of [["system", "Automatic"], ["dark", "Dark"], ["light", "Light"]]) $("themes").append(el("button", { "data-id": id, onclick: () => act("setting", { id: "theme", value: id }) }, label));
$("dev").prepend(icon("headphones", 18));
$("dev").onclick = () => go("devices");
$("on").onclick = () => act("on", { on: !s.on });
$("compare").onclick = () => act("compare", { on: !s.compare });
$("sur").onclick = () => s.surround.on || s.surround.ready ? act("surround", { on: !s.surround.on }) : askSurround();
$("pill").onclick = $("verBtn").onclick = () => act("update");
$("repair").onclick = () => act("repair");
$("log").onclick = () => act("log"); $("winsound").onclick = () => act("sound-settings");
$("details").onclick = async () => { await navigator.clipboard.writeText(await invoke("details")); toast("Copied."); };
$("adv").onclick = () => { const o = $("advBox").hidden; $("advBox").hidden = !o; $("adv").setAttribute("aria-expanded", o); $("adv").querySelector("svg").style.transform = o ? "rotate(180deg)" : ""; if (o) $("advBox").scrollIntoView({ block: "end" }); };
document.querySelectorAll("[data-set]").forEach(b => b.onclick = () => act("setting", { id: b.dataset.set, on: b.getAttribute("aria-checked") !== "true" }));
$("use").onclick = () => act("setup", { id: picked });
$("abOff").onclick = () => act("compare", { on: true }); $("abOn").onclick = () => act("compare", { on: false });
$("done").onclick = () => { act("compare", { on: false }); first = null; go("sound"); };

function go(p) { page = p; render(); $(p).classList.remove("in"); void $(p).offsetWidth; $(p).classList.add("in"); $(p).scrollTop = 0; }
function toast(t) { const o = $("toast"); o.textContent = t; o.hidden = false; o.classList.remove("in"); void o.offsetWidth; o.classList.add("in"); clearTimeout(toastTimer); toastTimer = setTimeout(() => o.hidden = true, 2600 + t.length * 35); }

// ---- the strip under the title bar: one thing at a time, the most urgent first
let surAsk = false;
function askSurround() { surAsk = true; render(); }
function strip() {
  const n = $("note"), kids = [];
  const btn = (label, cls, f) => el("button", { class: "btn " + cls, onclick: f }, label);
  if (s.busy && !first) kids.push(el("div", { class: "spin" }), el("div", { class: "t" }, s.busy.text + (s.busy.text.endsWith(".") ? "" : "…")));
  else if (s.ask) kids.push(icon("headphones", 20), el("div", { class: "t" }, el("b", {}, s.ask.name), " ", el("span", { class: "mu" }, "just connected. Use sound modes with these headphones?")),
    btn("Not now", "bare", () => act("not-now")), btn("Use sound modes", "pri", () => act("device", { id: s.ask.guid, on: true })));
  else if (surAsk) kids.push(el("div", { class: "t" }, el("b", {}, "7.1 surround needs a virtual sound card."), " ", el("span", { class: "mu" }, "Vellotone downloads VB-CABLE (1 MB, free) from vb-audio.com and installs it. Windows asks for permission once.")),
    btn("Not now", "bare", () => { surAsk = false; render(); }), btn("Download and install", "pri", () => { surAsk = false; act("surround", { on: true }); }));
  else if (s.paused && page === "sound") kids.push(el("div", { class: "t" }, s.paused + " ", el("span", { class: "mu" }, "Two effects at once would sound wrong.")), btn("Windows sound settings", "", () => act("sound-settings")));
  const sig = kids.map(k => k.textContent).join("|");
  n.hidden = !kids.length || !!first;
  if (n.dataset.sig !== sig) { n.dataset.sig = sig; n.replaceChildren(...kids); n.classList.remove("in"); void n.offsetWidth; n.classList.add("in"); }
}

function sound() {
  const live = s.on && !s.compare && !s.paused, no = !s.device;
  $("title").textContent = no ? "No headphones" : !s.on ? "Sound modes off" : titleOf(s.profile, s.tone);
  $("sub").textContent = no ? "Connect your headphones and Vellotone picks them up." : !s.on ? "You hear " + s.device.name + " as it is." : s.compare ? "You are hearing the original sound."
    : s.paused ? "Paused for now. You hear Windows Spatial sound." : SUB[s.profile][s.tone];
  $("compare").hidden = !s.on || !!s.paused; $("compare").textContent = s.compare ? "Back to " + NAMES[s.profile] : "Hear original"; $("compare").setAttribute("aria-pressed", s.compare);
  $("onText").textContent = s.on ? "On" : "Off"; $("on").setAttribute("aria-checked", s.on); $("on").disabled = no || !!s.busy;
  for (const b of $("modes").children) { b.setAttribute("aria-pressed", s.on && s.profile === b.dataset.id); b.disabled = no; }
  const seg = $("tones").querySelector(".seg"), choice = TONES[s.profile];
  if (seg.dataset.of !== s.profile) { seg.dataset.of = s.profile; seg.replaceChildren(...choice.map(t => el("button", { "data-id": t, onclick: () => act("mode", { id: s.profile, tone: t }) }, t))); }
  for (const b of seg.children) b.setAttribute("aria-pressed", s.tone === b.dataset.id);
  $("tones").hidden = choice.length < 2; $("toneNote").hidden = choice.length > 1; $("toneNote").textContent = NAMES[s.profile] + " uses one tone, " + choice[0] + ".";
  curve.show(live ? curveOf(s.profile, s.tone) : ZERO, live);
  $("curve").setAttribute("aria-label", "Tone curve of " + $("title").textContent);
  // 7.1
  $("sur").setAttribute("aria-checked", s.surround.on); $("sur").disabled = !!s.busy;
  const a = $("apps"); a.hidden = !s.surround.on;
  if (s.surround.on) {
    const sig = JSON.stringify([s.surround.apps, s.surround.note]);
    if (a.dataset.sig !== sig) {
      a.dataset.sig = sig;
      a.replaceChildren(el("span", { class: "mu" }, s.surround.note ? s.surround.note[0].toUpperCase() + s.surround.note.slice(1) + "." : s.surround.apps.length ? "Play in 7.1:" : "Start a film or a game and it shows up here, so you can send it to 7.1."),
        ...s.surround.apps.map(p => el("button", { class: "chip", "aria-pressed": p.surround, title: p.exe, onclick: () => act("app", { id: p.exe, on: !p.surround }) }, p.name)));
    }
  }
}

function devices() {
  const list = $("devs"), sig = JSON.stringify([s.devices, !!s.busy, s.busy?.guid]);
  if (list.dataset.sig === sig) return;
  const keep = document.activeElement?.dataset?.dev; list.dataset.sig = sig;
  list.replaceChildren(...s.devices.map(d => {
    const mem = titleOf(d.profile, d.tone), wait = s.busy?.guid === d.guid;
    const note = wait ? "Setting up. Sound may pause for a moment." : d.on ? "Remembers " + mem
      : d.kind !== "headphones" ? (d.makerFx ? "Shapes its own sound (" + d.makerFx + "). That is replaced while sound modes are on." : "Sound modes are made for headphones, but you can try them here.") : "Sound modes are off for these headphones.";
    return el("div", { class: "dev" + (d.connected ? "" : " off") }, icon(d.kind, 28),
      el("div", {}, el("div", { class: "n" }, el("b", {}, d.name), d.default ? el("span", { style: "color:var(--ok)" }, "Playing now") : d.connected ? null : el("span", { class: "mu" }, "Not connected")), el("div", { class: "mu", style: "margin-top:2px" }, note)),
      el("button", { class: "sw", role: "switch", "aria-checked": d.on, "aria-label": "Sound modes on " + d.name, "data-dev": d.guid, onclick: () => act("device", { id: d.guid, on: !d.on }), ...(s.busy ? { disabled: "" } : {}) }));
  }));
  if (keep) list.querySelector(`[data-dev="${keep}"]`)?.focus();
}

const PILL = { available: () => "Update " + up.version, downloading: () => "Downloading " + up.percent + "%", ready: () => "Restart to update", installing: () => "Restarting…", failed: () => "Update failed. Retry" };
function updates() {
  const t = PILL[up.stage], p = $("pill");
  p.hidden = !t || !!first; p.classList.toggle("solid", ["available", "ready"].includes(up.stage));
  p.querySelector("span").textContent = t ? t() : ""; p.querySelector("i").style.width = up.stage === "downloading" ? up.percent + "%" : "0";
  $("ver").textContent = s.version; $("verNote").textContent = up.stage && up.stage !== "checking" ? up.version + " is available" : "";
  $("verBtn").textContent = up.stage === "checking" ? "Checking…" : t ? t() : "Check for updates"; $("verBtn").disabled = ["checking", "downloading", "installing"].includes(up.stage);
}

function firstRun() {
  const choose = first === "choose"; $("choose").hidden = !choose; $("hear").hidden = choose;
  if (!choose) {
    const live = s.on && !s.compare; curve2.show(live ? curveOf(s.profile, s.tone) : ZERO, live);
    $("abOn").setAttribute("aria-pressed", !s.compare); $("abOff").setAttribute("aria-pressed", s.compare); return;
  }
  const phones = s.devices.filter(d => d.connected && d.kind === "headphones"), list = phones.length ? phones : s.devices.filter(d => d.connected && d.default);
  if (!list.some(d => d.guid === picked)) picked = (list.find(d => d.default) || list[0])?.guid || null;
  $("fTitle").textContent = phones.length ? "Found your headphones" : "Connect your headphones";
  $("fText").textContent = phones.length ? "Pick where you want sound modes. You can change this later." : list.length ? "They show up here by themselves. Or go on with what is playing now." : "They show up here by themselves.";
  const sig = JSON.stringify([list, picked, !!s.busy]);
  if ($("fList").dataset.sig !== sig) {
    $("fList").dataset.sig = sig;
    $("fList").replaceChildren(...list.map(d => el("button", { role: "radio", "aria-checked": d.guid === picked, onclick: () => { picked = d.guid; render(); }, ...(s.busy ? { disabled: "" } : {}) },
      icon(d.kind, 26), el("span", {}, el("b", {}, d.name), el("small", {}, d.default ? "Playing now" : "Connected")), el("i"))));
  }
  $("fGo").hidden = !list.length; $("use").disabled = !!s.busy;
  $("use").textContent = s.busy ? "Setting up…" : phones.length ? "Use these headphones" : "Use this device";
  $("useNote").textContent = s.busy ? s.busy.text + (s.busy.text.endsWith(".") ? "" : "…") : "Windows asks for permission once. Sound may pause for a few seconds.";
}

function render() {
  if (!s?.version) return;   // the app is still starting
  paint(s.settings.theme);
  if (!s.onboarded) first = "choose"; else if (first === "choose") first = "hear";
  $("tabs").hidden = $("dev").hidden = !!first;
  $("dev").querySelector("span").textContent = s.device?.name || "No headphones";
  for (const b of $("tabs").children) if (b.dataset.id === page) b.setAttribute("aria-current", "page"); else b.removeAttribute("aria-current");
  for (const id of ["sound", "devices", "settings"]) $(id).hidden = !!first || page !== id;
  $("first").hidden = !first;
  strip(); updates();
  if (first) firstRun(); else { sound(); devices(); }
  document.querySelectorAll("[data-set]").forEach(b => b.setAttribute("aria-checked", !!s.settings[b.dataset.set]));
  for (const b of $("themes").children) b.setAttribute("aria-pressed", s.settings.theme === b.dataset.id);
  if (!shown) { shown = true; requestAnimationFrame(() => invoke("drawn")); }
}


listen("state", e => { s = e.payload; render(); });
listen("update", e => { up = e.payload; render(); });
listen("toast", e => toast(e.payload));
Promise.all([ready, invoke("state").then(v => s = v), invoke("update_state").then(v => up = v)]).then(render);
