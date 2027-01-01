"use client";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { RecordPicker } from "@/components/fields";
import { Button, Empty, Field, Form, Input, Loaded, Note, PageHeader, Select, Sheet, Status, cn } from "@/design-system";
import { Plus } from "@/design-system/icons";
import { LEG_BG, asLeg } from "@/design-system/patterns/journey";
import { api, str, type Rec } from "@/lib/api";
import { useApi, useForm, useMe, useMeta } from "@/lib/session";

type Step = { key: string; name: string; kind: string; leg: unknown };
/** Each workflow is drawn as the way it describes, so that two of them can be told apart at a glance. */
export function WorkflowsPage() {
  const q = useApi<{ items: Rec[] }>("/workflows"), { can } = useMe(), meta = useMeta().data, router = useRouter(), [add, setAdd] = useState(false), country = (c: unknown) => meta?.countries.find((x) => x.value === c)?.label ?? str(c);
  const f = useForm({ name: "", country: "", branchId: null as string | null, copyFrom: "" }, (v) => api("POST", "/workflows", { name: v.name, country: v.country || null, branchId: v.branchId, copyFrom: v.copyFrom || null }), "Draft created", (r) => router.push(`/app/workflows/${str((r as Rec).id)}`));
  return <><PageHeader title="Workflows" sub="The steps every application goes through, from registration to departure." actions={can("workflow.manage") ? <Button look="primary" icon={<Plus />} onClick={() => setAdd(true)}>New workflow</Button> : undefined} />
    <Loaded q={q}>{(d) => d.items.length ? <ul className="divide-y border-y">{d.items.map((w) => { const way = (w.stages as Step[]).filter((s) => !["rejected", "withdrawn"].includes(s.kind)); return <li key={str(w.id)} className="relative py-5 hover:bg-surface-2"><div className="mb-3 flex flex-wrap items-baseline gap-x-5 gap-y-1"><Link href={`/app/workflows/${str(w.id)}`} className="text-lg font-semibold after:absolute after:inset-0">{str(w.name)}</Link><span className="text-muted">{[w.country ? country(w.country) : "", str(w.branch_name)].filter(Boolean).join(", ") || (w.is_default ? "Used when nothing more specific fits" : "Any country and branch")}</span><span className="ms-auto flex gap-5">{w.has_draft ? <Status tone="warn">Unpublished changes</Status> : null}<Status tone={w.published_version ? "ok" : "muted"}>{w.published_version ? `Version ${str(w.published_version)}` : "Not published"}</Status><span><span className="num">{str(w.active_applications)}</span> running</span></span></div>
      <ol aria-label={`Steps of ${str(w.name)}`} className="flex gap-[3px]">{way.map((s) => <li key={s.key} className="min-w-0 flex-1" title={s.name}><span aria-hidden className={cn("block h-1.5", LEG_BG[asLeg(s.leg)])} /><span className="mt-1 block truncate text-xs text-muted max-lg:sr-only">{s.name}</span></li>)}</ol></li>; })}</ul> : <Empty title="No workflows yet" />}</Loaded>
    <p className="mt-4 max-w-prose text-sm text-muted">The most specific published workflow is used: country and branch together, then the country, then the branch, then the default.</p>
    <Sheet open={add} onClose={() => setAdd(false)} title="New workflow" description="It starts as a draft. Nobody is affected before you publish it."><Form className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<Field label="Name" required error={f.errors.name}><Input value={f.v.name} onChange={(e) => f.set("name", e.target.value)} /></Field><Field label="Start from" error={f.errors.copyFrom}><Select value={f.v.copyFrom} empty="The standard steps" onChange={(picked) => f.set("copyFrom", picked)} options={(q.data?.items ?? []).filter((w) => w.published_version).map((w) => ({ value: str(w.id), label: `A copy of ${str(w.name)}` }))} /></Field><Field label="Only for vacancies in" error={f.errors.country}><Select value={f.v.country} empty="Any country" onChange={(picked) => f.set("country", picked)} options={meta?.countries ?? []} /></Field><Field label="Only for the branch" error={f.errors.branchId}><RecordPicker from="branches" value={f.v.branchId} onChange={(v) => f.set("branchId", v)} placeholder="Any branch" /></Field><Button type="submit" look="primary" busy={f.busy}>Create draft</Button></Form></Sheet></>;
}
