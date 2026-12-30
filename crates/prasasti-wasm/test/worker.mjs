// A Worker that opens the PDF posted to it and returns its text and spans.
import init, { Document } from "../pkg/prasasti_wasm.js";
import wasm from "../pkg/prasasti_wasm_bg.wasm";

let ready;

export default {
  async fetch(request) {
    ready ??= init({ module_or_path: wasm });
    await ready;
    const doc = new Document(new Uint8Array(await request.arrayBuffer()));
    try {
      const lines = doc.spans(0);
      return Response.json({
        pageCount: doc.pageCount,
        pages: doc.extractText(),
        lines: lines.map((l) => l.text),
        firstSpan: lines[0]?.spans[0] ?? null,
        pageBox: doc.pageBox(0),
      });
    } finally {
      doc.free();
    }
  },
};
