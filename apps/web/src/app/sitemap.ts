import type { MetadataRoute } from "next";
import { pub, site, type Job, type PageDoc } from "@/lib/site";
export const dynamic = "force-dynamic";
export default async function sitemap(): Promise<MetadataRoute.Sitemap> { const base = process.env.PUBLIC_URL ?? "http://localhost:3220", [s, jobs, pages] = await Promise.all([site(), pub<{ items: Job[] }>("/jobs"), pub<{ items: PageDoc[] }>("/pages")]); return ["", "/jobs", "/countries", "/services", "/employers", "/news", "/faq", "/contact", ...(s?.pages ?? []).map((p) => `/${p.slug}`), ...(jobs?.items ?? []).map((j) => `/jobs/${j.slug}`), ...(pages?.items ?? []).filter((p) => ["news", "notice", "article"].includes(p.kind)).map((p) => `/news/${p.slug}`)].map((u) => ({ url: `${base}${u}` })); }
