import type { Metadata, Viewport } from "next";
import { cookies, headers } from "next/headers";
import type { ReactNode } from "react";
import { LOOK_COOKIE, isDark, readLook } from "@/design-system/theme/appearance";
import { DesignSystem } from "@/design-system/theme/provider";
import { complete, themeCss, type Tokens } from "@/design-system/theme/theme";
import { lang } from "@/lib/lang";
import { site } from "@/lib/site";
import { Providers } from "@/lib/session";
import "./globals.css";

export async function generateMetadata(): Promise<Metadata> {
  const s = await site(); const name = s?.name ?? "Manpower ERP";
  return { metadataBase: new URL(process.env.PUBLIC_URL ?? "http://localhost:3220"), title: { default: name, template: `%s · ${name}` }, icons: { icon: s?.branding.favicon ? "/api/v1/branding/favicon" : "/icon.svg" } };
}
export const viewport: Viewport = { width: "device-width", initialScale: 1 };

export default async function Root({ children }: { children: ReactNode }) {
  const nonce = (await headers()).get("x-nonce") ?? undefined, [s, jar, { lang: l }] = await Promise.all([site(), cookies(), lang()]);
  const theme = complete(s?.theme as Partial<Tokens> | null | undefined), look = readLook(jar.get(LOOK_COOKIE)?.value, theme.mode);
  return <html lang={l} data-mode={isDark(look) ? "dark" : "light"} data-contrast={look.contrast} data-density={look.density ?? theme.density} suppressHydrationWarning><head><style nonce={nonce} dangerouslySetInnerHTML={{ __html: themeCss(theme) }} /></head><body><DesignSystem theme={theme} initial={look} lang={l}><Providers>{children}</Providers></DesignSystem></body></html>;
}
