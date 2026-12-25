const curve = new Curve($("curve"));
let s = null, up = { stage: "" };

for (const id of Object.keys(NAMES)) $("modes").append(el("button", { class: "pick", "data-id": id, onclick: () => act("mode", { id }) }, NAMES[id]));
$("on").onclick = () => act("on", { on: !s.on });
$("open").onclick = () => act("open");
$("yes").onclick = () => act("device", { id: s.ask.guid, on: true });
$("no").onclick = () => act("not-now");

function render() {
  if (!s?.version) return;   // the app is still starting
  paint(s.settings.theme);
  const live = s.on && !s.compare && !s.paused;
  $("q").hidden = !s.ask; $("normal").style.display = s.ask ? "none" : "contents";
  $("qName").textContent = s.ask?.name || "";
  $("name").textContent = s.device?.name || "No headphones connected";
  $("on").setAttribute("aria-checked", s.on); $("on").disabled = !s.device || !!s.busy;
  for (const b of $("modes").children) { b.setAttribute("aria-pressed", s.on && s.profile === b.dataset.id); b.disabled = !s.device; }
  $("foot").textContent = s.busy ? "Setting up…" : s.paused ? "Paused" : up.stage === "ready" ? "Update is ready" : "Version " + s.version;
  $("foot").title = s.paused || "";
  curve.show(live ? curveOf(s.profile, s.tone) : ZERO, live);
}
listen("state", e => { s = e.payload; render(); });
listen("update", e => { up = e.payload; render(); });
Promise.all([ready, invoke("state").then(v => s = v), invoke("update_state").then(v => up = v)]).then(render);
