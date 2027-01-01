"use client";
import { Modal } from "antd";
import { useRouter } from "next/navigation";
import { useDeferredValue, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { cn } from "@/design-system";
import { Clock, Plus, Search, type Icon, Building2, ClipboardList, FolderKanban, IdCard, UserRound, FileText, BookOpen } from "@/design-system/icons";
import { refPath } from "@/components/fields";
import { str, type Rec } from "@/lib/api";
import { useApi, useMe } from "@/lib/session";
import { useNav } from "./nav";
import { useRecent } from "./recent";

type Hit = { key: string; href: string; label: string; icon: Icon; side?: ReactNode };
/** Finds a record, a page or something to start. It offers only what this person may open, and passports show only their masked number. */
export function Palette({ close }: { close: () => void }) {
  const [q, setQ] = useState(""), [at, setAt] = useState(0), wait = useDeferredValue(q.trim()), router = useRouter(), nav = useNav(), { can } = useMe(), recent = useRecent((s) => s.items), box = useRef<HTMLDivElement>(null);
  const find = (r: string, need: string) => (wait.length > 1 && can(need) ? `/lookup/${r}?q=${encodeURIComponent(wait)}` : null), keep = { keep: true };
  const a = useApi<{ items: Rec[] }>(find("candidates", "candidate.view"), keep), b = useApi<{ items: Rec[] }>(find("applications", "application.view"), keep), c = useApi<{ items: Rec[] }>(find("passports", "passport.view"), keep), d = useApi<{ items: Rec[] }>(find("employers", "employer.view"), keep), e = useApi<{ items: Rec[] }>(find("demands", "demand.view"), keep);
  const vouchers = useApi<{ items: Rec[] }>(wait.length > 1 && can("accounting.view") ? `/accounting/vouchers?q=${encodeURIComponent(wait)}` : null, keep), docs = useApi<{ items: Rec[] }>(wait.length > 1 && can("document.view") ? `/documents?q=${encodeURIComponent(wait)}` : null, keep);
  const groups = useMemo(() => {
    const low = wait.toLowerCase(), has = (s: string) => s.toLowerCase().includes(low), out: { title: string; hits: Hit[] }[] = [];
    if (!wait) out.push({ title: "Opened recently", hits: recent.slice(0, 5).map((r) => ({ key: r.href, href: r.href, label: r.label, icon: Clock, side: r.kind })) });
    if (wait.length > 1) { for (const [t, kind, icon, r] of [["candidates", "Candidates", UserRound, a], ["applications", "Applications", FolderKanban, b], ["passports", "Passports", IdCard, c], ["employers", "Employers", Building2, d], ["demands", "Demands", ClipboardList, e]] as const) out.push({ title: kind, hits: (r.data?.items ?? []).slice(0, 5).map((x) => ({ key: str(x.id), href: refPath(t, str(x.id)), label: str(x.label), icon })) });
      out.push({ title: "Vouchers", hits: (vouchers.data?.items ?? []).slice(0, 4).map((x) => ({ key: str(x.id), href: `/app/accounting/vouchers/${str(x.id)}`, label: `${str(x.number) || "Draft"} · ${str(x.narration)}`, icon: BookOpen })) }, { title: "Documents", hits: (docs.data?.items ?? []).slice(0, 4).map((x) => ({ key: str(x.id), href: `/app/documents?q=${encodeURIComponent(wait)}`, label: str(x.title) || str(x.file_name) || str(x.number), icon: FileText })) }); }
    out.push({ title: "Start something", hits: nav.pages.filter((p) => p.create && has(`new ${p.create}`)).slice(0, wait ? 6 : 4).map((p) => ({ key: `new${p.href}`, href: `${p.href}?new=1`, label: `New ${p.create?.toLowerCase() ?? ""}`, icon: Plus })) });
    out.push({ title: "Go to", hits: nav.pages.filter((p) => has(`${p.label} ${p.space}`)).slice(0, wait ? 7 : 6).map((p) => ({ key: p.href, href: p.href, label: p.label, icon: p.icon, side: p.space })) });
    return out.filter((g) => g.hits.length);
  }, [wait, recent, a, b, c, d, e, vouchers, docs, nav.pages]);
  const all = groups.flatMap((g) => g.hits), go = (h: Hit | undefined) => { if (h) { close(); router.push(h.href); } };
  useEffect(() => setAt(0), [wait]);
  useEffect(() => { box.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }); }, [at]);
  let n = -1;
  return <Modal open onCancel={close} footer={null} closable={false} width={620} style={{ top: "9vh" }} styles={{ container: { padding: 0, overflow: "hidden" } }} title={<span className="sr-only">Search</span>}>
    <div className="flex items-center gap-3 border-b px-4"><Search className="text-muted" /><input autoFocus role="combobox" aria-expanded aria-controls="palette" aria-activedescendant={all[at] ? `hit-${at}` : undefined} aria-label="Search records and pages" placeholder="A name, a passport number, an LT number, a page…" className="h-14 w-full bg-transparent text-lg outline-none placeholder:text-muted" value={q} onChange={(x) => setQ(x.target.value)} onKeyDown={(x) => { if (x.key === "ArrowDown") { x.preventDefault(); setAt((i) => Math.min(all.length - 1, i + 1)); } if (x.key === "ArrowUp") { x.preventDefault(); setAt((i) => Math.max(0, i - 1)); } if (x.key === "Enter") go(all[at]); }} /><kbd className="num hidden text-xs text-muted sm:block">esc</kbd></div>
    <div id="palette" ref={box} role="listbox" aria-label="Results" className="max-h-[62vh] overflow-y-auto pb-2">{groups.map((g) => <div key={g.title} role="group" aria-label={g.title}><p className="px-4 pt-3 pb-1 text-xs font-medium text-muted">{g.title}</p>{g.hits.map((h) => { const i = ++n; return <div key={h.key} id={`hit-${i}`} role="option" aria-selected={i === at} onMouseMove={() => setAt(i)} onClick={() => go(h)} className={cn("flex min-h-9 cursor-pointer items-center gap-3 border-s-2 border-transparent px-4 py-1.5 max-md:min-h-11", i === at && "border-stamp bg-surface-2")}><h.icon className="text-muted" /><span className="min-w-0 flex-1 truncate">{h.label}</span>{h.side && <span className="text-xs text-muted">{h.side}</span>}</div>; })}</div>)}{!all.length && <p className="px-4 py-10 text-center text-muted">Nothing matches “{q}”. Try a number or part of a name.</p>}</div>
  </Modal>;
}
