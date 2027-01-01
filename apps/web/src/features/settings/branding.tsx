"use client";
import { useState } from "react";
import { Button } from "@/design-system";
import { api, str } from "@/lib/api";
import { useAct, useApi } from "@/lib/session";

/** The office's own marks. The server draws them again as plain pictures, so nothing hidden in a file gets through. */
export function Branding() {
  const q = useApi<{ branding: { logo?: { key?: string } | null; favicon?: { key?: string } | null } | null }>("/themes"), { act, busy } = useAct(), [v, setV] = useState(0);
  const one = (k: "logo" | "favicon", title: string, help: string) => { const has = !!q.data?.branding?.[k]; return <div key={k} className="flex items-start gap-4"><div className="grid size-20 shrink-0 place-items-center rounded-md border bg-white p-2">{has ? <img src={`/api/v1/branding/${k}?v=${v}${str(q.data?.branding?.[k]?.key).slice(-8)}`} alt={`Current ${title.toLowerCase()}`} className="max-h-full max-w-full" /> : <span className="text-xs text-[#546273]">None</span>}</div><div className="min-w-0"><p className="font-medium">{title}</p><p className="mb-2 text-sm text-muted">{help}</p><div className="flex flex-wrap gap-2"><label className="relative inline-flex min-h-9 cursor-pointer items-center rounded-md border border-line-strong px-3 font-medium focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-[var(--focus)] hover:bg-surface-2">{has ? "Replace" : "Upload"}<input type="file" accept="image/png,image/jpeg,image/webp" className="absolute inset-0 cursor-pointer opacity-0" disabled={busy} aria-label={`Upload the ${title.toLowerCase()}`} onChange={(e) => { const x = e.target.files?.[0]; if (!x) return; const b = new FormData(); b.append("file", x); void act(() => api("POST", `/branding/${k}`, b), "Uploaded").then(() => setV(Date.now())); e.target.value = ""; }} /></label>{has && <Button look="quiet" onClick={() => void act(() => api("DELETE", `/branding/${k}`), "Removed")}>Remove</Button>}</div></div></div>; };
  return <div className="grid gap-6 sm:grid-cols-2">{one("logo", "Logo", "PNG, JPEG or WebP. Shown on the website, in the app and on documents.")}{one("favicon", "Browser icon", "A square picture.")}</div>;
}
