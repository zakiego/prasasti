#!/usr/bin/env bash
# Build the WebAssembly module and its JavaScript bindings into pkg/.
#
#   crates/prasasti-wasm/build.sh [path/to/wasm-bindgen]
#
# Needs the wasm32-unknown-unknown target and a wasm-bindgen CLI of the same
# version as the wasm-bindgen crate in Cargo.lock (by default the one on PATH).
set -euo pipefail
bindgen="${1:-wasm-bindgen}"
cd "$(dirname "$0")/../.."
cargo build -p prasasti-wasm --target wasm32-unknown-unknown --profile wasm
"$bindgen" --target web --out-dir crates/prasasti-wasm/pkg target/wasm32-unknown-unknown/wasm/prasasti_wasm.wasm
ls -l crates/prasasti-wasm/pkg/prasasti_wasm_bg.wasm
