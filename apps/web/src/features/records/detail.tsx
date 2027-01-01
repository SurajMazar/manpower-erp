"use client";
import { useParams, useRouter, useSearchParams } from "next/navigation";
import { useState, type ReactNode } from "react";
import { DocumentList } from "@/components/documents";
import { Side, extras } from "@/components/extras";
import { RecordPicker, StatusBadge, useValue } from "@/components/fields";
import { History } from "@/components/history";
import { RecordSheet, Transitions, useChildren, useDef, useRecord, usualWay } from "@/components/record";
import { Badge, Button, Dialog, Failure, Field, Form, KeyValue, Loaded, Menu, Note, PageHeader, Panel, Split, Tabs, confirm, toast } from "@/design-system";
import { Archive, Pencil, Plus, UserPlus } from "@/design-system/icons";
import { CandidateAside, CandidateOverview } from "@/features/candidates/overview";
import { StatePath } from "@/design-system/patterns/journey";
import { PageEditor } from "@/features/website/editor";
import { useVisit } from "@/features/shell/recent";
import { ApiError, api, str, type Rec } from "@/lib/api";
import { date, time, words } from "@/lib/format";
import { useAct, useMe, type ResourceDef } from "@/lib/session";
import { PLANS } from "./plan";
import { Payments, Placements, Related } from "./related";

const WITH_DOCS = ["candidates", "employers", "demands", "contracts", "medicals", "trainings", "visas", "travels", "complaints", "staff", "vendors", "expense_claims", "incidents", "tickets", "employer_contracts"];
/** Small lists of related records share a tab, so a person's file has a handful of tabs and not fifteen. */
const GROUPS: Record<string, [string, string]> = { followups: ["care", "Care"], complaints: ["care", "Care"], appointments: ["care", "Care"], tickets: ["care", "Care"], consents: ["privacy", "Privacy"], privacy_requests: ["privacy", "Privacy"] };
const HERE = ["candidate_education", "candidate_experience"];

export function DetailPage() {
  const { resource, id } = useParams<{ resource: string; id: string }>(), { meta, def } = useDef(resource), q = useRecord(resource, id);
  if (!meta.data) return <Loaded q={meta}>{() => null}</Loaded>; if (!def) return <Failure error={new ApiError(404, "not_found", "")} />;
  return <Loaded q={q} rows={9}>{(r) => resource === "pages" ? <PageEditor key={id} def={def} r={r} /> : <File key={id} def={def} r={r} />}</Loaded>;
}
function File({ def, r }: { def: ResourceDef; r: Rec }) {
  const resource = def.name, id = str(r.id), children = useChildren(resource), { can, view } = useMe(), { meta } = useDef(resource), router = useRouter(), params = useSearchParams(), show = useValue(), { act, busy } = useAct();
  const [edit, setEdit] = useState(false), [give, setGive] = useState(false), [to, setTo] = useState<string | null>(null), tab = params.get("tab") ?? "details", person = resource === "candidates";
  const a = (r._actions as { update: boolean; archive: boolean } | undefined) ?? { update: false, archive: false }, lead = def.fields.find((f) => f.name === (PLANS[resource]?.lead ?? def.title)), name = lead ? show(lead, r, { plain: true }) : str(r.number);
  useVisit(typeof name === "string" ? name : str(r.number), def.label);
  const aside = new Set(person ? ["phone", "email", "address", "emergency_name", "emergency_phone", "date_of_birth"] : []), shown = def.fields.filter((f) => f.name !== lead?.name && !aside.has(f.name) && !(f.sensitive && !can(f.sensitive))), sections = person ? [""] : [...new Set(shown.map((f) => f.section ?? ""))], X = extras[resource];
  const filled = (v: unknown) => v !== null && v !== undefined && v !== "" && !(Array.isArray(v) && !v.length);
  const facts = sections.map((s) => { const all = person ? shown : shown.filter((f) => (f.section ?? "") === s), short = all.filter((f) => f.kind !== "long_text" && (!person || filled(r[f.name]))), long = all.filter((f) => f.kind === "long_text" && filled(r[f.name])); return short.length || long.length ? <Panel key={s} title={s || "Details"}>{short.length > 0 && <KeyValue wide items={short.map((f) => [f.label, show(f, r)])} />}{long.map((f) => <div key={f.name} className="mt-4"><p className="text-xs text-muted">{f.label}</p><p className="prose-page mt-0.5 whitespace-pre-line [overflow-wrap:anywhere]">{str(r[f.name])}</p></div>)}</Panel> : null; });
  const record = <Panel aside title="Record"><KeyValue one items={[...(def.number ? [["Number", <span key="n" className="num">{str(r.number)}</span>] as [string, ReactNode]] : []), ["Assigned to", str(r.assigned_to_label) || "Nobody"], ["Branch", str(r.branch_id_label)], ["Created", date(r.created_at, view)], ["Last change", time(r.updated_at, view)]]} /></Panel>;
  const way = usualWay(def);
  type Tab = { key: string; label: string; content: ReactNode; rank: number }; const tabs: Tab[] = [{ key: "details", rank: 0, label: "Overview", content: <Split aside={<>{person && <CandidateAside row={r} />}<Side resource={resource} row={r} />{record}</>}>{person && <CandidateOverview row={r} />}{X && <X row={r} def={def} />}{facts}</Split> }];
  const places = { candidates: "candidateId", demands: "demandId", vacancies: "vacancyId" }[resource]; if (places && can("application.view")) tabs.push({ key: "applications", rank: 1, label: "Placements", content: <Placements path={`/applications?${places}=${id}`} who={!person} /> });
  const groups = new Map<string, { label: string; nodes: ReactNode[] }>();
  for (const c of children) { if (HERE.includes(c.def.name)) continue; const g = GROUPS[c.def.name], twice = children.filter((x) => x.def.name === c.def.name).length > 1, key = g?.[0] ?? `${c.def.name}.${c.field}`, box = groups.get(key) ?? { label: g?.[1] ?? c.def.plural, nodes: [] }; box.nodes.push(<Related key={c.def.name + c.field} def={c.def} field={c.field} parent={resource} id={id} {...(twice ? { title: `${c.def.plural}: ${c.def.fields.find((f) => f.name === c.field)?.label ?? ""}` } : {})} />); groups.set(key, box); }
  for (const [key, g] of groups) tabs.push({ key, label: g.label, rank: g.nodes.length > 1 ? 5 : 3, content: <div className="grid gap-7">{g.nodes}</div> });
  if (["candidates", "employers", "demands"].includes(resource)) { const both = [["communications", "communication"], ["tasks", "task"]].filter(([, p]) => can(`${p}.view`)).map(([n]) => meta.data?.resources.find((x) => x.name === n)).filter((x) => x !== undefined); if (both.length) tabs.push({ key: "talk", rank: 4, label: "Messages and tasks", content: <div className="grid gap-7">{both.map((d) => <Related key={d.name} def={d} field="subject_id" parent={resource} id={id} />)}</div> }); }
  if (WITH_DOCS.includes(resource) && can("document.view")) tabs.push({ key: "documents", rank: 2, label: "Documents", content: <DocumentList path={`/documents?ownerType=${resource}&ownerId=${id}`} owner={resource} id={id} /> });
  if (["candidates", "employers", "vendors"].includes(resource) && can("accounting.view")) tabs.push({ key: "payments", rank: 4, label: "Payments", content: <Payments party={id} /> });
  tabs.push({ key: "history", rank: 9, label: "History", content: <History path={`/${resource}/${id}/history`} /> }); tabs.sort((x, y) => x.rank - y.rank);
  return <><PageHeader back={{ href: `/app/r/${resource}`, label: def.plural }} title={<>{name}{person && r.name_ne ? <span lang="ne" className="ms-3 font-normal text-muted">{str(r.name_ne)}</span> : null}</>} sub={<span className="flex flex-wrap items-center gap-x-4 gap-y-1">{def.states.length > 0 && <StatusBadge def={def} value={r.status} />}{def.number && <span className="num">{str(r.number)}</span>}{r.archived_at ? <Badge>Archived {date(r.archived_at, view)}</Badge> : null}{r.legal_hold ? <Badge tone="warn">Legal hold</Badge> : null}{r.erased_at ? <Badge tone="danger">Personal data erased</Badge> : null}</span>} actions={<><Transitions def={def} row={r} primary />{a.update && <Button icon={<Pencil />} onClick={() => setEdit(true)}>Edit</Button>}{(a.update || a.archive) && <Menu items={[...(a.update ? [{ label: "Assign to someone", icon: <UserPlus />, onSelect: () => { setTo(str(r.assigned_to) || null); setGive(true); } }] : []), ...(person && can("application.create") ? [{ label: "Apply for a vacancy", icon: <Plus />, href: `/app/pipeline?candidate=${id}` }] : []), ...(person && can("passport.create") ? [{ label: "Receive a passport", icon: <Plus />, href: `/app/passports?candidate=${id}` }] : []), ...(a.archive ? ["line" as const, { label: "Archive", danger: true, icon: <Archive />, onSelect: () => confirm({ title: `Archive this ${def.label.toLowerCase()}?`, text: "It disappears from lists but stays in the history. Records that are still in use cannot be archived.", action: "Archive", danger: true, run: async () => { await api("POST", `/${resource}/${id}/archive`); toast(`${def.label} archived`); router.push(`/app/r/${resource}`); } }) }] : [])]} />}</>} />
    {r.status_reason ? <Note tone="warn" className="mb-4">{words(r.status)}: {str(r.status_reason)}</Note> : null}
    {way.length > 2 && !person && <StatePath steps={way} at={str(r.status)} off={def.states.find((s) => s.key === r.status)?.label} />}
    <Tabs value={tabs.some((t) => t.key === tab) ? tab : "details"} tabs={tabs} onChange={(k) => router.replace(`/app/r/${resource}/${id}${k === "details" ? "" : `?tab=${k}`}`, { scroll: false })} />
    <RecordSheet resource={resource} record={r} open={edit} onClose={() => setEdit(false)} />
    <Dialog open={give} onClose={() => setGive(false)} title="Assign to someone"><Form onSubmit={() => void act(() => api("POST", `/${resource}/${id}/assign`, { userId: to }), "Assigned").then(() => setGive(false))}><Field label="Person"><RecordPicker from="users" value={to} label={str(r.assigned_to_label)} onChange={setTo} placeholder="Nobody" /></Field><Button type="submit" look="primary" busy={busy}>Assign</Button></Form></Dialog></>;
}
