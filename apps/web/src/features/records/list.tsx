"use client";
import { Segmented } from "antd";
import { useParams, usePathname, useRouter, useSearchParams } from "next/navigation";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { exportReport } from "@/components/exports";
import { FieldInput, RecordPicker, StatusBadge, refPath, useValue } from "@/components/fields";
import { RecordSheet, listFields, useDef } from "@/components/record";
import { Button, Check, Dialog, Empty, Failure, Field, Form, Input, Loaded, Menu, PageHeader, Pager, Select, Skeleton, Table, cn, toast, type Column } from "@/design-system";
import { Board as BoardIcon, CalendarClock, Download, FileUp, Filter, List, Plus, Save, Trash2, X } from "@/design-system/icons";
import { Flight } from "@/design-system/patterns/boarding";
import { MiniJourney, asLeg } from "@/design-system/patterns/journey";
import { ApiError, api, query, str, type Page, type Rec } from "@/lib/api";
import { addDays, date, time, today, type View } from "@/lib/format";
import { useAct, useApi, useMe, type ResourceDef } from "@/lib/session";
import { Arrange, useLayout } from "./arrange";
import { StateBoard } from "./board";
import { BulkBar } from "./bulk";
import { Import } from "./import";
import { PLANS, type Plan } from "./plan";
import { Who } from "./who";

const PLAIN = ["q", "page", "pageSize", "sort", "archived"];
/** Address bar names → the names the API uses. */
const AHEAD = ["interviews", "travels", "appointments", "followups"];
const apiQuery = (p: Rec): Rec => Object.fromEntries(Object.entries(p).filter(([k]) => k !== "view").map(([k, v]) => [PLAIN.includes(k) ? k : `filter[${k}]`, v]));
const NUMERIC = ["int", "money", "decimal"];
const local = (v: unknown) => (str(v).length > 10 ? new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Kathmandu" }).format(new Date(str(v))) : str(v));
/** "Today", "Tomorrow" or the weekday with its date. */
function dayLabel(d: string, view: View) { if (!d) return "No date"; const n = Math.round((Date.parse(d) - Date.parse(today())) / 864e5), week = new Intl.DateTimeFormat("en", { weekday: "long", timeZone: "UTC" }).format(new Date(d)); return <span className={cn(n < 0 && "text-muted")}>{n === 0 ? "Today" : n === 1 ? "Tomorrow" : n === -1 ? "Yesterday" : week}, {date(d, view)}</span>; }

/** The way of each candidate on this page, asked for in one request. */
function useJourneys(on: boolean, rows: Rec[] | undefined) { const ids = on ? (rows ?? []).map((r) => str(r.id)).join(",") : "", q = useApi<{ items: Rec[] }>(ids ? `/candidates/journeys?ids=${ids}` : null, { keep: true }); return useMemo(() => new Map((q.data?.items ?? []).map((j) => [str(j.candidate_id), j])), [q.data]); }

const NO_PLAN: Plan = {};
export function ListPage() {
  const { resource } = useParams<{ resource: string }>(), { meta, def } = useDef(resource), { can } = useMe();
  if (!meta.data) return <Loaded q={meta}>{() => null}</Loaded>;
  if (!def) return <Failure error={new ApiError(404, "not_found", "")} />;
  if (!can(`${def.permission}.view`)) return <Failure error={new ApiError(403, "forbidden", "", {}, `${def.permission}.view`)} />;
  return <Records key={def.name} def={def} />;
}
function Records({ def }: { def: ResourceDef }) {
  const resource = def.name, plan: Plan = PLANS[resource] ?? NO_PLAN, { can, view } = useMe(), router = useRouter(), path = usePathname(), params = useSearchParams(), show = useValue(), { act } = useAct();
  const create = resource === "candidates" ? () => router.push("/app/candidates/new") : () => setAdd(true);
  const [text, setText] = useState(params.get("q") ?? ""), [add, setAdd] = useState(params.get("new") === "1" && resource !== "candidates"), [imp, setImp] = useState(false), [more, setMore] = useState(false), [saving, setSaving] = useState(false), [picked, setPicked] = useState<Set<string>>(new Set());
  const p = Object.fromEntries(params.entries()), page = Number(p.page ?? 1); delete p.new;
  const mode = p.view ?? (plan.agenda && !p.sort ? "agenda" : plan.board === "first" ? "board" : "table"), board = mode === "board" && def.states.length > 0, agenda = mode === "agenda" && !!plan.agenda;
  const split = agenda && AHEAD.includes(resource), past = p.when === "past"; delete p.when;
  const go = (n: Rec) => { setPicked(new Set()); router.replace(`${path}${query({ ...p, ...(past ? { when: "past" } : {}), page: "", ...n })}`, { scroll: false }); };
  useEffect(() => { const t = setTimeout(() => { if (text !== (params.get("q") ?? "")) go({ q: text }); }, 300); return () => clearTimeout(t); }); // typing settles before the list reloads
  useEffect(() => { if (params.get("new") !== "1") return; if (resource === "candidates") router.replace("/app/candidates/new"); else setAdd(true); }, [params, resource, router]);

  const journeyOn = resource === "candidates" && can("application.view"), [size, setSize] = useState(25);
  const q = useApi<Page>(board ? null : `/${resource}${query({ ...apiQuery(p), ...(agenda ? { sort: p.sort || (resource === "communications" || resource === "attendance" || (split && past) ? `-${plan.agenda ?? ""}` : plan.agenda), ...(split ? { [`filter[${plan.agenda ?? ""}_${past ? "to" : "from"}]`]: past ? addDays(today(), -1) : today() } : {}) } : {}), pageSize: size })}`, { keep: true }), views = useApi<{ items: Rec[] }>(`/saved-views/${resource}`), journeys = useJourneys(journeyOn, q.data?.items);
  const cols = useMemo<Column<Rec>[]>(() => {
    const title = def.fields.find((f) => f.name === (plan.lead ?? def.title)), skip = new Set([title?.name, ...(plan.drop ?? [])]), out: Column<Rec>[] = [];
    if (title) out.push({ key: title.name, label: title.label, sort: title.kind !== "ref", cell: (r) => (plan.lead ? <Who label={str(r[`${title.name}_label`])} /> : show(title, r, { plain: true })) });
    if (def.number) out.push({ key: "number", label: "Number", sort: true, width: 120, cell: (r) => <span className="num whitespace-nowrap text-muted">{str(r.number)}</span> });
    if (journeyOn) out.push({ key: "journey", label: "Placement", width: 190, cell: (r) => { const j = journeys.get(str(r.id)); return j ? <MiniJourney leg={asLeg(j.leg)} step={Number(j.step ?? 0)} steps={Number(j.steps ?? 0)} label={str(j.stage_name)} late={j.late === true} stopped={["rejected", "withdrawn"].includes(str(j.stage_kind))} /> : <span className="text-sm text-muted">Not placed yet</span>; } });
    if (resource === "travels") out.push({ key: "flight", label: "Flight", cell: (r) => <Flight from={str(r.from_airport)} to={str(r.to_airport)} code={str(r.flight_no)} /> });
    if (agenda) { const f = def.fields.find((x) => x.name === plan.agenda); if (f?.kind === "date_time") { skip.add(f.name); out.splice(0, 0, { key: f.name, label: "Time", width: 84, cell: (r) => <span className="num">{time(r[f.name], view).split(", ")[1]}</span> }); } }
    if (def.states.length) out.push({ key: "status", label: "Status", sort: true, cell: (r) => <StatusBadge def={def} value={r.status} /> });
    listFields(def).filter((f) => !skip.has(f.name)).forEach((f, i) => out.push({ key: f.name, label: f.label, sort: !f.encrypted && f.kind !== "ref", cell: (r) => show(f, r, { plain: true }), ...(NUMERIC.includes(f.kind) ? { align: "end" as const } : {}), ...(i > 4 ? { hideBelow: "xl" as const } : i > 1 ? { hideBelow: "lg" as const } : {}) }));
    return out;
  }, [def, plan, show, journeyOn, journeys, resource, agenda, view]);
  const t = useLayout(`r_${resource}`, cols);

  const filters = def.fields.filter((f) => f.filter && !(f.sensitive && !can(f.sensitive)) && !(f.name === "subject_id" && !p.subject_type));
  const chips: { key: string; text: ReactNode }[] = [...filters.filter((f) => p[f.name]).map((f) => ({ key: f.name, text: <>{f.label}: {f.kind === "ref" ? "chosen" : f.kind === "bool" ? (p[f.name] === "true" ? "Yes" : "No") : show(f, { [f.name]: p[f.name] }, { plain: true })}</> })), ...(p.assigned_to ? [{ key: "assigned_to", text: p.assigned_to === "me" ? "Assigned to me" : "Assigned to one person" }] : []), ...(p.branch_id ? [{ key: "branch_id", text: "One branch" }] : []), ...(p.archived ? [{ key: "archived", text: "Archived only" }] : []), ...(p.status?.includes(",") ? [{ key: "status", text: p.status.split(",").map((s) => def.states.find((x) => x.key === s)?.label ?? s).join(", ") }] : [])];
  const filtered = chips.length > 0 || !!p.q || !!p.status, clear = () => { setText(""); router.replace(`${path}${query({ view: p.view })}`); };
  const canCreate = !def.managed && can(`${def.permission}.create`), canExport = can(`${def.permission}.export`), canImport = can("import.run") && canCreate, edit = !def.managed && can(`${def.permission}.update`);
  const few = def.states.length > 0 && def.states.length <= 7 && !board, name = def.plural.toLowerCase();
  const modes = [...(plan.agenda ? [{ value: "agenda", icon: <CalendarClock />, label: "By day" }] : []), { value: "table", icon: <List />, label: "Table" }, ...(plan.board && def.states.length ? [{ value: "board", icon: <BoardIcon />, label: "Board" }] : [])];
  return <><PageHeader title={def.plural} sub={plan.intro} actions={<>{modes.length > 1 && <Segmented aria-label="View" value={board ? "board" : agenda ? "agenda" : "table"} options={modes} onChange={(v) => go({ view: v, sort: "" })} />}{(canExport || canImport) && <Menu items={[...(canExport ? (["xlsx", "csv", "pdf"] as const).map((f) => ({ label: `Export as ${f === "xlsx" ? "Excel" : f.toUpperCase()}`, icon: <Download />, onSelect: () => void act(() => exportReport(`list:${def.name}`, f, { filters: apiQuery(Object.fromEntries(Object.entries(p).filter(([k]) => k !== "page"))) })) })) : []), ...(canImport ? [{ label: "Import from CSV", icon: <FileUp />, onSelect: () => setImp(true) }] : [])]} />}{canCreate && <Button look="primary" icon={<Plus />} onClick={create}>New {def.label.toLowerCase()}</Button>}</>} />
    {few && <div role="group" aria-label="Status" className="mb-3 flex gap-5 overflow-x-auto border-b">{[{ key: "", label: "All" }, ...def.states].map((s) => { const on = (p.status ?? "") === s.key; return <button type="button" key={s.key} aria-pressed={on} onClick={() => go({ status: s.key })} className={cn("-mb-px min-h-9 shrink-0 border-b-2 border-transparent text-muted hover:text-ink max-md:min-h-11", on && "border-stamp font-medium text-ink")}>{s.label}</button>; })}</div>}
    <div className="mb-2 flex flex-wrap items-center gap-2">{split && <Segmented aria-label="When" value={past ? "past" : ""} options={[{ value: "", label: "Ahead" }, { value: "past", label: "Before today" }]} onChange={(w) => go({ when: w })} />}<Input type="search" aria-label={`Search ${name}`} placeholder={`Search ${name}`} value={text} onChange={(e) => setText(e.target.value)} className="w-full sm:w-72" />{!few && !board && def.states.length > 0 && <Select aria-label="Status" className="w-auto min-w-40 max-sm:flex-1" empty="Any status" value={p.status?.includes(",") ? "" : str(p.status)} onChange={(x) => go({ status: x })} options={def.states.map((s) => ({ value: s.key, label: s.label }))} />}<Button icon={<Filter />} onClick={() => setMore(!more)} aria-expanded={more}>Filters{chips.length ? ` (${chips.length})` : ""}</Button>
      {chips.map((c) => <span key={c.key} className="inline-flex min-h-7 items-center gap-1 rounded-sm bg-primary-soft ps-2 text-sm text-primary-text">{c.text}<button type="button" aria-label="Remove this filter" onClick={() => go({ [c.key]: "" })} className="grid size-7 place-items-center text-[11px]"><X /></button></span>)}{filtered && <Button look="quiet" small onClick={clear}>Clear all</Button>}
      <div className="ms-auto flex gap-2">{(views.data?.items.length ?? 0) > 0 && <Menu label="Saved views" trigger={<Button>Views</Button>} items={(views.data?.items ?? []).flatMap((v) => [{ label: str(v.name), onSelect: () => { const x = v.query as Record<string, string>; setText(x.q ?? ""); router.replace(`${path}${query(x)}`); } }, ...(v.mine ? [{ label: `Delete “${str(v.name)}”`, danger: true, icon: <Trash2 />, onSelect: () => void act(() => api("DELETE", `/saved-views/${resource}/${str(v.id)}`), "View deleted") }] : [])])} />}{filtered && <Button icon={<Save />} onClick={() => setSaving(true)}>Save view</Button>}{!board && <Arrange table={`r_${resource}`} t={t} />}</div></div>
    {more && <div className="mb-3 grid gap-3 rounded-md bg-bg p-4 sm:grid-cols-2 lg:grid-cols-4">{filters.map((f) => <Field key={f.name} label={f.label}>{f.kind === "bool" ? <Select value={str(p[f.name])} onChange={(x) => go({ [f.name]: x })} empty="Any" options={[{ value: "true", label: "Yes" }, { value: "false", label: "No" }]} /> : f.kind === "text" ? <Input defaultValue={str(p[f.name])} onBlur={(e) => e.target.value !== str(p[f.name]) && go({ [f.name]: e.target.value })} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} /> : <FieldInput def={f} value={p[f.name] ?? ""} all={p} onChange={(v) => go({ [f.name]: v })} />}</Field>)}{can("user.view") ? <Field label="Assigned to"><RecordPicker from="users" value={p.assigned_to === "me" ? null : (p.assigned_to ?? null)} onChange={(v) => go({ assigned_to: v })} placeholder="Anyone" /></Field> : null}<div className="grid content-end"><Check checked={p.assigned_to === "me"} onChange={(e) => go({ assigned_to: e.target.checked ? "me" : "" })}>Only mine</Check><Check checked={p.archived === "true"} onChange={(e) => go({ archived: e.target.checked ? "true" : "" })}>Show archived only</Check></div>{can("branch.view") && <Field label="Branch"><RecordPicker from="branches" value={p.branch_id ?? null} onChange={(v) => go({ branch_id: v })} placeholder="Every branch" /></Field>}</div>}
    {board ? <StateBoard def={def} filters={apiQuery(Object.fromEntries(Object.entries(p).filter(([k]) => !["status", "page", "sort"].includes(k))))} />
      : q.isPending ? <Skeleton rows={9} /> : q.error && !q.data ? <Failure error={q.error} retry={() => void q.refetch()} />
        : q.data && (q.data.items.length ? <>{picked.size > 0 && <BulkBar def={def} rows={q.data.items.filter((r) => picked.has(str(r.id)))} clear={() => setPicked(new Set())} />}<Table caption={def.plural} columns={t.shown} rows={q.data.items} rowKey={(r) => str(r.id)} href={(r) => refPath(resource, str(r.id))} sort={p.sort ?? ""} onSort={(s) => go({ sort: s })} onResize={t.resize} busy={q.isPlaceholderData} sticky {...(edit ? { selected: picked, onSelect: setPicked } : {})} {...(agenda && plan.agenda ? { group: (r: Rec) => { const d = local(r[plan.agenda ?? ""]); return { key: d, label: dayLabel(d, view) }; } } : {})} /><Pager page={page} size={q.data.pageSize} total={q.data.total} onPage={(n) => go({ page: n })} onSize={(n) => { setSize(n); go({ page: "" }); }} /></>
          : filtered ? <Empty title="Nothing matches" action={<Button onClick={clear}>Clear the filters</Button>}>Try fewer filters or another word.</Empty> : split ? <Empty title={past ? "Nothing before today" : `No ${name} ahead`} action={canCreate ? <Button look="primary" icon={<Plus />} onClick={create}>New {def.label.toLowerCase()}</Button> : undefined}>{past ? "Earlier ones will be kept here." : "Earlier ones are under “Before today”."}</Empty> : <Empty title={`No ${name} yet`} action={canCreate ? <Button look="primary" icon={<Plus />} onClick={create}>New {def.label.toLowerCase()}</Button> : undefined}>{plan.intro ?? "Records appear here once they are created."}</Empty>)}
    <RecordSheet resource={resource} open={add} onClose={() => { setAdd(false); if (params.get("new")) router.replace(`${path}${query(p)}`, { scroll: false }); }} done={(r) => router.push(refPath(resource, str(r.id)))} />{imp && <Import def={def} close={() => setImp(false)} />}
    {saving && <SaveView resource={resource} q={Object.fromEntries(Object.entries(p).filter(([k]) => k !== "page"))} close={() => setSaving(false)} />}</>;
}
function SaveView({ resource, q, close }: { resource: string; q: Rec; close: () => void }) {
  const [name, setName] = useState(""), [shared, setShared] = useState(false), { act, busy } = useAct();
  return <Dialog open onClose={close} title="Save this view" description="The filters and the order of the list are kept under a name."><Form onSubmit={() => void act(() => api("POST", `/saved-views/${resource}`, { name, query: q, shared })).then((r) => { if (r) { toast("View saved"); close(); } })}><Field label="Name" required><Input autoFocus value={name} onChange={(e) => setName(e.target.value)} /></Field><Check checked={shared} onChange={(e) => setShared(e.target.checked)}>Colleagues may use it too</Check><div className="flex justify-end gap-2"><Button onClick={close}>Cancel</Button><Button type="submit" look="primary" busy={busy} disabled={!name.trim()}>Save view</Button></div></Form></Dialog>;
}
