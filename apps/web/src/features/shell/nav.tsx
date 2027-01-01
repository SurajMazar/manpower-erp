"use client";
import { useMemo } from "react";
import { BarChart3, Bell, BookOpen, Briefcase, Building2, CalendarClock, CheckSquare, ClipboardCheck, ClipboardList, Download, FileCheck2, FileText, Flag, FolderKanban, Globe, GraduationCap, HeartHandshake, Home, IdCard, Landmark, LifeBuoy, Mail, MessageSquare, MonitorCog, Plane, Receipt, ScrollText, Settings, ShieldAlert, ShieldCheck, Stamp, Stethoscope, UserRound, Users, Wallet, Warehouse, Wrench, Workflow, type Icon } from "@/design-system/icons";
import { useMe, useMeta } from "@/lib/session";

export type Entry = { href: string; label: string; icon: Icon; need?: string; create?: string };
type Spec = { res: string; icon: Icon; short?: string } | Entry | { title: string };
export type Space = { key: string; label: string; hint: string; icon: Icon; items: (Entry | { title: string })[] };
const page = (href: string, label: string, icon: Icon, need?: string): Entry => ({ href, label, icon, ...(need ? { need } : {}) }), res = (name: string, icon: Icon): Spec => ({ res: name, icon });
/** Seven places, in the order a placement moves through the office. Everything else lives inside one of them. */
const SPACES: { key: string; label: string; hint: string; icon: Icon; items: Spec[] }[] = [
  { key: "today", label: "Today", hint: "Your desk", icon: Home, items: [page("/app", "My desk", Home), res("tasks", CheckSquare), res("appointments", CalendarClock), page("/app/notifications", "Notifications", Bell)] },
  { key: "people", label: "People", hint: "From registration to departure", icon: Users, items: [page("/app/pipeline", "Pipeline", FolderKanban, "application.view"), res("candidates", Users), { title: "Selection" }, res("interviews", CalendarClock), res("scorecards", ClipboardCheck), { title: "Processing" }, res("medicals", Stethoscope), res("trainings", GraduationCap), res("visas", Stamp), res("contracts", FileCheck2), { res: "travels", icon: Plane, short: "Departures" }, { title: "After arrival" }, res("followups", HeartHandshake), res("complaints", Flag)] },
  { key: "employers", label: "Employers", hint: "Demand and permission to fill it", icon: Building2, items: [res("employers", Building2), res("employer_contacts", UserRound), res("employer_contracts", FileCheck2), { title: "Jobs" }, res("demands", ClipboardList), page("/app/lt-register", "Approval register", Landmark, "demand.view"), res("vacancies", Briefcase)] },
  { key: "papers", label: "Papers", hint: "Who holds what, and where", icon: IdCard, items: [page("/app/passports", "Passport register", IdCard, "passport.view"), page("/app/passports/dispatches", "Dispatches", Plane, "passport.view"), page("/app/passports/inventory", "Inventory counts", ClipboardCheck, "passport.inventory"), res("storage_locations", Warehouse), { title: "Documents" }, page("/app/documents", "Document library", FileText, "document.view")] },
  { key: "money", label: "Money", hint: "The books", icon: BookOpen, items: [page("/app/accounting", "Overview", Landmark, "accounting.view"), page("/app/accounting/vouchers", "Vouchers", BookOpen, "accounting.view"), page("/app/accounting/invoices", "Invoices", FileText, "accounting.view"), page("/app/accounting/settlements", "Money in and out", Receipt, "accounting.view"), res("expense_claims", Wallet), res("vendors", Building2), { title: "Books" }, page("/app/reports/daybook", "Daybook", ScrollText, "accounting.view"), page("/app/reports/general-ledger", "Ledger", BookOpen, "accounting.view"), page("/app/reports/trial-balance", "Trial balance", BarChart3, "accounting.view"), page("/app/reports/profit-loss", "Profit and loss", BarChart3, "accounting.view"), page("/app/reports/balance-sheet", "Balance sheet", BookOpen, "accounting.view"), page("/app/accounting/bank", "Bank reconciliation", Landmark, "accounting.reconcile"), { title: "Setup" }, page("/app/accounting/accounts", "Chart of accounts", ClipboardList, "accounting.view"), page("/app/accounting/years", "Fiscal years", CalendarClock, "accounting.view"), page("/app/accounting/rules", "Posting rules", Wrench, "accounting.view"), res("tax_rates", Receipt), res("cost_centres", FolderKanban), res("budgets", Wallet), res("exchange_rates", Landmark)] },
  { key: "office", label: "Office", hint: "Messages, staff and reports", icon: MessageSquare, items: [page("/app/email", "Email", Mail, "email.view"), res("communications", MessageSquare), res("tickets", LifeBuoy), page("/app/reports", "Reports", BarChart3, "report.view"), page("/app/exports", "Exports", Download), { title: "Staff" }, res("staff", UserRound), res("attendance", CalendarClock), res("leaves", Plane), { title: "Website" }, res("pages", Globe)] },
  { key: "admin", label: "Admin", hint: "How the office is set up", icon: Settings, items: [page("/app/settings", "Settings", Settings, "settings.view"), page("/app/workflows", "Workflows", Workflow, "workflow.view"), { title: "Who may do what" }, page("/app/users", "Users", Users, "user.view"), page("/app/roles", "Roles", ShieldCheck, "role.view"), { title: "The office" }, res("branches", Building2), res("departments", Users), res("document_types", FileText), res("checklists", ClipboardCheck), res("email_templates", Mail), { title: "Watch" }, page("/app/jobs", "System health", MonitorCog, "job.view"), page("/app/audit", "Audit log", ScrollText, "audit.view"), res("incidents", ShieldAlert), { title: "Privacy" }, res("consents", FileCheck2), res("privacy_requests", LifeBuoy)] },
];
const isEntry = (x: Entry | { title: string }): x is Entry => "href" in x;
/** Only what this person may open. Records the server knows but the list above does not are added to Office, so nothing is ever unreachable. */
export function useNav(): { spaces: Space[]; pages: (Entry & { space: string })[] } {
  const { can } = useMe(), meta = useMeta().data;
  return useMemo(() => {
    const defs = new Map((meta?.resources ?? []).map((r) => [r.name, r])), used = new Set<string>();
    const real = (s: Spec): Entry | { title: string } | null => { if (!("res" in s)) return "href" in s && s.need && !can(s.need) ? null : s; const d = defs.get(s.res); used.add(s.res); return d?.nav && can(`${d.permission}.view`) ? { href: `/app/r/${d.name}`, label: s.short ?? d.plural, icon: s.icon, ...(!d.managed && can(`${d.permission}.create`) ? { create: d.label } : {}) } : null; };
    const spaces = SPACES.map((s) => ({ ...s, items: s.items.map(real).filter((x) => x !== null) }));
    const rest = [...defs.values()].filter((d) => d.nav && !used.has(d.name) && can(`${d.permission}.view`)).map((d): Entry => ({ href: `/app/r/${d.name}`, label: d.plural, icon: FileText, ...(!d.managed && can(`${d.permission}.create`) ? { create: d.label } : {}) }));
    for (const r of rest) { const at = ["Administration"].includes(defs.get(r.href.slice(7))?.group ?? "") ? "admin" : "office"; spaces.find((s) => s.key === at)?.items.push(r); }
    const tidy = spaces.map((s) => ({ ...s, items: s.items.filter((x, i, a) => { const n = a[i + 1]; return isEntry(x) || (n !== undefined && isEntry(n)); }) })).filter((s) => s.items.some(isEntry));
    return { spaces: tidy, pages: tidy.flatMap((s) => s.items.filter(isEntry).map((e) => ({ ...e, space: s.label }))) };
  }, [can, meta]);
}
/** The entry with the longest matching address is where we are. */
export function where(path: string, spaces: Space[]): { space: Space | undefined; entry: Entry | undefined } {
  if (path === "/app/candidates/new") path = "/app/r/candidates";
  let best: { space: Space; entry: Entry } | undefined;
  for (const space of spaces) for (const entry of space.items) if (isEntry(entry) && (path === entry.href || (entry.href !== "/app" && path.startsWith(`${entry.href}/`))) && entry.href.length > (best?.entry.href.length ?? 0)) best = { space, entry };
  return { space: best?.space ?? spaces.find((s) => path.startsWith(`/app/${s.key === "money" ? "accounting" : "-"}`)) ?? spaces[0], entry: best?.entry };
}
export { isEntry };
