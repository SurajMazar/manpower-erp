import Link from "next/link";
import { date } from "@/lib/format";
import { lang } from "@/lib/lang";
import { pub, type PageDoc } from "@/lib/site";
export const metadata = { title: "News and notices" };
export default async function News() { const [d, { lang: l, t, pick }] = await Promise.all([pub<{ items: PageDoc[] }>("/pages"), lang()]), list = (d?.items ?? []).filter((p) => ["news", "notice", "article"].includes(p.kind)); return <div className="site py-10"><h1 className="text-3xl font-semibold">{t("News and notices", "समाचार र सूचना")}</h1>{list.length ? <ul className="mt-6 divide-y border-y">{list.map((p) => <li key={p.slug} className="relative py-5"><h2 className="text-lg font-semibold"><Link href={`/news/${p.slug}`} className="after:absolute after:inset-0 hover:underline">{pick(p.title, p.title_ne)}</Link></h2><p className="max-w-[68ch] text-muted">{p.excerpt}</p><p className="mt-1 text-sm text-muted">{date(p.created_at, { lang: l, calendar: l === "ne" ? "bs" : "ad" })}</p></li>)}</ul> : <p className="mt-4 text-muted">{t("Nothing has been published yet.", "अहिलेसम्म केही प्रकाशित भएको छैन।")}</p>}</div>; }
