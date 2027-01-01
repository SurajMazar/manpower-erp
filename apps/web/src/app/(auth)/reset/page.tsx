import { Suspense } from "react";
import { AuthFrame, NewPasswordForm } from "@/components/auth";
import { lang } from "@/lib/lang";
export const metadata = { title: "Choose a new password", robots: { index: false } };
export default async function Page() { const { lang: l, t } = await lang(); return <AuthFrame lang={l} title={t("Choose a new password", "नयाँ पासवर्ड छान्नुहोस्")}><Suspense><NewPasswordForm kind="reset" lang={l} /></Suspense></AuthFrame>; }
