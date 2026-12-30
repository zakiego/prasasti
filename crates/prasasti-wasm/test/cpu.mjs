// CPU time of the WebAssembly build on one file, in Node (V8, the engine
// workerd runs too):
//
//   node test/cpu.mjs paper.pdf [runs]
import { readFileSync } from "node:fs";
import init, { Document } from "../pkg/prasasti_wasm.js";

const [file, runsArg] = process.argv.slice(2);
if (!file) {
  console.error("usage: node test/cpu.mjs <file.pdf> [runs]");
  process.exit(2);
}
const runs = Number(runsArg ?? 30);
const bytes = readFileSync(file);
const ms = (u) => (u.user + u.system) / 1000;

const t = process.cpuUsage();
await init({ module_or_path: readFileSync(new URL("../pkg/prasasti_wasm_bg.wasm", import.meta.url)) });
const initMs = ms(process.cpuUsage(t));

const median = (v) => [...v].sort((a, b) => a - b)[Math.floor(v.length / 2)];
const measure = (f) => {
  const out = [];
  for (let i = 0; i < runs; i++) {
    const s = process.cpuUsage();
    f();
    out.push(ms(process.cpuUsage(s)));
  }
  const rest = out.slice(1);
  return { first: out[0], median: median(rest), max: Math.max(...rest) };
};

let pages = 0;
const count = measure(() => {
  const d = new Document(bytes);
  pages = d.pageCount;
  d.free();
});
const text = measure(() => {
  const d = new Document(bytes);
  d.extractText();
  d.free();
});
const spans = measure(() => {
  const d = new Document(bytes);
  for (let i = 0; i < d.pageCount; i++) d.spans(i);
  d.free();
});
const fmt = (r) => `first ${r.first.toFixed(1)} ms, median ${r.median.toFixed(1)} ms, max ${r.max.toFixed(1)} ms`;
console.log(`${file}: ${pages} pages, ${bytes.length} bytes, ${runs} runs`);
console.log(`init (compile + instantiate): ${initMs.toFixed(1)} ms`);
console.log(`open + count:             ${fmt(count)}`);
console.log(`open + extract text:      ${fmt(text)}`);
console.log(`open + spans, every page: ${fmt(spans)}`);
