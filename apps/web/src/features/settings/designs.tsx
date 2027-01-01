"use client";
import { useRouter } from "next/navigation";
import { Button, Empty, LinkButton, Loaded, Menu, Status, confirm } from "@/design-system";
import { Pencil } from "@/design-system/icons";
import { complete, type Tokens } from "@/design-system/theme/theme";
import { api } from "@/lib/api";
import { time } from "@/lib/format";
import { useAct, useApi, useMe } from "@/lib/session";
import { Swatch } from "./preview";

export type Design = { id: string; name: string; tokens: Tokens; status: string; published_at: string | null; updated_at: string };
export type DesignList = { presets: { name: string; tokens: Tokens }[]; items: Design[] };
/** The design in use, the ones being worked on, and five to start from. */
export function Designs() {
  const q = useApi<DesignList>("/themes"), { act } = useAct(), { view } = useMe(), router = useRouter();
  const publish = (t: Design) => confirm({ title: `Use “${t.name}” for everyone?`, text: "The website and the staff application change at once. You can undo it.", action: "Publish", run: async () => { await api("POST", `/themes/${t.id}/publish`); location.reload(); } });
  return <Loaded q={q}>{(d) => { const live = d.items.find((t) => t.status === "published"), rest = d.items.filter((t) => t.status !== "published"); return <div className="grid gap-8">
    <section className="grid overflow-hidden rounded-md border sm:grid-cols-[18rem_minmax(0,1fr)]"><Swatch t={complete(live?.tokens ?? d.presets[0]?.tokens)} /><div className="flex flex-wrap items-center justify-between gap-3 p-4 max-sm:border-t"><div><p className="text-lg font-semibold">{live?.name ?? d.presets[0]?.name}</p><Status tone="ok">In use{live?.published_at ? ` since ${time(live.published_at, view)}` : ", as delivered"}</Status></div><div className="flex flex-wrap gap-2"><LinkButton href={live ? `/app/settings/design?copy=${live.id}` : "/app/settings/design?from=0"} icon={<Pencil />}>Change it</LinkButton>{live && <Button onClick={() => confirm({ title: "Go back to the design before?", text: `“${live.name}” becomes a draft again.`, action: "Go back", run: async () => { await api("POST", "/themes/rollback"); location.reload(); } })}>Undo the last publication</Button>}</div></div></section>
    <section><h3 className="mb-2 border-b pb-2 font-semibold">Drafts and earlier designs</h3>{rest.length ? <ul className="divide-y">{rest.map((t) => <li key={t.id} className="flex flex-wrap items-center gap-x-4 gap-y-2 py-2.5"><span className="flex" aria-hidden><span className="size-7" style={{ background: t.tokens.primary }} /><span className="h-7 w-3" style={{ background: t.tokens.accent }} /></span><div className="min-w-0 flex-1"><p className="font-medium">{t.name}</p><p className="text-sm text-muted">{t.status === "previous" ? "In use before the current one" : `Draft, last changed ${time(t.updated_at, view)}`}</p></div>{t.status === "draft" && <LinkButton small href={`/app/settings/design?id=${t.id}`}>Edit</LinkButton>}<Button small onClick={() => publish(t)}>Publish</Button><Menu label={`More for ${t.name}`} items={[{ label: "Make a copy", onSelect: () => router.push(`/app/settings/design?copy=${t.id}`) }, ...(t.status === "draft" ? [{ label: "Delete", danger: true, onSelect: () => confirm({ title: `Delete the draft “${t.name}”?`, action: "Delete", danger: true, run: async () => { await act(() => api("DELETE", `/themes/${t.id}`), "Deleted"); } }) }] : [])]} /></li>)}</ul> : <Empty title="No drafts">Start from one of the designs below and save it with your colours.</Empty>}</section>
    <section><h3 className="mb-3 border-b pb-2 font-semibold">Start from a design</h3><ul className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-5">{d.presets.map((p, i) => <li key={p.name}><button type="button" onClick={() => router.push(`/app/settings/design?from=${i}`)} className="w-full overflow-hidden rounded-md border text-start hover:border-line-strong"><Swatch t={complete(p.tokens)} /><span className="block border-t px-3 py-2 font-medium">{p.name}</span></button></li>)}</ul></section></div>; }}</Loaded>;
}
