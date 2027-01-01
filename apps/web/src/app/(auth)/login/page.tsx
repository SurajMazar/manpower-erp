import { Suspense } from "react";
import { AuthFrame, LoginForm } from "@/components/auth";
export const metadata = { title: "Sign in", robots: { index: false } };
export default function Page() { return <AuthFrame title="Sign in" sub="For office staff."><Suspense><LoginForm portal={false} /></Suspense></AuthFrame>; }
