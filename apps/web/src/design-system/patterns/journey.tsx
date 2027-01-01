"use client";
import Link from "next/link";
import { LEGS, type Leg } from "../tokens";
import { cn } from "../utils/cn";

export const LEG_NAME: Record<Leg, string> = { register: "Registration", select: "Selection", medical: "Medical and training", visa: "Visa and contract", travel: "Departure" };
export const LEG_BG: Record<Leg, string> = { register: "bg-leg-register", select: "bg-leg-select", medical: "bg-leg-medical", visa: "bg-leg-visa", travel: "bg-leg-travel" };
export const LEG_TEXT: Record<Leg, string> = { register: "text-leg-register", select: "text-leg-select", medical: "text-leg-medical", visa: "text-leg-visa", travel: "text-leg-travel" };
const LEG_BORDER: Record<Leg, string> = { register: "border-leg-register", select: "border-leg-select", medical: "border-leg-medical", visa: "border-leg-visa", travel: "border-leg-travel" };
export const asLeg = (x: unknown): Leg => (LEGS as readonly unknown[]).includes(x) ? (x as Leg) : "register";

/** One person's way in the width of a table cell: five legs, filled as far as they have come. */
export function MiniJourney({ leg, step, steps, label, late, stopped }: { leg: Leg; step: number; steps: number; label: string; late?: boolean; stopped?: boolean }) {
  const at = LEGS.indexOf(leg);
  return <span className="inline-grid w-40 gap-1" title={stopped ? label : `${label}, step ${step} of ${steps}`}><span className={cn("truncate text-sm leading-4", stopped ? "text-muted" : late && "font-medium text-danger")}>{label}{late && " (late)"}</span><span aria-hidden className="grid grid-cols-5 gap-[2px]">{LEGS.map((l, i) => <span key={l} className={cn("h-[3px]", stopped ? "bg-line" : i <= at ? LEG_BG[l] : "bg-line")} />)}</span></span>;
}
export type Stop = { key: string; name: string; leg: unknown; n: number; late: number; days: number | null };
/** The whole office as one route: every step is a stop, and the number is how many people stand there now. */
export function Route({ stops, href }: { stops: Stop[]; href: (s: Stop) => string }) {
  const max = Math.max(1, ...stops.map((s) => s.n));
  return <ol className="grid max-lg:gap-0 lg:flex" aria-label="People at each step">{stops.map((s, i) => { const leg = asLeg(s.leg), first = i === 0 || stops[i - 1]?.leg !== s.leg, next = stops[i + 1], size = s.n ? 14 + Math.round((s.n / max) * 16) : 10;
    return <li key={s.key} className="min-w-0 flex-1"><Link href={href(s)} aria-label={`${s.name}: ${s.n} ${s.n === 1 ? "person" : "people"}${s.late ? `, ${s.late} late` : ""}`} className="group grid h-full grid-cols-[3.25rem_2rem_1fr] items-center rounded-md py-1 hover:bg-surface-2 max-lg:min-h-11 lg:grid-cols-1 lg:content-start lg:justify-items-start lg:py-2">
      <span className={cn("hidden h-5 truncate text-xs font-medium whitespace-nowrap lg:block", LEG_TEXT[leg])}>{first && LEG_NAME[leg]}</span>
      <span className={cn("font-mono text-2xl leading-8 tracking-tight max-lg:text-end max-lg:text-lg", s.n ? "font-medium" : "text-muted")}>{s.n}</span>
      <span aria-hidden className="relative flex items-center max-lg:h-full max-lg:justify-center lg:h-9 lg:w-full"><span className={cn("absolute", LEG_BG[leg], "max-lg:inset-y-[-4px] max-lg:w-[3px] lg:h-[3px] lg:inset-x-0", i === 0 && "max-lg:top-1/2", !next && "max-lg:bottom-1/2 lg:right-auto lg:w-4")} /><span className={cn("relative z-10 rounded-full border-[3px] bg-surface transition-transform group-hover:scale-110", LEG_BORDER[leg], s.n > 0 && cn(LEG_BG[leg], "border-surface outline-2 outline-offset-0"), )} style={{ width: size, height: size, outlineColor: s.n ? `var(--leg-${leg})` : undefined }} /></span>
      <span className="min-w-0 pe-2"><span className="block text-sm leading-4 [overflow-wrap:anywhere]">{s.name}</span><span className={cn("block text-xs", s.late ? "font-medium text-danger" : "text-muted")}>{s.late ? `${s.late} late` : s.n && s.days !== null ? (s.days ? `${s.days} d on average` : "since today") : "\u00a0"}</span></span></Link></li>; })}</ol>;
}
/** One placement in full: where it has been, where it is, what is left. It always fits; only the present step is written out. */
export function Track({ stops, at, passed }: { stops: { key: string; name: string; leg?: unknown }[]; at: string; passed: Set<unknown> }) {
  const here = stops.findIndex((s) => s.key === at), legs = LEGS.map((l) => ({ l, n: stops.filter((s) => asLeg(s.leg) === l).length, i: stops.findIndex((s) => asLeg(s.leg) === l) })).filter((x) => x.n), now = stops[here];
  return <div><div aria-hidden className="grid max-sm:hidden" style={{ gridTemplateColumns: `repeat(${stops.length}, minmax(0, 1fr))` }}>{legs.map((x) => <span key={x.l} className={cn("truncate pe-2 text-xs font-medium whitespace-nowrap", x.i <= here ? LEG_TEXT[x.l] : "text-muted")} style={{ gridColumn: `span ${x.n}` }}>{LEG_NAME[x.l]}</span>)}</div>
    <ol aria-label="Steps of this placement" className="grid" style={{ gridTemplateColumns: `repeat(${stops.length}, minmax(0, 1fr))` }}>{stops.map((s, i) => { const leg = asLeg(s.leg), cur = i === here, done = i < here && passed.has(s.key); return <li key={s.key} aria-current={cur ? "step" : undefined} title={s.name} className="relative flex h-8 items-center"><span aria-hidden className={cn("absolute h-[3px]", i === stops.length - 1 ? "w-0" : "inset-x-0", i < here ? LEG_BG[leg] : "bg-line")} /><span aria-hidden className={cn("relative rounded-full", cur ? cn("size-5 border-[3px] border-surface outline-2", LEG_BG[leg]) : done ? cn("size-2.5", LEG_BG[leg]) : "size-2.5 border-2 border-line-strong bg-surface")} style={cur ? { outlineColor: `var(--leg-${leg})` } : {}} /><span className="sr-only">{s.name}{cur ? " (now)" : done ? " (done)" : i < here ? " (skipped)" : " (to come)"}</span></li>; })}</ol>
    {now && <div aria-hidden className="grid" style={{ gridTemplateColumns: `repeat(${stops.length}, minmax(0, 1fr))` }}><span className={cn("font-semibold whitespace-nowrap", here > stops.length * 0.7 ? "justify-self-end text-end" : "")} style={here > stops.length * 0.7 ? { gridColumn: `1 / ${here + 2}` } : { gridColumn: `${here + 1} / -1` }}>{now.name}</span></div>}</div>;
}
/** The usual way of a record through its states, with the present one written out. */
export function StatePath({ steps, at, off }: { steps: { key: string; label: string }[]; at: string; off?: string | undefined }) {
  const here = steps.findIndex((s) => s.key === at);
  return <ol aria-label="States of this record" className="mb-5 flex gap-[3px]">{steps.map((s, i) => <li key={s.key} aria-current={i === here ? "step" : undefined} className="min-w-0 flex-1"><span aria-hidden className={cn("block h-[5px]", i <= here ? (i === here ? "bg-stamp" : "bg-ink") : "bg-line")} /><span className={cn("mt-1 block truncate pe-1 text-xs", i === here ? "font-semibold" : "text-muted max-md:sr-only")}>{s.label}{i < here && <span className="sr-only"> (done)</span>}</span></li>)}{here < 0 && off && <li className="flex-1"><span aria-hidden className="block h-[5px] bg-danger" /><span className="mt-1 block text-xs font-semibold text-danger">{off}</span></li>}</ol>;
}
