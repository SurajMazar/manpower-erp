import { Suspense } from "react";
import { AuthFrame, LoginForm } from "@/components/auth";
import { lang } from "@/lib/lang";
export const metadata = { title: "Candidate sign-in", robots: { index: false } };
export default async function Page() { const { lang: l, t } = await lang(); return <AuthFrame portal lang={l} title={t("Your account", "तपाईंको खाता")} sub={t("See where your application is.", "तपाईंको आवेदन कहाँ पुग्यो, हेर्नुहोस्।")}><Suspense><LoginForm portal lang={l} /></Suspense></AuthFrame>; }
