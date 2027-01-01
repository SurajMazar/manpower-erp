"use client";
import { useQueries, useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import type { ReactNode } from "react";
import { Board, type Lane } from "@/design-system/patterns/board";
import { Failure, Menu, Skeleton, confirm, toast, type Tone } from "@/design-system";
import { MoreHorizontal } from "@/design-system/icons";
import { refPath, useValue } from "@/components/fields";
import { api, query, str, type Page, type Rec } from "@/lib/api";
import { useMe, type ResourceDef } from "@/lib/session";
import { PLANS } from "./plan";
import { Who } from "./who";

const LINE: Record<Tone, string> = { ok: "bg-ok", warn: "bg-warn", danger: "bg-danger", info: "bg-info", muted: "bg-line-strong" };
/** The same records by state. Each lane is its own request; moving a card runs the same checked transition as the button on the record. */
export function StateBoard({ def, filters }: { def: ResourceDef; filters: Rec }) {
  const qc = useQueryClient(), show = useValue(), { can } = useMe(), plan = PLANS[def.name] ?? {}, lead = def.fields.find((f) => f.name === (plan.lead ?? def.title)), facts = (plan.facts ?? []).map((n) => def.fields.find((f) => f.name === n)).filter((f) => f !== undefined);
  const qs = useQueries({ queries: def.states.map((s) => { const path = `/${def.name}${query({ ...filters, "filter[status]": s.key, pageSize: 25 })}`; return { queryKey: [path], queryFn: () => api<Page>("GET", path) }; }) });
  const bad = qs.find((q) => q.error); if (bad) return <Failure error={bad.error} retry={() => void bad.refetch()} />; if (qs.some((q) => q.isPending)) return <Skeleton rows={9} />;
  const lanes: Lane<Rec>[] = def.states.map((s, i) => { const d = qs[i]?.data; return { key: s.key, title: s.label, label: s.label, count: d?.total ?? 0, line: LINE[(s.tone as Tone | undefined) ?? "muted"], cards: d?.items ?? [], ...(d && d.total > d.items.length ? { more: <Link className="block py-1.5 text-sm text-primary-text underline" href={`/app/r/${def.name}?view=table&status=${s.key}`}>Show all {d.total}</Link> } : {}) }; });
  // States nobody is in and nothing leads to only take space at the far end.
  const seen = lanes.filter((l) => l.count || !/cancel|reject|expire|closed|superseded|left/.test(l.key));
  const ways = (from: string) => def.transitions.filter((t) => t.from === from && (!t.permission || can(t.permission)));
  const move = (r: Rec, to: string) => { const t = ways(str(r.status)).find((x) => x.to === to), s = def.states.find((x) => x.key === to); if (!t) return; confirm({ title: t.label, text: <>{lead ? show(lead, r, { plain: true }) : def.label} moves to “{s?.label ?? to}”.</>, action: t.label, danger: s?.tone === "danger", reason: t.reason, run: async (reason) => { await api("POST", `/${def.name}/${str(r.id)}/transition`, { to, ...(reason ? { reason } : {}) }); toast(`${t.label}: done`); await qc.invalidateQueries(); } }); };
  const edit = can(`${def.permission}.update`), name = (r: Rec) => (lead ? str(show(lead, r, { plain: true })) : str(r.number));
  const card = (r: Rec): ReactNode => { const w = edit ? ways(str(r.status)) : []; return <><div className="flex items-start justify-between gap-1"><Link href={refPath(def.name, str(r.id))} className="font-medium [overflow-wrap:anywhere] hover:underline">{plan.lead ? <Who label={name(r)} /> : name(r)}</Link>{w.length > 0 && <Menu label={`Move ${name(r)}`} items={w.map((t) => ({ label: t.label, onSelect: () => move(r, t.to) }))} trigger={<button type="button" aria-label={`Move ${name(r)}`} onPointerDown={(e) => e.stopPropagation()} className="-me-1 -mt-0.5 grid size-6 shrink-0 place-items-center rounded-sm text-muted hover:bg-surface-2 max-md:size-9"><MoreHorizontal /></button>} />}</div><div className="mt-0.5 text-sm leading-[1.35] text-muted">{facts.filter((f) => r[f.name] !== null && r[f.name] !== "").map((f, i) => <span key={f.name}>{i > 0 && ", "}{show(f, r, { plain: true })}</span>)}</div></>; };
  return <Board lanes={seen} id={(r) => str(r.id)} name={name} card={card} allowed={(r) => (edit ? ways(str(r.status)).map((t) => t.to) : [])} onMove={(r, _, to) => move(r, to)} empty="Empty" />;
}
