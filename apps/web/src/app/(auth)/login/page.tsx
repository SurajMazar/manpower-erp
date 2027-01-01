import { Suspense } from "react";
import { AuthFrame, LoginForm } from "@/components/auth";
import { lang } from "@/lib/lang";
export const metadata = { title: "Sign in", robots: { index: false } };
export default async function Page() { const { lang: l, t } = await lang(); return <AuthFrame lang={l} title={t("Sign in", "लगइन")} sub={t("For office staff.", "कार्यालयका कर्मचारीका लागि।")}><Suspense><LoginForm portal={false} lang={l} /></Suspense></AuthFrame>; }
