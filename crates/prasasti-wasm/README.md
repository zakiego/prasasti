# prasasti-wasm

prasasti's PDF engine compiled to WebAssembly, for Cloudflare Workers and browsers. It's built without the `mmap` and `parallel` features: a document opens from bytes and is read on one thread.

## Build

Needs the `wasm32-unknown-unknown` target and a `wasm-bindgen` CLI of the same version as the `wasm-bindgen` crate in `Cargo.lock`.

```bash
rustup target add wasm32-unknown-unknown
crates/prasasti-wasm/build.sh            # or: build.sh path/to/wasm-bindgen
```

The module and its JavaScript bindings land in `crates/prasasti-wasm/pkg/` (`--target web`). The `.wasm` is about 1.1 MB, under the 3 MB limit of a Workers Free script.

## Use

```js
import init, { Document } from "./pkg/prasasti_wasm.js";
import wasm from "./pkg/prasasti_wasm_bg.wasm"; // in a Worker: a WebAssembly.Module

let ready;

export default {
  async fetch(request) {
    ready ??= init({ module_or_path: wasm });
    await ready;
    const doc = new Document(new Uint8Array(await request.arrayBuffer()));
    try {
      return Response.json({ pages: doc.pageCount, text: doc.extractText(), spans: doc.spans(0) });
    } finally {
      doc.free();
    }
  },
};
```

In a browser, `await init()` fetches `prasasti_wasm_bg.wasm` next to the script.

| Member | Returns |
|---|---|
| `new Document(bytes, password?)` | Opens a PDF from a `Uint8Array` |
| `pageCount`, `isEncrypted`, `wasRecovered` | Getters |
| `pageText(index, order?)` | The text of one page. `order` is `"auto"`, `"geometry"` or `"tags"` |
| `extractText(order?)` | The text of every page |
| `spans(index)` | The lines of one page with their styled spans, as in the Node binding |
| `pageBox(index)` | `{ mediaBox, cropBox, rotate, width, height }` |
| `free()` | Releases the document's memory now instead of at garbage collection |

A panic can't be caught on this target. It ends the call with a `RuntimeError` ("unreachable"), and the instance should be thrown away.

## Test

```bash
cd crates/prasasti-wasm
npm install --no-package-lock
node --test test/*.test.mjs        # in Node, and in workerd through Miniflare
node test/cpu.mjs paper.pdf 30     # CPU time per call
```
