import { bsLong, nepaliDigits, toBs } from "./calendar";

export type Lang = "en" | "ne";
export type View = { lang: Lang; calendar: "ad" | "bs" };
const ZONE = "Asia/Kathmandu";
/** Indian-style grouping, the way amounts are written in Nepal: 12,34,567.50 */
export function money(v: unknown, currency?: string | null): string {
  if (v === null || v === undefined || v === "") return "–";
  const s = String(v), neg = s.startsWith("-"); const [whole = "0", dec = ""] = s.replace("-", "").split(".");
  const head = whole.slice(0, -3), tail = whole.slice(-3);
  const g = head ? `${head.replace(/\B(?=(\d{2})+(?!\d))/g, ",")},${tail}` : tail;
  return `${currency ? `${currency} ` : ""}${neg ? "−" : ""}${g}.${dec.padEnd(2, "0")}`;
}
/** Figures in the script of the reader. */
export const nepali = (v: string | number, lang: Lang) => (lang === "ne" ? nepaliDigits(String(v)) : String(v));
export const number = (v: unknown) => (v === null || v === undefined ? "–" : new Intl.NumberFormat("en-IN").format(Number(v)));
export function date(v: unknown, view: View): string {
  if (!v) return "–"; const s = String(v);
  const day = s.length > 10 ? new Intl.DateTimeFormat("en-CA", { timeZone: ZONE }).format(new Date(s)) : s;
  if (view.calendar === "bs") { const b = toBs(day); if (b) return view.lang === "ne" ? nepaliDigits(b) : b; }
  return new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }).format(new Date(`${day}T00:00:00Z`));
}
export function time(v: unknown, view: View): string {
  if (!v) return "–"; const d = new Date(String(v)); if (Number.isNaN(d.getTime())) return "–";
  return `${date(v, view)}, ${new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", timeZone: ZONE }).format(d)}`;
}
export function ago(v: unknown): string {
  if (!v) return "–"; const s = (Date.now() - new Date(String(v)).getTime()) / 1000;
  const f = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
  for (const [u, n] of [["day", 86400], ["hour", 3600], ["minute", 60]] as const) if (Math.abs(s) >= n) return f.format(-Math.round(s / n), u);
  return "just now";
}
export const today = () => new Intl.DateTimeFormat("en-CA", { timeZone: ZONE }).format(new Date());
export const addDays = (d: string, n: number) => new Date(new Date(`${d}T00:00:00Z`).getTime() + n * 864e5).toISOString().slice(0, 10);
export const bytes = (n: unknown) => { const x = Number(n) || 0; return x < 1024 ? `${x} B` : x < 1048576 ? `${Math.round(x / 1024)} KB` : `${(x / 1048576).toFixed(1)} MB`; };
export const words = (s: unknown) => { const t = String(s ?? "").replaceAll("_", " ").replaceAll("-", " "); return t.charAt(0).toUpperCase() + t.slice(1); };
export const otherCalendar = (ad: string, view: View) => (view.calendar === "bs" ? date(ad, { ...view, calendar: "ad" }) : `${bsLong(ad, view.lang)} BS`);
/** datetime-local works in the device's zone; the office works in Nepal time. */
export const toLocalInput = (iso: string) => { const p = Object.fromEntries(new Intl.DateTimeFormat("en-GB", { timeZone: ZONE, year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).formatToParts(new Date(iso)).map((x) => [x.type, x.value])); return `${p.year}-${p.month}-${p.day}T${p.hour}:${p.minute}`; };
export const fromLocalInput = (v: string) => (v ? new Date(`${v}:00+05:45`).toISOString() : null);
