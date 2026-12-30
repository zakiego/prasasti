// Runs test/worker.mjs in workerd, the Cloudflare Workers runtime, through Miniflare.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { Miniflare } from "miniflare";

const hello = readFileSync(new URL("../../../tests/fixtures/hello.pdf", import.meta.url));

test("open, extract and read spans in workerd", async () => {
  const mf = new Miniflare({
    modules: true,
    modulesRoot: fileURLToPath(new URL("..", import.meta.url)),
    scriptPath: fileURLToPath(new URL("./worker.mjs", import.meta.url)),
    modulesRules: [{ type: "CompiledWasm", include: ["**/*.wasm"] }],
    compatibilityDate: "2026-12-01",
  });
  try {
    const res = await mf.dispatchFetch("http://localhost/", { method: "POST", body: hello });
    assert.equal(res.status, 200);
    const body = await res.json();
    assert.equal(body.pageCount, 2);
    assert.deepEqual(body.pages, ["Hello world\nSecond line", "Kerning works"]);
    assert.deepEqual(body.lines, ["Hello world", "Second line"]);
    assert.equal(body.firstSpan.font, "Helvetica");
    assert.deepEqual(body.firstSpan.op, { stream: { num: 5, gen: 0 }, start: 23, end: 39 });
    assert.equal(body.pageBox.width, 612);
  } finally {
    await mf.dispose();
  }
});
