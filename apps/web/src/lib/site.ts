import "server-only";
import { cache } from "react";

const API = process.env.API_URL ?? "http://127.0.0.1:3210";
export type Site = { name: string; name_ne: string | null; country: string; captchaSiteKey: string | null; branding: { logo: unknown; favicon: unknown }; theme: Record<string, string | number> | null; pages: { slug: string; title: string; title_ne: string | null }[]; website: { address: string; email: string; phone: string; intro: string; tagline: string; licenceNo: string; officeHours: string; showSalary: boolean } };
export type PageDoc = { slug: string; kind: string; title: string; title_ne: string | null; body: string | null; body_ne: string | null; excerpt?: string; seo_description: string | null; created_at: string; updated_at: string };
export type Job = { id: string; slug: string; title: string; title_ne: string | null; category: string; country: string; currency: string | null; salary: string | null; contract_months: number; openings: number; apply_by: string; published_at: string; [k: string]: unknown };
/** Public data, fetched on the server. `null` means "not found"; anything else that goes wrong is an error the page must show. */
export async function pub<T>(path: string, seconds = 30): Promise<T | null> {
  const r = await fetch(`${API}/api/v1/public${path}`, { next: { revalidate: seconds } });
  if (r.status === 404) return null;
  if (!r.ok) throw new Error(`public API answered ${r.status}`);
  return (await r.json()) as T;
}
export const site = cache(async (): Promise<Site | null> => { try { return await pub<Site>("/site"); } catch { return null; } });
