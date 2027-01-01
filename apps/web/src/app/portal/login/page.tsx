import { Suspense } from "react";
import { AuthFrame, LoginForm } from "@/components/auth";
export const metadata = { title: "Candidate sign-in", robots: { index: false } };
export default function Page() { return <AuthFrame title="Candidate sign-in" sub="उम्मेदवार लगइन"><Suspense><LoginForm portal /></Suspense></AuthFrame>; }
