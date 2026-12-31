# Fermata's scan reader

Reads a page of scanned or photographed sheet music: pixels in, MusicXML out,
with where every note and staff is on the page. It runs on the person's own
machine, in a Web Worker (`web/worker.js`) or natively; nothing is uploaded.

**Status (2026-12-30).** It reads pages natively, in Node and in Chromium,
and is the reader behind "read as a scan" in [Fermata](https://fermatissimo.com)'s
web app. Its readings are measured by Fermata's own tools, on scans of old
print and on pictures of engraved choir pages; the figures are in Fermata's
documents, not here. A phone is slow (a page takes most of a minute on a
desk).

## What it is made of

- **[homr](https://github.com/liebharc/homr)** (Christian Liebhardt and
  contributors, AGPL-3.0): the optical music recognition and its models.
- **[homr-rs](https://github.com/pzfreo/homr-rs)** (Paul Fremantle, AGPL-3.0):
  homr in Rust, all of its models included, built for WebAssembly.
- **[partsong-omr](https://github.com/pzfreo/partsong)** (Betwixt Limited,
  AGPL-3.0): Partsong's page analysis and its grouping of staves into systems.
- This crate: a small driver round them (`src/lib.rs`), its WebAssembly
  surface (`src/wasm.rs`) and the worker.
- `src/flatten.rs`: Partsong's `flatten.js` in Rust (no model): a photo
  that is askew (4 degrees or more) or curled is laid flat before it is
  read; the worker says so with the reading and gives the flat picture when
  asked (`flat`), since
  every place in the reading is on it. A page that is nearly flat is read
  as it was taken. `cargo run --release --example flatten_png -- in.png
  out.png` does it to one picture.

## What was taken from Partsong

Besides `partsong-omr` as a dependency, these files are ports to Rust of
Partsong's JavaScript (Betwixt Limited, AGPL-3.0, at 8ef749e), each saying
so at its head:

- `src/flatten.rs` from `flatten.js`: a photo askew or curled laid flat.
  Standing the uprights of a photo taken from one side is added here.
- `src/orient.rs` from `orient.js`: a page photographed on its side is
  turned. Partsong turns only a picture wider than tall; here the staff
  lines decide alone.
- `src/align.rs` from `score.js` (`alignBars`, `alignBarsWholePage`,
  `alignSegment`, `barTolerance`, `carryMarks`): a page's bars lined up
  across its staves by where they are. Cutting a bar whose barlines were
  missed is added here.

Not Partsong's: `src/doubt.rs` (the decoder's own doubt carried out as a
comment), `src/place.rs` (each note set on the notehead the staff finder
saw), `src/triplets.rs` (triplets the print does not mark) and telling a
picture of two pages side by side.

It knows nothing of Fermata's score model, its review or its app. It hands
back homr's own reading; what is made of that is the app's work, in the app's
own code.

## Licence

GNU Affero General Public License v3.0 only (`LICENSE`), as it has to be: it
is built on, and distributes, AGPL code. Whoever serves a build of it to
people offers them this source at the revision built.

The models are homr's, fetched from wherever the host serves them; homr
1.0.0's weights are under CC BY-SA 4.0 (homr's `LICENSE_WEIGHTS.md`). They are
not in this repository.

## Building and trying it

    sh scripts/build-web.sh        # web/pkg (relaxed SIMD) and web/pkg-strict

Needs Rust with the `wasm32-unknown-unknown` target and `wasm-bindgen-cli`
0.2.129. The models (about 157 MB) are homr's release assets
(`onnx_checkpoints`): `segnet_308`, `encoder_pytorch_model_617`,
`decoder_pytorch_model_617`, `staff_pieces_h1`, `staff_relations_pdmx2`.

    cargo run --release --example read_png -- <models dir> page.png
    node scripts/smoke.mjs <models dir> page.rgba            # the wasm in Node
    node scripts/browser-smoke.mjs <models dir> page.rgba    # the worker in Chromium

`scripts/rgba.py page.png page.rgba` makes the raw page the two scripts take.

## The worker

`web/worker.js` says its messages at its head. One worker leads, holding the
models and reading the staves; the staff finder, which is most of a page's
time, is shared tile by tile with helper workers. The models are fetched once
and kept in the Cache API.

Two builds, chosen by the worker: with relaxed SIMD where the machine fuses a
multiply-add (homr-rs matches homr exactly only there), else plain SIMD128,
exact everywhere and several times slower.

## Measured so far

One page (3248 x 4280, Gray's "Sleep on", page 1; 48 tiles, 6 staves, 223
notes), on one Windows desktop:

| Build | A page |
| --- | --- |
| Native x86-64, 8 threads (Partsong's driver) | 53 s, nearly all in the encoder: homr-rs has no fast path for x86 |
| WebAssembly with relaxed SIMD, Node, one thread | 74 s: 53 s the staff finder, about 3 s a staff |
