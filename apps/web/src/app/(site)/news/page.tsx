import Link from "next/link";
import { date } from "@/lib/format";
import { lang } from "@/lib/lang";
import { pub, type PageDoc } from "@/lib/site";
export const metadata = { title: "News and notices" };
export default async function News() { const [d, { lang: l, t, pick }] = await Promise.all([pub<{ items: PageDoc[] }>("/pages"), lang()]), list = (d?.items ?? []).filter((p) => ["news", "notice", "article"].includes(p.kind)); return <div className="site py-12"><h1 className="title">{t("News and notices", "समाचार र सूचना")}</h1>{list.length ? <ul className="mt-10 divide-y border-t-2 border-b border-t-ink">{list.map((p) => <li key={p.slug} className="relative grid gap-x-16 gap-y-1 py-7 lg:grid-cols-[21rem_minmax(0,1fr)]"><p className="text-muted">{date(p.created_at, { lang: l, calendar: l === "ne" ? "bs" : "ad" })}</p><div><h2 className="text-xl font-semibold"><Link href={`/news/${p.slug}`} className="after:absolute after:inset-0 hover:underline">{pick(p.title, p.title_ne)}</Link></h2><p className="max-w-[62ch] text-muted">{p.excerpt}</p></div></li>)}</ul> : <p className="mt-4 text-muted">{t("Nothing has been published yet.", "अहिलेसम्म केही प्रकाशित भएको छैन।")}</p>}</div>; }
