import { AuthFrame } from "@/components/auth";
import { Verify } from "@/components/register";
export const metadata = { title: "Confirm your email", robots: { index: false } };
export default function Page() { return <AuthFrame title="Confirm your email"><Verify /></AuthFrame>; }
