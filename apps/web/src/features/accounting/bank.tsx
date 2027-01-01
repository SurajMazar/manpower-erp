"use client";
import { Plus } from "@/design-system/icons";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { api, str, type Rec } from "@/lib/api";
import { date, money } from "@/lib/format";
import { AccountPicker } from "@/components/money";
import { MoneyInput } from "@/components/fields";
import { Meter } from "@/design-system/patterns/meter";
import { FileDrop } from "@/components/documents";
import { Form, Button, Empty, Field, Input, Loaded, Note, PageHeader, Sheet, Table, Textarea } from "@/design-system";
import { useApi, useForm, useMe } from "@/lib/session";
export function BankPage() {
  const q = useApi<{ items: Rec[] }>("/accounting/bank/statements"), { view } = useMe(), router = useRouter(), [add, setAdd] = useState(false);
  const f = useForm({ accountId: null as string | null, name: "", closingBalance: "", csv: "" }, (v) => api("POST", "/accounting/bank/statements", { ...v, closingBalance: v.closingBalance || null }), "Statement imported", (r) => router.push(`/app/accounting/bank/${str((r as Rec).id)}`));
  return <><PageHeader title="Bank reconciliation" sub="Compare bank statements with the ledger." actions={<Button look="primary" onClick={() => setAdd(true)}><Plus />Import a statement</Button>} /><Loaded q={q}>{(d) => d.items.length ? <Table caption="Statements" rows={d.items} rowKey={(r) => str(r.id)} href={(r) => `/app/accounting/bank/${str(r.id)}`} columns={[{ key: "n", label: "Statement", cell: (r) => str(r.name) }, { key: "a", label: "Account", cell: (r) => str(r.account) }, { key: "m", label: "Matched", cell: (r) => <span className="block w-32"><Meter used={Number(r.matched)} of={Number(r.lines)} label="Lines matched" goal /></span> }, { key: "c", label: "Closing balance", align: "end", cell: (r) => money(r.closing_balance) }, { key: "d", label: "Imported", cell: (r) => date(r.created_at, view) }]} /> : <Empty title="No statements yet">Download a statement from your bank as CSV and import it here.</Empty>}</Loaded>
    <Sheet open={add} onClose={() => setAdd(false)} title="Import a statement"><Form className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<Field label="Bank account" required error={f.errors.accountId}><AccountPicker kind="money" value={f.v.accountId} onChange={(v) => f.set("accountId", v)} /></Field><Field label="Name" required error={f.errors.name}><Input placeholder="January 2027" value={f.v.name} onChange={(e) => f.set("name", e.target.value)} /></Field><Field label="Closing balance on the statement" error={f.errors.closingBalance}><MoneyInput value={f.v.closingBalance} onChange={(v) => f.set("closingBalance", v)} /></Field><Field label="CSV" required error={f.errors.csv} help="Columns: date, description, reference, amount. Money that left the account is negative. Separate debit and credit columns also work."><Textarea rows={6} className="font-mono text-sm" value={f.v.csv} onChange={(e) => f.set("csv", e.target.value)} /></Field><FileDrop file={null} accept=".csv,text/csv" onFile={(x) => void x?.text().then((t) => f.set("csv", t))} /><Button type="submit" look="primary" busy={f.busy}>Import statement</Button></Form></Sheet></>;
}
