// Second half of windows.ps1: works the app's own window like a person and compares what the headphones receive.
const { chromium } = require("playwright-core"), { spawn, spawnSync, execFileSync } = require("child_process"), fs = require("fs"), http = require("http"), path = require("path");
const { HP, LISTEN, OUT, NEXT_SETUP, TEST_KEY, T, LOCALAPPDATA, APPDATA } = process.env;
const EXE = path.join(LOCALAPPDATA, "Vellotone/vellotone.exe"), CFG = "C:/Program Files/EqualizerAPO/config/";
let bad = 0;
const check = (what, ok, detail = "") => { if (!ok) bad++; console.log(ok ? "  ok   " : "  FAIL ", what, detail); };
/** One failing part does not hide the others. */
const part = async (name, f) => { console.log("\n== " + name); try { await f(); } catch (e) { check(name, false, e.message.split("\n").slice(0, 4).join(" / ")); } };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const read = f => { try { return fs.readFileSync(f, "utf8"); } catch { return ""; } };
const until = async (f, ms = 20000) => { const e = Date.now() + ms; for (;;) { try { const v = await f(); if (v) return v; } catch {} if (Date.now() > e) return null; await sleep(250); } };
const listen = (...a) => { try { return hear(...a); } catch (e) { console.log("  (again:", e.message + ")"); spawnSync("powershell", ["-Command", "Start-Sleep 2"]); return hear(...a); } };
const hear = (...a) => { const r = spawnSync(LISTEN, a.map(String), { encoding: "utf8" }); if (r.status !== 0) throw new Error(`listen ${a.join(" ")}: ${r.stdout} ${r.stderr}`.replace(/\s+/g, " ")); return r.stdout.trim(); };
const levels = t => t.split(" ").map(Number);
const sign = f => execFileSync("pwsh", ["-NoProfile", "-Command", `$env:TAURI_SIGNING_PRIVATE_KEY = $null; tauri signer sign -f '${TEST_KEY}' -p '' '${f}'`], { stdio: ["ignore", "ignore", "pipe"] });
/** Closes the app and waits for its page processes too, or the next start would not listen on the debugging port. */
const quit = () => until(() => { spawnSync(EXE, ["--quit"]); return !spawnSync("powershell", ["-Command", "(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Where-Object CommandLine -like '*quannh26.vellotone*').Count"], { encoding: "utf8" }).stdout.match(/[1-9]/); }, 30000);
/** Plays a tone on `dev` and returns what arrives at the headphones' far end (dB per channel). */
async function arrives(dev, channel, hz, db = -30) {
  const p = spawn(LISTEN, ["play", dev, channel, hz, db, 7].map(String)); await sleep(2500);
  const v = levels(listen("record", "Hi-Fi", 2)); p.kill(); await sleep(300); return v;
}

(async () => {
  let page, browser, t0, flat;
  const attach = async (file = "localhost/") => {
    browser = await until(() => chromium.connectOverCDP("http://127.0.0.1:9333"), 30000);
    return until(() => browser.contexts().flatMap(c => c.pages()).find(p => p.url().endsWith(file)), 15000);
  };
  const shot = n => page.screenshot({ path: path.join(OUT, n + ".png") }).catch(e => console.log("  no picture", n, e.message.split("\n")[0]));
  const state = () => page.evaluate(() => window.__TAURI__.core.invoke("state"));
  page = await attach();
  page?.setDefaultTimeout(8000);
  if (!page) { console.log("  FAIL  no window to look into", browser?.contexts().flatMap(c => c.pages()).map(p => p.url())); console.log(spawnSync("powershell", ["-Command", "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Select-Object -Expand CommandLine; Get-NetTCPConnection -State Listen | Where-Object LocalPort -gt 9000 | Format-Table LocalPort, OwningProcess"], { encoding: "utf8" }).stdout.slice(0, 5000)); process.exit(1); }
  page.on("pageerror", e => check("no errors in the page", false, e.message));

  await part("First run", async () => {
    await page.waitForSelector("#fList button", { timeout: 15000 }); await shot("10-first");
    check("finds the headphones", (await page.textContent("#fList")).includes("Test Headphones"), await page.textContent("#fList"));
    await arrives(HP, 0, 100); flat = [await arrives(HP, 0, 100), await arrives(HP, 0, 8000)]; console.log("  before:", JSON.stringify(flat));
    t0 = Date.now(); await page.click("#use"); await sleep(1500); await shot("11-setting-up");
    const ok = await until(() => page.isVisible("#hear"), 180000);
    check("setup ends with 'Hear the difference'", ok, ((Date.now() - t0) / 1000).toFixed(1) + " s " + (ok ? "" : await page.textContent("#app")));
    if (!ok) { console.log(read("C:/Program Files/Vellotone/helper.json"), read(path.join(APPDATA, "Vellotone/activity.log"))); process.exit(1); }
    await sleep(900); await shot("12-hear");
    console.log("  helper:", JSON.parse(read("C:/Program Files/Vellotone/helper.json")).log.join(" | "));
    check("the engine reads our file", read(CFG + "config.txt").includes("Include: Vellotone\\vellotone.txt"));
    check("mode is written", read(CFG + "Vellotone/vellotone.txt").includes("# music Warm"));
    await sleep(1500);
    const warm = [await arrives(HP, 0, 100), await arrives(HP, 0, 8000)]; console.log("  warm:  ", JSON.stringify(warm));
    const tilt = w => w[0][0] - w[1][0], d = tilt(warm) - tilt(flat);
    check("the sound is really changed", Math.abs(warm[0][0] - flat[0][0]) > .5 || Math.abs(warm[1][0] - flat[1][0]) > .5, "bass against treble " + d.toFixed(1) + " dB");
    if (Math.abs(warm[0][0] - flat[0][0]) <= .5) for (const u of ["LocalService", "NetworkService"]) console.log("  engine log:", read(`C:/Windows/ServiceProfiles/${u}/AppData/Local/Temp/EqualizerAPO.log`).slice(-2500));
    await page.click("#abOff"); await sleep(1200);
    const orig = await arrives(HP, 0, 100); check("'Original' is the original", Math.abs(orig[0] - flat[0][0]) < .3, orig[0] + " against " + flat[0][0]);
    await page.click("#done"); await sleep(600); await shot("13-sound");
    check("comparing ends with first run", !(await state()).compare);
  });

  await part("Modes", async () => {
    t0 = Date.now(); await page.click("#modes [data-id=movie]");
    check("mode changes at once", await until(() => read(CFG + "Vellotone/vellotone.txt").includes("# movie"), 3000), Date.now() - t0 + " ms");
    await sleep(700); await shot("14-movie"); await page.click("#modes [data-id=music]"); await page.click("#tones [data-id=Balanced]");
    check("tone changes", await until(() => read(CFG + "Vellotone/vellotone.txt").includes("# music Balanced"), 3000));
    await page.click("#on"); check("off is off", await until(() => !read(CFG + "Vellotone/vellotone.txt").includes("If:"), 3000)); await page.click("#on");
    check("on again keeps the tone", await until(() => read(CFG + "Vellotone/vellotone.txt").includes("# music Balanced"), 3000));
  });

  await part("Game and Voice", async () => {
    const heard = async () => { await sleep(900); return [(await arrives(HP, 0, 80))[0], (await arrives(HP, 0, 3000))[0]]; };
    const pick = async (id, tone) => { await page.click(`#modes [data-id=${id}]`); await page.click(`#tones [data-id=${tone}]`); return until(() => read(CFG + "Vellotone/vellotone.txt").includes(`# ${id} ${tone}`), 3000); };
    for (const [id, tone, bass, treble] of [["game", "Footsteps", -3.5, 3.4], ["voice", "Clear", -4, 4.2]]) {
      await page.click(`#modes [data-id=${id}]`);
      check(`${id} starts with ${tone}`, await until(() => read(CFG + "Vellotone/vellotone.txt").includes(`# ${id} ${tone}`), 3000));
      const on = await heard(); await shot("14-" + id);
      check(`${id} Original can be picked`, await pick(id, "Original"));
      const flat = await heard(), low = on[0] - flat[0], high = on[1] - flat[1];
      check(`${id} ${tone} is heard`, Math.abs(low - bass) < 1 && Math.abs(high - treble) < 1, `80 Hz ${low.toFixed(1)} dB (${bass} meant), 3 kHz ${high.toFixed(1)} dB (${treble} meant)`);
    }
    await page.click("#modes [data-id=game]"); check("game keeps its own tone", await until(() => read(CFG + "Vellotone/vellotone.txt").includes("# game Original"), 3000));
    await page.click("#modes [data-id=music]"); check("music keeps its own tone", await until(() => read(CFG + "Vellotone/vellotone.txt").includes("# music Balanced"), 3000));
  });

  await part("7.1", async () => {
    await page.click("#sur"); await sleep(500); await shot("15-surround-question");
    t0 = Date.now(); await page.click("#note .pri");
    const sur = await until(async () => { const s = await state(); return s.surround.ready && s.surround.on && !s.busy; }, 150000);
    check("7.1 is ready", sur, ((Date.now() - t0) / 1000).toFixed(1) + " s");
    const devs = JSON.parse(listen("devices")); console.log("  devices:", devs.map(d => `${d.name} [${d.kind}] ${d.channels} ch default ${d.default} attached ${d.attached}`).join("; "));
    check("headphones are still the default", devs.find(d => d.guid === HP)?.default);
    const cable = devs.find(d => d.name.startsWith("CABLE Input"))?.guid;
    if (cable && sur) {
      await sleep(3500);
      const p = spawn(LISTEN, ["play", cable, "4", "1000", "-20", "5"], { stdio: ["ignore", "inherit", "inherit"] }); await sleep(1500);         // rear left
      const l = levels(listen("loop", cable, 2)); p.kill(); console.log("  at the cable:", JSON.stringify(l));
      check("7.1 becomes headphone sound", l[0] > -60 && l[1] > -80 && l.slice(2).every(v => v < -90));
      check("the left ear hears rear left louder", l[0] > l[1] + 3);
      const got = await arrives(cable, 4, 1000, -20); check("it is played on the headphones", got[0] > -60 && got[0] > got[1] + 3, JSON.stringify(got));
      console.log("\n== Apps in 7.1");
      const wav = path.join(T, "long.wav"), n = 48000 * 60, b = Buffer.alloc(44 + n * 4);
      b.write("RIFF"); b.writeUInt32LE(36 + n * 4, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(2, 22); b.writeUInt32LE(48000, 24); b.writeUInt32LE(192000, 28); b.writeUInt16LE(4, 32); b.writeUInt16LE(16, 34); b.write("data", 36); b.writeUInt32LE(n * 4, 40);
      for (let i = 0; i < n; i++) { const v = Math.round(1500 * Math.sin(i / 48000 * 440 * 2 * Math.PI)); b.writeInt16LE(v, 44 + i * 4); b.writeInt16LE(v, 46 + i * 4); }
      fs.writeFileSync(wav, b);
      const play = () => spawn("pwsh", ["-NoProfile", "-Command", `(New-Object Media.SoundPlayer '${wav}').PlaySync()`]);
      const pw = play();
      const chip = await until(() => page.$("#apps .chip:has-text('pwsh')"), 15000);
      check("the playing app shows up", chip, chip ? await page.textContent("#apps") : JSON.stringify((await state()).surround)); await shot("16-apps");
      if (chip) {
        await page.click("#apps .chip:has-text('pwsh')");
        check("it is sent to 7.1", await until(async () => (await state()).surround.apps.some(a => a.surround), 8000)); await sleep(800); await shot("17-app-in-71");
        console.log("  running sound at the cable:", listen("loop", cable, 1.5));
        pw.kill(); await sleep(500); const again = play(); await sleep(6000);      // simple players only look for their device when they start a sound
        const w = levels(listen("loop", cable, 1.5)); console.log("  next sound at the cable:", JSON.stringify(w)); check("its sound goes through the cable", w[0] > -60); again.kill();
        await page.click("#apps .chip:has-text('pwsh')"); check("and back", await until(async () => !(await state()).surround.apps.some(a => a.surround), 8000));
      }
      pw.kill();
      await page.click("#sur"); check("7.1 off", await until(async () => !(await state()).surround.on, 4000)); await sleep(1500);
      const plain = await arrives(cable, 1, 1000, -20); check("the cable still plays, in plain stereo", plain[1] > -60 && plain[0] < plain[1] - 20, JSON.stringify(plain));
    }
  });

  await part("Devices and settings", async () => {
    await page.click("#tabs [data-id=devices]"); await sleep(400); await shot("18-devices");
    await page.click("#tabs [data-id=settings]"); await sleep(400); await page.click("#themes [data-id=light]"); await sleep(300); await shot("19-settings-light");
    await page.click("#repair"); await sleep(700); console.log("  repair says:", await page.textContent("#toast"));
    check("repair finds nothing wrong", (await page.textContent("#toast")).includes("set up correctly"));
    const run = () => spawnSync("reg", ["query", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", "/v", "Vellotone"], { encoding: "utf8" }).stdout;
    check("starts with Windows", run().includes("--hidden")); await page.click("[data-set=start]"); await sleep(500); check("unless told not to", !run().includes("--hidden")); await page.click("[data-set=start]");
  });

  await part("Update", async () => {
    const setup = path.join(T, "update.exe"); fs.copyFileSync(NEXT_SETUP, setup);
    sign(setup);
    const good = read(setup + ".sig").trim(); let sig = "";
    const wrong = path.join(T, "other.exe"); fs.writeFileSync(wrong, "something else"); sign(wrong); sig = read(wrong + ".sig").trim();
    const srv = http.createServer((q, r) => q.url === "/latest.json" ? r.end(JSON.stringify({ version: "9.9.9", notes: "test", platforms: { "windows-x86_64": { url: "http://127.0.0.1:8099/update.exe", signature: sig } } })) : fs.createReadStream(setup).pipe(r)).listen(8099, "127.0.0.1");
    await page.click("#verBtn");
    check("a file with a wrong signature is refused", await until(async () => (await page.textContent("#verBtn")).includes("failed"), 30000), await page.textContent("#verBtn")); await shot("19b-update-refused");
    sig = good; await page.reload(); await sleep(800);
    // the app remembers the answer it got: ask again after a restart, as people would
    await browser.close().catch(() => {}); await quit(); spawn(EXE, [], { detached: true, stdio: "ignore" }).unref();
    page = await attach(); await sleep(1200); await page.click("#tabs [data-id=settings]"); await page.click("#verBtn");
    const ready = await until(async () => (await page.textContent("#pill")).includes("Restart to update"), 60000);
    check("the right one downloads by itself", ready); await shot("19c-update-ready");
    if (ready) {
      const before = fs.statSync(EXE).ctimeMs, pid = () => spawnSync("tasklist", ["/fi", "imagename eq vellotone.exe", "/fo", "csv", "/nh"], { encoding: "utf8" }).stdout.split('","')[1]; const old = pid();
      await page.click("#pill"); await browser.close().catch(() => {});
      const again = await until(() => { const p = pid(); return p && p !== old && fs.statSync(EXE).ctimeMs !== before; }, 60000);
      check("it installs and opens again", again, `${old} -> ${pid()}`); await sleep(4000);
      check("settings survive", JSON.parse(read(path.join(APPDATA, "Vellotone/settings.json"))).devices[HP]?.tone === "Balanced");
    }
    srv.close();
  });

  await part("New headphones", async () => {
    await quit();
    const f = path.join(APPDATA, "Vellotone/settings.json"), set = JSON.parse(read(f)); set.devices = {}; fs.writeFileSync(f, JSON.stringify(set));
    spawnSync("C:/Program Files/Vellotone/vellotone-helper.exe", ["detach", HP, "123"]);      // as if Vellotone had never seen them
    check("detaching works", !JSON.parse(listen("devices")).find(d => d.guid === HP).attached);
    spawn(EXE, ["--hidden"], { detached: true, stdio: "ignore" }).unref();
    page = await attach("panel.html");
    check("the small panel asks by itself", page && await until(() => page.isVisible("#q"), 10000));
    if (page) {
      await sleep(500); await shot("21-panel-ask"); spawnSync("powershell", ["-Command", `Add-Type -A System.Windows.Forms,System.Drawing; $b=[Windows.Forms.SystemInformation]::VirtualScreen; $i=New-Object Drawing.Bitmap $b.Width,$b.Height; [Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size); $i.Save('${path.join(OUT, "22-desktop.png")}')`]);
      await page.click("#yes"); check("one click turns modes on", await until(() => read(CFG + "Vellotone/vellotone.txt").includes("# music"), 20000)); await sleep(800); await shot("23-panel");
      await sleep(2500); const now = await arrives(HP, 0, 100); check("and they are heard", Math.abs(now[0] - flat[0][0]) > .5, now[0] + " against " + flat[0][0]);
    }
    const task = spawnSync("powershell", ["-Command", "$i = Get-ScheduledTaskInfo 'Vellotone device helper'; \"$($i.LastTaskResult) $(((Get-Date) - $i.LastRunTime).TotalSeconds -lt 60)\""], { encoding: "utf8" }).stdout.trim();
    check("through the approved task, without a prompt", task === "0 True", task);
  });

  await browser?.close().catch(() => {});
  process.exit(Math.min(bad, 100));
})().catch(e => { console.log("  FAIL ", e.stack); process.exit(1); });
