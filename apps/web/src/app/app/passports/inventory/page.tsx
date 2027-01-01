"use client";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { api, str, type Rec } from "@/lib/api";
import { time } from "@/lib/format";
import { RecordPicker } from "@/components/fields";
import { Form, Badge, Button, Empty, Field, Loaded, Note, PageHeader, Panel, Sheet, Table } from "@/design-system";
import { useApi, useForm, useMe } from "@/lib/session";
export default function InventoryPage() {
  const q = useApi<{ items: Rec[] }>("/passports/inventory"), { me, view } = useMe(), router = useRouter(), [add, setAdd] = useState(false);
  const f = useForm({ branchId: me.branchId, locationId: null as string | null }, (v) => api("POST", "/passports/inventory", v), "Count started", (r) => router.push(`/app/passports/inventory/${str((r as Rec).id)}`));
  const res = (r: Rec) => { const x = r.result as { missing: unknown[]; unexpected: unknown[] } | null; return !x ? "–" : x.missing.length + x.unexpected.length ? <Badge tone="danger">{x.missing.length} missing, {x.unexpected.length} unexpected</Badge> : <Badge tone="ok">Everything in place</Badge>; };
  return <><PageHeader title="Inventory counts" sub="Compare the passports in the cabinet with the records." actions={<Button look="primary" onClick={() => setAdd(true)}>Start a count</Button>} /><Panel flush><Loaded q={q}>{(d) => d.items.length ? <Table caption="Counts" rows={d.items} rowKey={(r) => str(r.id)} href={(r) => `/app/passports/inventory/${str(r.id)}`} columns={[{ key: "n", label: "Count", cell: (r) => str(r.number) }, { key: "b", label: "Branch", cell: (r) => str(r.branch_name) }, { key: "l", label: "Place", cell: (r) => str(r.location) || "Whole branch" }, { key: "s", label: "Scanned", align: "end", cell: (r) => str(r.scans) }, { key: "r", label: "Result", cell: (r) => (r.status === "open" ? <Badge tone="info">In progress</Badge> : res(r)) }, { key: "t", label: "Started", cell: (r) => time(r.created_at, view) }]} /> : <Empty title="No counts yet" action={<Button look="primary" onClick={() => setAdd(true)}>Start a count</Button>}>Scan every label in a cabinet. The system lists what is missing and what should not be there.</Empty>}</Loaded></Panel>
    <Sheet open={add} onClose={() => setAdd(false)} title="Start a count"><Form className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<Field label="Branch" required error={f.errors.branchId}><RecordPicker from="branches" value={f.v.branchId} onChange={(v) => f.set("branchId", v)} /></Field><Field label="Storage place" help="Leave empty to count the whole branch" error={f.errors.locationId}><RecordPicker from="storage_locations" value={f.v.locationId} onChange={(v) => f.set("locationId", v)} /></Field><Button type="submit" look="primary" busy={f.busy} disabled={!f.v.branchId}>Start the count</Button></Form></Sheet></>;
}
