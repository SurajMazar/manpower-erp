import { Suspense } from "react";
import { AuthFrame, NewPasswordForm } from "@/components/auth";
export const metadata = { title: "Choose a new password", robots: { index: false } };
export default function Page() { return <AuthFrame title="Choose a new password" sub=""><Suspense><NewPasswordForm kind="reset" /></Suspense></AuthFrame>; }
