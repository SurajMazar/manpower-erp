import Link from "next/link";
export const metadata = { title: "Page not found" };
export default function NotFound() { return <main className="mx-auto grid min-h-dvh max-w-md place-content-center px-6 text-center"><h1 className="text-2xl font-semibold">This page does not exist</h1><p className="mt-2 text-muted">The address may be wrong, or the page was removed.</p><p className="mt-5"><Link className="text-primary-text underline" href="/">Go to the start page</Link></p></main>; }
