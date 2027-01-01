import Link from "next/link";
import { Prose } from "@/components/prose";
import { lang } from "@/lib/lang";
import { pub, type PageDoc } from "@/lib/site";
export const metadata = { title: "Questions and answers" };
export default async function Faq() { const [d, { t, pick }] = await Promise.all([pub<{ items: PageDoc[] }>("/pages?kind=faq"), lang()]); return <div className="site py-10"><h1 className="text-3xl font-semibold">{t("Questions and answers", "प्रश्न र उत्तर")}</h1><div className="mt-6 border-t">{d?.items.map((p) => <details key={p.slug} className="border-b"><summary className="flex min-h-14 cursor-pointer items-center py-3 text-lg font-medium">{pick(p.title, p.title_ne)}</summary><div className="pb-5"><Prose>{pick(p.body, p.body_ne)}</Prose></div></details>)}</div><p className="mt-6 text-muted">{t("Your question is not here?", "तपाईंको प्रश्न यहाँ छैन?")} <Link className="text-primary-text underline" href="/contact">{t("Ask the office", "कार्यालयमा सोध्नुहोस्")}</Link></p></div>; }
