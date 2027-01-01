import Link from "next/link";
import { Prose } from "@/components/prose";
import { lang } from "@/lib/lang";
import { pub, type PageDoc } from "@/lib/site";
export const metadata = { title: "Services", description: "What the office does for workers and for employers." };
export default async function Services() {
  const [d, { t, pick }] = await Promise.all([pub<{ items: PageDoc[] }>("/pages?kind=service"), lang()]), list = d?.items ?? [];
  return <div className="site py-12"><h1 className="title">{t("What we do", "हामी के गर्छौं")}</h1><div className="mt-10 border-t-2 border-ink">{list.map((p) => <section key={p.slug} className="grid gap-x-16 gap-y-2 border-b py-8 lg:grid-cols-[21rem_minmax(0,1fr)]"><h2 className="head">{pick(p.title, p.title_ne)}</h2><Prose>{pick(p.body ?? p.excerpt, p.body_ne)}</Prose></section>)}{!list.length && <p className="border-b py-6">{t("The office has not written about its services yet.", "कार्यालयले सेवाबारे अझै लेखेको छैन।")}</p>}</div><p className="mt-8 flex flex-wrap gap-x-8"><Link className="inline-flex min-h-11 items-center font-semibold underline underline-offset-4" href="/jobs">{t("I look for work", "म काम खोज्दैछु")}</Link><Link className="inline-flex min-h-11 items-center font-semibold underline underline-offset-4" href="/employers">{t("I look for workers", "म कामदार खोज्दैछु")}</Link></p></div>;
}
