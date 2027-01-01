"use client";
import Link from "next/link";
import { Title } from "./parts";
import { useT } from "./shell";
import { api, str, type Rec } from "@/lib/api";
import { time } from "@/lib/format";
import { Button, Empty, Loaded, cn } from "@/design-system";
import { useAct, useApi, useMe } from "@/lib/session";
export function News() { const q = useApi<{ items: Rec[]; unread: number }>("/notifications"), t = useT(), { view } = useMe(), { act, busy } = useAct(), d0 = q.data; return <><Title action={d0?.unread ? <Button busy={busy} onClick={() => void act(() => api("POST", "/notifications/read", { all: true }))}>{t("Mark all as read", "सबै पढियो")}</Button> : undefined}>{t("News for you", "तपाईंका लागि सूचना")}</Title><Loaded q={q}>{(d) => d.items.length ? <ul className="divide-y border-y">{d.items.map((n) => <li key={str(n.id)} className="relative grid grid-cols-[1rem_minmax(0,1fr)] gap-x-2 py-4 hover:bg-bg"><span aria-hidden className={cn("mt-2.5 size-2 rounded-full", !n.read_at && "bg-stamp")} /><div><p className={cn(!n.read_at && "font-semibold")}>{!n.read_at && <span className="sr-only">{t("Unread", "नपढिएको")}: </span>}{n.link ? <Link className="after:absolute after:inset-0" href={str(n.link)} onClick={() => { if (!n.read_at) void api("POST", "/notifications/read", { ids: [n.id] }); }}>{str(n.title)}</Link> : str(n.title)}</p>{n.body ? <p className="text-muted">{str(n.body)}</p> : null}<p className="text-base text-muted">{time(n.created_at, view)}</p></div></li>)}</ul> : <Empty title={t("No news yet", "अहिले सूचना छैन")}>{t("When something moves, it appears here.", "केही अगाडि बढेपछि यहाँ देखिन्छ।")}</Empty>}</Loaded></>; }
