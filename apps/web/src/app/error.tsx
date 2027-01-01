"use client";
import { Failure } from "@/design-system";
export default function ErrorPage({ error, reset }: { error: Error; reset: () => void }) { return <main className="mx-auto max-w-lg py-16"><Failure error={error} retry={reset} /></main>; }
