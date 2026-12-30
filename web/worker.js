// Fermata's scan reader in a Web Worker: pages of pixels in, each page's
// MusicXML out, read on this machine by homr's models (AGPL-3.0; see
// ../README.md and ../LICENSE). Nothing is uploaded.
//
// One worker leads: it holds the five models and reads the staves. The staff
// finder, which is most of a page's time and goes tile by tile, is shared
// with helper workers (this same file, started by the leader), each holding
// that one model.
//
//   in:  {cmd: "start", models, helpers?}
//          models: the address the five .onnx files are under (a trailing
//          slash), fetched once and kept in the Cache API (CACHE);
//          helpers: how many helper workers (default: by the machine)
//   out: {type: "fetching", done, of}      bytes of the models so far
//        {type: "ready", fused, helpers}   the models are loaded
//   in:  {cmd: "page", n, rgba, w, h, beside?}   rgba: Uint8Array or
//                                          Uint8ClampedArray, w * h * 4;
//                                          beside: true from a host that
//                                          cuts a picture of two pages
//                                          (the "beside" answer below)
//   out: {type: "progress", n, stage: "staves", done, of}   the staff finder's tiles
//        {type: "progress", n, stage: "notes", done}        staves read so far
//        {type: "page", n, musicxml, ms: {staves, notes, flat}, staff, flat?,
//         unaligned}   (the page before its bars were lined up, for measuring)
//                                          staff: the share of the page taken
//                                          for staff lines, per cent;
//                                          flat: {w, h, half?}, only for a
//                                          photo that was on its side
//                                          (it is turned upright), askew
//                                          or curled; half: true where the
//                                          picture "flat" gives has to be
//                                          turned half round as well (a
//                                          page on its side that the turn
//                                          left on its head, which only
//                                          the reading can tell):
//                                          the size of its page laid flat,
//                                          which is the picture every place
//                                          in the reading is on, so the host
//                                          shows that picture and reads the
//                                          words from it ("flat" gives it)
//        {type: "beside", n, x, w, h, flat?}   only to a host that asked with
//                                          `beside`: a picture of two pages
//                                          side by side (an open book).
//                                          Nothing is read, since each page
//                                          would get half the detail (a host
//                                          that does not ask gets the left
//                                          page's reading). The host cuts the
//                                          picture at x (of w across; the
//                                          picture laid flat where `flat` is
//                                          there, which "flat" gives) and
//                                          sends the halves as pages of their
//                                          own, the left one first
//        {type: "unread", n, message}      a page with no music found, or one
//                                          the reader gave up on: no fault
//   in:  {cmd: "stop"}                     the page being read is dropped
//   in:  {cmd: "flat", n, rgba, w, h}      a page's picture laid flat as the
//                                          reader would before reading it;
//                                          needs no "start" and no models
//   out: {type: "flat", n, rgba?, w?, h?}  no rgba: the page is read as it
//                                          was taken. The same picture gives
//                                          the same answer every time, so a
//                                          host need not keep flat pictures.
//
//        {type: "error", message}          any failure, in plain words
//
// Pages are read one at a time, in the order they come.

const CACHE = "fermata-scan-models-1";

// homr 1.0.0's models, as its release names them, with their sizes in bytes
// (a wrong size is a broken download, not a model).
const MODELS = {
  segnet: ["segnet_308-3296ccd40960f90ca6ab9c035cca945675d30a0f.onnx", 57311361],
  encoder: ["encoder_pytorch_model_617-b37c78a93962ecd3b4d64c17c1e4e9452e695497.onnx", 52827838],
  decoder: ["decoder_pytorch_model_617-b37c78a93962ecd3b4d64c17c1e4e9452e695497.onnx", 47357593],
  pieces: ["staff_pieces_h1-165e413e0edb2d8d2486e2bface8f345e6641ec9.onnx", 1378747],
  relations: ["staff_relations_pdmx2-cc40992a36690003f7ed2bebe197016f19242fa6.onnx", 1573197],
};
const TOTAL = Object.values(MODELS).reduce((sum, m) => sum + m[1], 0);

function text(e) {
  return e && e.message ? e.message : String(e);
}

// homr-rs's encoder and decoder give homr's own results with relaxed SIMD
// only where the machine fuses a multiply-add (one rounding, not two). Where
// it does not, or the browser has no relaxed SIMD, the strict build is used.
const RELAXED_PROBE = new Uint8Array([
  0, 97, 115, 109, 1, 0, 0, 0, 1, 8, 1, 96, 3, 125, 125, 125, 1, 125, 3, 2, 1, 0, 7, 5, 1, 1, 102, 0, 0, 10, 22, 1, 20,
  0, 32, 0, 253, 19, 32, 1, 253, 19, 32, 2, 253, 19, 253, 133, 2, 253, 31, 0, 11,
]);
async function fused() {
  try {
    const { instance } = await WebAssembly.instantiate(RELAXED_PROBE);
    // a * b + c with a * b inexact in float32: fused and unfused differ
    const a = Math.fround(1 + 2 ** -12);
    const got = instance.exports.f(a, a, Math.fround(-1));
    return got === Math.fround(a * a - 1);
  } catch (_) {
    return false;
  }
}

async function wasm(strict) {
  const dir = strict ? "./pkg-strict/" : "./pkg/";
  const mod = await import(dir + "fermata_scan_reader.js");
  await mod.default({ module_or_path: new URL(dir + "fermata_scan_reader_bg.wasm", import.meta.url) });
  return mod;
}

// A model's bytes: from the cache, else fetched, checked by size, and kept.
async function model(base, [name, size], said) {
  const url = new URL(name, base).href;
  let cache = null;
  try {
    cache = await caches.open(CACHE);
    const hit = await cache.match(url);
    if (hit) {
      const bytes = new Uint8Array(await hit.arrayBuffer());
      if (bytes.length === size) {
        said(size);
        return bytes;
      }
      await cache.delete(url);
    }
  } catch (_) {
    cache = null; // (a private window: fetched each time)
  }
  const res = await fetch(url);
  if (!res.ok) throw new Error(`the reader's model could not be fetched (${res.status})`);
  const bytes = new Uint8Array(size);
  let at = 0;
  const reader = res.body.getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    if (at + value.length > size) throw new Error("the reader's model is not the size it should be");
    bytes.set(value, at);
    at += value.length;
    said(value.length);
  }
  if (at !== size) throw new Error("the reader's model came short");
  if (cache) {
    try {
      await cache.put(url, new Response(bytes, { headers: { "content-type": "application/octet-stream" } }));
    } catch (_) {
      // (no room: read from memory this time)
    }
  }
  return bytes;
}

// ---- a helper: the staff finder alone -------------------------------------

let finder = null;
async function helper(msg) {
  if (msg.cmd === "finder") {
    const mod = await wasm(msg.strict);
    finder = new mod.ScanTiles(msg.segnet);
    postMessage({ type: "finder" });
  } else if (msg.cmd === "tile") {
    const classes = finder.classes(msg.input);
    postMessage({ type: "tile", i: msg.i, classes }, [classes.buffer]);
  }
}

// ---- the leader ------------------------------------------------------------

let reader = null;
let lib = null; // the wasm module, for what needs no model

let helpers = [];
let queue = Promise.resolve();
let stopped = 0;

function helpersFor(asked) {
  if (Number.isInteger(asked) && asked >= 0) return Math.min(asked, 8);
  const cores = navigator.hardwareConcurrency || 2;
  // a phone or a small machine: the leader alone (each helper holds the
  // staff finder's model again)
  if ((navigator.deviceMemory || 8) <= 4) return 0;
  return Math.max(0, Math.min(cores - 2, 6));
}

async function start(msg) {
  const strict = !(await fused());
  let done = 0;
  const said = (n) => {
    done += n;
    postMessage({ type: "fetching", done, of: TOTAL });
  };
  const got = {};
  for (const [key, m] of Object.entries(MODELS)) got[key] = await model(msg.models, m, said);
  const mod = await wasm(strict);
  lib = mod;
  reader = new mod.ScanReader(got.segnet, got.encoder, got.decoder, got.pieces, got.relations);
  const n = helpersFor(msg.helpers);
  helpers = await Promise.all(
    Array.from({ length: n }, () => {
      const w = new Worker(import.meta.url, { type: "module" });
      return new Promise((resolve, reject) => {
        w.onmessage = () => resolve(w);
        w.onerror = (e) => reject(new Error("a helper could not start: " + text(e)));
        w.postMessage({ cmd: "finder", segnet: got.segnet, strict });
      });
    }),
  );
  postMessage({ type: "ready", fused: !strict, helpers: helpers.length });
}

// The staff finder over every tile: the helpers take tiles from the front,
// the leader from the back, until they meet.
async function tiles(n, of, mine) {
  let front = 0;
  let back = of;
  let done = 0;
  const tick = () => postMessage({ type: "progress", n, stage: "staves", done: ++done, of });
  const run = helpers.map(
    (w) =>
      new Promise((resolve, reject) => {
        const next = () => {
          if (front >= back || mine !== stopped) return resolve();
          const i = front++;
          const input = reader.tile_input(i);
          w.postMessage({ cmd: "tile", i, input }, [input.buffer]);
        };
        w.onmessage = (e) => {
          if (mine === stopped) {
            reader.set_tile(e.data.i, e.data.classes);
            tick();
          }
          next();
        };
        w.onerror = (e) => reject(new Error("a helper failed: " + text(e)));
        next();
      }),
  );
  const own = (async () => {
    while (front < back && mine === stopped) {
      reader.tile(--back);
      tick();
      // (let the helpers' answers in between two tiles)
      await new Promise((r) => setTimeout(r, 0));
    }
  })();
  await Promise.all([...run, own]);
}

async function flat(msg) {
  // (the strict build runs everywhere, and laying flat is the same in both)
  if (!lib) lib = await wasm(true);
  const rgba = msg.rgba instanceof Uint8Array ? msg.rgba : new Uint8Array(msg.rgba.buffer, msg.rgba.byteOffset, msg.rgba.byteLength);
  const laid = lib.lay_flat(rgba, msg.w, msg.h);
  if (!laid) return postMessage({ type: "flat", n: msg.n });
  const [w, h] = [laid.w, laid.h];
  const out = laid.rgba();
  laid.free();
  postMessage({ type: "flat", n: msg.n, rgba: out, w, h }, [out.buffer]);
}

async function page(msg) {
  if (!reader) throw new Error("the reader is not started");
  const mine = stopped;
  const t0 = performance.now();
  let rgba = msg.rgba instanceof Uint8Array ? msg.rgba : new Uint8Array(msg.rgba.buffer, msg.rgba.byteOffset, msg.rgba.byteLength);
  let [w, h] = [msg.w, msg.h];
  let laidFlat = null;
  let turned = false;
  const laid = lib.lay_flat(rgba, w, h);
  if (laid) {
    [w, h] = [laid.w, laid.h];
    turned = !!laid.turned;
    rgba = laid.rgba();
    laid.free();
    laidFlat = { w, h };
  }
  const tf = performance.now();
  try {
    let of = reader.open(rgba, w, h);
    await tiles(msg.n, of, mine);
    if (mine !== stopped) return;
    // A page that was on its side was turned a quarter clockwise, which may
    // have put it on its head: it is looked at the other way up too, and read
    // the way more of its clefs stand at the left. (Looking only when the
    // page is not plainly upright let pages through on their heads: a few
    // hundred marks at the left pass for upright, where the right way up has
    // thousands. Measured on 146 pages, the comparison was never wrong.)
    if (turned && reader.clefs_left) {
      const first = reader.clefs_left();
      const other = lib.half_turn(rgba);
      of = reader.open(other, w, h);
      await tiles(msg.n, of, mine);
      if (mine !== stopped) return;
      if (reader.clefs_left() > first) {
        rgba = other;
        laidFlat.half = true;
      } else {
        of = reader.open(rgba, w, h);
        await tiles(msg.n, of, mine);
        if (mine !== stopped) return;
      }
    }
    const staff = reader.find_staves();
    const beside = msg.beside ? reader.beside?.() : undefined;
    if (beside) {
      postMessage({ type: "beside", n: msg.n, x: beside, w, h, ...(laidFlat ? { flat: laidFlat } : {}) });
      return;
    }
    const t1 = performance.now();
    let done = 0;
    while (reader.next()) {
      reader.read_staff();
      postMessage({ type: "progress", n: msg.n, stage: "notes", done: ++done });
      await new Promise((r) => setTimeout(r, 0));
      if (mine !== stopped) return;
    }
    postMessage({
      type: "page",
      n: msg.n,
      musicxml: reader.musicxml(),
      unaligned: reader.unaligned?.(),
      staff,
      ms: { staves: Math.round(t1 - tf), notes: Math.round(performance.now() - t1), flat: Math.round(tf - t0) },
      ...(laidFlat ? { flat: laidFlat } : {}),
    });
  } catch (e) {
    // The reader's own answers come as strings (homr's "No staffs found"):
    // a page that is no music is not a fault.
    if (typeof e === "string") postMessage({ type: "unread", n: msg.n, message: e });
    else throw e;
  } finally {
    reader.close();
  }
}

self.onmessage = (e) => {
  const msg = e.data || {};
  if (msg.cmd === "finder" || msg.cmd === "tile") {
    helper(msg).catch((err) => {
      throw err;
    });
    return;
  }
  if (msg.cmd === "stop") {
    stopped++;
    return;
  }
  const step = msg.cmd === "start" ? start : msg.cmd === "page" ? page : msg.cmd === "flat" ? flat : null;
  if (!step) return;
  queue = queue
    .then(() => step(msg))
    .catch((err) => postMessage({ type: "error", message: "the scan reader failed: " + text(err) }));
};
