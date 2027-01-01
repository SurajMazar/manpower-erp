"use client";
import { useQueryClient } from "@tanstack/react-query";
import { Dialog as D } from "radix-ui";
import { BarChart3, Bell, BookOpen, Briefcase, Building2, CalendarClock, ChevronDown, ClipboardCheck, ClipboardList, FileCheck2, FileText, FolderKanban, Globe, HeartHandshake, Home, IdCard, Landmark, LifeBuoy, LogOut, Mail, Menu as Bars, MessageSquare, MonitorCog, Plane, Receipt, ScrollText, Search, Settings, ShieldAlert, ShieldCheck, Stamp, Stethoscope, UserRound, Users, Wallet, Workflow, X, GraduationCap, FileSignature, CheckSquare, BookUser, Wrench, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useDeferredValue, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, str, type Rec } from "@/lib/api";
import { ago } from "@/lib/format";
import { desktopApp, playSound, showDesktop } from "@/lib/sound";
import { useApi, useMe, useMeta } from "@/lib/session";
import { Badge, IconButton, Menu, cn, toast } from "./ui";
import { refPath } from "./fields";

type Entry = { href: string; label: string; icon: LucideIcon; need?: string };
const ICONS: Record<string, LucideIcon> = { candidates: Users, employers: Building2, employer_contacts: BookUser, employer_contracts: FileSignature, demands: ClipboardList, vacancies: Briefcase, interviews: CalendarClock, scorecards: ClipboardCheck, medicals: Stethoscope, trainings: GraduationCap, visas: Stamp, contracts: FileSignature, travels: Plane, followups: HeartHandshake, complaints: LifeBuoy, tasks: CheckSquare, appointments: CalendarClock, communications: MessageSquare, tickets: LifeBuoy, incidents: ShieldAlert, staff: UserRound, vendors: Building2, expense_claims: Wallet, pages: Globe, storage_locations: IdCard };
const EXTRA: Record<string, Entry[]> = {
  Recruitment: [{ href: "/app/pipeline", label: "Pipeline", icon: FolderKanban, need: "application.view" }],
  Employers: [{ href: "/app/lt-register", label: "Approval register", icon: Landmark, need: "demand.view" }],
  Passports: [{ href: "/app/passports", label: "Passports", icon: IdCard, need: "passport.view" }, { href: "/app/passports/dispatches", label: "Dispatches", icon: Plane, need: "passport.view" }, { href: "/app/passports/inventory", label: "Inventory counts", icon: ClipboardCheck, need: "passport.inventory" }],
  Office: [{ href: "/app/documents", label: "Documents", icon: FileCheck2, need: "document.view" }, { href: "/app/email", label: "Email", icon: Mail, need: "email.view" }],
  Finance: [{ href: "/app/accounting/vouchers", label: "Vouchers", icon: BookOpen, need: "accounting.view" }, { href: "/app/accounting/invoices", label: "Invoices", icon: FileText, need: "accounting.view" }, { href: "/app/accounting/settlements", label: "Receipts and payments", icon: Receipt, need: "accounting.view" }, { href: "/app/accounting/bank", label: "Bank reconciliation", icon: Landmark, need: "accounting.reconcile" }, { href: "/app/accounting/accounts", label: "Chart of accounts", icon: BookOpen, need: "accounting.view" }, { href: "/app/accounting/years", label: "Fiscal years", icon: CalendarClock, need: "accounting.view" }, { href: "/app/accounting/rules", label: "Posting rules", icon: Wrench, need: "accounting.view" }],
  Administration: [{ href: "/app/workflows", label: "Workflows", icon: Workflow, need: "workflow.view" }, { href: "/app/users", label: "Users", icon: Users, need: "user.view" }, { href: "/app/roles", label: "Roles", icon: ShieldCheck, need: "role.view" }, { href: "/app/settings", label: "Settings", icon: Settings, need: "settings.view" }, { href: "/app/jobs", label: "Background jobs", icon: MonitorCog, need: "job.view" }, { href: "/app/audit", label: "Audit log", icon: ScrollText, need: "audit.view" }],
};
const ORDER = ["Recruitment", "Employers", "Passports", "Processing", "Welfare", "Office", "Finance", "Staff", "Website", "Administration"];
export function useNav() {
  const { can } = useMe(), meta = useMeta().data;
  return useMemo(() => {
    const top: Entry[] = [{ href: "/app", label: "Dashboard", icon: Home }, { href: "/app/reports", label: "Reports", icon: BarChart3, need: "report.view" }];
    const groups = ORDER.map((g) => ({ name: g, items: [...(EXTRA[g] ?? []), ...(meta?.resources ?? []).filter((r) => r.group === g && r.nav).map((r) => ({ href: `/app/r/${r.name}`, label: r.plural, icon: ICONS[r.name] ?? FileText, need: `${r.permission}.view` }))].filter((e) => !e.need || can(e.need)) })).filter((g) => g.items.length);
    return { top: top.filter((e) => !e.need || can(e.need)), groups };
  }, [can, meta]);
}
const active = (path: string, href: string) => path === href || (href !== "/app" && path.startsWith(`${href}/`) && !(href === "/app/passports" && /\/(dispatches|inventory)/.test(path)));

const intoView = (el: HTMLElement | null) => el?.scrollIntoView({ block: "nearest" });
function Nav({ small, done }: { small?: boolean; done?: () => void }) {
  const path = usePathname(), nav = useNav(), [shut, setShut] = useState<Record<string, boolean>>({});
  const item = (e: Entry) => { const on = active(path, e.href); return <Link key={e.href} href={e.href} onClick={done} ref={on ? intoView : undefined} aria-current={on ? "page" : undefined} title={small ? e.label : undefined} className={cn("flex min-h-9 items-center gap-2.5 rounded-md px-2.5 text-side-muted hover:bg-side-active hover:text-side-ink max-lg:min-h-11", on && "bg-side-active font-medium text-side-ink", small && "justify-center px-0")}><e.icon className="size-[18px] shrink-0" aria-hidden />{small ? <span className="sr-only">{e.label}</span> : <span className="truncate">{e.label}</span>}</Link>; };
  const inside = nav.groups.find((g) => g.items.some((e) => active(path, e.href)))?.name;
  return <nav aria-label="Main" className={cn("grid gap-0.5", small ? "px-2" : "px-3")}>{nav.top.map(item)}{nav.groups.map((g) => { const open = !(shut[g.name] ?? (["Administration", "Website", "Staff", "Welfare"].includes(g.name) && inside !== g.name)); return <div key={g.name} className="mt-2.5">{small ? <div className="mx-2 mb-1.5 h-px bg-side-line" role="presentation" /> : <button type="button" aria-expanded={open} onClick={() => setShut((s) => ({ ...s, [g.name]: open }))} className="flex min-h-7 w-full items-center justify-between rounded-sm px-2.5 text-xs font-medium text-side-muted hover:text-side-ink max-lg:min-h-10">{g.name}<ChevronDown className={cn("size-3.5 transition-transform duration-150", !open && "-rotate-90")} aria-hidden /></button>}{(open || small) && <div className="grid gap-0.5">{g.items.map(item)}</div>}</div>; })}</nav>;
}

type Note = { id: string; title: string; body: string | null; category: string; link: string | null; created_at: string; read_at: string | null };
/** Listens for live events. Every notification is shown and sounded once per browser, even with several tabs open. */
function useLive() {
  const qc = useQueryClient(), { me } = useMe(), prefs = me.prefs, router = useRouter(); const latest = useRef(prefs); latest.current = prefs;
  useEffect(() => {
    const es = new EventSource("/api/v1/events"); let timer: ReturnType<typeof setTimeout> | undefined;
    const soon = () => { clearTimeout(timer); timer = setTimeout(() => void qc.invalidateQueries(), 700); };
    const note = (ev: MessageEvent<string>) => {
      soon(); const d = JSON.parse(ev.data) as Rec, id = str(d.id) || ev.lastEventId;
      void navigator.locks?.request(`erp-note-${id}`, { ifAvailable: true }, async (l) => { if (!l) return; const p = latest.current, cat = p.notifications?.[str(d.category)]; if (p.sound !== false && cat?.sound !== false) playSound(Number(p.volume ?? 60)); if (p.desktop) showDesktop(str(d.title), str(d.link), (to) => router.push(to)); await new Promise((r) => setTimeout(r, 4000)); });
    };
    es.addEventListener("notification", note as EventListener); es.addEventListener("changed", soon); es.onmessage = soon;
    return () => { es.close(); clearTimeout(timer); };
  }, [qc, router]);
}
function Notes() {
  const q = useApi<{ items: Note[]; unread: number }>("/notifications", { every: 60_000 }), qc = useQueryClient(), router = useRouter(), n = q.data?.unread ?? 0;
  useEffect(() => { void desktopApp()?.core.invoke("unread", { count: n }).catch(() => null); }, [n]);
  const go = async (x: Note) => { if (!x.read_at) await api("POST", "/notifications/read", { ids: [x.id] }).catch(() => null); void qc.invalidateQueries({ queryKey: ["/notifications"] }); if (x.link) router.push(x.link); };
  return <Menu label="Notifications" trigger={<button type="button" aria-label={n ? `Notifications, ${n} unread` : "Notifications"} className="relative grid size-9 max-md:size-11 place-items-center rounded-md text-muted hover:bg-surface-2 hover:text-ink"><Bell className="size-[18px]" />{n > 0 && <span className="num absolute end-0.5 top-0.5 min-w-4 rounded-full bg-danger px-1 text-center text-[10px] leading-4 font-semibold text-surface">{n > 99 ? "99+" : n}</span>}</button>} items={[...(q.data?.items ?? []).slice(0, 7).map((x) => ({ label: `${x.title} · ${ago(x.created_at)}`, onSelect: () => void go(x), icon: <span className={cn("size-2 shrink-0 rounded-full", x.read_at ? "bg-line" : "bg-info")} /> })), ...(q.data?.items.length ? [] : [{ label: "Nothing new" }]), "line" as const, { label: "See all notifications", href: "/app/notifications" }]} />;
}

function Palette({ open, close }: { open: boolean; close: () => void }) {
  const [q, setQ] = useState(""), [at, setAt] = useState(0), wait = useDeferredValue(q.trim()), router = useRouter(), nav = useNav(), { can } = useMe();
  const find = (res: string, need: string) => (open && wait.length > 1 && can(need) ? `/lookup/${res}?q=${encodeURIComponent(wait)}` : null);
  const a = useApi<{ items: Rec[] }>(find("candidates", "candidate.view"), { keep: true }), b = useApi<{ items: Rec[] }>(find("employers", "employer.view"), { keep: true }), c = useApi<{ items: Rec[] }>(find("applications", "application.view"), { keep: true }), d = useApi<{ items: Rec[] }>(find("passports", "passport.view"), { keep: true }), e = useApi<{ items: Rec[] }>(find("demands", "demand.view"), { keep: true });
  const pages = [...nav.top, ...nav.groups.flatMap((g) => g.items)].filter((x) => x.label.toLowerCase().includes(wait.toLowerCase())).slice(0, wait ? 6 : 8).map((x) => ({ href: x.href, label: x.label, kind: "Page" }));
  const list = wait.length > 1 ? ([["candidates", "Candidate", a], ["applications", "Application", c], ["passports", "Passport", d], ["employers", "Employer", b], ["demands", "Demand", e]] as const).flatMap(([t, k, r]) => (r.data?.items ?? []).slice(0, 5).map((x) => ({ href: refPath(t, str(x.id)), label: str(x.label), kind: k as string }))) : [];
  const all = [...list, ...pages]; const go = (h: string) => { close(); setQ(""); router.push(h); };
  useEffect(() => setAt(0), [wait]);
  return <D.Root open={open} onOpenChange={(o) => !o && close()}><D.Portal><D.Overlay className="anim-fade fixed inset-0 z-50 bg-black/45" /><D.Content aria-describedby={undefined} className="anim-pop fixed inset-x-3 top-[10vh] z-50 mx-auto max-w-xl overflow-hidden rounded-lg bg-surface shadow-float"><D.Title className="sr-only">Search</D.Title><div className="flex items-center gap-2 border-b px-4"><Search className="size-4 text-muted" aria-hidden /><input autoFocus role="combobox" aria-expanded aria-controls="palette" aria-label="Search records and pages" placeholder="Search candidates, applications, passports, pages" className="h-13 w-full bg-transparent py-3.5 text-lg outline-none" value={q} onChange={(x) => setQ(x.target.value)} onKeyDown={(x) => { if (x.key === "ArrowDown") { x.preventDefault(); setAt((i) => Math.min(all.length - 1, i + 1)); } if (x.key === "ArrowUp") { x.preventDefault(); setAt((i) => Math.max(0, i - 1)); } const h = all[at]; if (x.key === "Enter" && h) go(h.href); }} /><D.Close asChild><IconButton label="Close search"><X /></IconButton></D.Close></div><ul id="palette" role="listbox" aria-label="Results" className="max-h-[60vh] overflow-y-auto p-1.5">{all.map((x, i) => <li key={x.href + x.label} role="option" aria-selected={i === at} onMouseEnter={() => setAt(i)} onClick={() => go(x.href)} className={cn("flex min-h-10 cursor-pointer items-center justify-between gap-3 rounded-sm px-3 py-1.5", i === at && "bg-surface-2")}><span className="[overflow-wrap:anywhere]">{x.label}</span><Badge>{x.kind}</Badge></li>)}{!all.length && <li className="px-3 py-6 text-center text-muted">Nothing matches “{q}”</li>}</ul></D.Content></D.Portal></D.Root>;
}

export async function signOut(to: string) { try { await api("POST", "/auth/logout"); } catch { /* the session is gone either way */ } location.assign(to); }
export function Shell({ children, logo }: { children: ReactNode; logo: boolean }) {
  const { me } = useMe(), [drawer, setDrawer] = useState(false), [find, setFind] = useState(false), path = usePathname();
  useLive();
  useEffect(() => { setDrawer(false); }, [path]);
  useEffect(() => { const k = (e: KeyboardEvent) => { if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") { e.preventDefault(); setFind((o) => !o); } }; addEventListener("keydown", k); return () => removeEventListener("keydown", k); }, []);
  useEffect(() => { const off = () => toast("You are offline. Changes cannot be saved", "danger"), on = () => toast("You are online again"); addEventListener("offline", off); addEventListener("online", on); return () => { removeEventListener("offline", off); removeEventListener("online", on); }; }, []);
  const brand = (small?: boolean) => <Link href="/app" className={cn("flex h-14 shrink-0 items-center gap-2.5 px-4 font-semibold text-side-ink", small && "justify-center px-0")}>{ }{logo ? <img src="/api/v1/branding/logo" alt={small ? me.organization.name : ""} className="size-7 rounded-sm object-contain" /> : <span className="grid size-7 shrink-0 place-items-center rounded-sm bg-primary text-sm text-on-primary" aria-hidden>{me.organization.name.slice(0, 1)}</span>}{!small && <span className="truncate">{me.organization.name}</span>}</Link>;
  return <div className="min-h-dvh lg:grid lg:grid-cols-[4rem_minmax(0,1fr)] xl:grid-cols-[15.5rem_minmax(0,1fr)]">
    <a href="#main" className="sr-only z-[110] rounded-md bg-primary px-3 py-2 text-on-primary focus:not-sr-only focus:fixed focus:start-3 focus:top-3">Skip to content</a>
    <aside className="sticky top-0 hidden h-dvh flex-col border-e border-side-line bg-side no-print lg:flex"><div className="hidden min-h-0 flex-1 flex-col xl:flex">{brand()}<div className="min-h-0 flex-1 overflow-y-auto pb-4"><Nav /></div></div><div className="flex min-h-0 flex-1 flex-col xl:hidden">{brand(true)}<div className="min-h-0 flex-1 overflow-y-auto pb-4"><Nav small /></div></div></aside>
    <D.Root open={drawer} onOpenChange={setDrawer}><D.Portal><D.Overlay className="anim-fade fixed inset-0 z-40 bg-black/45 lg:hidden" /><D.Content aria-describedby={undefined} className="anim-fade fixed inset-y-0 start-0 z-40 flex w-72 flex-col bg-side lg:hidden"><D.Title className="sr-only">Menu</D.Title><div className="flex items-center justify-between pe-2">{brand()}<D.Close asChild><button type="button" aria-label="Close menu" className="grid size-11 place-items-center text-side-muted"><X className="size-5" /></button></D.Close></div><div className="min-h-0 flex-1 overflow-y-auto pb-6"><Nav done={() => setDrawer(false)} /></div></D.Content></D.Portal></D.Root>
    <div className="min-w-0">
      <header className="sticky top-0 z-30 flex h-14 items-center gap-2 border-b bg-surface px-3 no-print md:px-6"><IconButton label="Open menu" className="lg:hidden" onClick={() => setDrawer(true)}><Bars /></IconButton><button type="button" onClick={() => setFind(true)} className="flex h-9 min-w-0 flex-1 items-center gap-2 rounded-md border border-line-strong px-3 text-start text-muted hover:bg-surface-2 max-md:h-11 md:max-w-sm"><Search className="size-4 shrink-0" aria-hidden /><span className="truncate">Search</span><kbd className="ms-auto hidden text-xs md:block">⌘K</kbd></button><div className="ms-auto flex items-center gap-1"><Notes /><Menu label="Your account" trigger={<button type="button" aria-label="Your account" className="flex min-h-9 items-center gap-2 rounded-md px-1.5 hover:bg-surface-2 max-md:min-h-11"><span className="grid size-7 place-items-center rounded-full bg-primary-soft text-sm font-semibold text-primary-text" aria-hidden>{me.name.slice(0, 1)}</span><span className="hidden max-w-40 truncate md:block">{me.name}</span><ChevronDown className="size-3.5 text-muted" aria-hidden /></button>} items={[{ label: "Account and security", href: "/app/account", icon: <UserRound /> }, { label: "Exports", href: "/app/exports", icon: <FileText /> }, { label: "Public website", href: "/", icon: <Globe /> }, "line", { label: "Sign out", onSelect: () => void signOut("/login"), icon: <LogOut /> }]} /></div></header>
      <main id="main" tabIndex={-1} className="mx-auto max-w-[1440px] px-4 py-6 outline-none md:px-6">{children}</main>
    </div><Palette open={find} close={() => setFind(false)} />
  </div>;
}
