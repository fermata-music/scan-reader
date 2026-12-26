#!/bin/sh
# Builds the reader to WebAssembly for the worker (web/worker.js):
#   web/pkg/        with relaxed SIMD: homr-rs's encoder and decoder match homr
#                   there only where the browser fuses multiply-adds, which the
#                   worker checks before using it
#   web/pkg-strict/ with plain SIMD128: exact everywhere, and several times slower
# Needs Rust with the wasm32-unknown-unknown target and wasm-bindgen-cli 0.2.129.
set -e
cd "$(dirname "$0")/.."
build() { # <name> <target features>
  RUSTFLAGS="-C target-feature=$2" cargo build --release --lib --target wasm32-unknown-unknown --target-dir "target/$1"
  wasm-bindgen --target web --no-typescript --out-dir "web/$3" "target/$1/wasm32-unknown-unknown/release/fermata_scan_reader.wasm"
}
build fused +simd128,+relaxed-simd pkg
[ "$1" = "--fused-only" ] || build strict +simd128 pkg-strict
ls -l web/pkg*/*.wasm
