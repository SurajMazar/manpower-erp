/** Just enough of cron to draw a day and say a rule in words. The server decides when something really runs. */
function field(text: string, min: number, max: number): number[] | null {
  const out = new Set<number>();
  for (const part of text.split(",")) { const m = /^(\*|\d+)(?:-(\d+))?(?:\/(\d+))?$/.exec(part); if (!m) return null; const from = m[1] === "*" ? min : Number(m[1]), to = m[1] === "*" || (m[3] && !m[2]) ? max : Number(m[2] ?? m[1]); for (let i = from; i <= to && i <= max; i += Number(m[3] ?? 1) || 1) out.add(i); }
  return [...out].sort((a, b) => a - b);
}
const two = (n: number) => String(n).padStart(2, "0"), DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
/** Minutes after midnight at which a rule starts something, or nothing when the rule cannot be read. */
export function minutesOfDay(cron: string): number[] | null { const [m = "", h = ""] = cron.trim().split(/\s+/), ms = field(m, 0, 59), hs = field(h, 0, 23); return ms && hs ? hs.flatMap((x) => ms.map((y) => x * 60 + y)) : null; }
export function inWords(cron: string): string {
  const [m = "", h = "", d = "", mo = "", w = ""] = cron.trim().split(/\s+/), at = minutesOfDay(cron); if (!at || d !== "*" || mo !== "*") return cron;
  const on = w === "*" ? "Every day" : /^\d$/.test(w) ? `Every ${DAYS[Number(w) % 7] ?? ""}` : null; if (!on) return cron;
  if (h === "*") { const every = /^\*\/(\d+)$/.exec(m); return every ? `Every ${every[1] ?? ""} minutes` : /^\d+$/.test(m) ? `Every hour, ${m} past` : cron; }
  return at.length <= 3 ? `${on} at ${at.map((x) => `${two(Math.floor(x / 60))}:${two(x % 60)}`).join(", ")}` : cron;
}
