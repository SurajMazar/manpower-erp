import type { Metadata, Viewport } from "next";
import { headers } from "next/headers";
import type { ReactNode } from "react";
import { site } from "@/lib/site";
import { themeCss, type Tokens } from "@/lib/theme";
import { Providers } from "@/lib/session";
import "./globals.css";

export async function generateMetadata(): Promise<Metadata> {
  const s = await site(); const name = s?.name ?? "Manpower ERP";
  return { metadataBase: new URL(process.env.PUBLIC_URL ?? "http://localhost:3220"), title: { default: name, template: `%s · ${name}` }, icons: { icon: s?.branding.favicon ? "/api/v1/branding/favicon" : "/icon.svg" } };
}
export const viewport: Viewport = { width: "device-width", initialScale: 1 };

export default async function Root({ children }: { children: ReactNode }) {
  const nonce = (await headers()).get("x-nonce") ?? undefined, s = await site();
  const theme = s?.theme as Partial<Tokens> | null | undefined;
  // Applies the saved light or dark choice before the first paint.
  const boot = `try{var p=JSON.parse(localStorage.getItem("erp-look")||"{}"),d=document.documentElement;d.dataset.mode=p.mode==="dark"||(p.mode==="system"&&matchMedia("(prefers-color-scheme: dark)").matches)?"dark":"light";if(p.contrast)d.dataset.contrast=p.contrast;if(p.density)d.dataset.density=p.density}catch(e){}`;
  return <html lang="en" data-mode="light" data-density={theme?.density ?? "comfortable"} suppressHydrationWarning><head><style nonce={nonce} dangerouslySetInnerHTML={{ __html: themeCss(theme) }} /><script nonce={nonce} suppressHydrationWarning dangerouslySetInnerHTML={{ __html: boot }} /></head><body><Providers>{children}</Providers></body></html>;
}
