"use client";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { RecordPicker } from "@/components/fields";
import { Button, Empty, Field, Form, Loaded, Note, PageHeader, Sheet, Stamp } from "@/design-system";
import { Plus } from "@/design-system/icons";
import { Meter } from "@/design-system/patterns/meter";
import { api, str, type Rec } from "@/lib/api";
import { time } from "@/lib/format";
import { useApi, useForm, useMe } from "@/lib/session";

type Result = { missing: Rec[]; unexpected: Rec[] } | null;
/** Each count as the slip that hangs on the cabinet door: where, when, and whether it was right. */
export function CountsPage() {
  const q = useApi<{ items: Rec[] }>("/passports/inventory"), { me, view } = useMe(), router = useRouter(), [add, setAdd] = useState(false);
  const f = useForm({ branchId: me.branchId, locationId: null as string | null }, (v) => api("POST", "/passports/inventory", v), "Count started", (r) => router.push(`/app/passports/inventory/${str((r as Rec).id)}`)), start = <Button look="primary" icon={<Plus />} onClick={() => setAdd(true)}>Start a count</Button>;
  return <><PageHeader title="Inventory counts" sub="Open a cabinet, scan every label, and the register tells you what is wrong." actions={start} />
    <Loaded q={q}>{(d) => d.items.length ? <ul className="divide-y border-y">{d.items.map((r) => { const x = r.result as Result, open = r.status === "open", bad = x ? x.missing.length + x.unexpected.length : 0; return <li key={str(r.id)} className="relative grid items-center gap-x-8 gap-y-2 py-4 hover:bg-surface-2 md:grid-cols-[minmax(0,1fr)_16rem_13rem]"><div><p className="font-semibold"><Link href={`/app/passports/inventory/${str(r.id)}`} className="after:absolute after:inset-0">{str(r.location) || "Whole branch"}</Link></p><p className="text-sm text-muted">{str(r.branch_name)} · <span className="num">{str(r.number)}</span> · {time(r.created_at, view)}</p></div>{r.expected !== undefined ? <Meter used={Number(r.scans)} of={Number(r.expected)} label="Scanned" goal /> : <p><span className="num">{str(r.scans)}</span> <span className="text-muted">scanned</span></p>}<div className="md:justify-self-end">{open ? <span className="text-info">In progress</span> : bad ? <Stamp tone="danger" sub={`${x?.missing.length ?? 0} missing, ${x?.unexpected.length ?? 0} extra`}>Differs</Stamp> : <Stamp>In order</Stamp>}</div></li>; })}</ul> : <Empty title="No counts yet" action={start}>Scan every label in a cabinet. The system lists what is missing and what should not be there.</Empty>}</Loaded>
    <Sheet open={add} onClose={() => setAdd(false)} title="Start a count"><Form className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<Field label="Branch" required error={f.errors.branchId}><RecordPicker from="branches" value={f.v.branchId} onChange={(v) => f.set("branchId", v)} /></Field><Field label="Storage place" help="Leave empty to count the whole branch" error={f.errors.locationId}><RecordPicker from="storage_locations" value={f.v.locationId} onChange={(v) => f.set("locationId", v)} /></Field><Button type="submit" look="primary" busy={f.busy} disabled={!f.v.branchId}>Start the count</Button></Form></Sheet></>;
}
