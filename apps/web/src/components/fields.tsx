"use client";
import { Input as AntInput, Select as AntSelect } from "antd";
import Link from "next/link";
import { useDeferredValue, useEffect, useMemo, useState, type ReactNode } from "react";
import { Badge, Button, DateField, DateRangeField, DateTimeField, Input, Select, Status, Switch, Textarea, useField, type Tone } from "@/design-system";
import { str, type Rec } from "@/lib/api";
import { date, money, number, time, words } from "@/lib/format";
import { useApi, useMe, useMeta, type FieldDef, type ResourceDef } from "@/lib/session";

type Hit = { id: string; label: string; [k: string]: unknown };
/** Finds another record by name or number. The server searches, so the list is never loaded whole. */
export function RecordPicker({ from, value, label, onChange, path, disabled, placeholder = "Search by name or number", "aria-label": aria }: { "aria-label"?: string; from?: string; path?: string; value: string | null | undefined; label?: string | null; onChange: (id: string | null, hit: Hit | null) => void; disabled?: boolean; placeholder?: string }) {
  const [open, setOpen] = useState(false), [q, setQ] = useState(""), [name, setName] = useState(label ?? ""), wait = useDeferredValue(q), field = useField(), base = path ?? `/lookup/${from}`;
  const r = useApi<{ items: Hit[] }>(open || (value && !name) ? `${base}${base.includes("?") ? "&" : "?"}q=${encodeURIComponent(wait)}` : null, { keep: true }), found = r.data?.items, hits = useMemo(() => found ?? [], [found]);
  useEffect(() => { if (label) setName(label); }, [label]);
  useEffect(() => { if (value && !name) { const h = hits.find((x) => x.id === value); if (h) setName(h.label); } if (!value && name) setName(""); }, [value, hits, name]);
  const options = useMemo(() => { const o = hits.map((h) => ({ value: h.id, label: h.label })); return value && !o.some((x) => x.value === value) && !q ? [{ value, label: name || "Loading…" }, ...o] : o; }, [hits, value, name, q]);
  return <AntSelect {...field} aria-label={aria ?? (field.id ? undefined : placeholder)} className="w-full" value={value || undefined} placeholder={placeholder} allowClear disabled={disabled ?? false} open={open} onOpenChange={(o) => { setOpen(o); if (!o) setQ(""); }} showSearch={{ filterOption: false, onSearch: setQ, searchValue: q }} options={options} loading={r.isFetching && open} popupMatchSelectWidth={260} onChange={(id: string | undefined) => { const h = hits.find((x) => x.id === id) ?? null; setName(h?.label ?? (id ? name : "")); onChange(id ?? null, h); }} notFoundContent={<p className="py-2 text-sm text-muted">{r.isFetching ? "Searching…" : r.error ? "The list could not be loaded" : q ? "Nothing matches" : "There is nothing to choose yet"}</p>} />;
}

type DateProps = { value: string; onChange: (v: string) => void; disabled?: boolean; min?: string; max?: string; "aria-label"?: string };
/** A day in the calendar the person works with. The other calendar is always shown below it. */
export const DateInput = (p: DateProps) => <DateField {...p} view={useMe().view} />;
export const DateTimeInput = (p: Omit<DateProps, "min" | "max">) => <DateTimeField {...p} view={useMe().view} />;
export const DateRange = (p: { from: string; to: string; onChange: (from: string, to: string) => void; "aria-label"?: string }) => <DateRangeField {...p} view={useMe().view} />;
/** Amounts stay text from the keyboard to the server, so no digit is ever lost to rounding. */
export const MoneyInput = ({ value, onChange, currency, ...p }: { value: string; onChange: (v: string) => void; currency?: string; disabled?: boolean; placeholder?: string; "aria-label"?: string }) => <AntInput {...useField()} {...p} inputMode="decimal" {...(currency ? { prefix: <span className="text-xs font-medium text-muted">{currency}</span> } : {})} styles={{ input: { textAlign: "right", fontFamily: "var(--font-mono)" } }} value={value} onChange={(e) => onChange(e.target.value.replace(/[^\d.]/g, ""))} />;
const TagInput = ({ value, onChange }: { value: string[]; onChange: (v: string[]) => void }) => <AntSelect {...useField()} mode="tags" className="w-full" open={false} suffix={null} tokenSeparators={[","]} placeholder="Type and press Enter" value={value} onChange={(v: string[]) => onChange(v.map((x) => x.trim()).filter(Boolean))} />;
const CRITERIA = ["communication", "experience", "skill", "attitude", "language"];
function Scores({ value, onChange }: { value: Rec; onChange: (v: Rec) => void }) { return <div className="grid gap-2">{CRITERIA.map((c) => <div key={c} className="grid grid-cols-[8rem_1fr] items-center gap-2"><span className="text-sm">{words(c)}</span><Select aria-label={words(c)} value={str(value[c])} onChange={(picked) => { const n = { ...value }; if (picked) n[c] = Number(picked); else delete n[c]; onChange(n); }} empty="Not scored" options={[1, 2, 3, 4, 5].map((n) => ({ value: String(n), label: `${n} of 5` }))} /></div>)}</div>; }

/** The right control for a field, chosen from its definition on the server. */
export function FieldInput({ def, value, onChange, all, label, disabled }: { def: FieldDef; value: unknown; onChange: (v: unknown) => void; all: Rec; label?: string | null; disabled?: boolean }) {
  const meta = useMeta().data, off = disabled ? { disabled: true } : {};
  switch (def.kind) {
    case "long_text": return <Textarea value={str(value)} onChange={(e) => onChange(e.target.value)} {...off} />;
    case "bool": return <Switch label={def.help ?? def.label} checked={value === true || value === "true"} onChange={onChange} {...off} />;
    case "enum": return <Select value={str(value)} onChange={(picked) => onChange(picked)} empty="Choose…" options={def.options} {...off} />;
    case "country": return <Select value={str(value)} onChange={(picked) => onChange(picked)} empty="Choose…" options={meta?.countries ?? []} {...off} />;
    case "currency": return <Select value={str(value)} onChange={(picked) => onChange(picked)} empty="Choose…" options={(meta?.currencies ?? []).map((c) => ({ value: c, label: c }))} {...off} />;
    case "ref": { const to = def.reference ?? str(all.subject_type); return to ? <RecordPicker key={to} from={to} value={str(value) || null} {...(label ? { label } : {})} onChange={(v) => onChange(v)} {...off} /> : <Input disabled value="" placeholder="Choose the type first" />; }
    case "date": return <DateInput value={str(value)} onChange={onChange} {...off} />;
    case "date_time": return <DateTimeInput value={str(value)} onChange={(x) => onChange(x || null)} {...off} />;
    case "money": return <MoneyInput value={str(value)} onChange={onChange} {...off} />;
    case "decimal": return <Input inputMode="decimal" value={str(value)} onChange={(e) => onChange(e.target.value)} {...off} />;
    case "int": return <Input type="number" inputMode="numeric" min={def.min ?? undefined} max={def.max ?? undefined} value={str(value)} onChange={(e) => onChange(e.target.value)} {...off} />;
    case "tags": return <TagInput value={Array.isArray(value) ? value.map(String) : []} onChange={onChange} />;
    case "scores": return <Scores value={(value as Rec | null) ?? {}} onChange={onChange} />;
    default: return <Input type={def.kind === "email" ? "email" : def.kind === "phone" ? "tel" : def.kind === "url" ? "url" : "text"} value={str(value)} onChange={(e) => onChange(e.target.value)} {...off} />;
  }
}
/** Form values → the types the API expects. Empty means "no value". */
export function toBody(defs: FieldDef[], v: Rec): Rec {
  const out: Rec = {};
  for (const d of defs) { if (!(d.name in v)) continue; const x = v[d.name]; out[d.name] = x === "" || x === undefined ? null : d.kind === "int" ? (Number.isInteger(Number(x)) ? Number(x) : x) : d.kind === "bool" ? x === true || x === "true" : x; }
  return out;
}
const OWN_PAGE: Record<string, string> = { applications: "/app/pipeline", passports: "/app/passports", users: "/app/users", documents: "/app/documents", workflows: "/app/workflows", vouchers: "/app/accounting/vouchers", invoices: "/app/accounting/invoices", settlements: "/app/accounting/settlements" };
export const refPath = (to: string, id: string) => `${OWN_PAGE[to] ?? `/app/r/${to}`}/${id}`;

export function useValue() {
  const { view } = useMe(), meta = useMeta().data;
  return (def: FieldDef, row: Rec, o: { plain?: boolean } = {}): ReactNode => {
    const v = row[def.name]; if (v === null || v === undefined || v === "" || (Array.isArray(v) && !v.length)) return def.kind === "bool" ? "No" : "–";
    switch (def.kind) {
      case "date": return date(v, view);
      case "date_time": return time(v, view);
      case "money": return money(v, str(row.currency) || null);
      case "int": return number(v);
      case "bool": return v === true ? "Yes" : "No";
      case "enum": return def.options.find((x) => x.value === v)?.label ?? words(v);
      case "country": return meta?.countries.find((c) => c.value === v)?.label ?? str(v);
      case "tags": return <span className="flex flex-wrap gap-1">{(v as unknown[]).map((x) => <Badge key={str(x)}>{str(x)}</Badge>)}</span>;
      case "scores": return Object.entries(v as Rec).map(([k, n]) => `${words(k)} ${str(n)}`).join(", ");
      case "ref": { const to = def.reference ?? str(row.subject_type), name = str(row[`${def.name}_label`]) || "Open record"; return o.plain || !to ? name : <Link className="text-primary-text hover:underline" href={refPath(to, str(v))}>{name}</Link>; }
      case "url": return o.plain || !/^https?:\/\//.test(str(v)) ? str(v) : <a className="text-primary-text hover:underline" href={str(v)} target="_blank" rel="noopener noreferrer">{str(v)}</a>;
      default: return str(v);
    }
  };
}
export function StatusBadge({ def, value }: { def?: ResourceDef | undefined; value: unknown }) { const s = def?.states.find((x) => x.key === value); return <Status tone={(s?.tone as Tone | undefined) ?? toneOf(str(value))}>{s?.label ?? words(value)}</Status>; }
const GOOD = ["verified", "posted", "approved", "active", "done", "clean", "returned", "in_office", "open", "finished", "switched", "ok"], BAD = ["rejected", "dead", "infected", "lost", "failed", "disabled", "blocked", "damaged", "denied", "stuck"], WAIT = ["pending", "awaiting_approval", "submitted", "dispatched", "sent", "running", "queued", "checked_out", "invited", "verifying", "unverified", "draft_change", "suspended"];
export const toneOf = (s: string): Tone => (GOOD.includes(s) ? "ok" : BAD.includes(s) ? "danger" : WAIT.includes(s) ? "warn" : "muted");
export const AddButton = ({ children, onClick }: { children: ReactNode; onClick: () => void }) => <Button look="primary" onClick={onClick}>{children}</Button>;
