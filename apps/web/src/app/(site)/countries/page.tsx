import Link from "next/link";
import { country } from "@/lib/countries";
import { nepali } from "@/lib/format";
import { lang } from "@/lib/lang";
import { pub } from "@/lib/site";
export const metadata = { title: "Countries", description: "The countries with open jobs, and the kind of work in each." };
export default async function Countries() {
  const [d, { lang: l, t }] = await Promise.all([pub<{ filters: { country: string; category: string; n: number }[] }>("/jobs"), lang()]), by = new Map<string, { n: number; work: { category: string; n: number }[] }>();
  for (const f of d?.filters ?? []) { const c = by.get(f.country) ?? { n: 0, work: [] }; c.n += f.n; c.work.push(f); by.set(f.country, c); }
  const list = [...by].sort((a, b) => b[1].n - a[1].n || country(a[0], l).localeCompare(country(b[0], l)));
  return <div className="site py-12"><h1 className="title">{t("Where the work is", "काम कहाँ छ")}</h1><p className="mt-3 max-w-[58ch] lead text-muted">{t("These countries have jobs you can apply for today.", "यी देशका जागिरमा आज नै आवेदन दिन सकिन्छ।")}</p>{list.length ? <ul className="mt-10 border-t-2 border-ink">{list.map(([c, x]) => <li key={c} className="grid grid-cols-[5rem_minmax(0,1fr)] items-start gap-x-5 border-b py-7 sm:grid-cols-[9rem_minmax(0,1fr)_auto]"><span aria-hidden className="font-mono text-5xl leading-none font-medium tracking-tighter sm:text-7xl">{c}</span><div className="min-w-0"><h2 className="head"><Link className="hover:underline" href={`/jobs?country=${c}`}>{country(c, l)}</Link></h2><ul className="mt-2 flex flex-wrap gap-x-6">{x.work.map((w) => <li key={w.category}><Link className="inline-flex min-h-10 items-center text-primary-text underline underline-offset-4" href={`/jobs?country=${c}&category=${encodeURIComponent(w.category)}`}>{w.category}</Link></li>)}</ul></div><p className="text-muted max-sm:col-start-2"><span className="num text-xl font-semibold text-ink">{nepali(x.n, l)}</span> {t(x.n === 1 ? "open job" : "open jobs", "खुला जागिर")}</p></li>)}</ul> : <p className="mt-8 border-y py-6">{t("No job is open right now.", "अहिले कुनै जागिर खुला छैन।")} <Link className="text-primary-text underline" href="/contact">{t("Ask the office", "कार्यालयमा सोध्नुहोस्")}</Link></p>}</div>;
}
