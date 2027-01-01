"use client";
import { api, str, type Rec } from "@/lib/api";
import { bytes, time, words } from "@/lib/format";
import { StatusBadge } from "@/components/fields";
import { Button, Empty, Loaded, PageHeader, Panel, Table } from "@/components/ui";
import { useAct, useApi, useMe } from "@/lib/session";
export default function ExportsPage() {
  const q = useApi<{ items: Rec[] }>("/exports", { every: 5000 }), { view } = useMe(), { act } = useAct();
  return <><PageHeader title="Exports" sub="Files you asked for. They are deleted after a few days, and only you can open them." /><Panel flush><Loaded q={q}>{(d) => d.items.length ? <Table caption="Exports" rows={d.items} rowKey={(r) => str(r.id)} columns={[{ key: "r", label: "Report", cell: (r) => words(str(r.report).replace("list:", "")) }, { key: "f", label: "Format", cell: (r) => str(r.format).toUpperCase() }, { key: "s", label: "State", cell: (r) => <><StatusBadge value={r.status} />{r.error ? <span className="block text-sm text-danger">{str(r.error)}</span> : null}</> }, { key: "t", label: "Asked for", cell: (r) => time(r.created_at, view) }, { key: "e", label: "Kept until", hideBelow: "lg", cell: (r) => time(r.expires_at, view) }, { key: "z", label: "Size", align: "end", cell: (r) => r.size ? bytes(r.size) : "–" }, { key: "x", label: "", align: "end", cell: (r) => r.status === "done" ? <Button small onClick={() => void act(async () => { const x = await api<{ url: string }>("POST", `/exports/${str(r.id)}/access`); location.assign(x.url); })}>Download</Button> : null }]} /> : <Empty title="No exports yet">Use “Export” on a list or a report.</Empty>}</Loaded></Panel></>;
}
