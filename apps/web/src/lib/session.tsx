"use client";
import { QueryClient, QueryClientProvider, keepPreviousData, useQuery, useQueryClient, type UseQueryResult } from "@tanstack/react-query";
import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";
import { Form, Button, Dialog, Field, Input, Loaded, toast, useGuard } from "@/design-system";
import { ApiError, api, setCsrf, useStepUp, type Rec } from "./api";
import type { View } from "./format";

export type Me = { id: string; name: string; email: string; kind: "staff" | "candidate"; isSuper: boolean; branchId: string | null; locale: "en" | "ne"; permissions: string[]; organization: { id: string; name: string; name_ne: string | null; currency: string }; prefs: Prefs; mfa: boolean; csrf: string };
export type Prefs = { mode?: "light" | "dark" | "system"; contrast?: "normal" | "high"; density?: "comfortable" | "standard" | "compact"; calendar?: "ad" | "bs"; sound?: boolean; volume?: number; desktop?: boolean; voice?: boolean; notifications?: Record<string, { app?: boolean; email?: boolean; sound?: boolean }> } & Rec;
export type FieldDef = { name: string; label: string; kind: string; required: boolean; list: boolean; filter: boolean; fixed: boolean; system: boolean; encrypted: boolean; sensitive: string | null; reference: string | null; options: { value: string; label: string }[]; section: string | null; help: string | null; default: string | null; min: number | null; max: number | null };
export type ResourceDef = { name: string; label: string; plural: string; permission: string; group: string; title: string; number: string | null; managed: boolean; nav: boolean; fields: FieldDef[]; states: { key: string; label: string; tone: string }[]; transitions: { from: string; to: string; label: string; permission: string | null; reason: boolean }[] };
export type Meta = { resources: ResourceDef[]; countries: { value: string; label: string }[]; currencies: string[]; permissions: Record<string, string>; gates: string[]; conditionFields: string[] };

const Ctx = createContext<{ me: Me; can: (p: string) => boolean; view: View } | null>(null);
export function useMe() { const c = useContext(Ctx); if (!c) throw new Error("used outside the signed-in area"); return c; }

export function Providers({ children }: { children: ReactNode }) {
  const [client] = useState(() => new QueryClient({ defaultOptions: { queries: { staleTime: 15_000, refetchOnWindowFocus: true, retry: (n, e) => !(e instanceof ApiError && e.status >= 400 && e.status < 500) && n < 2 } } }));
  return <QueryClientProvider client={client}>{children}<StepUpHost /></QueryClientProvider>;
}
export const useApi = <T = Rec,>(path: string | null, o: { every?: number; stale?: number; keep?: boolean } = {}): UseQueryResult<T> => useQuery<T, Error, T, (string | null)[]>({ queryKey: [path], queryFn: () => api<T>("GET", path ?? ""), enabled: path !== null, ...(o.every ? { refetchInterval: o.every } : {}), ...(o.stale ? { staleTime: o.stale } : {}), ...(o.keep ? { placeholderData: keepPreviousData as never } : {}) });
/** What the staff app knows about its records. Candidates have no access to it and do not need it. */
export const useMeta = () => useApi<Meta>(useMe().me.kind === "staff" ? "/meta" : null, { stale: 3_600_000 });

/** Runs a change, says what happened and brings every list on screen up to date. */
export function useAct() {
  const qc = useQueryClient(); const [busy, setBusy] = useState(false);
  const act = useCallback(async <T,>(run: () => Promise<T>, done?: string): Promise<T | undefined> => {
    setBusy(true);
    try { const r = await run(); if (done) toast(done); await qc.invalidateQueries(); return r; }
    catch (e) { toast(e instanceof ApiError ? (Object.values(e.fields)[0] ?? e.message) : "This did not work. Try again", "danger"); return undefined; }
    finally { setBusy(false); }
  }, [qc]);
  const refresh = useCallback(() => qc.invalidateQueries(), [qc]);
  return { act, busy, refresh };
}
/** Form state with errors from the server placed at their fields. */
export function useForm<V extends Rec>(initial: V, send: (v: V) => Promise<unknown>, done?: string, after?: (r: unknown) => void, draft = false) {
  const qc = useQueryClient(); const [v, write] = useState<V>(initial), [errors, setErrors] = useState<Record<string, string>>({}), [error, setError] = useState(""), [busy, setBusy] = useState(false), [dirty, setDirty] = useState(false);
  useGuard(dirty && !draft); // a form that keeps its own draft loses nothing
  const setV = useCallback((n: V | ((o: V) => V)) => { setDirty(true); write(n); }, []);
  const set = useCallback((k: keyof V & string, x: unknown) => { setV((o) => ({ ...o, [k]: x })); setErrors((e) => { if (!(k in e)) return e; const n = { ...e }; delete n[k]; return n; }); }, [setV]);
  const submit = async () => {
    if (busy) return; setBusy(true); setError(""); setErrors({});
    try { const r = await send(v); setDirty(false); if (done) toast(done); await qc.invalidateQueries(); after?.(r); }
    catch (x) { if (x instanceof ApiError) { setErrors(x.fields); setError(x.message); requestAnimationFrame(() => document.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus()); } else setError("This did not work. Try again"); }
    finally { setBusy(false); }
  };
  return { v, set, setV, errors, error, busy, submit, setError, setErrors };
}

export function Session({ kind, children }: { kind: "staff" | "candidate"; children: ReactNode }) {
  const q = useQuery({ queryKey: ["/auth/me"], queryFn: async () => { const m = await api<Me>("GET", "/auth/me"); setCsrf(m.csrf); return m; }, staleTime: 60_000 });
  const value = useMemo(() => { if (!q.data) return null; const me = q.data, set = new Set(me.permissions); return { me, can: (p: string) => set.has(p), view: { lang: me.locale, calendar: me.prefs.calendar ?? "ad" } satisfies View }; }, [q.data]);
  if (q.error instanceof ApiError && q.error.status === 401) return null;
  if (!value) return <div className="mx-auto max-w-5xl p-6"><Loaded q={q}>{() => null}</Loaded></div>;
  if (value.me.kind !== kind) { location.replace(value.me.kind === "staff" ? "/app" : "/portal"); return null; }
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

function StepUpHost() {
  const { resolve, answer } = useStepUp(); const [value, setValue] = useState(""), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const mfa = useQueryClient().getQueryData<Me>(["/auth/me"])?.mfa ?? false;
  if (!resolve) return null;
  const go = async () => { setBusy(true); setError(""); try { await api("POST", "/auth/step-up", mfa ? { code: value } : { password: value }, { retried: true }); setValue(""); answer(true); } catch (x) { setError(x instanceof ApiError ? (Object.values(x.fields)[0] ?? x.message) : "This did not work"); } finally { setBusy(false); } };
  return <Dialog open onClose={() => { setValue(""); setError(""); answer(false); }} title="Confirm that it is you" description="This action needs a fresh confirmation. It is valid for 10 minutes."><Form onSubmit={() => void go()} className="grid gap-4"><Field label={mfa ? "Code from your authenticator app" : "Your password"} error={error} required><Input autoFocus type={mfa ? "text" : "password"} inputMode={mfa ? "numeric" : undefined} autoComplete={mfa ? "one-time-code" : "current-password"} value={value} onChange={(e) => setValue(e.target.value)} /></Field><Button type="submit" look="primary" busy={busy}>Confirm</Button></Form></Dialog>;
}
