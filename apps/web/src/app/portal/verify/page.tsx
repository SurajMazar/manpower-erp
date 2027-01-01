import { AuthFrame } from "@/components/auth";
import { Verify } from "@/components/register";
import { lang } from "@/lib/lang";
export const metadata = { title: "Confirm your email", robots: { index: false } };
export default async function Page() { const { lang: l, t } = await lang(); return <AuthFrame portal lang={l} title={t("Confirm your email", "इमेल पुष्टि गर्नुहोस्")}><Verify lang={l} /></AuthFrame>; }
