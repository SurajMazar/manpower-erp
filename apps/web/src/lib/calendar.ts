import NepaliDate from "nepali-date-converter";

/** Nepali (Bikram Sambat) dates. The server uses its own table; both agree for 2000–2090 BS. */
const MONTHS = { en: ["Baishakh", "Jestha", "Ashadh", "Shrawan", "Bhadra", "Ashwin", "Kartik", "Mangsir", "Poush", "Magh", "Falgun", "Chaitra"], ne: ["बैशाख", "जेठ", "असार", "साउन", "भदौ", "असोज", "कात्तिक", "मंसिर", "पुस", "माघ", "फागुन", "चैत"] };
const pad = (n: number) => String(n).padStart(2, "0");
/** "2026-07-17" → "2083-04-01". Returns null outside the supported range. */
export function toBs(ad: string): string | null {
  const [y, m, d] = ad.slice(0, 10).split("-").map(Number);
  if (!y || !m || !d) return null;
  try { const b = NepaliDate.fromAD(new Date(y, m - 1, d)).getBS(); return `${b.year}-${pad(b.month + 1)}-${pad(b.date)}`; } catch { return null; }
}
export function toAd(bs: string): string | null {
  const m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(bs.trim());
  if (!m) return null;
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
  if (mo < 1 || mo > 12 || d < 1 || d > 32) return null;
  try { const a = new NepaliDate(y, mo - 1, d).getAD(); const ad = `${a.year}-${pad(a.month + 1)}-${pad(a.date)}`; return toBs(ad) === `${y}-${pad(mo)}-${pad(d)}` ? ad : null; } catch { return null; }
}
export const nepaliDigits = (s: string) => s.replace(/\d/g, (d) => "०१२३४५६७८९"[Number(d)] ?? d);
export function bsLong(ad: string, lang: "en" | "ne"): string {
  const b = toBs(ad); if (!b) return "";
  const [y, m, d] = b.split("-").map(Number);
  const s = `${d} ${MONTHS[lang][(m ?? 1) - 1]} ${y}`;
  return lang === "ne" ? nepaliDigits(s) : s;
}
