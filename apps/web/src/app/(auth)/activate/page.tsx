import { Suspense } from "react";
import { AuthFrame, NewPasswordForm } from "@/components/auth";
import { lang } from "@/lib/lang";
export const metadata = { title: "Set up your account", robots: { index: false } };
export default async function Page() { const { lang: l, t } = await lang(); return <AuthFrame lang={l} title={t("Set up your account", "आफ्नो खाता तयार गर्नुहोस्")} sub={t("Choose the password you will sign in with.", "लगइन गर्ने पासवर्ड छान्नुहोस्।")}><Suspense><NewPasswordForm kind="activate" lang={l} /></Suspense></AuthFrame>; }
