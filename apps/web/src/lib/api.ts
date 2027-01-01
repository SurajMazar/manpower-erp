"use client";
import { create } from "zustand";

export type Rec = Record<string, unknown>;
export type Page<T = Rec> = { items: T[]; total: number; page: number; pageSize: number };
export class ApiError extends Error {
  constructor(readonly status: number, readonly code: string, message: string, readonly fields: Record<string, string> = {}, readonly permission?: string, readonly requestId?: string) { super(message); }
}
let csrf = "";
export const setCsrf = (v: string) => { csrf = v; };

/** Asks the person to confirm who they are, then lets the interrupted request continue. */
type Ask = { resolve: ((ok: boolean) => void) | null; ask: () => Promise<boolean>; answer: (ok: boolean) => void };
export const useStepUp = create<Ask>((set, get) => ({
  resolve: null,
  ask: () => new Promise((resolve) => { get().resolve?.(false); set({ resolve }); }),
  answer: (ok) => { get().resolve?.(ok); set({ resolve: null }); },
}));

type Options = { key?: string; headers?: Record<string, string>; quiet401?: boolean; retried?: boolean };
async function fail(r: Response): Promise<never> {
  const b = (await r.json().catch(() => ({}))) as { code?: string; message?: string; fields?: Record<string, string> | null; permission?: string; requestId?: string };
  throw new ApiError(r.status, b.code ?? "unknown", b.message ?? (r.status >= 500 ? "The server could not answer. Try again in a moment" : "The request was not accepted"), b.fields ?? {}, b.permission, b.requestId);
}
async function raw(method: string, path: string, body: unknown, o: Options): Promise<Response> {
  const form = body instanceof FormData, text = typeof body === "string";
  let r: Response;
  try {
    r = await fetch(`/api/v1${path}`, { method, credentials: "same-origin", headers: { ...(csrf ? { "x-csrf-token": csrf } : {}), ...(body === undefined || form ? {} : { "content-type": text ? "text/csv" : "application/json" }), ...(o.key ? { "idempotency-key": o.key } : {}), ...o.headers }, ...(body === undefined ? {} : { body: form || text ? (body as BodyInit) : JSON.stringify(body) }) });
  } catch { throw new ApiError(0, "offline", "There is no connection to the server. Check your network and try again"); }
  if (r.ok) return r;
  if (r.status === 401 && !o.quiet401 && typeof window !== "undefined") {
    const portal = location.pathname.startsWith("/portal");
    if (location.pathname.startsWith("/app") || (portal && location.pathname !== "/portal/login")) location.assign(`${portal ? "/portal/login" : "/login"}?next=${encodeURIComponent(location.pathname + location.search)}`);
  }
  const copy = r.clone(); const code = ((await copy.json().catch(() => ({}))) as { code?: string }).code;
  if (code === "step_up_required" && !o.retried && (await useStepUp.getState().ask())) return raw(method, path, body, { ...o, retried: true });
  return fail(r);
}
export async function api<T = Rec>(method: string, path: string, body?: unknown, o: Options = {}): Promise<T> {
  const r = await raw(method, path, body, o);
  const t = await r.text();
  return (t ? JSON.parse(t) : null) as T;
}
/** Sends a form with files and reports how much has left, which `fetch` cannot do. */
export function sendFile<T = Rec>(path: string, body: FormData, onPart: (percent: number) => void, retried = false): Promise<T> {
  return new Promise((resolve, reject) => {
    const x = new XMLHttpRequest(); x.open("POST", `/api/v1${path}`); if (csrf) x.setRequestHeader("x-csrf-token", csrf);
    x.upload.onprogress = (e) => { if (e.lengthComputable) onPart((e.loaded / e.total) * 100); };
    x.onerror = () => reject(new ApiError(0, "offline", "There is no connection to the server. Check your network and try again"));
    x.onload = () => {
      if (x.status >= 200 && x.status < 300) { resolve((x.responseText ? JSON.parse(x.responseText) : null) as T); return; }
      void fail(new Response(x.responseText, { status: x.status })).catch(async (e: unknown) => { if (e instanceof ApiError && e.code === "step_up_required" && !retried && (await useStepUp.getState().ask())) sendFile<T>(path, body, onPart, true).then(resolve, reject); else reject(e instanceof Error ? e : new Error("The file did not arrive")); });
    };
    x.send(body);
  });
}
/** Opens a PDF or other file the API makes, without leaving a token in the address bar. */
export async function openFile(path: string, method = "GET", body?: unknown, name?: string): Promise<void> {
  const r = await raw(method, path, body, {}); const url = URL.createObjectURL(await r.blob());
  const a = document.createElement("a"); a.href = url; if (name) a.download = name; else { a.target = "_blank"; a.rel = "noopener"; }
  a.click(); setTimeout(() => URL.revokeObjectURL(url), 60_000);
}
export const query = (p: Record<string, unknown>) => { const s = new URLSearchParams(); for (const [k, v] of Object.entries(p)) if (v !== undefined && v !== null && v !== "") s.set(k, String(v)); const t = s.toString(); return t ? `?${t}` : ""; };
export const str = (v: unknown) => (v === null || v === undefined ? "" : String(v));
/** Leaves for a sign-in page of another service. The identity check comes first, because a redirect cannot ask for it. */
export async function leave(path: string): Promise<void> {
  const r = await fetch(`/api/v1${path}`, { credentials: "same-origin", redirect: "manual" });
  if (r.type !== "opaqueredirect" && !r.ok) { const code = ((await r.clone().json().catch(() => ({}))) as { code?: string }).code; if (code !== "step_up_required") return fail(r); if (!(await useStepUp.getState().ask())) return; }
  location.assign(`/api/v1${path}`);
}
