import { Suspense } from "react";
import { AuthFrame, ForgotForm } from "@/components/auth";
export const metadata = { title: "Reset your password", robots: { index: false } };
export default function Page() { return <AuthFrame title="Reset your password" sub="We send a link to your email address."><Suspense><ForgotForm /></Suspense></AuthFrame>; }
