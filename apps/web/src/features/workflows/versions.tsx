"use client";
import { useState } from "react";
import { Button, Status, cn } from "@/design-system";
import { Lock, Tick, Undo } from "@/design-system/icons";
import { Track } from "@/design-system/patterns/journey";
import type { Leg } from "@/design-system/tokens";
import { time, words } from "@/lib/format";
import { useMe } from "@/lib/session";
import { GATES, type Graph, type Version } from "./graph";

/** A walk through the steps as the staff will meet them. Nothing is saved and nobody is moved. */
export function Rehearsal({ g, legOf }: { g: Graph; legOf: Map<string, Leg> }) {
  const first = g.stages.find((s) => s.kind === "start")?.key ?? g.stages[0]?.key ?? "", [walk, setWalk] = useState<string[]>([first]), at = walk.at(-1) ?? first, now = g.stages.find((s) => s.key === at), out = g.transitions.filter((t) => t.from === at), main = g.stages.filter((s) => !["rejected", "withdrawn"].includes(s.kind));
  if (!now) return <p className="text-muted">Add a first step to try the workflow.</p>;
  const needs = [...now.gates.map((x) => GATES[x] ?? words(x)), ...now.required_documents.map((x) => `Verified: ${words(x).toLowerCase()}`), ...now.required_fields.map((x) => `Filled in: ${words(x).toLowerCase()}`)], name = (k: string) => g.stages.find((s) => s.key === k)?.name ?? k;
  return <div className="grid max-w-4xl gap-6"><p className="text-muted">Move one imagined person through the steps. Nothing is saved.</p><Track stops={main.map((s) => ({ key: s.key, name: s.name, leg: legOf.get(s.key) }))} at={at} passed={new Set(walk)} />
    <div className="grid gap-x-10 gap-y-5 md:grid-cols-2"><section><h3 className="mb-2 border-b pb-1.5 font-semibold">To get here</h3>{needs.length ? <ul className="grid gap-1.5">{needs.map((x) => <li key={x} className="flex items-baseline gap-2"><Tick className="text-accent-text" />{x}</li>)}</ul> : <p className="text-muted">Nothing is asked for.</p>}</section><section><h3 className="mb-2 border-b pb-1.5 font-semibold">When they arrive</h3><ul className="grid gap-1.5">{now.tasks.map((t, i) => <li key={i}>Task: {t.title || "without a name"} <span className="text-muted">due in {t.due_days} {t.due_days === 1 ? "day" : "days"}</span></li>)}{now.sla_hours ? <li>Late after {now.sla_hours >= 48 ? `${Math.round(now.sla_hours / 24)} days` : `${now.sla_hours} hours`}</li> : null}{now.notify_candidate && <li>The candidate is told</li>}{!now.tasks.length && !now.sla_hours && !now.notify_candidate && <li className="text-muted">Nothing happens by itself.</li>}</ul></section></div>
    <section><h3 className="mb-2 border-b pb-1.5 font-semibold">The buttons staff will see</h3>{out.length ? <ul className="flex flex-wrap gap-2">{out.map((t, i) => <li key={`${t.to}${i}`}><Button look={i === 0 ? "primary" : "plain"} {...(t.requires_approval ? { icon: <Lock /> } : {})} onClick={() => setWalk([...walk, t.to])} title={`To ${name(t.to)}${t.requires_approval ? ", after a second person approves" : ""}${t.condition ? `, only when ${words(t.condition.field).toLowerCase()} fits` : ""}`}>{t.label}</Button></li>)}</ul> : <p className="text-muted">The way ends here.</p>}{walk.length > 1 && <Button look="quiet" className="mt-3" icon={<Undo />} onClick={() => setWalk(walk.slice(0, -1))}>Back to {name(walk.at(-2) ?? first)}</Button>}</section></div>;
}
const arrows = (g: Graph) => new Map(g.transitions.map((t) => [`${t.from}>${t.to}`, JSON.stringify(t)]));
/** What one version changed compared with the one before it. */
function diff(now: Graph, before: Graph): { text: string; tone: "ok" | "danger" | "muted" }[] {
  const a = new Map(before.stages.map((s) => [s.key, s])), b = new Map(now.stages.map((s) => [s.key, s])), rules = (s: Graph["stages"][number]) => JSON.stringify({ ...s, x: 0, y: 0, name: "" }), out: ReturnType<typeof diff> = [];
  for (const s of now.stages) { const o = a.get(s.key); if (!o) out.push({ text: `New step: ${s.name}`, tone: "ok" }); else { if (o.name !== s.name) out.push({ text: `“${o.name}” is now called “${s.name}”`, tone: "muted" }); if (rules(o) !== rules(s)) out.push({ text: `Other rules for ${s.name}`, tone: "muted" }); } }
  for (const s of before.stages) if (!b.has(s.key)) out.push({ text: `Step removed: ${s.name}`, tone: "danger" });
  const x = arrows(before), y = arrows(now), added = [...y.keys()].filter((k) => !x.has(k)).length, gone = [...x.keys()].filter((k) => !y.has(k)).length, changed = [...y].filter(([k, v]) => x.has(k) && x.get(k) !== v).length;
  if (added) out.push({ text: `${added} new ${added === 1 ? "way" : "ways"} between steps`, tone: "ok" }); if (gone) out.push({ text: `${gone} ${gone === 1 ? "way" : "ways"} removed`, tone: "danger" }); if (changed) out.push({ text: `${changed} ${changed === 1 ? "way has" : "ways have"} other rules`, tone: "muted" });
  return out;
}
const MARK = { ok: "text-ok", danger: "text-danger", muted: "text-muted" } as const;
export function Changes({ versions, shown, show }: { versions: Version[]; shown: string | undefined; show: (v: Version) => void }) {
  const { view } = useMe();
  return <ol className="max-w-3xl divide-y border-y">{versions.map((v, i) => { const before = versions[i + 1], d = before ? diff(v.graph, before.graph) : []; return <li key={v.id} className="grid gap-x-6 gap-y-2 py-4 sm:grid-cols-[6rem_minmax(0,1fr)_auto]"><p className="num text-2xl font-medium">{v.version}</p><div><p className="flex flex-wrap gap-x-4"><Status tone={v.status === "published" ? "ok" : v.status === "draft" ? "warn" : "muted"}>{v.status === "published" ? "In use" : words(v.status)}</Status><span className="text-muted">{v.published_at ? `published ${time(v.published_at, view)}` : "not published"}</span>{v.active_applications > 0 && <span>{v.active_applications} running</span>}</p>{before ? d.length ? <ul className="mt-2 grid gap-0.5 text-sm">{d.map((x) => <li key={x.text} className={cn(MARK[x.tone])}>{x.text}</li>)}</ul> : <p className="mt-2 text-sm text-muted">Same rules as version {before.version}.</p> : <p className="mt-2 text-sm text-muted">The first version, with {v.graph.stages.length} steps.</p>}</div>{v.id === shown ? <span className="text-sm text-muted">Shown now</span> : <Button small onClick={() => show(v)}>Show it</Button>}</li>; })}</ol>;
}
