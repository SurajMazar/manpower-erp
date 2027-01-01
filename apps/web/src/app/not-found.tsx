import Link from "next/link";
export const metadata = { title: "Page not found" };
export default function NotFound() { return <main className="site-page mx-auto grid min-h-dvh max-w-md place-content-center px-6"><p className="stamp mb-6 justify-self-start text-stamp">Not in the register</p><h1 className="title">This page does not exist</h1><p className="mt-2 text-muted">The address may be wrong, or the page was removed.</p><p className="mt-5"><Link className="text-primary-text underline" href="/">Go to the start page</Link></p></main>; }
