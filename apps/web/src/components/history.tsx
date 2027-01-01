"use client";
import { str, type Rec } from "@/lib/api";
import { time, words } from "@/lib/format";
import { useApi, useMe } from "@/lib/session";
import { Empty, Loaded, Panel } from "@/design-system";

const flat = (d: unknown): string => { if (!d || typeof d !== "object") return ""; return Object.entries(d as Rec).filter(([, v]) => v !== null && typeof v !== "object").map(([k, v]) => `${words(k)}: ${words(v)}`).concat(Object.entries(d as Rec).filter(([, v]) => v !== null && typeof v === "object" && !Array.isArray(v)).map(([k, v]) => `${words(k)}: ${Object.keys(v as Rec).map(words).join(", ") || "none"}`)).join(" · "); };
export function Timeline({ items }: { items: { id: string; at: unknown; title: React.ReactNode; text?: React.ReactNode }[] }) { const { view } = useMe(); return <ol className="relative ms-1.5 border-s">{items.map((i) => <li key={i.id} className="relative pb-5 ps-5 last:pb-0"><span className="absolute -start-[5px] top-1.5 size-2.5 rounded-full bg-primary" aria-hidden /><p className="font-medium [overflow-wrap:anywhere]">{i.title}</p>{i.text && <div className="text-muted [overflow-wrap:anywhere]">{i.text}</div>}<p className="text-xs text-muted">{time(i.at, view)}</p></li>)}</ol>; }
export function History({ path }: { path: string }) { const q = useApi<{ items: Rec[] }>(path); return <Panel title="History"><Loaded q={q}>{(d) => d.items.length ? <Timeline items={d.items.map((x) => ({ id: str(x.id), at: x.at, title: <>{words(str(x.action).split(".").slice(1).join(" ") || x.action)} <span className="font-normal text-muted">by {str(x.actor_name) || "the system"}</span></>, text: flat(x.details) }))} /> : <Empty title="Nothing has happened yet" />}</Loaded></Panel>; }
