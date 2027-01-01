"use client";
import Link from "next/link";
import { useState } from "react";
import { Empty, Input, Loaded, PageHeader, Panel } from "@/components/ui";
import { useApi, useMe } from "@/lib/session";
export default function ReportsPage() {
  const q = useApi<{ items: { key: string; title: string; titleNe: string; group: string }[] }>("/reports"), { view } = useMe(), [t, setT] = useState("");
  return <><PageHeader title="Reports" sub="Every figure comes from the records. Nothing is estimated." actions={<Input type="search" aria-label="Search reports" placeholder="Search reports" value={t} onChange={(e) => setT(e.target.value)} className="sm:w-64" />} /><Loaded q={q}>{(d) => { const list = d.items.filter((r) => `${r.title} ${r.titleNe}`.toLowerCase().includes(t.toLowerCase())); return list.length ? <div className="grid items-start gap-5 lg:grid-cols-3">{[...new Set(list.map((r) => r.group))].map((g) => <Panel key={g} flush title={g}><ul className="divide-y">{list.filter((r) => r.group === g).map((r) => <li key={r.key}><Link className="flex min-h-11 items-center px-4 py-2 hover:bg-surface-2" href={`/app/reports/${r.key}`}>{view.lang === "ne" ? r.titleNe : r.title}</Link></li>)}</ul></Panel>)}</div> : <Panel><Empty title="No report matches" /></Panel>; }}</Loaded></>;
}
