// node scripts/smoke.mjs <models dir> <page.rgba> [--strict]
// Reads one page with the WebAssembly build, as the worker does, and says how
// long each step took. <page.rgba>: "w h\n" then w*h*4 bytes (scripts/rgba.py).
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [dir, pagePath, flag] = process.argv.slice(2);
const pkg = flag === "--strict" ? "pkg-strict" : "pkg";
const { default: init, ScanReader } = await import(`../web/${pkg}/fermata_scan_reader.js`);
await init({ module_or_path: readFileSync(new URL(`../web/${pkg}/fermata_scan_reader_bg.wasm`, import.meta.url)) });

const model = (start) => readFileSync(join(dir, readdirSync(dir).find((n) => n.startsWith(start) && n.endsWith(".onnx"))));
let t = performance.now();
const reader = new ScanReader(model("segnet_308"), model("encoder_pytorch_model_617"), model("decoder_pytorch_model_617"), model("staff_pieces_h1"), model("staff_relations_pdmx2"));
console.log(`models loaded in ${Math.round(performance.now() - t)} ms`);

const raw = readFileSync(pagePath);
const nl = raw.indexOf(10);
const [w, h] = raw.subarray(0, nl).toString().split(" ").map(Number);
const rgba = raw.subarray(nl + 1);
t = performance.now();
const tiles = reader.open(rgba, w, h);
for (let i = 0; i < tiles; i++) reader.tile(i);
const tTiles = performance.now();
const staffShare = reader.find_staves();
let staves = 0;
while (reader.next()) {
  const s = performance.now();
  reader.read_staff();
  staves++;
  console.log(`  staff ${staves}: ${((performance.now() - s) / 1000).toFixed(1)} s`);
}
const xml = reader.musicxml();
const notes = (xml.match(/<note[ >]/g) || []).length;
console.log(`${pagePath}: ${w}x${h}, ${((performance.now() - t) / 1000).toFixed(1)} s (${((tTiles - t) / 1000).toFixed(1)} s the staff finder over ${tiles} tiles, staff lines ${staffShare.toFixed(1)}%), ${staves} staves, ${notes} notes`);
writeFileSync(pagePath + ".wasm.musicxml", xml);
