import type generatePicker from "antd/es/date-picker/generatePicker";
import { toAd, toBs } from "@/lib/calendar";

/** A moment in the Bikram Sambat calendar: days since 1970-01-01 and seconds of that day. */
export type Bs = { n: number; s: number };
const DAY = 864e5, iso = (n: number) => new Date(n * DAY).toISOString().slice(0, 10), epoch = (ad: string) => Math.round(Date.parse(`${ad}T00:00:00Z`) / DAY);
const pad = (n: number, w = 2) => String(n).padStart(w, "0");
const FIRST_YEAR = 2000, LAST_YEAR = 2089, months = new Map<number, number>();
/** Months have 29 to 32 days, and no rule predicts which. */
export function monthDays(y: number, m: number): number { const k = y * 12 + m; let d = months.get(k); if (d === undefined) { d = 32; while (d > 28 && !toAd(`${y}-${pad(m + 1)}-${pad(d)}`)) d--; months.set(k, d); } return d; }
const MIN = epoch(toAd(`${FIRST_YEAR}-01-01`) ?? "1943-04-14"), MAX = epoch(toAd(`${LAST_YEAR}-12-${pad(monthDays(LAST_YEAR, 11))}`) ?? "2033-04-13"), clamp = (n: number) => Math.min(MAX, Math.max(MIN, n));
const parts = (v: Bs): [number, number, number] => { const [y = FIRST_YEAR, m = 1, d = 1] = (toBs(iso(clamp(v.n))) ?? "").split("-").map(Number); return [y, m - 1, d]; };
const make = (y: number, m: number, d: number, s: number): Bs => { const at = y * 12 + m, yy = Math.min(LAST_YEAR, Math.max(FIRST_YEAR, Math.floor(at / 12))), mm = ((at % 12) + 12) % 12; const ad = toAd(`${yy}-${pad(mm + 1)}-${pad(Math.min(d, monthDays(yy, mm)))}`); return { n: ad ? epoch(ad) : MIN, s }; };
export const BS_MONTHS = { en: ["Baishakh", "Jestha", "Ashadh", "Shrawan", "Bhadra", "Ashwin", "Kartik", "Mangsir", "Poush", "Magh", "Falgun", "Chaitra"], ne: ["बैशाख", "जेठ", "असार", "साउन", "भदौ", "असोज", "कात्तिक", "मंसिर", "पुस", "माघ", "फागुन", "चैत"] };
const ne = (locale: string) => locale.startsWith("ne"), hm = (s: number) => [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60] as const;
const now = (): Bs => { const t = new Date(Date.now() + 5.75 * 36e5); return { n: Math.floor(t.getTime() / DAY), s: t.getUTCHours() * 3600 + t.getUTCMinutes() * 60 }; };
export const fromAd = (ad: string, s = 0): Bs | null => (/^\d{4}-\d{2}-\d{2}$/.test(ad) && toBs(ad) ? { n: epoch(ad), s } : null);
export const adOf = (v: Bs) => iso(v.n);

/** Lets Ant Design's pickers draw real Nepali months, from Baishakh to Chaitra, with the right number of days. */
type Engine = Parameters<typeof generatePicker<Bs>>[0];
export const nepali: Engine = {
  getNow: now, getFixedDate: (x) => fromAd(x.slice(0, 10)) ?? now(), getEndDate: (v) => { const [y, m] = parts(v); return make(y, m, monthDays(y, m), v.s); },
  getWeekDay: (v) => (((v.n + 4) % 7) + 7) % 7, getYear: (v) => parts(v)[0], getMonth: (v) => parts(v)[1], getDate: (v) => parts(v)[2], getHour: (v) => hm(v.s)[0], getMinute: (v) => hm(v.s)[1], getSecond: (v) => hm(v.s)[2], getMillisecond: () => 0,
  addYear: (v, k) => { const [y, m, d] = parts(v); return make(y + k, m, d, v.s); }, addMonth: (v, k) => { const [y, m, d] = parts(v); return make(y, m + k, d, v.s); }, addDate: (v, k) => ({ n: v.n + k, s: v.s }),
  setYear: (v, y) => { const [, m, d] = parts(v); return make(y, m, d, v.s); }, setMonth: (v, m) => { const [y, , d] = parts(v); return make(y, m, d, v.s); }, setDate: (v, d) => { const [y, m] = parts(v); return make(y, m, d, v.s); },
  setHour: (v, h) => ({ ...v, s: h * 3600 + (v.s % 3600) }), setMinute: (v, m) => ({ ...v, s: hm(v.s)[0] * 3600 + m * 60 + (v.s % 60) }), setSecond: (v, s) => ({ ...v, s: v.s - (v.s % 60) + s }), setMillisecond: (v) => v,
  isAfter: (a, b) => a.n * 86400 + a.s > b.n * 86400 + b.s, isValidate: (v) => Number.isFinite(v.n) && v.n >= MIN && v.n <= MAX,
  locale: {
    getWeekFirstDay: () => 0, getWeekFirstDate: (_, v) => ({ n: v.n - ((((v.n + 4) % 7) + 7) % 7), s: v.s }), getWeek: (_, v) => { const [y] = parts(v); return Math.floor((v.n - make(y, 0, 1, 0).n) / 7) + 1; },
    getShortWeekDays: (l) => (ne(l) ? ["आ", "सो", "मं", "बु", "बि", "शु", "श"] : ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]), getShortMonths: (l) => BS_MONTHS[ne(l) ? "ne" : "en"],
    format: (l, v, f) => { const [y, m, d] = parts(v), [h, i, s] = hm(v.s), name = BS_MONTHS[ne(l) ? "ne" : "en"][m] ?? ""; return f.replace(/YYYY|MMMM|MMM|MM|M|DD|D|HH|H|mm|ss/g, (t) => ({ YYYY: String(y), MMMM: name, MMM: name, MM: pad(m + 1), M: String(m + 1), DD: pad(d), D: String(d), HH: pad(h), H: String(h), mm: pad(i), ss: pad(s) })[t] ?? t); },
    parse: (_, text) => { const x = /^(\d{4})-(\d{1,2})-(\d{1,2})(?: (\d{1,2}):(\d{2}))?/.exec(text.trim()); if (!x) return null; const ad = toAd(`${x[1]}-${x[2]}-${x[3]}`); return ad ? { n: epoch(ad), s: Number(x[4] ?? 0) * 3600 + Number(x[5] ?? 0) * 60 } : null; },
  },
};
