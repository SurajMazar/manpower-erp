"use client";
import { useQueryClient } from "@tanstack/react-query";
import { Badge as Count } from "antd";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import { Button, Empty, IconButton, LinkButton, Loaded, Sheet, cn } from "@/design-system";
import { Bell, CircleAlert, FileText } from "@/design-system/icons";
import { ABOUT } from "@/features/messages/notices";
import { api } from "@/lib/api";
import { ago, words } from "@/lib/format";
import { useApi } from "@/lib/session";
import { desktopApp } from "@/lib/sound";

type Note = { id: string; title: string; body: string | null; category: string; link: string | null; priority: string; created_at: string; read_at: string | null };
export function Notes() {
  const [open, setOpen] = useState(false), q = useApi<{ items: Note[]; unread: number }>("/notifications", { every: 60_000 }), qc = useQueryClient(), router = useRouter(), n = q.data?.unread ?? 0;
  useEffect(() => { void desktopApp()?.core.invoke("unread", { count: n }).catch(() => null); }, [n]);
  const seen = async (ids: string[]) => { await api("POST", "/notifications/read", { ids }).catch(() => null); void qc.invalidateQueries({ queryKey: ["/notifications"] }); };
  const go = (x: Note) => { if (!x.read_at) void seen([x.id]); setOpen(false); if (x.link) router.push(x.link); };
  const fresh = (q.data?.items ?? []).filter((x) => !x.read_at).map((x) => x.id);
  return <><Count count={n} size="small" overflowCount={99} offset={[-6, 6]} color="var(--stamp)"><IconButton label={n ? `Notifications, ${n} unread` : "Notifications"} onClick={() => setOpen(true)}><Bell /></IconButton></Count>
    <Sheet open={open} onClose={() => setOpen(false)} title="Notifications" extra={fresh.length > 0 ? <Button small look="quiet" onClick={() => void seen(fresh)}>Mark all as read</Button> : undefined}><Loaded q={q}>{(d) => <>{d.items.length ? <ol className="-mx-5 -mt-5 divide-y">{d.items.slice(0, 20).map((x) => <li key={x.id}><button type="button" onClick={() => go(x)} className="flex w-full gap-3 px-5 py-3 text-start hover:bg-surface-2"><Kind n={x} /><span className="min-w-0 flex-1"><span className={cn("block [overflow-wrap:anywhere]", !x.read_at && "font-semibold")}>{x.title}{!x.read_at && <span className="sr-only"> (unread)</span>}</span><span className="text-sm text-muted">{ABOUT[x.category]?.[0] ?? words(x.category)} · {ago(x.created_at)}</span></span></button></li>)}</ol> : <Empty title="Nothing new">You will see approvals, expiring papers and new tasks here.</Empty>}<div className="pt-4"><LinkButton href="/app/notifications" onClickCapture={() => setOpen(false)}>Open all notifications</LinkButton></div></>}</Loaded></Sheet></>;
}
function Kind({ n }: { n: Note }) { const I = ABOUT[n.category]?.[1] ?? FileText; return <span className="relative mt-0.5 shrink-0">{n.priority === "high" ? <CircleAlert className="text-danger" aria-label="Urgent" /> : <I className="text-muted" />}{!n.read_at && <span aria-hidden className="absolute -top-0.5 -right-1 size-1.5 rounded-full bg-stamp" />}</span>; }
