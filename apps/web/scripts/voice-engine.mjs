// Copies the speech engine next to the app, so that the browser does not load code from another site.
import { copyFileSync, existsSync, mkdirSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
const near = createRequire(createRequire(import.meta.url).resolve("kokoro-js"));
const from = dirname(near.resolve("@huggingface/transformers")), to = new URL("../public/voice/", import.meta.url).pathname;
mkdirSync(to, { recursive: true });
for (const f of ["ort-wasm-simd-threaded.jsep.mjs", "ort-wasm-simd-threaded.jsep.wasm"]) {
  const a = join(from, f), b = join(to, f);
  if (!existsSync(b) || statSync(a).size !== statSync(b).size) copyFileSync(a, b);
}
