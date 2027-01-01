import { Suspense } from "react";
import { AuthFrame, ForgotForm } from "@/components/auth";
import { lang } from "@/lib/lang";
export const metadata = { title: "Reset your password", robots: { index: false } };
export default async function Page() { const { lang: l, t } = await lang(); return <AuthFrame lang={l} title={t("Reset your password", "नयाँ पासवर्ड बनाउनुहोस्")} sub={t("We send a link to your email address.", "तपाईंको इमेलमा लिंक पठाउँछौं।")}><Suspense><ForgotForm lang={l} /></Suspense></AuthFrame>; }
