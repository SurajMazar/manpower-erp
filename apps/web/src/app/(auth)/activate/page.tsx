import { Suspense } from "react";
import { AuthFrame, NewPasswordForm } from "@/components/auth";
export const metadata = { title: "Set up your account", robots: { index: false } };
export default function Page() { return <AuthFrame title="Set up your account" sub="Choose the password you will sign in with."><Suspense><NewPasswordForm kind="activate" /></Suspense></AuthFrame>; }
