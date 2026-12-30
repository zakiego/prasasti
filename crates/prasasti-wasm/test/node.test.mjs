import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, { Document, version } from "../pkg/prasasti_wasm.js";

const hello = readFileSync(new URL("../../../tests/fixtures/hello.pdf", import.meta.url));
const damaged = readFileSync(new URL("../../../tests/fixtures/damaged-objstm.pdf", import.meta.url));
await init({ module_or_path: readFileSync(new URL("../pkg/prasasti_wasm_bg.wasm", import.meta.url)) });

test("open bytes, count pages, extract text", () => {
  const doc = new Document(hello);
  assert.equal(doc.pageCount, 2);
  assert.equal(doc.isEncrypted, false);
  assert.deepEqual(doc.extractText(), ["Hello world\nSecond line", "Kerning works"]);
  assert.equal(doc.pageText(1), "Kerning works");
  assert.equal(doc.pageText(0, "geometry"), "Hello world\nSecond line");
  doc.free();
  assert.equal(typeof version(), "string");
});

test("spans and page boxes", () => {
  const doc = new Document(hello);
  const lines = doc.spans(0);
  assert.deepEqual(lines.map((l) => l.text), ["Hello world", "Second line"]);
  const s = lines[0].spans[0];
  assert.equal(s.font, "Helvetica");
  assert.equal(s.size, 12);
  assert.deepEqual(s.origin, [72, 700]);
  assert.deepEqual(s.op.stream, { num: 5, gen: 0 });
  const data = hello.subarray(hello.indexOf("stream\n") + 7);
  assert.equal(data.subarray(s.op.start, s.op.end).toString(), "(Hello world) Tj");
  assert.deepEqual(doc.pageBox(0), { mediaBox: [0, 0, 612, 792], cropBox: [0, 0, 612, 792], rotate: 0, width: 612, height: 792 });
  doc.free();
});

test("damaged files and errors", () => {
  const doc = new Document(damaged);
  assert.equal(doc.wasRecovered, true);
  assert.deepEqual(doc.extractText(), ["Damaged but readable"]);
  doc.free();
  assert.throws(() => new Document(new Uint8Array([1, 2, 3])));
  const ok = new Document(hello);
  assert.throws(() => ok.pageText(7), /out of range/);
  assert.throws(() => ok.spans(7), /out of range/);
  assert.throws(() => ok.extractText("sideways"), /unknown order/);
  ok.free();
});
