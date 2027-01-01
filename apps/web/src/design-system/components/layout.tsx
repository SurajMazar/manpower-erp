"use client";
import { Descriptions, Tabs as AntTabs } from "antd";
import Link from "next/link";
import { useEffect, useId, useRef, type ReactNode } from "react";
import { ChevronLeft } from "../icons";
import { usePhone } from "../hooks/use-media";
import { cn } from "../utils/cn";

export function PageHeader({ title, sub, actions, back }: { title: ReactNode; sub?: ReactNode; actions?: ReactNode; back?: { href: string; label: string } }) {
  return <header className="mb-5">{back && <Link href={back.href} className="no-print mb-1 inline-flex min-h-6 items-center gap-1 text-sm text-muted hover:text-ink"><ChevronLeft className="text-[10px]" />{back.label}</Link>}<div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3"><div className="min-w-0"><h1 className="text-xl leading-7 font-semibold [overflow-wrap:anywhere]">{title}</h1>{sub && <div className="mt-0.5 max-w-[75ch] text-muted">{sub}</div>}</div>{actions && <div className="no-print flex flex-wrap items-center gap-2">{actions}</div>}</div></header>;
}
/** A part of a page. It has no box: a heading and a rule are enough. `aside` is for facts next to the main work. */
export const Panel = ({ title, actions, children, className, aside }: { title?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string; flush?: boolean; aside?: boolean }) => <section className={cn("min-w-0", aside && "rounded-md bg-bg p-4", className)}>{(title || actions) && <div className={cn("flex flex-wrap items-center justify-between gap-2", aside ? "mb-3" : "mb-3 min-h-9 border-b pb-1.5")}><h2 className={aside ? "text-sm font-semibold" : "text-lg font-semibold"}>{title}</h2>{actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}</div>}{children}</section>;
/** Main work on the left, facts on the right. */
export const Split = ({ children, aside, width = "20rem" }: { children: ReactNode; aside: ReactNode; width?: string }) => <div className="grid grid-cols-1 items-start gap-x-8 gap-y-6 xl:grid-cols-[minmax(0,1fr)_var(--aside)]" style={{ "--aside": width } as React.CSSProperties}><div className="grid min-w-0 grid-cols-1 gap-7">{children}</div><aside className="grid min-w-0 gap-3 md:grid-cols-2 xl:grid-cols-1">{aside}</aside></div>;
const blank = (v: ReactNode) => v === null || v === undefined || v === "";
export const KeyValue = ({ items, wide, one }: { items: [ReactNode, ReactNode][]; wide?: boolean; one?: boolean }) => <Descriptions className={one ? "" : "facts"} size="small" layout={one ? "horizontal" : "vertical"} colon={false} column={one ? 1 : wide ? { xs: 1, sm: 2, xl: 3 } : { xs: 1, sm: 2 }} styles={one ? { label: { width: "42%" } } : { label: { fontSize: 12, paddingBottom: 0 } }} items={items.map(([k, v], i) => ({ key: i, label: k, children: <span className="whitespace-pre-line [overflow-wrap:anywhere]">{blank(v) ? <span className="text-muted">–</span> : v}</span> }))} />;
type Tab = { key: string; label: ReactNode; content: ReactNode };
export function Tabs({ tabs, value, onChange }: { tabs: Tab[]; value: string; onChange: (k: string) => void }) { return usePhone() ? <PhoneTabs tabs={tabs} value={value} onChange={onChange} /> : <AntTabs activeKey={value} onChange={onChange} destroyOnHidden items={tabs.map((t) => ({ key: t.key, label: t.label, children: t.content }))} />; }
/** On a phone the row simply scrolls, and the open tab is brought into view. */
function PhoneTabs({ tabs, value, onChange }: { tabs: Tab[]; value: string; onChange: (k: string) => void }) {
  const row = useRef<HTMLDivElement>(null), id = useId(); useEffect(() => { const on = row.current?.querySelector<HTMLElement>("[aria-selected=true]"), box = row.current; if (on && box) box.scrollTo({ left: on.offsetLeft - box.clientWidth / 2 + on.clientWidth / 2 }); }, [value]);
  const step = (by: number) => { const i = tabs.findIndex((t) => t.key === value), n = tabs[(i + by + tabs.length) % tabs.length]; if (n) { onChange(n.key); requestAnimationFrame(() => row.current?.querySelector<HTMLElement>("[aria-selected=true]")?.focus()); } };
  return <><div ref={row} role="tablist" className="relative -mx-4 mb-4 flex gap-5 overflow-x-auto border-b px-4">{tabs.map((t) => <button key={t.key} type="button" role="tab" id={`${id}-${t.key}`} aria-selected={t.key === value} aria-controls={`${id}-panel`} tabIndex={t.key === value ? 0 : -1} onClick={() => onChange(t.key)} onKeyDown={(e) => { if (e.key === "ArrowRight") step(1); if (e.key === "ArrowLeft") step(-1); }} className={cn("min-h-11 shrink-0 border-b-2 whitespace-nowrap", t.key === value ? "border-stamp font-medium" : "border-transparent text-muted")}>{t.label}</button>)}</div><div role="tabpanel" id={`${id}-panel`} aria-labelledby={`${id}-${value}`}>{tabs.find((t) => t.key === value)?.content}</div></>;
}
