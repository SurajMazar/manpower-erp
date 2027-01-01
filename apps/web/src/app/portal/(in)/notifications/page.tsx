"use client";
import Link from "next/link";
import { useT } from "@/components/portal";
import { api, str, type Rec } from "@/lib/api";
import { time } from "@/lib/format";
import { Button, Empty, Loaded, PageHeader, Panel, cn } from "@/components/ui";
import { useAct, useApi, useMe } from "@/lib/session";
export default function News() { const q = useApi<{ items: Rec[]; unread: number }>("/notifications"), t = useT(), { view } = useMe(), { act, busy } = useAct(); return <><PageHeader title={t("News", "सूचना")} actions={<Button busy={busy} disabled={!q.data?.unread} onClick={() => void act(() => api("POST", "/notifications/read", { all: true }))}>{t("Mark all as read", "सबै पढियो")}</Button>} /><Panel flush><Loaded q={q}>{(d) => d.items.length ? <ul className="divide-y">{d.items.map((n) => <li key={str(n.id)} className={cn("relative px-4 py-3 hover:bg-surface-2", !n.read_at && "bg-primary-soft")}><p className={cn(!n.read_at && "font-semibold")}>{n.link ? <Link className="after:absolute after:inset-0" href={str(n.link)} onClick={() => { if (!n.read_at) void api("POST", "/notifications/read", { ids: [n.id] }); }}>{str(n.title)}</Link> : str(n.title)}</p>{n.body ? <p className="text-muted">{str(n.body)}</p> : null}<p className="text-sm text-muted">{time(n.created_at, view)}</p></li>)}</ul> : <Empty title={t("No news yet", "अहिले सूचना छैन")} />}</Loaded></Panel></>; }
