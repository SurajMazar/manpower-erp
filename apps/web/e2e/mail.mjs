// A mail catcher for tests: accepts SMTP on MAIL_PORT and writes every message to MAIL_DIR. Never use it in production.
import { createServer } from "node:net";
import { mkdirSync, writeFileSync } from "node:fs";
const dir = process.env.MAIL_DIR ?? ".data/mail", port = Number(process.env.MAIL_PORT ?? 2525);
mkdirSync(dir, { recursive: true });
let n = 0;
createServer((s) => {
  let data = false, body = "", to = "", rest = "";
  s.write("220 localhost test\r\n");
  s.on("error", () => undefined);
  s.on("data", (chunk) => {
    rest += chunk.toString("utf8");
    for (let i; (i = rest.indexOf("\r\n")) >= 0;) {
      const line = rest.slice(0, i); rest = rest.slice(i + 2);
      if (data) {
        if (line !== ".") { body += `${line.replace(/^\.\./, ".")}\n`; continue; }
        data = false; writeFileSync(`${dir}/${Date.now()}-${++n}.eml`, `X-To: ${to}\n${body}`); body = ""; to = ""; s.write("250 stored\r\n");
      } else if (/^(EHLO|HELO)/i.test(line)) s.write("250 localhost\r\n");
      else if (/^RCPT TO/i.test(line)) { to += `${/<(.*)>/.exec(line)?.[1] ?? ""} `; s.write("250 ok\r\n"); }
      else if (/^DATA/i.test(line)) { data = true; s.write("354 go\r\n"); }
      else if (/^QUIT/i.test(line)) { s.write("221 bye\r\n"); s.end(); }
      else s.write("250 ok\r\n");
    }
  });
}).listen(port, "127.0.0.1", () => console.log(`mail catcher on ${port}`));
