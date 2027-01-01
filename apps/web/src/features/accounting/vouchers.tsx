"use client";
import { Segmented } from "antd";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useState } from "react";
import { DateInput, StatusBadge } from "@/components/fields";
import { VOUCHER_TYPES } from "@/components/money";
import { Button, Empty, Input, LinkButton, Loaded, PageHeader, Pager, Select, Table } from "@/design-system";
import { Plus } from "@/design-system/icons";
import { query, str, type Page, type Rec } from "@/lib/api";
import { date, money, otherCalendar, words } from "@/lib/format";
import { useApi, useMe } from "@/lib/session";
/** Entries in the order of a daybook: by day, with the day written in both calendars. */
export function VouchersPage() {
  const sp = useSearchParams(), p = Object.fromEntries(sp.entries()), router = useRouter(), { can, view } = useMe(), [text, setText] = useState(p.q ?? ""), go = (n: Rec) => router.replace(`/app/accounting/vouchers${query({ ...p, page: "", ...n })}`, { scroll: false });
  useEffect(() => { const t = setTimeout(() => { if (text !== (sp.get("q") ?? "")) go({ q: text }); }, 300); return () => clearTimeout(t); });
  const q = useApi<Page>(`/accounting/vouchers${query(p)}`, { keep: true }), filtered = Object.keys(p).some((k) => k !== "page");
  return <><PageHeader title="Vouchers" sub="Posted vouchers are never changed or deleted, only reversed." actions={<><LinkButton href="/app/reports/daybook">Print the daybook</LinkButton>{can("accounting.voucher.create") && <LinkButton look="primary" href="/app/accounting/vouchers/new"><Plus />New voucher</LinkButton>}</>} />
    <div className="mb-2 overflow-x-auto"><Segmented aria-label="Status" value={p.status ?? ""} onChange={(v) => go({ status: v })} options={[["", "All"], ["draft", "Drafts"], ["submitted", "To approve"], ["approved", "To post"], ["posted", "Posted"], ["rejected", "Rejected"], ["cancelled", "Cancelled"]].map(([value = "", label = ""]) => ({ value, label }))} /></div>
    <div className="mb-3 flex flex-wrap items-center gap-2"><Input type="search" aria-label="Search vouchers" placeholder="Number, narration or reference" className="w-full sm:w-64" value={text} onChange={(e) => setText(e.target.value)} /><Select aria-label="Type" className="w-auto min-w-32 max-sm:flex-1" empty="Any type" value={p.type ?? ""} onChange={(x) => go({ type: x })} options={VOUCHER_TYPES} /><div className="flex items-center gap-2 max-sm:w-full"><div className="w-36 max-sm:w-auto max-sm:flex-1"><DateInput aria-label="From" value={p.from ?? ""} onChange={(v) => go({ from: v })} /></div><span className="text-muted">to</span><div className="w-36 max-sm:w-auto max-sm:flex-1"><DateInput aria-label="To" value={p.to ?? ""} onChange={(v) => go({ to: v })} /></div></div>{filtered && <Button look="quiet" onClick={() => { setText(""); router.replace("/app/accounting/vouchers"); }}>Clear all</Button>}</div>
    <Loaded q={q}>{(d) => d.items.length ? <><Table caption="Vouchers" sticky busy={q.isPlaceholderData} rows={d.items} rowKey={(r) => str(r.id)} href={(r) => `/app/accounting/vouchers/${str(r.id)}`} group={(r) => ({ key: str(r.date), label: <>{date(r.date, view)} <span className="font-normal text-muted">{otherCalendar(str(r.date), view)}</span></> })} columns={[{ key: "x", label: "Narration", cell: (r) => str(r.narration) }, { key: "t", label: "Type", cell: (r) => words(r.type) }, { key: "n", label: "Number", cell: (r) => <span className="num whitespace-nowrap text-muted">{str(r.number) || "–"}</span> }, { key: "s", label: "Status", cell: (r) => <span className="inline-flex gap-3"><StatusBadge value={r.status} />{r.reversed_by_id ? <StatusBadge value="reversed" /> : null}</span> }, { key: "b", label: "Prepared by", hideBelow: "xl", cell: (r) => str(r.created_by_name) }, { key: "a", label: "Amount", align: "end", cell: (r) => money(r.total) }]} /><Pager page={Number(p.page ?? 1)} size={d.pageSize} total={d.total} onPage={(n) => go({ page: n })} /></> : <Empty title="No vouchers found">{filtered ? "Nothing matches these filters." : "Invoices, receipts and payments create vouchers by themselves. Other entries start here."}</Empty>}</Loaded></>;
}
