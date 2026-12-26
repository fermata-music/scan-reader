// node scripts/browser-smoke.mjs <models dir> <page.rgba> [--helpers N] [--channel chrome]
// Reads one page with web/worker.js in headless Chromium, as an app would:
// the models fetched from a local server and kept, the page handed over as
// pixels. Prints each step's time and writes <page.rgba>.browser.musicxml.
// Playwright on NODE_PATH. A measurement and a smoke check, not a test.
import { createServer } from "node:http";
import { createReadStream, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const flag = (name) => {
  const i = args.indexOf(name);
  return i < 0 ? null : args.splice(i, 2)[1];
};
const helpers = flag("--helpers");
const channel = flag("--channel");
const [models, pagePath] = args.map((a) => resolve(a));
const web = join(dirname(fileURLToPath(import.meta.url)), "..", "web");
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");

const TYPES = { ".js": "text/javascript", ".wasm": "application/wasm", ".html": "text/html" };
const PAGE = `<!doctype html><meta charset="utf-8"><title>scan reader smoke</title><script type="module">
window.run = (helpers) => new Promise(async (done) => {
  const said = [];
  const raw = new Uint8Array(await (await fetch("/page.rgba")).arrayBuffer());
  const nl = raw.indexOf(10);
  const [w, h] = new TextDecoder().decode(raw.subarray(0, nl)).split(" ").map(Number);
  const rgba = raw.slice(nl + 1);
  const worker = new Worker("/web/worker.js", { type: "module" });
  const t0 = performance.now();
  let tReady = 0;
  worker.onerror = (e) => done({ error: String(e.message || e) });
  worker.onmessage = (e) => {
    const m = e.data;
    if (m.type === "ready") {
      tReady = performance.now();
      said.push("ready after " + Math.round(tReady - t0) + " ms, fused " + m.fused + ", helpers " + m.helpers);
      worker.postMessage({ cmd: "page", n: 1, rgba, w, h }, [rgba.buffer]);
    } else if (m.type === "page") {
      done({ said, w, h, ms: m.ms, staff: m.staff, total: Math.round(performance.now() - tReady), musicxml: m.musicxml });
    } else if (m.type === "unread" || m.type === "error") {
      done({ said, error: m.message });
    }
  };
  worker.postMessage({ cmd: "start", models: location.origin + "/models/", helpers });
});
</script>`;

const server = createServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (path === "/") return res.writeHead(200, { "content-type": "text/html" }).end(PAGE);
  const file = path === "/page.rgba" ? pagePath : path.startsWith("/models/") ? join(models, path.slice(8)) : path.startsWith("/web/") ? join(web, path.slice(5)) : null;
  try {
    if (!file || file.includes("..")) throw new Error("no");
    const size = statSync(file).size;
    res.writeHead(200, { "content-type": TYPES[extname(file)] || "application/octet-stream", "content-length": size });
    createReadStream(file).pipe(res);
  } catch (_) {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${server.address().port}`;

const browser = await chromium.launch(channel ? { channel } : {});
try {
  const page = await browser.newPage();
  page.on("console", (m) => console.log("  page:", m.text()));
  page.on("pageerror", (e) => console.log("  page error:", e.message));
  await page.goto(origin + "/");
  for (const round of ["cold (models fetched)", "warm (models kept)"]) {
    const got = await page.evaluate((h) => window.run(h), helpers === null ? undefined : Number(helpers));
    console.log(round + ":");
    for (const line of got.said || []) console.log("  " + line);
    if (got.error) {
      console.log("  failed: " + got.error);
      process.exitCode = 1;
      break;
    }
    const notes = (got.musicxml.match(/<note[ >]/g) || []).length;
    console.log(`  ${got.w}x${got.h}: ${(got.total / 1000).toFixed(1)} s (staff finder ${(got.ms.staves / 1000).toFixed(1)} s, staves ${(got.ms.notes / 1000).toFixed(1)} s), staff lines ${got.staff.toFixed(1)}%, ${notes} notes`);
    writeFileSync(pagePath + ".browser.musicxml", got.musicxml);
  }
} finally {
  await browser.close();
  server.close();
}
