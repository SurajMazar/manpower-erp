"use client";
import Link from "next/link";
import type { ReactNode } from "react";
import { cn } from "@/design-system";
import { str, type Rec } from "@/lib/api";
export type Col = { key: string; label: string; kind: string };
export type Report = { title: string; subtitle: string; columns: Col[]; rows: Rec[]; notes: string[]; truncated: boolean };
type Cell = (r: Rec, c: Col) => string;
const RIGHT = ["money", "int", "num", "number"], figures = (r: Rec, cols: Col[]) => cols.some((c) => c.kind === "money" && r[c.key] !== null && r[c.key] !== undefined && r[c.key] !== "");
/** On a phone a trial balance shows where every account stands now. How it got there needs more width, or paper. */
const EARLIER = ["od", "oc", "debit", "credit"], OFF = "[@media_screen_and_(max-width:767px)]:hidden";
/** Headings, lines and totals, ruled the way accountants rule them: one line above a total, two below the last. */
export function Statement({ r, cell, busy, narrow, byDay }: { r: Pick<Report, "title" | "columns" | "rows">; cell: Cell; busy?: boolean; narrow?: boolean; byDay?: (d: string) => ReactNode }) {
  const cols = byDay ? r.columns.filter((c) => c.key !== "date") : r.columns, last = r.rows.length - 1, name = Math.max(0, cols.findIndex((c) => c.key !== "code")), three = cols.some((c) => c.key === "od") && cols.some((c) => c.key === "cd"), off = (c: Col) => three && EARLIER.includes(c.key) && OFF; let day = "";
  return <>{three && <p className="mb-2 text-sm text-muted md:hidden print:hidden">Closing balances. Opening balances and movements are on a wider screen, in print and in the export.</p>}<div className={cn("overflow-x-auto", narrow && "max-w-3xl")} tabIndex={0} role="region" aria-label={r.title} aria-busy={busy}><table className={cn("w-full", three && "max-md:[&_td]:px-1.5 max-md:[&_th]:px-1.5 max-md:[&_th]:whitespace-normal", cols.length > 3 && (three ? "md:min-w-[44rem]" : "min-w-[44rem]"))}><thead><tr className="border-b-2 border-ink text-sm text-muted">{cols.map((c) => <th key={c.key} scope="col" className={cn("px-3 py-2 font-medium whitespace-nowrap first:ps-0 last:pe-0", RIGHT.includes(c.kind) ? "text-end" : "text-start", off(c))}>{c.label}</th>)}</tr></thead>
    <tbody>{r.rows.map((x, i) => { const strong = x._bold === true, sum = strong && figures(x, cols), head = strong && !sum, out: ReactNode[] = []; if (byDay && x.date && x.date !== day) { day = str(x.date); out.push(<tr key={`d${i}`}><th scope="colgroup" colSpan={cols.length} className="bg-bg px-2 py-1.5 text-start text-sm font-semibold">{byDay(day)}</th></tr>); }
      out.push(<tr key={i} className={cn("relative align-top", sum ? (i === last ? "grand-total" : "font-semibold [&>td]:border-t [&>td]:border-ink") : head ? "font-semibold" : "border-b border-dotted border-line-strong", x._link ? "hover:bg-surface-2" : "")}>{cols.map((c, n) => <td key={c.key} className={cn("px-3 py-1.5 first:ps-0 last:pe-0 [overflow-wrap:break-word]", n === name && cols.length > 3 && (three ? "min-w-28" : "min-w-36"), head && "pt-5", RIGHT.includes(c.kind) && "num text-end whitespace-nowrap", (c.key === "code" || c.key === "number") && "num whitespace-nowrap text-muted", off(c))} style={n === name && Number(x._level) ? { paddingInlineStart: Number(x._level) * 18 + (n ? 12 : 0) } : undefined}>{n === 0 && x._link ? <Link href={str(x._link)} className="after:absolute after:inset-0">{cell(x, c) || "Open"}</Link> : cell(x, c)}</td>)}</tr>); return out; })}</tbody></table></div></>;
}
/** The balance sheet in its two-sided form: what there is on the right, where it came from on the left. Stacked on small screens. */
export function BothSides({ r, cell }: { r: Report; cell: Cell }) {
  const cut = r.rows.findIndex((x) => x._bold === true && x.account === "Total assets"); if (cut < 0) return <Statement r={r} cell={cell} />;
  const columns = r.columns.filter((c) => c.key !== "code" || r.rows.some((x) => x.code)), part = (title: string, rows: Rec[]) => <section aria-label={title} className="flex flex-col"><Statement r={{ title, columns, rows }} cell={cell} /></section>;
  return <div className="grid gap-x-12 gap-y-10 xl:grid-cols-2">{part("Liabilities and equity", r.rows.slice(cut + 1))}{part("Assets", r.rows.slice(0, cut + 1))}</div>;
}
