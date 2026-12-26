// Opens the pages with a stand-in for the app and saves pictures of every state. node app/tests/ui.cjs [folder]   (needs Playwright)
const { chromium } = require("playwright"), path = require("path"), fs = require("fs");
const out = process.argv[2] || path.join(__dirname, "shots"), ui = path.join(__dirname, "../ui");
fs.mkdirSync(out, { recursive: true });
const dev = (guid, name, x = {}) => ({ guid, name, kind: "headphones", connected: true, default: false, on: true, profile: "music", tone: "Warm", makerFx: "", ...x });
const studio = dev("a", "UGREEN Studio Pro", { default: true }), max = dev("b", "UGREEN HiTune Max5c", { connected: false, tone: "Balanced" }), spk = dev("c", "Speakers (Realtek(R) Audio)", { kind: "speakers", on: false, makerFx: "Nahimic" });
const base = { version: "2.0.0", onboarded: true, on: true, compare: false, paused: "", device: studio, profile: "music", tone: "Warm", devices: [studio, max, spk], ask: null, busy: null,
  surround: { on: false, ready: true, apps: [], note: "" }, settings: { start: true, ask: true, auto: true, theme: "dark" } };
const cur = JSON.parse(fs.readFileSync(path.join(__dirname, "curves.json"), "utf8"));
const shots = {
  sound: {}, light: { settings: { ...base.settings, theme: "light" } }, off: { on: false }, compare: { compare: true }, game: { profile: "game", tone: "Footsteps" }, gameOriginal: { profile: "game", tone: "Original" }, voice: { profile: "voice", tone: "Clear" }, movie: { profile: "movie", tone: "Balanced", surround: { on: true, ready: true, note: "", apps: [{ exe: "C:\\x\\chrome.exe", name: "Chrome", surround: true }, { exe: "C:\\x\\vlc.exe", name: "VLC", surround: false }] } },
  ask: { ask: dev("d", "Sony WH-1000XM5") }, busy: { busy: { text: "Installing the sound engine", percent: 20, guid: "a" } }, paused: { paused: "Windows Spatial sound is on for these headphones, so sound modes are paused." }, none: { device: null, on: false },
  devices: { _page: "devices" }, devicesLight: { _page: "devices", settings: { ...base.settings, theme: "light" } }, settings: { _page: "settings" }, first: { onboarded: false, on: false }, firstNone: { onboarded: false, on: false, device: null, devices: [] }, hear: { onboarded: false, on: false, _then: { onboarded: true } },
};
(async () => {
  const b = await chromium.launch(); let bad = 0;
  const run = async (file, name, st, size, up = {}) => {
    const p = await b.newPage({ viewport: size, deviceScaleFactor: 1 });
    p.on("pageerror", e => { bad++; console.log(name, "ERROR", e.message); });
    await p.addInitScript(([s, c, u]) => {
      const L = {}; window.__calls = [];
      window.__TAURI__ = { core: { invoke: async (n, a) => { window.__calls.push([n, a]); return n === "curves" ? c : n === "state" ? s : n === "update_state" ? u : null; } }, event: { listen: async (n, f) => { L[n] = f; } }, window: { getCurrentWindow: () => ({}) } };
      window.__emit = (n, v) => L[n]({ payload: v });
    }, [{ ...base, ...st }, cur, { stage: "", version: "", percent: 0, ...up }]);
    await p.goto("file://" + path.join(ui, file));
    await p.waitForTimeout(150);
    if (st._then) { await p.evaluate(v => window.__emit("state", v), { ...base, ...st, ...st._then }); await p.waitForTimeout(700); }
    if (st._page) await p.click(`#tabs [data-id=${st._page}]`);
    await p.waitForTimeout(350);
    const wide = await p.evaluate(() => document.documentElement.scrollWidth > innerWidth || [...document.querySelectorAll("main:not([hidden]) *")].some(e => e.checkVisibility() && e.getBoundingClientRect().right > innerWidth + 1 && !e.closest("svg")));
    if (wide) { bad++; console.log(name, "is wider than the window"); }
    await p.screenshot({ path: path.join(out, name + ".png") }); await p.close();
  };
  for (const [n, st] of Object.entries(shots)) await run("index.html", n, st, { width: 1040, height: 740 }, n === "sound" ? { stage: "ready", version: "2.1.0" } : n === "light" ? { stage: "downloading", version: "2.1.0", percent: 43 } : {});
  await run("index.html", "small", { surround: shots.movie.surround, profile: "music" }, { width: 760, height: 600 }, { stage: "ready", version: "2.1.0" });
  await run("panel.html", "panel", {}, { width: 340, height: 400 });
  await run("panel.html", "panelAsk", { ask: dev("d", "Sony WH-1000XM5"), settings: { ...base.settings, theme: "light" } }, { width: 340, height: 400 });
  await b.close();
  console.log(bad ? bad + " problems" : "all pages fine"); process.exit(bad ? 1 : 0);
})();
