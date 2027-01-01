"use client";
import { Check as Tick, ChevronsUpDown, X } from "lucide-react";
import Link from "next/link";
import { Popover } from "radix-ui";
import { useDeferredValue, useEffect, useRef, useState, type ReactNode, useMemo } from "react";
import { str, type Rec } from "@/lib/api";
import { toAd, toBs } from "@/lib/calendar";
import { date, fromLocalInput, money, number, otherCalendar, time, toLocalInput, words, type View } from "@/lib/format";
import { useApi, useMe, useMeta, type FieldDef, type ResourceDef } from "@/lib/session";
import { Badge, Button, Input, Select, Switch, Textarea, cn, useField, type Tone } from "./ui";

type Hit = { id: string; label: string; [k: string]: unknown };
/** Finds another record by name or number. */
export function RecordPicker({ from, value, label, onChange, path, disabled, placeholder = "Choose…", "aria-label": aria }: { "aria-label"?: string; from?: string; path?: string; value: string | null | undefined; label?: string | null; onChange: (id: string | null, hit: Hit | null) => void; disabled?: boolean; placeholder?: string }) {
  const [open, setOpen] = useState(false), [q, setQ] = useState(""), [at, setAt] = useState(0), [name, setName] = useState(label ?? "");
  const wait = useDeferredValue(q), field = useField(), list = useRef<HTMLUListElement>(null);
  const base = path ?? `/lookup/${from}`;
  const r = useApi<{ items: Hit[] }>(open || (value && !name) ? `${base}${base.includes("?") ? "&" : "?"}q=${encodeURIComponent(wait)}` : null, { keep: true });
  const found = r.data?.items, hits = useMemo(() => found ?? [], [found]);
  useEffect(() => { if (label) setName(label); }, [label]);
  useEffect(() => { if (value && !name) { const h = hits.find((x) => x.id === value); if (h) setName(h.label); } if (!value && name) setName(""); }, [value, hits, name]);
  useEffect(() => { setAt(0); }, [wait]);
  const pick = (h: Hit) => { setName(h.label); onChange(h.id, h); setOpen(false); setQ(""); };
  return <Popover.Root open={open} onOpenChange={setOpen}><div className="relative"><Popover.Trigger asChild><button type="button" role="combobox" aria-expanded={open} aria-label={aria ?? (field.id ? undefined : placeholder)} {...field} disabled={disabled} className={cn("control flex items-center justify-between gap-2 text-start", value && !disabled && "pe-16")}><span className={cn("truncate", !value && "text-muted")}>{value ? name || "Loading…" : placeholder}</span><ChevronsUpDown className="size-4 shrink-0 text-muted" aria-hidden /></button></Popover.Trigger>{value && !disabled && <button type="button" aria-label="Clear" className="absolute end-8 top-1/2 grid size-6 -translate-y-1/2 place-items-center text-muted hover:text-ink" onClick={() => { setName(""); onChange(null, null); }}><X className="size-4" /></button>}</div>
    <Popover.Portal><Popover.Content align="start" sideOffset={4} className="anim-pop z-[80] w-[max(var(--radix-popover-trigger-width),17rem)] rounded-md border bg-surface p-1 shadow-float">
      <input autoFocus aria-label="Search" placeholder="Search by name or number" className="control mb-1" value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); const n = Math.min(hits.length - 1, Math.max(0, at + (e.key === "ArrowDown" ? 1 : -1))); setAt(n); list.current?.children[n]?.scrollIntoView({ block: "nearest" }); } if (e.key === "Enter") { e.preventDefault(); const h = hits[at]; if (h) pick(h); } }} />
      <ul ref={list} role="listbox" aria-label="Results" className="max-h-64 overflow-y-auto">{hits.map((h, i) => <li key={h.id} role="option" aria-selected={h.id === value} className={cn("flex min-h-9 cursor-pointer items-center justify-between gap-2 rounded-sm px-2.5 py-1.5 max-md:min-h-11", i === at && "bg-surface-2")} onMouseEnter={() => setAt(i)} onClick={() => pick(h)}><span className="[overflow-wrap:anywhere]">{h.label}</span>{h.id === value && <Tick className="size-4" />}</li>)}</ul>
      {!hits.length && <p className="px-2.5 py-3 text-sm text-muted">{r.isFetching ? "Searching…" : r.error ? "The list could not be loaded" : q ? "Nothing matches" : "There is nothing to choose yet"}</p>}
    </Popover.Content></Popover.Portal></Popover.Root>;
}

/** A date in the calendar the person works with. The other calendar is always shown below it. */
type DateProps = { value: string; onChange: (v: string) => void; disabled?: boolean; min?: string; max?: string; "aria-label"?: string };
export const DateInput = (p: DateProps) => <DateBox {...p} view={useMe().view} />;
export function DateBox({ value, onChange, disabled, min, max, view, ...rest }: DateProps & { view: View }) {
  const bs = view.calendar === "bs"; const [text, setText] = useState(bs && value ? (toBs(value) ?? "") : "");
  useEffect(() => { if (bs) setText((t) => (toAd(t) === value && t ? t : value ? (toBs(value) ?? "") : t && !toAd(t) ? t : "")); }, [value, bs]);
  const note = value ? otherCalendar(value, view) : "";
  return <div>{bs ? <Input {...rest} inputMode="numeric" placeholder="2083-01-15" value={text} disabled={disabled} onChange={(e) => { const t = e.target.value; setText(t); const ad = toAd(t); if (ad) onChange(ad); else if (!t) onChange(""); }} onBlur={() => { if (text && !toAd(text)) onChange(text); }} /> : <Input {...rest} type="date" value={value} min={min} max={max} disabled={disabled} onChange={(e) => onChange(e.target.value)} />}{note && note !== " BS" && <p className="mt-1 text-xs text-muted">{note}</p>}</div>;
}
export const MoneyInput = ({ value, onChange, currency, ...p }: { value: string; onChange: (v: string) => void; currency?: string; disabled?: boolean; placeholder?: string; "aria-label"?: string }) => <div className="relative">{currency && <span className="pointer-events-none absolute start-3 top-1/2 -translate-y-1/2 text-sm text-muted">{currency}</span>}<Input {...p} inputMode="decimal" className={cn("num text-end", currency && "ps-14")} value={value} onChange={(e) => onChange(e.target.value.replace(/[^\d.]/g, ""))} /></div>;

function TagInput({ value, onChange }: { value: string[]; onChange: (v: string[]) => void }) { const [t, setT] = useState(""); const add = () => { const x = t.trim().replace(/,$/, ""); if (x && !value.includes(x)) onChange([...value, x]); setT(""); }; return <div className="control flex flex-wrap items-center gap-1.5">{value.map((x) => <span key={x} className="inline-flex items-center gap-1 rounded-sm bg-surface-2 ps-2 text-sm">{x}<button type="button" aria-label={`Remove ${x}`} className="grid size-6 place-items-center" onClick={() => onChange(value.filter((y) => y !== x))}><X className="size-3.5" /></button></span>)}<input {...useField()} className="min-w-28 flex-1 bg-transparent outline-none" placeholder={value.length ? "" : "Type and press Enter"} value={t} onChange={(e) => setT(e.target.value)} onBlur={add} onKeyDown={(e) => { if (e.key === "Enter" || e.key === ",") { e.preventDefault(); add(); } if (e.key === "Backspace" && !t) onChange(value.slice(0, -1)); }} /></div>; }
const CRITERIA = ["communication", "experience", "skill", "attitude", "language"];
function Scores({ value, onChange }: { value: Rec; onChange: (v: Rec) => void }) { return <div className="grid gap-2">{CRITERIA.map((c) => <div key={c} className="grid grid-cols-[8rem_1fr] items-center gap-2"><span className="text-sm">{words(c)}</span><Select aria-label={words(c)} value={str(value[c])} onChange={(e) => { const n = { ...value }; if (e.target.value) n[c] = Number(e.target.value); else delete n[c]; onChange(n); }} empty="Not scored" options={[1, 2, 3, 4, 5].map((n) => ({ value: String(n), label: `${n} of 5` }))} /></div>)}</div>; }

/** The right control for a field, chosen from its definition on the server. */
export function FieldInput({ def, value, onChange, all, label, disabled }: { def: FieldDef; value: unknown; onChange: (v: unknown) => void; all: Rec; label?: string | null; disabled?: boolean }) {
  const meta = useMeta().data, off = disabled ? { disabled: true } : {};
  switch (def.kind) {
    case "long_text": return <Textarea value={str(value)} onChange={(e) => onChange(e.target.value)} {...off} />;
    case "bool": return <Switch label={def.help ?? def.label} checked={value === true || value === "true"} onChange={onChange} {...off} />;
    case "enum": return <Select value={str(value)} onChange={(e) => onChange(e.target.value)} empty="Choose…" options={def.options} {...off} />;
    case "country": return <Select value={str(value)} onChange={(e) => onChange(e.target.value)} empty="Choose…" options={meta?.countries ?? []} {...off} />;
    case "currency": return <Select value={str(value)} onChange={(e) => onChange(e.target.value)} empty="Choose…" options={(meta?.currencies ?? []).map((c) => ({ value: c, label: c }))} {...off} />;
    case "ref": { const to = def.reference ?? str(all.subject_type); return to ? <RecordPicker key={to} from={to} value={str(value) || null} {...(label ? { label } : {})} onChange={(v) => onChange(v)} {...off} /> : <Input disabled value="" placeholder="Choose the type first" />; }
    case "date": return <DateInput value={str(value)} onChange={onChange} {...off} />;
    case "date_time": return <Input type="datetime-local" value={value ? (str(value).includes("Z") || str(value).includes("+") ? toLocalInput(str(value)) : str(value)) : ""} onChange={(e) => onChange(fromLocalInput(e.target.value))} {...off} />;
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
export const refPath = (to: string, id: string) => (to === "applications" ? `/app/pipeline/${id}` : to === "passports" ? `/app/passports/${id}` : to === "users" ? `/app/users/${id}` : `/app/r/${to}/${id}`);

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
export function StatusBadge({ def, value }: { def?: ResourceDef | undefined; value: unknown }) { const s = def?.states.find((x) => x.key === value); return <Badge tone={(s?.tone as Tone | undefined) ?? toneOf(str(value))}>{s?.label ?? words(value)}</Badge>; }
const GOOD = ["verified", "posted", "approved", "active", "done", "clean", "returned", "in_office", "open", "finished", "switched", "ok"], BAD = ["rejected", "dead", "infected", "lost", "failed", "disabled", "blocked", "damaged", "denied", "stuck"], WAIT = ["pending", "awaiting_approval", "submitted", "dispatched", "sent", "running", "queued", "checked_out", "invited", "verifying", "unverified", "draft_change", "suspended"];
export const toneOf = (s: string): Tone => (GOOD.includes(s) ? "ok" : BAD.includes(s) ? "danger" : WAIT.includes(s) ? "warn" : "muted");
export const AddButton = ({ children, onClick }: { children: ReactNode; onClick: () => void }) => <Button look="primary" onClick={onClick}>{children}</Button>;
