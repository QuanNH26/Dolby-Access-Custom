// Draws the app's icons from the logo. Run: node tools/make-icons.cjs (needs Playwright). Output: app/src-tauri/icons
const { chromium } = require('playwright');
const fs = require('fs'), path = require('path');
const out = path.join(__dirname, '../app/src-tauri/icons');

const V = 'M4.5 7 14.2 24.4a2 2 0 0 0 3.6 0L27.5 7', v = 'M12.2 7 15.2 12.8a.9.9 0 0 0 1.6 0L19.8 7';
const glyph = (stroke, w = [4, 3.4]) => `<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="4" y1="0" x2="28" y2="0"><stop offset="0" stop-color="#FF9E7A"/><stop offset=".5" stop-color="#E58BC2"/><stop offset="1" stop-color="#7FB2FF"/></linearGradient></defs>
<g fill="none" stroke="${stroke}" stroke-linecap="round" stroke-linejoin="round"><path d="${V}" stroke-width="${w[0]}"/><path d="${v}" stroke-width="${w[1]}"/></g>`;
// app icon: dark tile; the mark takes more of it at small sizes
const tile = size => { const k = size <= 24 ? .86 : size <= 48 ? .78 : .68, o = (1 - k) * 16; return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 32 32"><rect width="32" height="32" rx="${size <= 24 ? 6 : 7.5}" fill="#0E0E11"/><g transform="translate(${o} ${o}) scale(${k})">${glyph('url(#g)', size <= 24 ? [4.4, 3.4] : undefined)}</g></svg>`; };
const bare = (size, stroke) => `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="2 0 28 28" >${glyph(stroke)}</svg>`;

(async () => {
  const b = await chromium.launch(), p = await b.newPage({ viewport: { width: 600, height: 600 } });
  const shot = async (svg, size) => { await p.setContent(`<body style="margin:0">${svg.replace('<svg ', '<svg style="display:block" ')}`); return p.screenshot({ omitBackground: true, clip: { x: 0, y: 0, width: size, height: size } }); };
  fs.mkdirSync(out, { recursive: true });
  const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256], png = [];
  for (const s of sizes) png.push(await shot(tile(s), s));
  let at = 6 + 16 * sizes.length; const head = Buffer.alloc(at); head.writeUInt16LE(1, 2); head.writeUInt16LE(sizes.length, 4);
  sizes.forEach((s, i) => { const e = 6 + 16 * i; head[e] = head[e + 1] = s % 256; head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6); head.writeUInt32LE(png[i].length, e + 8); head.writeUInt32LE(at, e + 12); at += png[i].length; });
  fs.writeFileSync(path.join(out, 'icon.ico'), Buffer.concat([head, ...png]));
  fs.writeFileSync(path.join(out, 'icon.png'), await shot(tile(512), 512));
  fs.writeFileSync(path.join(out, 'tray-on.png'), await shot(bare(32, 'url(#g)'), 32));
  fs.writeFileSync(path.join(out, 'tray-off-dark.png'), await shot(bare(32, '#A6A6B0'), 32));     // on a dark taskbar
  fs.writeFileSync(path.join(out, 'tray-off-light.png'), await shot(bare(32, '#6A6A74'), 32));
  // installer picture (24-bit BMP, twice the size it is shown at)
  const font = fs.readFileSync(path.join(__dirname, '../app/ui/fonts/be-vietnam-pro-latin-600-normal.woff2')).toString('base64');
  const q = await b.newPage({ viewport: { width: 600, height: 214 }, deviceScaleFactor: 2 });
  await q.setContent(`<style>@font-face{font-family:B;font-weight:600;src:url(data:font/woff2;base64,${font})}body{margin:0;background:#16161A;color:#F3F3F6;font-family:B;overflow:hidden}</style>
<svg width="600" height="110" viewBox="0 0 1000 220" preserveAspectRatio="none" style="position:absolute;top:104px;left:0" fill="none" stroke-linecap="round"><defs><linearGradient id="c" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="1000" y2="0"><stop offset="0" stop-color="#FF9E7A"/><stop offset=".5" stop-color="#E58BC2"/><stop offset="1" stop-color="#7FB2FF"/></linearGradient></defs>
${[[1, 4, 1], [.62, 2, .5], [.3, 1.5, .26]].map(([k, w, o]) => { const y = v => 110 - v * k; return `<path d="M0 ${y(75)}C120 ${y(75)} 200 ${y(85)} 290 ${y(80)}S430 ${y(-2)} 570 ${y(0)} S720 ${y(-42)} 780 ${y(-38)} S900 ${y(-40)} 1000 ${y(-40)}" stroke="url(#c)" stroke-width="${w}" opacity="${o}" vector-effect="non-scaling-stroke"/>`; }).join('')}</svg>
<div style="position:absolute;left:40px;top:32px;display:flex;align-items:center;gap:16px">${bare(58, 'url(#g)')}<div><div style="font-size:40px;line-height:1.05;letter-spacing:-.02em">Vellotone</div><div style="font:15px 'Segoe UI',Inter,sans-serif;color:#ABABB8;margin-top:2px">Sound modes for headphones</div></div></div>`);
  await q.waitForTimeout(200);
  const raw = await q.evaluate(async src => { const i = new Image(); i.src = src; await i.decode(); const c = document.createElement('canvas'); c.width = i.width; c.height = i.height; const x = c.getContext('2d'); x.drawImage(i, 0, 0); return [i.width, i.height, Array.from(x.getImageData(0, 0, i.width, i.height).data)]; }, 'data:image/png;base64,' + (await q.screenshot()).toString('base64'));
  const [w, h, px] = raw, line = (w * 3 + 3) & ~3, bmp = Buffer.alloc(54 + line * h);
  bmp.write('BM'); bmp.writeUInt32LE(bmp.length, 2); bmp.writeUInt32LE(54, 10); bmp.writeUInt32LE(40, 14); bmp.writeInt32LE(w, 18); bmp.writeInt32LE(h, 22); bmp.writeUInt16LE(1, 26); bmp.writeUInt16LE(24, 28);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const s = (y * w + x) * 4, d = 54 + (h - 1 - y) * line + x * 3; bmp[d] = px[s + 2]; bmp[d + 1] = px[s + 1]; bmp[d + 2] = px[s]; }
  fs.writeFileSync(path.join(out, '../installer/hero.bmp'), bmp);
  await b.close();
})();
