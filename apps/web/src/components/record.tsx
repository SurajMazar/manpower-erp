"use client";
import { useState } from "react";
import { ApiError, api, query, str, type Rec } from "@/lib/api";
import { useForm, useMe, useMeta, useApi, type FieldDef, type ResourceDef } from "@/lib/session";
import { FieldInput, RecordPicker, refPath, toBody } from "./fields";
import { Form, Button, Check, Field, Loaded, Note, Sheet, confirm, toast } from "@/design-system";
import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";

const BRANCHED = ["candidates", "employers", "demands", "staff", "tasks", "appointments", "tickets", "incidents", "expense_claims", "vendors", "storage_locations"];
/** Create and edit form of any record, built from the definition the server validates against. */
export function RecordForm({ def, record, preset, done, cancel }: { def: ResourceDef; record?: Rec; preset?: Rec; done: (r: Rec) => void; cancel: () => void }) {
  const { can } = useMe(); const create = !record;
  const defs = def.fields.filter((f) => !f.system && (create || !f.fixed) && !(preset && f.name in preset && create) && !(record && f.sensitive && !can(f.sensitive)));
  const start: Rec = { ...preset }; for (const f of defs) start[f.name] = record ? record[f.name] : (preset?.[f.name] ?? f.default ?? (f.kind === "tags" ? [] : f.kind === "scores" ? {} : ""));
  const [dupes, setDupes] = useState<Rec[] | null>(null), [sure, setSure] = useState(false), [branch, setBranch] = useState<string | null>(str(record?.branch_id) || null);
  const branched = BRANCHED.includes(def.name) && can("branch.view");
  const f = useForm<Rec>(start, async (v) => {
    const body: Rec = { ...toBody(defs, v), ...(create ? preset : { version: record?.version }), ...(branched && branch ? { branch_id: branch } : {}) };
    if (create) for (const k of Object.keys(body)) if (body[k] === null) delete body[k];
    try { return await api(create ? "POST" : "PATCH", create ? `/${def.name}` : `/${def.name}/${str(record?.id)}`, body, sure ? { headers: { "x-confirm-duplicate": "1" } } : {}); }
    catch (e) { if (e instanceof ApiError && e.code === "possible_duplicate" && def.name === "candidates") { const d = await api<{ items: Rec[] }>("GET", `/candidates/duplicates${query({ name: v.full_name, dob: v.date_of_birth, phone: v.phone })}`).catch(() => ({ items: [] as Rec[] })); setDupes(d.items); } throw e; }
  }, `${def.label} ${create ? "created" : "saved"}`, (r) => done(r as Rec));
  const sections = [...new Set(defs.map((d) => d.section ?? ""))];
  return <Form onSubmit={() => void f.submit()} className="grid gap-5">{f.error && <Note tone="danger">{f.error}</Note>}
    {dupes && <div className="rounded-md border border-warn p-3"><p className="font-medium">People who look the same</p><ul className="mt-1 grid gap-1">{dupes.map((d) => <li key={str(d.id)}><Link className="text-primary-text underline" href={refPath("candidates", str(d.id))}>{str(d.number)} · {str(d.full_name)}</Link></li>)}</ul><Check className="mt-2" label="This is a different person. Save anyway" checked={sure} onChange={(e) => setSure(e.target.checked)} /></div>}
    {sections.map((s) => <fieldset key={s} className="grid min-w-0 gap-4 sm:grid-cols-2">{s && <legend className="mb-3 w-full border-b pb-1 font-semibold">{s}</legend>}{defs.filter((d) => (d.section ?? "") === s).map((d) => d.kind === "bool" ? <div key={d.name} className="sm:col-span-2"><FieldInput def={d} value={f.v[d.name]} all={{ ...record, ...f.v }} onChange={(x) => f.set(d.name, x)} /></div> : <Field key={d.name} className={["long_text", "tags", "scores"].includes(d.kind) || d.name === def.title ? "sm:col-span-2" : ""} label={d.label} required={d.required} error={f.errors[d.name]} help={d.help}><FieldInput def={d} value={f.v[d.name]} all={{ ...record, ...f.v }} label={str(record?.[`${d.name}_label`])} onChange={(x) => f.set(d.name, x)} /></Field>)}</fieldset>)}
    {branched && <Field label="Branch" error={f.errors.branch_id} help="Leave empty to use your own branch"><RecordPicker from="branches" value={branch} label={str(record?.branch_id_label)} onChange={setBranch} /></Field>}
    <div className="sticky -bottom-5 -mx-5 flex justify-end gap-2 border-t bg-surface px-5 py-3"><Button onClick={cancel}>Cancel</Button><Button type="submit" look="primary" busy={f.busy}>{create ? `Create ${def.label.toLowerCase()}` : "Save changes"}</Button></div></Form>;
}
export function RecordSheet({ resource, record, preset, open, onClose, done }: { resource: string; record?: Rec; preset?: Rec; open: boolean; onClose: () => void; done?: (r: Rec) => void }) {
  const meta = useMeta(), def = meta.data?.resources.find((r) => r.name === resource);
  return <Sheet open={open} onClose={onClose} title={def ? `${record ? "Edit" : "New"} ${def.label.toLowerCase()}` : ""}><Loaded q={meta}>{() => def ? <RecordForm def={def} {...(record ? { record } : {})} {...(preset ? { preset } : {})} cancel={onClose} done={(r) => { onClose(); done?.(r); }} /> : <Note tone="danger">Unknown record type</Note>}</Loaded></Sheet>;
}
/** Buttons for the status changes the server allows this person to make now. */
export function Transitions({ def, row, primary }: { def: ResourceDef; row: Rec; primary?: boolean }) {
  const qc = useQueryClient(), all = ((row._actions as Rec | undefined)?.transitions ?? []) as { to: string; label: string; reason: boolean }[];
  const bad = (to: string) => /reject|cancel|blacklist|inactive|withdraw|terminate|archiv|unfit|expire|suspend|noshow|no_show/.test(to);
  // The step forward comes first and is highlighted. Steps back ask for a reason.
  const place = (k: unknown) => def.states.findIndex((s) => s.key === k), forward = (t: { to: string; reason: boolean }) => !t.reason && !bad(t.to) && place(t.to) > place(row.status), list = [...all.filter(forward), ...all.filter((t) => !forward(t))];
  return <>{list.map((t, i) => <Button key={t.to} look={primary && i === 0 && forward(t) ? "primary" : "plain"} onClick={() => confirm({ title: t.label, text: <>The status changes to “{def.states.find((s) => s.key === t.to)?.label ?? t.to}”.</>, action: t.label, danger: bad(t.to), reason: t.reason, run: async (reason) => { await api("POST", `/${def.name}/${str(row.id)}/transition`, { to: t.to, ...(reason ? { reason } : {}) }); toast(`${def.label}: ${t.label.toLowerCase()} done`); await qc.invalidateQueries(); } })}>{t.label}</Button>)}</>;
}
export const useDef = (name: string) => { const m = useMeta(); return { meta: m, def: m.data?.resources.find((r) => r.name === name) }; };
export const listFields = (def: ResourceDef): FieldDef[] => def.fields.filter((f) => f.list);
/** Everything that links to this record, as [resource, field] pairs taken from the definitions. */
export function useChildren(name: string) { const { can } = useMe(), m = useMeta().data; return (m?.resources ?? []).filter((r) => can(`${r.permission}.view`)).flatMap((r) => r.fields.filter((f) => f.reference === name).map((f) => ({ def: r, field: f.name }))); }
export const useRecord = (resource: string, id: string) => useApi(`/${resource}/${id}`);
/** The states a record passes when all goes well: always the nearest step forward. */
export function usualWay(def: ResourceDef): { key: string; label: string }[] {
  const out: string[] = []; let at = def.states[0]?.key; const order = (k: string) => def.states.findIndex((s) => s.key === k), bad = /reject|cancel|blacklist|inactive|withdraw|unfit|expire|suspend|no_show|correction|failed|superseded|left|lost|closed$/;
  while (at && !out.includes(at)) { out.push(at); const from = at; at = def.transitions.filter((t) => t.from === from && !t.reason && !bad.test(t.to) && order(t.to) > order(from)).sort((a, b) => order(a.to) - order(b.to))[0]?.to; }
  return out.map((k) => ({ key: k, label: def.states.find((s) => s.key === k)?.label ?? k }));
}
