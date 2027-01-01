"use client";
import Link from "next/link";
import type { ReactNode } from "react";
import { Stamp, cn } from "@/design-system";
import { usePhone } from "@/design-system/hooks/use-media";
import { str, type Rec } from "@/lib/api";
import { date, money, otherCalendar, words } from "@/lib/format";
import { useMe } from "@/lib/session";
import { inWords } from "./amount";

const PARTY: Record<string, string> = { candidates: "/app/r/candidates", employers: "/app/r/employers", vendors: "/app/r/vendors", staff: "/app/r/staff" };
const STAMP: Record<string, [string, "ok" | "danger" | undefined]> = { posted: ["Posted", "ok"], rejected: ["Rejected", "danger"], cancelled: ["Cancelled", "danger"] };
/** The sheet that vouchers, invoices and receipts are drawn on: who, what, number, and the date in both calendars. */
export function Sheetlet({ kind, number, on, children, stamp }: { kind: string; number: string; on: string; children: ReactNode; stamp?: ReactNode }) {
  const { me, view } = useMe();
  return <article className="relative border border-line-strong bg-surface"><header className="flex flex-wrap items-start justify-between gap-x-8 gap-y-2 border-b-2 border-ink px-3 sm:px-5 py-4"><div><p className="font-semibold">{view.lang === "ne" ? (me.organization.name_ne ?? me.organization.name) : me.organization.name}</p><p className="text-lg">{kind}</p></div><dl className="sm:text-end"><div className="flex gap-2 sm:justify-end"><dt className="text-muted">No.</dt><dd className="num font-semibold">{number}</dd></div><div><dt className="sr-only">Date</dt><dd>{date(on, view)}<span className="block text-sm text-muted">{otherCalendar(on, view)}</span></dd></div></dl></header>{children}{stamp && <div className="pointer-events-none absolute end-8 bottom-24 max-sm:static max-sm:px-3 max-sm:pb-5">{stamp}</div>}</article>;
}
/** A voucher as it is written in the book: debits first, credits set in, the reason below, the amount in words, and who signed. */
export function VoucherPaper({ v }: { v: Rec }) {
  const { me, view } = useMe(), lines = v.lines as Rec[], mark = STAMP[str(v.status)], last = (v.approvals as Rec[]).filter((a) => (a.decision ?? a.status) === "approved").at(-1), phone = usePhone(), has = (x: unknown) => str(x) !== "0" && !!str(x);
  const sign: [string, string, unknown][] = [["Prepared by", str(v.created_by_name), v.created_at], ["Approved by", str(last?.name ?? last?.decided_by_name), last?.decided_at ?? last?.at ?? last?.created_at], ["Posted by", str(v.posted_by_name), v.posted_at]];
  return <Sheetlet kind={`${words(v.type)} voucher`} number={str(v.number) || "Draft"} on={str(v.date)} stamp={mark ? <Stamp {...(mark[1] ? { tone: mark[1] } : {})} sub={v.posted_at && v.status === "posted" ? date(v.posted_at, view) : undefined}>{mark[0]}</Stamp> : undefined}>
    <div className="overflow-x-auto" tabIndex={0} role="region" aria-label="Lines"><table className="w-full sm:min-w-[34rem]"><thead><tr className="border-b text-sm text-muted"><th scope="col" className="px-3 sm:px-5 py-2 text-start font-medium">Particulars</th><th scope="col" className="w-20 border-s px-3 text-start font-medium max-sm:hidden">Code</th><th scope="col" className="w-24 border-s sm:w-36 px-3 text-end font-medium">Debit</th><th scope="col" className="w-24 border-s sm:w-36 px-3 pe-3 sm:pe-5 text-end font-medium">Credit</th></tr></thead>
      <tbody>{lines.map((l) => { const credit = has(l.credit); return <tr key={str(l.line_no)} className="align-top"><td className={cn("px-3 sm:px-5 py-2", credit && "ps-8 sm:ps-12")}><span className="text-muted">{credit ? "To " : ""}</span><Link className="font-medium hover:underline" href={`/app/reports/general-ledger?accountId=${str(l.account_id)}`}>{str(l.account)}</Link>{!credit && <span className="text-muted"> Dr.</span>}{l.party ? <Link className="block min-h-6 text-sm leading-6 text-primary-text hover:underline" href={`${PARTY[str(l.party_type)] ?? ""}/${str(l.party_id)}`}>{str(l.party)}</Link> : null}{l.description ? <span className="block text-sm text-muted">{str(l.description)}</span> : null}{l.currency ? <span className="block text-sm text-muted">{money(l.fx_amount, str(l.currency))} at {str(l.fx_rate)}</span> : null}</td><td className="num border-s px-3 py-2 text-muted max-sm:hidden">{str(l.code)}</td><td className="num border-s px-3 py-2 text-end">{has(l.debit) ? money(l.debit) : ""}</td><td className="num border-s px-3 py-2 pe-3 sm:pe-5 text-end">{credit ? money(l.credit) : ""}</td></tr>; })}
        <tr className="align-top"><td className="px-3 sm:px-5 pt-3 pb-4 whitespace-pre-line text-muted [overflow-wrap:anywhere]">(Being {str(v.narration).replace(/^[A-Z](?=[a-z])/, (c) => c.toLowerCase())})</td><td className="border-s max-sm:hidden" /><td className="border-s" /><td className="border-s" /></tr></tbody>
      <tfoot><tr className="grand-total"><th scope="row" colSpan={phone ? 1 : 2} className="px-3 sm:px-5 py-2 text-start">Total {me.organization.currency}</th><td className="num px-3 text-end">{money(v.total)}</td><td className="num px-3 pe-3 sm:pe-5 text-end">{money(v.total)}</td></tr></tfoot></table></div>
    <p className="px-3 sm:px-5 pt-3 text-sm"><span className="text-muted">In words: </span>{inWords(str(v.total), me.organization.currency)}</p>
    <dl className="grid grid-cols-3 gap-6 px-3 sm:px-5 pt-10 pb-5 text-sm">{sign.map(([k, who, at]) => <div key={k}><dd className="min-h-5 font-medium">{who}</dd><dt className="border-t border-ink pt-1 text-muted">{k}{who && at ? <span className="block">{date(at, view)}</span> : null}</dt></div>)}</dl></Sheetlet>;
}
