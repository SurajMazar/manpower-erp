"use client";
import type { InputRef } from "antd";
import Link from "next/link";
import { useParams } from "next/navigation";
import { useRef, useState } from "react";
import { api, str, type Rec } from "@/lib/api";
import { Form, Badge, Button, Empty, Field, Input, Loaded, Note, PageHeader, Panel, Table, confirm, type Tone } from "@/design-system";
import { fault } from "@/components/auth";
import { useApi } from "@/lib/session";
type Found = { found: boolean; holder: string | null; repeated: boolean };
export default function CountPage() {
  const { id } = useParams<{ id: string }>(), q = useApi(`/passports/inventory/${id}`), [code, setCode] = useState(""), [last, setLast] = useState<[Tone, string] | null>(null), box = useRef<InputRef>(null);
  const scan = async () => { const c = code.trim(); if (!c) return; setCode(""); try { const r = await api<Found>("POST", `/passports/inventory/${id}/scans`, { code: c }); setLast(r.repeated ? ["info", `${c} was already scanned`] : r.found ? ["ok", `${c}: ${r.holder ?? ""}`] : ["warn", `${c} is not a known label. It will be listed as unexpected`]); await q.refetch(); } catch (e) { setLast(["danger", fault(e)]); } box.current?.focus(); };
  return <Loaded q={q}>{(k) => { const scans = k.scans as Rec[], open = k.status === "open", r = k.result as { missing: Rec[]; unexpected: Rec[] } | null;
    return <><PageHeader back={{ href: "/app/passports/inventory", label: "Inventory counts" }} title={`Count ${str(k.number)}`} sub={`${str(k.branch_name)} · ${str(k.location) || "whole branch"}`} actions={open ? <Button look="primary" onClick={() => confirm({ title: "Finish this count?", text: `${scans.length} of ${str(k.expected)} expected passports were scanned. Afterwards nothing can be added.`, action: "Finish the count", run: async () => { await api("POST", `/passports/inventory/${id}/finish`); await q.refetch(); } })}>Finish the count</Button> : undefined} />
      <div className="grid items-start gap-5 xl:grid-cols-2">{open && <Panel title="Scan a label"><Form className="flex items-end gap-2" onSubmit={() => {  void scan(); }}><Field label="Label" className="flex-1"><Input ref={box} autoFocus value={code} onChange={(e) => setCode(e.target.value)} placeholder="PP-000001" /></Field><Button type="submit">Add</Button></Form>{last && <Note tone={last[0]} className="mt-3">{last[1]}</Note>}<p className="num mt-4 text-xl font-semibold">{scans.length} of {str(k.expected)}</p><p className="text-sm text-muted">scanned, compared with the passports that should be here</p></Panel>}
        {r && <Panel title="Result">{r.missing.length + r.unexpected.length === 0 ? <Note tone="ok">Every passport is where the records say.</Note> : <div className="grid gap-4">{([["Missing", r.missing], ["Unexpected", r.unexpected]] as const).map(([t, l]) => l.length ? <div key={t}><h3 className="mb-1 font-semibold">{t} ({l.length})</h3><ul className="divide-y">{l.map((x, i) => <li key={i} className="flex min-h-9 flex-wrap items-center justify-between gap-2 py-1">{x.id ? <Link className="text-primary-text underline" href={`/app/passports/${str(x.id)}`}>{str(x.number ?? x.code)}</Link> : <span>{str(x.code)}</span>}<span className="text-muted">{str(x.holder_name ?? x.holder) || "Unknown label"}</span></li>)}</ul></div> : null)}</div>}</Panel>}
        <Panel flush title="Scanned">{scans.length ? <Table caption="Scanned labels" rows={scans} rowKey={(s) => str(s.code)} columns={[{ key: "c", label: "Label", cell: (s) => str(s.code) }, { key: "h", label: "Holder", cell: (s) => str(s.holder) || "–" }, { key: "f", label: "Known", cell: (s) => s.found ? <Badge tone="ok">Yes</Badge> : <Badge tone="warn">No</Badge> }]} /> : <Empty title="Nothing scanned yet" />}</Panel></div></>; }}</Loaded>;
}
