"use client";
import { api, type Rec } from "@/lib/api";
import { toast } from "@/design-system";
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
/** Asks the worker to make the file, waits for it and starts the download. Long exports stay available on the Exports page. */
export async function exportReport(report: string, format: "csv" | "xlsx" | "pdf", params: Rec): Promise<void> {
  const { id } = await api<{ id: string }>("POST", "/exports", { report, format, params }); toast("The file is being made", "info");
  for (let i = 0; i < 40; i++) {
    await wait(i < 5 ? 500 : 1500); const list = await api<{ items: { id: string; status: string; error: string | null }[] }>("GET", "/exports"), e = list.items.find((x) => x.id === id);
    if (e?.status === "done") { const r = await api<{ url: string }>("POST", `/exports/${id}/access`); location.assign(r.url); return; }
    if (e?.status === "failed") { toast(e.error ?? "The file could not be made", "danger"); return; }
  }
  toast("This one takes longer. You will find it under Exports", "info");
}
