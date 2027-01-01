import Link from "next/link";
import { nepali } from "@/lib/format";
import { lang } from "@/lib/lang";
import { pub, type Job } from "@/lib/site";
import { JobRow, SearchForm } from "../job-row";
export const metadata = { title: "Jobs abroad", description: "Open jobs abroad with salary, working hours and contract length." };
type Found = { items: Job[]; total: number; page: number; pageSize: number; filters: { country: string; category: string; n: number }[] };
export default async function Jobs({ searchParams }: { searchParams: Promise<Record<string, string | undefined>> }) {
  const p = await searchParams, qs = new URLSearchParams(); for (const k of ["q", "country", "category", "page"]) if (p[k]) qs.set(k, p[k] ?? "");
  const [d, { lang: l, t }] = await Promise.all([pub<Found>(`/jobs?${qs}`), lang()]), all = d?.filters ?? [], countries = [...new Set(all.map((f) => f.country))].sort(), cats = [...new Set(all.filter((f) => !p.country || f.country === p.country).map((f) => f.category))].sort();
  const to = (n: Record<string, string>) => { const x = new URLSearchParams(qs); for (const [k, v] of Object.entries(n)) { if (v) x.set(k, v); else x.delete(k); } const s = x.toString(); return s ? `/jobs?${s}` : "/jobs"; }, last = d ? Math.max(1, Math.ceil(d.total / d.pageSize)) : 1, page = d?.page ?? 1, total = d?.total ?? 0, step = "inline-flex min-h-11 items-center font-semibold underline underline-offset-4";
  return <><div className="bg-side pt-10 pb-8 text-side-ink"><div className="site"><h1 className="title">{t("Jobs abroad", "वैदेशिक जागिर")}</h1><div className="mt-6"><SearchForm t={t} l={l} q={p.q ?? ""} c={p.country ?? ""} countries={countries} dark /></div></div></div>
    <div className="site pt-7">{cats.length > 1 && <nav aria-label={t("Kind of work", "कामको प्रकार")} className="flex flex-wrap gap-x-6 border-b">{["", ...cats].map((c) => <Link key={c} href={to({ category: c, page: "" })} aria-current={(p.category ?? "") === c ? "true" : undefined} className="-mb-px inline-flex min-h-11 items-center border-b-[3px] border-transparent text-muted hover:text-ink aria-[current=true]:border-stamp aria-[current=true]:font-semibold aria-[current=true]:text-ink">{c || t("All work", "सबै काम")}</Link>)}</nav>}
      <p className="my-5 text-muted" role="status">{nepali(total, l)} {t(total === 1 ? "job" : "jobs", "जागिर")}</p>{d?.items.length ? <ul className="grid gap-3">{d.items.map((j) => <JobRow key={j.id} j={j} t={t} l={l} />)}</ul> : <p className="border-y py-6">{t("No job matches your search. Try another word or country.", "खोजसँग मिल्ने जागिर भेटिएन। अर्को शब्द वा देश छान्नुहोस्।")} <Link className="text-primary-text underline" href="/jobs">{t("Show all jobs", "सबै जागिर हेर्नुहोस्")}</Link></p>}
      {last > 1 && <nav aria-label={t("Pages", "पृष्ठ")} className="mt-6 flex items-center justify-between">{page > 1 ? <Link className={step} href={to({ page: String(page - 1) })}>{t("Newer", "नयाँ")}</Link> : <span />}<span className="num">{nepali(`${page} / ${last}`, l)}</span>{page < last ? <Link className={step} href={to({ page: String(page + 1) })}>{t("Older", "पुराना")}</Link> : <span />}</nav>}</div></>;
}
