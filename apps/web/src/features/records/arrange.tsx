"use client";
import { Popover, Segmented } from "antd";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button, Check, IconButton, toast, type Column } from "@/design-system";
import { ArrowDown, ArrowUp, Columns as ColumnsIcon } from "@/design-system/icons";
import { useLook } from "@/design-system/theme/provider";
import { asDensity, type Density } from "@/design-system/tokens";
import { api } from "@/lib/api";
import { useApi, useMe } from "@/lib/session";
import { useQueryClient } from "@tanstack/react-query";

export type Layout = { order: string[]; hidden: string[]; widths?: Record<string, number>; size?: number };
/** Columns in the person's own order, then the office's, then ours. Only names of columns are saved, never what is in them. */
export function useLayout<R>(table: string, columns: Column<R>[]) {
  const { me } = useMe(), qc = useQueryClient(), office = useApi<Record<string, Layout>>("/tables", { stale: 600_000 }).data?.[table], saved = (me.prefs.tables as Record<string, Layout> | undefined)?.[table];
  const [own, setOwn] = useState<Layout | null>(saved ?? null), timer = useRef<ReturnType<typeof setTimeout>>(undefined), prefs = useRef(me.prefs);
  useEffect(() => { prefs.current = me.prefs; }, [me.prefs]);
  const store = useCallback((l: Layout | null) => { setOwn(l); clearTimeout(timer.current); timer.current = setTimeout(() => { const tables = { ...(prefs.current.tables as object | undefined) } as Record<string, Layout>; if (l) tables[table] = l; else delete tables[table]; void api("PUT", "/account/preferences", { locale: me.locale, prefs: { ...prefs.current, tables } }).then(() => qc.invalidateQueries({ queryKey: ["/auth/me"] }), () => toast("The columns could not be saved", "danger")); }, 900); }, [table, me.locale, qc]);
  const base = useMemo<Layout>(() => own ?? office ?? { order: [], hidden: [] }, [own, office]);
  const ordered = useMemo(() => { const at = (k: string) => { const i = base.order.indexOf(k); return i < 0 ? 999 : i; }; const [lead, ...rest] = columns; return [...(lead ? [lead] : []), ...rest.map((c, i) => ({ c, i })).sort((x, y) => at(x.c.key) - at(y.c.key) || x.i - y.i).map((x) => x.c)]; }, [columns, base.order]);
  const shown = useMemo(() => ordered.filter((c, i) => !i || !base.hidden.includes(c.key)).map((c) => ({ ...c, ...(base.widths?.[c.key] ? { width: base.widths[c.key] } : {}), ...(own ? { hideBelow: undefined } : {}) }) as Column<R>), [ordered, base, own]);
  return { shown, ordered, layout: base, own: !!own, set: (n: Partial<Layout>) => store({ ...base, ...n }), reset: () => store(null), resize: (k: string, w: number) => store({ ...base, widths: { ...base.widths, [k]: w } }) };
}
const DENSE: { value: Density; label: string }[] = [{ value: "comfortable", label: "Roomy" }, { value: "standard", label: "Normal" }, { value: "compact", label: "Tight" }];
export function Arrange<R>({ table, t }: { table: string; t: ReturnType<typeof useLayout<R>> }) {
  const { can, me } = useMe(), { look, setLook, tokens } = useLook(), rest = t.ordered.slice(1), keys = rest.map((c) => c.key);
  const move = (i: number, by: number) => { const n = [...keys], [x] = n.splice(i, 1); if (x) n.splice(i + by, 0, x); t.set({ order: n }); };
  const office = async () => { await api("PUT", `/tables/${table}`, { order: keys, hidden: t.layout.hidden.filter((k) => /^[a-z0-9_]+$/.test(k)) }); toast("Everybody starts with these columns now"); };
  const body = <div className="w-72"><p className="mb-1 text-xs text-muted">Row height</p><Segmented<Density> block size="small" value={look.density ?? asDensity(tokens.density)} options={DENSE} onChange={(density) => { setLook({ density }); void api("PUT", "/account/preferences", { locale: me.locale, prefs: { ...me.prefs, density } }).catch(() => null); }} /><p className="mt-3 mb-1 text-xs text-muted">Columns. Drag the edge of a heading to change its width.</p><ul className="max-h-[46vh] overflow-y-auto">{rest.map((c, i) => <li key={c.key} className="flex min-h-8 items-center justify-between"><Check checked={!t.layout.hidden.includes(c.key)} onChange={(e) => t.set({ hidden: e.target.checked ? t.layout.hidden.filter((k) => k !== c.key) : [...t.layout.hidden, c.key] })}>{c.label}</Check><span className="flex"><IconButton small label={`Move ${c.label} earlier`} disabled={!i} onClick={() => move(i, -1)}><ArrowUp /></IconButton><IconButton small label={`Move ${c.label} later`} disabled={i === rest.length - 1} onClick={() => move(i, 1)}><ArrowDown /></IconButton></span></li>)}</ul><div className="mt-2 flex justify-between border-t pt-2"><Button small look="quiet" disabled={!t.own} onClick={t.reset}>Reset</Button>{can("settings.manage") && <Button small look="quiet" onClick={() => void office().catch(() => toast("This could not be saved", "danger"))}>Use for everybody</Button>}</div></div>;
  return <Popover trigger="click" placement="bottomRight" content={body} destroyOnHidden><Button icon={<ColumnsIcon />} aria-label="Columns and row height" /></Popover>;
}
