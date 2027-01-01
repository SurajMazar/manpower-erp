"use client";
import Link from "next/link";
import type { ReactNode } from "react";
import { Badge, cn } from "@/design-system";
import { LEG_BG, asLeg } from "@/design-system/patterns/legs";
import { LEGS, type Leg } from "@/design-system/tokens";
import { str, type Rec } from "@/lib/api";
import { bsLong } from "@/lib/calendar";
import { country } from "@/lib/countries";
import { date, nepali, time, words } from "@/lib/format";
import { useMe } from "@/lib/session";
import { useT } from "./shell";

export function Title({ children, sub, action, back }: { children: ReactNode; sub?: ReactNode; action?: ReactNode; back?: [string, string] }) { return <div className="mb-7">{back && <Link href={back[0]} className="inline-flex min-h-11 items-center text-muted underline underline-offset-4">{back[1]}</Link>}<div className="flex flex-wrap items-end justify-between gap-x-4 gap-y-3"><div className="min-w-0"><h1 className="head [overflow-wrap:anywhere]">{children}</h1>{sub && <p className="text-muted">{sub}</p>}</div>{action}</div></div>; }
export const Part = ({ title, children, action }: { title: string; children: ReactNode; action?: ReactNode }) => <section className="mt-9"><div className="mb-1 flex items-center justify-between gap-3 border-b-2 border-ink pb-2"><h2 className="text-xl font-semibold">{title}</h2>{action}</div>{children}</section>;
export const going = (a: Rec) => ["start", "normal", "selected"].includes(str(a.stage_kind));
export function useLegs(): Record<Leg, string> { const t = useT(); return { register: t("Start", "दर्ता"), select: t("Selection", "छनोट"), medical: t("Medical", "स्वास्थ्य"), visa: t("Visa", "भिसा"), travel: t("Departure", "प्रस्थान") }; }
/** The five legs, filled as far as this person has come. The words below say the same. */
export function Legs({ a, big }: { a: Rec; big?: boolean }) {
  const names = useLegs(), t = useT(), at = str(a.stage_kind) === "deployed" ? LEGS.length : LEGS.indexOf(asLeg(a.leg)), live = going(a) || at === LEGS.length;
  return <ol aria-label={t("Your journey", "तपाईंको यात्रा")} className="grid grid-cols-5 gap-1">{LEGS.map((l, i) => <li key={l} aria-current={live && i === at ? "step" : undefined} className="min-w-0"><span aria-hidden className={cn("block", big ? "h-2" : "h-1.5", live && i <= at ? LEG_BG[l] : "bg-line", live && i <= at && "anim-draw")} />{big && <span className={cn("mt-1.5 block truncate text-sm", live && i === at ? "font-semibold" : "text-muted")}>{names[l]}</span>}<span className="sr-only">{!big && names[l]} {live && (i < at ? t("done", "सकियो") : i === at ? t("now", "अहिले") : "")}</span></li>)}</ol>;
}
/** One application, drawn as the ticket the person is travelling on. */
export function Ticket({ a }: { a: Rec }) {
  const t = useT(), { view } = useMe(), name = view.lang === "ne" && a.title_ne ? str(a.title_ne) : str(a.title), live = going(a);
  return <div className={cn("relative grid grid-cols-[4.5rem_minmax(0,1fr)] border hover:border-ink", !live && "bg-bg")}><span aria-hidden className={cn("grid place-content-center border-e-2 border-dashed font-mono text-2xl font-medium", live ? "bg-side text-side-ink" : "text-muted")}>{str(a.country)}</span><div className="min-w-0 p-4"><h3 className="text-xl leading-snug font-semibold"><Link href={`/portal/applications/${str(a.id)}`} className="[overflow-wrap:anywhere] after:absolute after:inset-0">{name}</Link></h3><p className="text-base text-muted">{country(str(a.country), view.lang)}, {t("applied", "आवेदन")} {date(a.created_at, view)}</p><p className={cn("mt-3 mb-1.5 font-semibold", a.stage_kind === "rejected" && "text-danger")}>{str(a.stage)}</p><Legs a={a} /></div></div>;
}
const day = (iso: unknown, view: Parameters<typeof date>[1]) => { const at = new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Kathmandu" }).format(new Date(str(iso))), parts = (view.calendar === "bs" ? bsLong(at, view.lang) : date(at, view)).split(" "); return { d: parts[0] ?? "", m: parts.slice(1).join(" ") }; };
/** A leaf torn off the calendar, for a date somebody has to keep. */
export function Leaf({ x }: { x: Rec }) {
  const { view } = useMe(), t = useT(), d = day(x.starts_at, view), past = new Date(str(x.starts_at)).getTime() < Date.now(), full = time(x.starts_at, view), hour = full.split(", ").at(-1) ?? "";
  return <div className={cn("grid grid-cols-[5.5rem_minmax(0,1fr)] gap-x-4", past && "text-muted")}><div className={cn("self-start border text-center", past ? "bg-bg" : "border-ink")}><span aria-hidden className={cn("block h-1.5", past ? "bg-line-strong" : "bg-stamp")} /><span className="num block pt-2 text-3xl leading-none font-medium">{nepali(d.d, view.lang)}</span><span className="block px-1 py-1.5 text-sm">{d.m}</span></div><div className="min-w-0"><p className="text-xl leading-snug font-semibold [overflow-wrap:anywhere]">{str(x.title)}</p><p><span className="num font-semibold">{nepali(hour, view.lang)}</span>{x.location ? `, ${str(x.location)}` : ""}</p>{view.calendar === "bs" && <p className="text-base text-muted">{date(x.starts_at, { ...view, calendar: "ad" })}</p>}{str(x.status) && !["scheduled", "confirmed", "booked"].includes(str(x.status)) && <Badge>{words(x.status)}</Badge>}{!past && /^https:\/\//.test(str(x.meeting_url)) && <a className="flex min-h-11 items-center font-semibold text-primary-text underline" href={str(x.meeting_url)} target="_blank" rel="noopener noreferrer">{t("Open the video call", "भिडियो कल खोल्नुहोस्")}</a>}</div></div>;
}
