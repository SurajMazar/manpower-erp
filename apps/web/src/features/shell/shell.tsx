"use client";
import { Breadcrumb, Layout, Menu as AntMenu } from "antd";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Button, Hint, IconButton, Menu, Sheet, cn, toast } from "@/design-system";
import { Bars, ChevronDown, Clock, FileText, Globe, LogOut, Moon, MoreHorizontal, Panel, PanelOpen, Plus, Search, Sun, UserRound } from "@/design-system/icons";
import { useLook } from "@/design-system/theme/provider";
import { NAV } from "@/design-system/tokens";
import { api } from "@/lib/api";
import { bsLong } from "@/lib/calendar";
import { date, today } from "@/lib/format";
import { useAct, useMe } from "@/lib/session";
import { useLive } from "./live";
import { isEntry, useNav, where, type Space } from "./nav";
import { Notes } from "./notes";
import { Palette } from "./palette";
import { useMedia } from "@/design-system/hooks/use-media";
import { LeaveGuard } from "./leave";
import { forget, useRecent } from "./recent";

export async function signOut(to: string) { forget(); try { await api("POST", "/auth/logout"); } catch { /* the session is gone either way */ } location.assign(to); }

function Rail({ spaces, now, logo, name, pick, picked }: { spaces: Space[]; now: string | undefined; logo: boolean; name: string; pick?: (k: string) => void; picked?: string | undefined }) {
  return <nav aria-label="Main" className="flex h-full flex-col items-stretch bg-side text-side-muted"><Link href="/app" aria-label={`${name}, home`} className="grid h-[52px] place-items-center">{logo ? <img src="/api/v1/branding/logo" alt="" className="size-8 rounded-sm object-contain" /> : <span aria-hidden className="grid size-8 place-items-center rounded-sm border-2 border-side-ink font-mono text-sm font-semibold text-side-ink">{name.split(/\s+/).slice(0, 2).map((w) => w[0]).join("")}</span>}</Link>
    <ul className="grid gap-0.5 px-1.5">{spaces.map((s) => { const first = s.items.find(isEntry), on = s.key === (picked ?? now), cls = cn("relative grid min-h-[54px] w-full content-center justify-items-center gap-1 rounded-md text-[11px] leading-none font-medium transition-colors hover:text-side-ink", on ? "bg-side-active text-side-ink" : ""), inner = <>{on && <span aria-hidden className="absolute inset-y-2.5 -start-1.5 w-[3px] rounded-e-sm bg-stamp" />}<s.icon className="text-[19px]" />{s.label}</>; return <li key={s.key}>{pick ? <button type="button" aria-pressed={on} onClick={() => pick(s.key)} className={cls}>{inner}</button> : <Link href={first?.href ?? "/app"} aria-current={s.key === now ? "true" : undefined} className={cls}>{inner}</Link>}</li>; })}</ul></nav>;
}
function Places({ space, path, done }: { space: Space; path: string; done?: () => void }) {
  const at = where(path, [space]).entry?.href ?? "", recent = useRecent((s) => s.items).filter((r) => r.href !== path).slice(0, 5);
  const items = useMemo(() => space.items.map((e, i) => (isEntry(e) ? { key: e.href, icon: <e.icon />, label: <Link href={e.href} aria-current={e.href === at ? "page" : undefined}>{e.label}</Link> } : { key: `t${i}`, type: "group" as const, label: e.title })), [space, at]);
  return <div className="flex h-full flex-col overflow-y-auto pb-6"><div className="px-4 pt-3.5 pb-2"><p className="text-lg leading-6 font-semibold">{space.label}</p><p className="text-xs text-muted">{space.hint}</p></div><AntMenu aria-label={space.label} mode="inline" inlineIndent={12} selectedKeys={[at]} items={items} {...(done ? { onClick: done } : {})} style={{ borderInlineEnd: 0, paddingInline: 8 }} />
    {recent.length > 0 && <div className="mt-5 border-t px-2 pt-3"><p className="mb-1 flex items-center gap-1.5 px-3 text-xs text-muted"><Clock />Opened recently</p><ul>{recent.map((r) => <li key={r.href}><Link href={r.href} {...(done ? { onClick: done } : {})} className="anim-arrive block truncate rounded-md px-3 py-1.5 text-sm hover:bg-surface-2" title={`${r.label}, ${r.kind}`}>{r.label}</Link></li>)}</ul></div>}</div>;
}
/** The office writes both dates on everything, so both are always in sight. */
function Today() { const { view } = useMe(), d = today(), other = bsLong(d, view.lang); return <p className="hidden text-end text-xs leading-4 whitespace-nowrap text-muted xl:block"><span className="block font-medium text-ink">{other}</span>{date(d, { ...view, calendar: "ad" })}</p>; }

const PANEL = "nav-panel";
export function Shell({ children, logo }: { children: ReactNode; logo: boolean }) {
  const { me, can } = useMe(), nav = useNav(), path = usePathname(), here = useRecent((s) => s.here), { look, setLook, dark } = useLook(), { act } = useAct(), live = useLive();
  const [find, setFind] = useState(false), [menu, setMenu] = useState(false), [kept, setKept] = useState<string | null>(null), roomy = useMedia("(min-width: 1280px)"), wide = kept ? kept === "on" : roomy, [picked, setPicked] = useState<string>(), at = where(path, nav.spaces), shown = nav.spaces.find((s) => s.key === picked) ?? at.space;
  useEffect(() => { setKept(localStorage.getItem(PANEL)); useRecent.getState().load(); }, []);
  useEffect(() => { setMenu(false); setPicked(undefined); }, [path]);
  useEffect(() => { const k = (e: KeyboardEvent) => { if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") { e.preventDefault(); setFind((o) => !o); } }; addEventListener("keydown", k); return () => removeEventListener("keydown", k); }, []);
  useEffect(() => { const off = () => toast("You are offline. Changes cannot be saved", "danger"), on = () => toast("You are online again"); addEventListener("offline", off); addEventListener("online", on); return () => { removeEventListener("offline", off); removeEventListener("online", on); }; }, []);
  const save = (n: { locale?: "en" | "ne"; mode?: "light" | "dark" }) => { if (n.mode) setLook({ mode: n.mode }); void act(() => api("PUT", "/account/preferences", { locale: n.locale ?? me.locale, prefs: { ...me.prefs, ...(n.mode ? { mode: n.mode } : {}) } })); };
  const panel = (v: boolean) => { setKept(v ? "on" : "off"); localStorage.setItem(PANEL, v ? "on" : "off"); }, create = nav.pages.filter((p) => p.create), name = me.organization.name;
  const trail = [...(at.space && at.entry?.href !== "/app" ? [{ title: at.space.label }] : []), ...(at.entry ? [{ title: here || path !== at.entry.href ? <Link href={at.entry.href}>{at.entry.label}</Link> : at.entry.label }] : []), ...(here ? [{ title: <span className="inline-block max-w-64 truncate align-bottom">{here.label}</span> }] : [])];
  const book = can("accounting.voucher.create") && !can("candidate.create"), tabs = [...nav.spaces].sort((a, b) => (book ? Number(b.key === "money") - Number(a.key === "money") : 0)).sort((a, b) => Number(b.key === "today") - Number(a.key === "today")).slice(0, 4);
  return <Layout className="min-h-dvh" hasSider><a href="#main" className="sr-only z-[1200] rounded-md bg-primary px-3 py-2 text-on-primary focus:not-sr-only focus:fixed focus:start-3 focus:top-3">Skip to content</a>
    <Layout.Sider width={NAV.rail + NAV.panel} collapsedWidth={NAV.rail} collapsed={!wide} trigger={null} className="no-print !sticky top-0 hidden h-dvh lg:block" style={{ background: "var(--bg)" }}><div className="flex h-dvh"><div className="shrink-0" style={{ width: NAV.rail }}><Rail spaces={nav.spaces} now={at.space?.key} logo={logo} name={name} /></div>{wide && at.space && <div className="min-w-0 flex-1 border-e"><Places space={at.space} path={path} /></div>}</div></Layout.Sider>
    <Layout className="min-w-0" style={{ background: "var(--surface)" }}>
      <header className="no-print sticky top-0 z-30 flex h-[52px] items-center gap-2 border-b bg-surface px-3 md:px-5"><IconButton label="Open menu" className="lg:hidden" onClick={() => setMenu(true)}><Bars /></IconButton><IconButton label={wide ? "Hide the menu" : "Show the menu"} className="max-lg:hidden" onClick={() => panel(!wide)}>{wide ? <Panel /> : <PanelOpen />}</IconButton><div className="min-w-0 flex-1 max-md:hidden"><Breadcrumb items={trail} className="truncate" /></div>
        <button type="button" onClick={() => setFind(true)} className="flex h-9 min-w-0 items-center gap-2 rounded-md bg-surface-2 px-3 text-start text-muted hover:text-ink max-md:h-11 max-md:flex-1 md:w-64"><Search /><span className="flex-1 truncate">Find anything</span><kbd className="num hidden text-xs md:block">⌘K</kbd></button>
        {create.length > 0 && <Menu label="Create" items={create.slice(0, 12).map((p) => ({ label: p.create, href: `${p.href}?new=1`, icon: <p.icon /> }))} trigger={<Button look="primary" aria-label="Create" icon={<Plus />}><span className="max-xl:hidden">New</span></Button>} />}<Notes />
        <Menu label="Your account" items={[{ label: <span><span className="block font-medium">{me.name}</span><span className="text-xs text-muted">{name}</span></span> }, "line", { label: "Account and security", href: "/app/account", icon: <UserRound /> }, { label: "Exports", href: "/app/exports", icon: <FileText /> }, { label: "Public website", href: "/", icon: <Globe /> }, "line", { label: dark ? "Light appearance" : "Dark appearance", icon: dark ? <Sun /> : <Moon />, onSelect: () => save({ mode: dark ? "light" : "dark" }) }, { label: me.locale === "ne" ? "Use English" : "नेपाली प्रयोग गर्नुहोस्", icon: <Globe />, onSelect: () => save({ locale: me.locale === "ne" ? "en" : "ne" }) }, "line", { label: "Sign out", onSelect: () => void signOut("/login"), icon: <LogOut /> }]} trigger={<button type="button" aria-label="Your account" className="flex min-h-9 items-center gap-1.5 rounded-md px-1 hover:bg-surface-2 max-md:min-h-11"><span aria-hidden className="grid size-7 place-items-center rounded-full bg-ink text-xs font-semibold text-surface">{me.name.slice(0, 1)}</span><ChevronDown className="text-[10px] text-muted" /></button>} />
        <Today /><Hint text={live === "on" ? "Live. Changes by colleagues appear by themselves" : live === "off" ? "The live connection is lost. Trying again" : "Connecting"}><span role="status" aria-label={live === "on" ? "Live updates are on" : "Live updates are off"} className={cn("hidden size-2 shrink-0 rounded-full md:block", live === "on" ? "bg-ok" : live === "off" ? "bg-danger" : "bg-line-strong")} /></Hint></header>
      <main id="main" tabIndex={-1} className="mx-auto w-full max-w-[1560px] px-4 py-5 outline-none max-lg:pb-24 md:px-6 xl:px-8">{children}</main>
    </Layout>
    <nav aria-label="Places" className="no-print fixed inset-x-0 bottom-0 z-30 grid grid-cols-5 border-t border-side-line bg-side pb-[env(safe-area-inset-bottom)] text-side-muted md:hidden">{tabs.map((s) => { const on = s.key === at.space?.key, to = s.items.find(isEntry)?.href ?? "/app"; return <Link key={s.key} href={to} aria-current={on ? "true" : undefined} className={cn("relative grid min-h-14 content-center justify-items-center gap-1 text-[11px] leading-none font-medium", on && "text-side-ink")}>{on && <span aria-hidden className="absolute inset-x-5 top-0 h-[3px] bg-stamp" />}<s.icon className="text-[19px]" />{s.label}</Link>; })}<button type="button" onClick={() => setMenu(true)} className="grid min-h-14 content-center justify-items-center gap-1 text-[11px] leading-none font-medium"><MoreHorizontal className="text-[19px]" />More</button></nav>
    <Sheet open={menu} onClose={() => setMenu(false)} title={name} flush side="start"><div className="grid h-full grid-cols-[68px_1fr]"><Rail spaces={nav.spaces} now={at.space?.key} picked={shown?.key} pick={setPicked} logo={logo} name={name} />{shown && <Places space={shown} path={path} done={() => setMenu(false)} />}</div></Sheet>
    <LeaveGuard />{find && <Palette close={() => setFind(false)} />}<span hidden data-look={look.mode} />
  </Layout>;
}
