"use client";
import type { InputRef } from "antd";
import Link from "next/link";
import { useParams } from "next/navigation";
import { useRef, useState } from "react";
import { fault } from "@/components/auth";
import { Button, Empty, Form, Input, Loaded, PageHeader, Panel, Stamp, cn, confirm, type Tone } from "@/design-system";
import { ScanLine } from "@/design-system/icons";
import { Meter } from "@/design-system/patterns/meter";
import { api, str, type Rec } from "@/lib/api";
import { useApi } from "@/lib/session";

type Found = { found: boolean; holder: string | null; repeated: boolean };
const SHOUT: Record<Tone, string> = { ok: "bg-ok-soft text-ok", warn: "bg-warn-soft text-warn", danger: "bg-danger-soft text-danger", info: "bg-info-soft text-info", muted: "bg-bg text-muted" };
/** Made to be read from an arm's length with a scanner in the hand: one field, one big answer. */
export function CountPage() {
  const { id } = useParams<{ id: string }>(), q = useApi(`/passports/inventory/${id}`), [code, setCode] = useState(""), [last, setLast] = useState<[Tone, string, string] | null>(null), box = useRef<InputRef>(null);
  const scan = async () => { const c = code.trim(); if (!c) return; setCode(""); try { const r = await api<Found>("POST", `/passports/inventory/${id}/scans`, { code: c }); setLast(r.repeated ? ["info", "Already scanned", c] : r.found ? ["ok", r.holder ?? "Found", c] : ["warn", "Not a known label", `${c} will be listed as extra`]); await q.refetch(); } catch (e) { setLast(["danger", "Not counted", fault(e)]); } box.current?.focus(); };
  return <Loaded q={q}>{(k) => { const scans = k.scans as Rec[], open = k.status === "open", r = k.result as { missing: Rec[]; unexpected: Rec[] } | null, bad = r ? r.missing.length + r.unexpected.length : 0;
    return <><PageHeader back={{ href: "/app/passports/inventory", label: "Inventory counts" }} title={str(k.location) || "Whole branch"} sub={<>{str(k.branch_name)} · <span className="num">{str(k.number)}</span></>} actions={open ? <Button look="primary" onClick={() => confirm({ title: "Finish this count?", text: `${scans.length} of ${str(k.expected)} expected passports were scanned. Afterwards nothing can be added.`, action: "Finish the count", run: async () => { await api("POST", `/passports/inventory/${id}/finish`); await q.refetch(); } })}>Finish the count</Button> : undefined} />
      {open && <div className="mb-7 max-w-3xl"><Form className="flex gap-2" label="Scan a label" onSubmit={() => void scan()}><Input ref={box} autoFocus aria-label="Label" prefix={<ScanLine className="text-muted" />} className="num text-lg" value={code} onChange={(e) => setCode(e.target.value)} placeholder="Scan or type PP-000001" /><Button type="submit" look="primary">Add</Button></Form>
        <div aria-live="polite" key={last?.[2]} className={cn("anim-arrive mt-3 mb-4 min-h-20 rounded-md px-5 py-4", SHOUT[last?.[0] ?? "muted"])}>{last ? <><p className="text-2xl font-semibold">{last[1]}</p><p className="num">{last[2]}</p></> : <p>The answer to each scan appears here.</p>}</div><Meter used={scans.length} of={Number(k.expected)} label="Scanned" goal /></div>}
      {r && <section className="mb-7"><div className="mb-4">{bad ? <Stamp tone="danger" sub={`${r.missing.length} missing, ${r.unexpected.length} extra`}>Differs</Stamp> : <Stamp sub="as the register says">In order</Stamp>}</div>{bad > 0 && <div className="grid gap-x-12 gap-y-6 md:grid-cols-2">{([["Missing from this place", r.missing, "Nobody scanned them, although the register says they lie here."], ["Extra in this place", r.unexpected, "Scanned here, although the register has them elsewhere."]] as const).map(([t, l, why]) => l.length ? <Panel key={t} title={`${t} (${l.length})`}><p className="mb-2 text-sm text-muted">{why}</p><ul className="divide-y">{l.map((x, i) => <li key={i} className="flex min-h-10 flex-wrap items-center justify-between gap-2 py-1">{x.id ? <Link className="num text-primary-text underline" href={`/app/passports/${str(x.id)}`}>{str(x.number ?? x.code)}</Link> : <span className="num">{str(x.code)}</span>}<span className="text-muted">{str(x.holder_name ?? x.holder) || "Unknown label"}</span></li>)}</ul></Panel> : null)}</div>}</section>}
      <Panel title={`Scanned (${scans.length})`}>{scans.length ? <ol className="grid gap-x-8 sm:grid-cols-2 xl:grid-cols-3">{scans.map((s) => <li key={str(s.code)} className="flex min-h-9 items-center justify-between gap-3 border-b"><span className="num">{str(s.code)}</span><span className={cn("truncate", s.found ? "" : "text-warn")}>{s.found ? str(s.holder) || "–" : "Unknown label"}</span></li>)}</ol> : <Empty title="Nothing scanned yet" />}</Panel></>; }}</Loaded>;
}
