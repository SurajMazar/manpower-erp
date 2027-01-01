"use client";
import { Checkbox, Pagination, Table as AntTable, type TableColumnType } from "antd";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useMemo, useRef, type KeyboardEvent, type MouseEvent, type PointerEvent, type ReactNode, type ThHTMLAttributes } from "react";
import { usePhone, useMedia } from "../hooks/use-media";
import { cn } from "../utils/cn";

export type Column<R> = { key: string; label: string; cell: (r: R) => ReactNode; align?: "end"; sort?: boolean; hideBelow?: "lg" | "xl"; width?: number; total?: ReactNode };
export type TableProps<R> = {
  columns: Column<R>[]; rows: R[]; rowKey: (r: R) => string; caption: string; href?: (r: R) => string | undefined; sort?: string; onSort?: (s: string) => void;
  selected?: Set<string>; onSelect?: (s: Set<string>) => void; actions?: (r: R) => ReactNode; onResize?: (key: string, width: number) => void; busy?: boolean; wide?: boolean; group?: (r: R) => { key: string; label: ReactNode }; sticky?: boolean;
};
const OWN = "a, button, input, label, select, textarea, [role=button], [role=menuitem], [role=checkbox]";

type HeadProps = ThHTMLAttributes<HTMLTableCellElement> & { onWidth?: ((w: number) => void) | undefined; columnName?: string };
/** The edge of a heading can be dragged, or moved with the arrow keys. */
function Head({ onWidth, columnName, children, ...p }: HeadProps) {
  const th = useRef<HTMLTableCellElement>(null), from = useRef<[number, number] | null>(null);
  const width = () => th.current?.offsetWidth ?? 120, set = (w: number) => onWidth?.(Math.round(Math.min(640, Math.max(72, w))));
  const move = (e: PointerEvent) => { if (from.current) set(from.current[1] + e.clientX - from.current[0]); };
  return <th ref={th} {...p}>{children}{onWidth && <span role="separator" aria-orientation="vertical" aria-label={`Width of ${columnName ?? "column"}`} aria-valuemin={72} aria-valuemax={640} aria-valuenow={(p.style?.width ? Number.parseInt(String(p.style.width), 10) : 0) || 160} tabIndex={0} className="absolute inset-y-1 end-0 z-10 w-1.5 cursor-col-resize touch-none rounded-sm hover:bg-line-strong focus-visible:bg-primary" onClick={(e) => e.stopPropagation()} onPointerDown={(e) => { e.stopPropagation(); e.currentTarget.setPointerCapture(e.pointerId); from.current = [e.clientX, width()]; }} onPointerMove={move} onPointerUp={() => { from.current = null; }} onKeyDown={(e: KeyboardEvent) => { if (e.key === "ArrowLeft" || e.key === "ArrowRight") { e.preventDefault(); e.stopPropagation(); set(width() + (e.key === "ArrowRight" ? 16 : -16)); } }} />}</th>;
}
type Line<R> = { id: string; row: R | null; label?: ReactNode };

/** Records in rows. On a phone each record becomes a short labelled summary. */
export function Table<R>({ columns, rows, rowKey, caption, href, sort, onSort, selected, onSelect, actions, onResize, busy, wide, group, sticky }: TableProps<R>) {
  const router = useRouter(), phone = usePhone(), lg = useMedia("(min-width: 1024px)"), xl = useMedia("(min-width: 1280px)");
  const scroll = wide || !xl; // below laptop width a long row scrolls inside the table, never the page
  const shown = columns.filter((c) => wide || !c.hideBelow || (c.hideBelow === "lg" ? lg : xl));
  const lines = useMemo<Line<R>[]>(() => { if (!group) return rows.map((row) => ({ id: rowKey(row), row })); const out: Line<R>[] = []; let last = ""; for (const row of rows) { const g = group(row); if (g.key !== last) { last = g.key; out.push({ id: `g:${g.key}`, row: null, label: g.label }); } out.push({ id: rowKey(row), row }); } return out; }, [rows, rowKey, group]);
  const open = (r: R) => (e: MouseEvent<HTMLElement>) => { const to = href?.(r); if (!to || (e.target as HTMLElement).closest(OWN) || getSelection()?.toString()) return; if (e.metaKey || e.ctrlKey) window.open(to, "_blank", "noopener"); else router.push(to); };
  const toggle = (id: string) => { const n = new Set(selected); if (!n.delete(id)) n.add(id); onSelect?.(n); };
  if (phone) return <ul aria-label={caption} aria-busy={busy} className={cn("divide-y border-y", busy && "opacity-60")}>{lines.map(({ id, row, label }) => { if (!row) return <li key={id} className="bg-bg px-1 py-1.5 text-sm font-semibold">{label}</li>; const [head, ...rest] = columns.filter((c) => !c.hideBelow && c.label), extra = columns.filter((c) => !c.hideBelow && !c.label), to = href?.(row), facts = rest.map((c) => ({ c, v: c.cell(row) })).filter(({ v }) => v !== "–" && v !== "" && v !== null); return <li key={id} className={cn("flex gap-3 py-3", selected?.has(id) && "bg-primary-soft", to && "cursor-pointer")} onClick={open(row)}>{onSelect && <Checkbox className="self-start pt-1" aria-label="Select this row" checked={selected?.has(id) ?? false} onChange={() => toggle(id)} />}<div className="min-w-0 flex-1"><div className="flex items-start justify-between gap-2"><div className="text-lg font-semibold [overflow-wrap:anywhere]">{head && (to ? <Link href={to} className="block min-h-6 text-ink">{head.cell(row)}</Link> : head.cell(row))}</div>{(extra.length > 0 || actions) && <div className="-my-1 flex shrink-0 items-center">{extra.map((c) => <span key={c.key}>{c.cell(row)}</span>)}{actions?.(row)}</div>}</div><dl className="mt-1 grid gap-0.5">{facts.map(({ c, v }) => <div key={c.key} className="grid grid-cols-[minmax(6rem,36%)_1fr] gap-2"><dt className="text-sm text-muted">{c.label}</dt><dd className="min-w-0 [overflow-wrap:anywhere]">{v}</dd></div>)}</dl></div></li>; })}</ul>;
  const on = sort?.replace("-", ""), down = sort?.startsWith("-"), span = shown.length + (actions ? 1 : 0);
  const cols: TableColumnType<Line<R>>[] = shown.map((c, i) => ({
    key: c.key, dataIndex: c.key, title: c.label, ...(c.align ? { align: "right" as const } : {}), ...(c.width ? { width: c.width } : {}), ...(c.sort && onSort ? { sorter: true, sortOrder: on === c.key ? (down ? "descend" as const : "ascend" as const) : null, showSorterTooltip: false } : {}),
    onHeaderCell: () => ({ onWidth: onResize ? (w: number) => onResize(c.key, w) : undefined, columnName: c.label }) as HeadProps,
    onCell: (l) => (l.row ? { className: cn(i ? "[overflow-wrap:break-word]" : "min-w-36 [overflow-wrap:anywhere]", c.align && "num whitespace-nowrap") } : { colSpan: i ? 0 : span, className: "!bg-bg !py-1.5 text-sm font-semibold" }),
    render: (_: unknown, l: Line<R>) => { if (!l.row) return i ? null : l.label; const to = i === 0 ? href?.(l.row) : undefined; const v = to ? <Link href={to} className="font-medium text-ink hover:text-primary-text hover:underline">{c.cell(l.row)}</Link> : c.cell(l.row); return i || !scroll ? v : <div className="max-w-72">{v}</div>; } /* one very long name must not push the other columns out of sight */,
  }));
  if (actions) cols.push({ key: "actions", title: <span className="sr-only">Actions</span>, width: 56, align: "right", onCell: (l) => (l.row ? {} : { colSpan: 0 }), render: (_: unknown, l: Line<R>) => l.row && actions(l.row) });
  return <AntTable<Line<R>> className={cn("erp-table", sticky && !scroll && "erp-sticky", busy && "opacity-60 transition-opacity")} aria-busy={busy} caption={<span className="sr-only">{caption}</span>} columns={cols} dataSource={lines} rowKey="id" pagination={false} size="medium" components={{ header: { cell: Head } }} {...(scroll ? { scroll: { x: "max-content" } } : {})}
    onRow={(l) => (l.row ? { onClick: open(l.row), className: href?.(l.row) ? "cursor-pointer" : "" } : {})} onChange={(_, __, s) => { if (Array.isArray(s) || !onSort) return; const key = String(s.columnKey ?? on ?? ""); onSort(s.order === "descend" ? `-${key}` : s.order === "ascend" ? key : ""); }}
    {...(onSelect ? { rowSelection: { selectedRowKeys: [...(selected ?? [])], onChange: (keys: React.Key[]) => onSelect(new Set(keys.map(String).filter((k) => !k.startsWith("g:")))), columnWidth: 40, getCheckboxProps: (l: Line<R>) => ({ "aria-label": "Select this row", disabled: !l.row }) as object, renderCell: (_: unknown, l: Line<R>, __: number, node: ReactNode) => (l.row ? node : null) } } : {})}
    {...(columns.some((c) => c.total !== undefined) ? { summary: () => <AntTable.Summary.Row className="grand-total">{onSelect && <AntTable.Summary.Cell index={0} />}{shown.map((c, i) => <AntTable.Summary.Cell key={c.key} index={i + 1} align={c.align ? "right" : "left"}><span className="num">{c.total}</span></AntTable.Summary.Cell>)}</AntTable.Summary.Row> } : {})} />;
}
export function Pager({ page, size, total, onPage, onSize }: { page: number; size: number; total: number; onPage: (p: number) => void; onSize?: (n: number) => void }) {
  const phone = usePhone(); if (!total) return null;
  return <nav aria-label="Pages" className="flex flex-wrap items-center justify-between gap-2 pt-3"><p className="num text-sm text-muted">{total <= size && page === 1 ? `${total} ${total === 1 ? "record" : "records"}` : `${Math.min(total, (page - 1) * size + 1)}–${Math.min(total, page * size)} of ${total}`}</p>{(total > size || page > 1 || (onSize && total > 25)) && <Pagination size="small" simple={phone} current={page} pageSize={size} total={total} onChange={(p, s) => { if (s !== size && onSize) onSize(s); else onPage(p); }} showSizeChanger={!!onSize && !phone} pageSizeOptions={[25, 50, 100]} />}</nav>;
}
