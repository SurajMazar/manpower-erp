import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { Prose } from "@/components/prose";
import { lang } from "@/lib/lang";
import { pub, type PageDoc } from "@/lib/site";
type P = { params: Promise<{ slug: string }> };
const get = async (slug: string) => { const p = /^[a-z0-9-]{1,80}$/.test(slug) ? await pub<PageDoc>(`/pages/${slug}`) : null; return p?.kind === "page" ? p : null; };
export async function generateMetadata({ params }: P): Promise<Metadata> { const p = await get((await params).slug); return p ? { title: p.title, description: p.seo_description ?? undefined, alternates: { canonical: `/${p.slug}` } } : { title: "Page not found" }; }
export default async function Written({ params }: P) { const [p, { pick }] = await Promise.all([get((await params).slug), lang()]); if (!p) notFound(); return <article className="site py-10"><h1 className="mb-6 text-3xl font-semibold text-balance">{pick(p.title, p.title_ne)}</h1><Prose>{pick(p.body, p.body_ne)}</Prose></article>; }
