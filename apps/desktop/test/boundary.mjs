// Opens the built desktop app on a stand-in office page and checks what that page may ask of the computer.
// node apps/desktop/test/boundary.mjs "<path to the program>"     Uses its own folder for settings, so a real setup is not touched.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

let child; const program = process.argv[2]; if (!program || !existsSync(program)) throw new Error("Give the path to the built program");
const dir = process.platform === "win32" ? join(process.env.APPDATA, "np.manpower-erp.desktop") : join(homedir(), "Library/Application Support/np.manpower-erp.desktop");
const file = join(dir, "office.json"), keep = `${file}.before-test`; mkdirSync(dir, { recursive: true }); if (existsSync(file)) renameSync(file, keep);
const page = `<!doctype html><title>t</title><script>
const calls = { notify: { title: "Boundary test" }, unread: { count: 3 }, connect: { address: "https://evil.example.com" }, office: {}, "plugin:dialog|message": { message: "x" }, "plugin:opener|open_url": { url: "https://example.com" }, "plugin:updater|check": {}, "plugin:window|close": { label: "main" }, "plugin:webview|create_webview_window": { options: { label: "x", url: "https://example.com" } } };
(async () => { const out = {}; for (const [k, v] of Object.entries(calls)) { try { await window.__TAURI__.core.invoke(k, v); out[k] = "allowed"; } catch (e) { out[k] = "refused"; } }
  await fetch("/report", { method: "POST", body: JSON.stringify(out) }); location.href = "http://127.0.0.1:3298/other"; setTimeout(() => fetch("/still-here", { method: "POST" }), 1500); })();
</script>`;
const wanted = { notify: "allowed", unread: "allowed", connect: "refused", office: "refused", "plugin:dialog|message": "refused", "plugin:opener|open_url": "refused", "plugin:updater|check": "refused", "plugin:window|close": "refused", "plugin:webview|create_webview_window": "refused" };
let left = false; const other = createServer((q, r) => { left = true; r.end("left"); }).listen(3298, "127.0.0.1");
const result = await new Promise((done, fail) => {
  const s = createServer((q, r) => { let b = ""; q.on("data", (d) => (b += d)).on("end", () => { if (q.url === "/report") s.report = JSON.parse(b); if (q.url === "/still-here") { done(s.report); s.close(); } r.setHeader("content-type", "text/html"); r.end(q.method === "GET" ? page : ""); }); }).listen(3299, "127.0.0.1", () => {
    writeFileSync(file, JSON.stringify({ office: "http://localhost:3299/" })); s.app = spawn(program, { stdio: "inherit" }); child = s.app;
  });
  setTimeout(() => fail(new Error("no answer in 25 s")), 25_000).unref();
}).finally(() => { child?.kill(); other.close(); rmSync(file, { force: true }); if (existsSync(keep)) renameSync(keep, file); });

let bad = 0; for (const [k, v] of Object.entries(wanted)) { const ok = result[k] === v; if (!ok) bad++; console.log(ok ? "ok  " : "FAIL", k, result[k]); }
if (left) bad++; console.log(left ? "FAIL the window left the office" : "ok   other addresses do not open in the window");
process.exit(bad ? 1 : 0);
