"use client";
import { str, type Rec } from "@/lib/api";
import { time, words } from "@/lib/format";
import { useApi, useMe } from "@/lib/session";
import { Timeline as AntTimeline } from "antd";
import { Empty, Loaded, Panel, type Tone } from "@/design-system";
import { asLeg } from "@/design-system/patterns/journey";

const flat = (d: unknown): string => { if (!d || typeof d !== "object") return ""; return Object.entries(d as Rec).filter(([, v]) => v !== null && typeof v !== "object").map(([k, v]) => `${words(k)}: ${words(v)}`).concat(Object.entries(d as Rec).filter(([, v]) => v !== null && typeof v === "object" && !Array.isArray(v)).map(([k, v]) => `${words(k)}: ${Object.keys(v as Rec).map(words).join(", ") || "none"}`)).join(" · "); };
const LINE: Record<string, string> = { ok: "green", warn: "orange", danger: "red", info: "blue", muted: "gray" };
type Item = { id: string; at: unknown; title: React.ReactNode; text?: React.ReactNode; leg?: unknown; tone?: Tone };
/** What happened, newest first. Nothing here can be edited: a correction is always a new entry. */
export function Timeline({ items }: { items: Item[] }) { const { view } = useMe(); return <AntTimeline items={items.map((i) => ({ key: i.id, color: i.leg ? `var(--leg-${asLeg(i.leg)})` : i.tone ? (LINE[i.tone] ?? "gray") : "gray", content: <div className="max-w-[75ch] pb-1"><p className="flex flex-wrap items-baseline justify-between gap-x-4"><span className="font-medium [overflow-wrap:anywhere]">{i.title}</span><span className="text-sm text-muted">{time(i.at, view)}</span></p>{i.text && <div className="text-sm text-muted [overflow-wrap:anywhere]">{i.text}</div>}</div> }))} />; }
export function History({ path }: { path: string }) { const q = useApi<{ items: Rec[] }>(path); return <Panel title="History"><Loaded q={q}>{(d) => d.items.length ? <Timeline items={d.items.map((x) => ({ id: str(x.id), at: x.at, title: <>{words(str(x.action).split(".").slice(1).join(" ") || x.action)} <span className="font-normal text-muted">by {str(x.actor_name) || "the system"}</span></>, text: flat(x.details) }))} /> : <Empty title="Nothing has happened yet" />}</Loaded></Panel>; }
