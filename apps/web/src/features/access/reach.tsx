"use client";
import { SCOPES, scopeLabel } from "@/components/access";
import { cn } from "@/design-system";

/** Permissions are named after records. These are the places of the menu they belong to, so that a role reads like the office does. */
const PLACES: [string, string, string[]][] = [
  ["people", "People", ["application", "candidate", "candidate_education", "candidate_experience", "candidate_note", "interview", "scorecard", "medical", "training", "visa", "contract", "travel", "followup", "complaint"]],
  ["employers", "Employers", ["employer", "employer_contact", "employer_contract", "demand", "vacancy"]],
  ["papers", "Papers", ["passport", "document", "storage_location"]],
  ["money", "Money", ["accounting", "vendor", "tax_rate", "cost_centre", "budget", "exchange_rate"]],
  ["office", "Office", ["task", "appointment", "expense_claim", "email", "communication", "ticket", "report", "dashboard", "staff", "leave", "attendance", "holiday", "page"]],
];
export const placeOf = (permission: string) => { const k = permission.split(".")[0] ?? ""; return PLACES.find(([, , l]) => l.includes(k))?.[0] ?? "admin"; };
export const PLACE_LIST: [string, string][] = [...PLACES.map(([k, l]): [string, string] => [k, l]), ["admin", "Admin"]];
const order = SCOPES.map((s) => s.value), far = (s: string) => order.indexOf(s) + 1;
export type Area = { key: string; label: string; n: number; change: boolean; reach: number; list: [string, string][] };
/** Several roles add up: the widest reach of each permission counts. */
export function areasOf(sets: Record<string, string>[]): Area[] {
  const all = new Map<string, string>(); for (const s of sets) for (const [k, v] of Object.entries(s)) if (far(v) > far(all.get(k) ?? "")) all.set(k, v);
  return PLACE_LIST.map(([key, label]) => { const list = [...all].filter(([k]) => placeOf(k) === key); return { key, label, list, n: list.length, change: list.some(([k]) => !/\.(view\w*|export)$/.test(k)), reach: Math.max(0, ...list.map(([, v]) => far(v))) }; });
}
/** Five steps from "only their own" to "the whole company". Hollow steps mean looking only. */
export const Steps5 = ({ a }: { a: Pick<Area, "reach" | "change" | "label"> }) => <span role="img" aria-label={a.reach ? `${a.change ? "May change" : "May look at"}: ${scopeLabel(order[a.reach - 1]).toLowerCase()}` : "No access"} className="inline-flex items-end gap-0.5">{order.map((s, i) => <span key={s} className={cn("w-2 border", i < a.reach ? (a.change ? "border-primary bg-primary" : "border-primary") : "border-line")} style={{ height: 6 + i * 3 }} />)}</span>;
export function Reach({ areas }: { areas: Area[] }) {
  return <><ul className="grid gap-x-8 sm:grid-cols-2">{areas.map((a) => <li key={a.key} className={cn("flex min-h-12 items-center gap-4 border-b py-2", !a.reach && "text-muted")}><Steps5 a={a} /><span className="min-w-0"><span className="block font-medium">{a.label}</span><span className="block text-sm text-muted">{a.reach ? `${a.change ? "Works here" : "Looks only"}, up to ${scopeLabel(order[a.reach - 1]).toLowerCase()}` : "No access"}</span></span></li>)}</ul></>;
}
