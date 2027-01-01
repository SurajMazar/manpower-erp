import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { Prose } from "@/components/prose";
import { date } from "@/lib/format";
import { lang } from "@/lib/lang";
import { pub, type PageDoc } from "@/lib/site";
type P = { params: Promise<{ slug: string }> };
const get = async (slug: string) => { const p = /^[a-z0-9-]{1,80}$/.test(slug) ? await pub<PageDoc>(`/pages/${slug}`) : null; return p && ["news", "notice", "article"].includes(p.kind) ? p : null; };
export async function generateMetadata({ params }: P): Promise<Metadata> { const p = await get((await params).slug); return p ? { title: p.title, description: p.seo_description ?? undefined, alternates: { canonical: `/news/${p.slug}` } } : { title: "Page not found" }; }
export default async function Article({ params }: P) { const [p, { lang: l, t, pick }] = await Promise.all([get((await params).slug), lang()]); if (!p) notFound(); return <article className="site py-8"><Link href="/news" className="inline-flex min-h-11 items-center text-primary-text underline">{t("All news", "सबै समाचार")}</Link><h1 className="mt-2 text-3xl font-semibold text-balance">{pick(p.title, p.title_ne)}</h1><p className="mt-1 mb-6 text-muted">{date(p.created_at, { lang: l, calendar: l === "ne" ? "bs" : "ad" })}</p><Prose>{pick(p.body, p.body_ne)}</Prose></article>; }
