"use client";
import { DndContext, DragOverlay, KeyboardSensor, PointerSensor, TouchSensor, pointerWithin, useDraggable, useDroppable, useSensor, useSensors } from "@dnd-kit/core";
import { useState, type ReactNode } from "react";
import { cn } from "../utils/cn";

export type Lane<C> = { key: string; title: ReactNode; label: string; count: number; line?: string; cards: C[]; more?: ReactNode; /** An empty lane takes less room until something is carried. */ tight?: boolean };
type Props<C> = { lanes: Lane<C>[]; id: (c: C) => string; name: (c: C) => string; card: (c: C, lane: Lane<C>) => ReactNode; allowed?: (c: C, from: string) => string[]; onMove?: (c: C, from: string, to: string) => void; empty?: string };
/** Cards in lanes. While one is carried, lanes that may take it stay bright and the others fade, so nobody drops in vain. Every move is also in the card's menu. */
export function Board<C>({ lanes, id, name, card, allowed, onMove, empty = "Nobody here" }: Props<C>) {
  const [held, setHeld] = useState<{ card: C; from: string; to: string[] } | null>(null), sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }), useSensor(TouchSensor, { activationConstraint: { delay: 220, tolerance: 8 } }), useSensor(KeyboardSensor));
  const find = (k: string) => { for (const l of lanes) for (const c of l.cards) if (id(c) === k) return { card: c, from: l.key }; return null; };
  return <DndContext sensors={sensors} collisionDetection={pointerWithin} onDragStart={(e) => { const f = find(String(e.active.id)); if (f) setHeld({ ...f, to: allowed?.(f.card, f.from) ?? [] }); }} onDragCancel={() => setHeld(null)} onDragEnd={(e) => { const h = held, to = e.over ? String(e.over.id) : ""; setHeld(null); if (h && to && to !== h.from && h.to.includes(to)) onMove?.(h.card, h.from, to); }}
    accessibility={{ announcements: { onDragStart: ({ active }) => { const f = find(String(active.id)); return f ? `Picked up ${name(f.card)}` : undefined; }, onDragOver: ({ over }) => (over ? `Over ${lanes.find((l) => l.key === over.id)?.label ?? ""}` : undefined), onDragEnd: ({ over }) => (over ? `Dropped on ${lanes.find((l) => l.key === over.id)?.label ?? ""}` : "Put back"), onDragCancel: () => "Put back" } }}>
    <div tabIndex={0} role="region" aria-label="Board" className="-mx-4 overflow-x-auto px-4 pb-4 md:-mx-6 md:px-6 xl:-mx-8 xl:px-8"><ol className="flex min-w-max items-stretch">{lanes.map((l) => <LaneView key={l.key} lane={l} held={held} empty={empty}>{l.cards.map((c) => <CardView key={id(c)} id={id(c)} off={!onMove} held={held ? id(held.card) === id(c) : false}>{card(c, l)}</CardView>)}</LaneView>)}</ol></div>
    <DragOverlay dropAnimation={null}>{held ? <div className="rotate-[1.5deg] rounded-md border border-ink bg-surface p-2.5 shadow-float">{card(held.card, lanes[0] as Lane<C>)}</div> : null}</DragOverlay></DndContext>;
}
function LaneView<C>({ lane, held, children, empty }: { lane: Lane<C>; held: { from: string; to: string[] } | null; children: ReactNode; empty: string }) {
  const { setNodeRef, isOver } = useDroppable({ id: lane.key }), ok = !held || held.from === lane.key || held.to.includes(lane.key), target = held && held.from !== lane.key && ok;
  return <li ref={setNodeRef} className={cn("flex shrink-0 flex-col border-e px-2 transition-opacity first:ps-0 last:border-e-0", lane.tight && !held ? "w-[7.5rem]" : "w-[15rem]", !ok && "opacity-35", target && "bg-bg", target && isOver && "bg-primary-soft")}><div className="sticky top-0 pb-2"><div aria-hidden className={cn("mb-2 h-[3px]", lane.line ?? "bg-line-strong")} /><div className="flex items-baseline justify-between gap-2"><h2 className="font-semibold">{lane.title}</h2><span className={cn("num text-lg", !lane.count && "text-muted")}>{lane.count}</span></div></div><ul className="grid flex-1 content-start gap-1.5">{children}{!lane.cards.length && <li className="py-3 text-sm text-muted">{target ? "Drop here" : empty}</li>}{lane.more && <li>{lane.more}</li>}</ul></li>;
}
function CardView({ id, off, held, children }: { id: string; off: boolean; held: boolean; children: ReactNode }) {
  const { setNodeRef, listeners, isDragging } = useDraggable({ id, disabled: off });
  return <li ref={setNodeRef} {...listeners} className={cn("rounded-md border bg-surface p-2.5 transition-colors hover:border-line-strong", !off && "cursor-grab", (held || isDragging) && "opacity-30")}>{children}</li>;
}
