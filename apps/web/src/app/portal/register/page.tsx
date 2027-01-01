import { AuthFrame } from "@/components/auth";
import { Register } from "@/components/register";
import { lang } from "@/lib/lang";
export const metadata = { title: "Create an account" };
export default async function Page() { const { lang: l, t } = await lang(); return <AuthFrame portal lang={l} wide title={t("Create an account", "खाता खोल्नुहोस्")} sub={t("With an account you apply, add your papers and follow every step.", "खाताबाट आवेदन दिन, कागजात थप्न र हरेक चरण हेर्न सकिन्छ।")}><Register lang={l} /></AuthFrame>; }
