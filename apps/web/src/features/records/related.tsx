"use client";
import { useState } from "react";
import { StatusBadge, refPath, useValue } from "@/components/fields";
import { RecordSheet, listFields } from "@/components/record";
import { Button, Loaded, Pager, Panel, Table } from "@/design-system";
import { Plus } from "@/design-system/icons";
import { LEG_TEXT, asLeg } from "@/design-system/patterns/journey";
import { query, str, type Page, type Rec } from "@/lib/api";
import { date, money, words } from "@/lib/format";
import { useApi, useMe, type ResourceDef } from "@/lib/session";

/** Records of another kind that point at this one. */
export function Related({ def, field, parent, id, title }: { def: ResourceDef; field: string; parent: string; id: string; title?: string }) {
  const [page, setPage] = useState(1), [add, setAdd] = useState(false), { can } = useMe(), show = useValue(), q = useApi<Page>(`/${def.name}${query({ [`filter[${field}]`]: id, ...(field === "subject_id" ? { "filter[subject_type]": parent } : {}), page, pageSize: 20 })}`, { keep: true });
  const cols = listFields(def).filter((f) => f.name !== field && f.name !== "subject_type").slice(0, 5), first = cols.find((c) => c.name === def.title) ?? cols[0], create = !def.managed && can(`${def.permission}.create`);
  return <Panel title={title ?? def.plural} actions={create ? <Button small icon={<Plus />} onClick={() => setAdd(true)}>Add</Button> : undefined}><Loaded q={q} rows={2}>{(d) => d.items.length ? <><Table caption={def.plural} rows={d.items} rowKey={(r) => str(r.id)} href={(r) => refPath(def.name, str(r.id))} columns={[...(first ? [{ key: first.name, label: first.label, cell: (r: Rec) => show(first, r, { plain: true }) }] : []), ...(def.states.length ? [{ key: "status", label: "Status", cell: (r: Rec) => <StatusBadge def={def} value={r.status} /> }] : []), ...cols.filter((c) => c !== first).map((c) => ({ key: c.name, label: c.label, cell: (r: Rec) => show(c, r, { plain: true }) }))]} /><Pager page={page} size={d.pageSize} total={d.total} onPage={setPage} /></> : <p className="text-muted">None yet.</p>}</Loaded><RecordSheet resource={def.name} preset={field === "subject_id" ? { subject_type: parent, subject_id: id } : { [field]: id }} open={add} onClose={() => setAdd(false)} /></Panel>;
}
/** Placements of a candidate, a demand or a vacancy. */
export function Placements({ path, who }: { path: string; who?: boolean }) {
  const q = useApi<Page>(path), { view } = useMe();
  return <Panel title="Placements"><Loaded q={q} rows={2}>{(d) => d.items.length ? <Table caption="Placements" rows={d.items} rowKey={(r) => str(r.id)} href={(r) => refPath("applications", str(r.id))} columns={[...(who ? [{ key: "c", label: "Candidate", cell: (r: Rec) => str(r.candidate_name) }] : []), { key: "v", label: "Vacancy", cell: (r) => str(r.vacancy_title) }, { key: "s", label: "Step", cell: (r) => <span className={r.stage_kind === "rejected" ? "text-danger" : r.leg ? LEG_TEXT[asLeg(r.leg)] : ""}>{str(r.stage_name)}</span> }, { key: "n", label: "Number", cell: (r) => <span className="num text-muted">{str(r.number)}</span> }, { key: "d", label: "There since", cell: (r) => date(r.stage_since, view) }]} /> : <p className="text-muted">None yet.</p>}</Loaded></Panel>;
}
/** Invoices and payments of one person or company. */
export function Payments({ party }: { party: string }) {
  const inv = useApi<Page>(`/accounting/invoices?party_id=${party}`), pay = useApi<Page>(`/accounting/settlements?party_id=${party}`), { view } = useMe();
  return <div className="grid gap-7"><Panel title="Invoices"><Loaded q={inv} rows={2}>{(d) => d.items.length ? <Table caption="Invoices" rows={d.items} rowKey={(r) => str(r.id)} href={(r) => `/app/accounting/invoices/${str(r.id)}`} columns={[{ key: "n", label: "Number", cell: (r) => str(r.number) || "Draft" }, { key: "k", label: "Kind", cell: (r) => words(r.kind) }, { key: "s", label: "Status", cell: (r) => <StatusBadge value={r.status} /> }, { key: "d", label: "Date", cell: (r) => date(r.date, view) }, { key: "t", label: "Total", align: "end", cell: (r) => money(r.total, str(r.currency)) }]} /> : <p className="text-muted">None yet.</p>}</Loaded></Panel>
    <Panel title="Receipts and payments"><Loaded q={pay} rows={2}>{(d) => d.items.length ? <Table caption="Receipts and payments" rows={d.items} rowKey={(r) => str(r.id)} href={(r) => `/app/accounting/settlements/${str(r.id)}`} columns={[{ key: "n", label: "Number", cell: (r) => str(r.number) || "Draft" }, { key: "k", label: "Kind", cell: (r) => words(r.kind) }, { key: "p", label: "For", cell: (r) => str(r.purpose) || "–" }, { key: "d", label: "Date", cell: (r) => date(r.date, view) }, { key: "t", label: "Amount", align: "end", cell: (r) => money(r.amount, str(r.currency)) }]} /> : <p className="text-muted">None yet.</p>}</Loaded></Panel></div>;
}
