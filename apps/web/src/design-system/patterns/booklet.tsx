import Link from "next/link";
import type { ReactNode } from "react";
/** A passport as it lies on the table: cover edge, masked number, and where the booklet is now. */
export const Booklet = ({ href, number, country, holder, state, place, foot }: { href?: string; number: string; country: string; holder: string; state: ReactNode; place?: ReactNode; foot?: ReactNode }) => {
  const body = <><span aria-hidden className="grid place-items-center bg-[#173a2b] text-[#d8c48a] [writing-mode:vertical-rl]"><span className="rotate-180 text-[10px] font-semibold tracking-[0.2em]">PASSPORT</span></span><span className="min-w-0 px-3 py-2.5"><span className="flex items-baseline justify-between gap-2"><span className="num font-medium">{number}</span><span className="num text-sm text-muted">{country}</span></span><span className="block truncate text-sm">{holder}</span><span className="mt-1.5 block text-sm">{state}</span>{place && <span className="block truncate text-sm text-muted">{place}</span>}{foot && <span className="mt-1 block text-xs">{foot}</span>}</span></>;
  const cls = "grid grid-cols-[1.75rem_1fr] overflow-hidden rounded-md border border-line-strong bg-surface"; return href ? <Link href={href} className={`${cls} hover:border-ink`}>{body}</Link> : <div className={cls}>{body}</div>;
};
