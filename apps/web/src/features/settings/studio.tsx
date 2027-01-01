"use client";
import { ColorPicker, Segmented, Slider } from "antd";
import { useRouter, useSearchParams } from "next/navigation";
import { useState } from "react";
import { Button, Empty, Field, Form, Input, LinkButton, Loaded, Note, PageHeader, confirm } from "@/design-system";
import { Moon, Save, Sun } from "@/design-system/icons";
import { complete, contrast, type Tokens } from "@/design-system/theme/theme";
import { api, str, type Rec } from "@/lib/api";
import { useApi, useForm } from "@/lib/session";
import type { DesignList } from "./designs";
import { Preview, type Scene } from "./preview";

type Start = { id?: string; name: string; tokens: Tokens };
/** One screen for a design: the few choices on the left, and what they do on the right. */
export function StudioPage() {
  const sp = useSearchParams(), q = useApi<DesignList>("/themes", { stale: 60_000 }), org = useApi("/organization");
  return <Loaded q={q}>{(d) => { const own = d.items.find((t) => t.id === (sp.get("id") ?? sp.get("copy"))), pre = d.presets[Number(sp.get("from") ?? 0)];
    const start: Start | null = own ? { ...(sp.get("id") && own.status === "draft" ? { id: own.id, name: own.name } : { name: `${own.name} copy`.slice(0, 60) }), tokens: complete(own.tokens) } : !sp.get("id") && !sp.get("copy") && pre ? { name: pre.name, tokens: complete(pre.tokens) } : null;
    return start ? <Studio key={start.id ?? "new"} start={start} office={str(org.data?.name) || "Your company"} /> : <Empty title="This design does not exist any more" action={<LinkButton href="/app/settings?tab=look">All designs</LinkButton>} />; }}</Loaded>;
}
const HEX = /^#[0-9a-f]{6}$/i;
function Studio({ start, office }: { start: Start; office: string }) {
  const router = useRouter(), [scene, setScene] = useState<Scene>("work"), [dark, setDark] = useState(false);
  const save = (v: { name: string; tokens: Tokens }) => api<Rec | undefined>(start.id ? "PATCH" : "POST", start.id ? `/themes/${start.id}` : "/themes", v).then((r) => start.id ?? str(r?.id));
  const f = useForm({ name: start.name, tokens: start.tokens }, save, "Draft saved", (id) => { if (!start.id) router.replace(`/app/settings/design?id=${String(id)}`); }), t = f.v.tokens, set = (n: Partial<Tokens>) => f.set("tokens", { ...t, ...n });
  const colour = (k: "primary" | "accent", label: string, help: string) => <Field label={label} help={help} error={f.errors[k]}><div className="flex gap-2"><ColorPicker value={HEX.test(t[k]) ? t[k] : "#000000"} disabledAlpha format="hex" onChange={(c) => set({ [k]: c.toHexString().slice(0, 7) })} /><Input aria-label={`${label}, as a code`} className="num" value={t[k]} onChange={(x) => set({ [k]: x.target.value.trim() })} /></div></Field>;
  const choice = (k: "sidebar" | "density" | "nav" | "mode" | "font", label: string, options: [string, string][]) => <Field label={label} error={f.errors[k]}><Segmented block aria-label={label} value={t[k]} onChange={(v) => set({ [k]: v })} options={options.map(([value, l]) => ({ value, label: l }))} /></Field>;
  const weak = HEX.test(t.primary) && contrast(t.primary, "#ffffff") < 4.5, shown = complete(t);
  return <><PageHeader back={{ href: "/app/settings?tab=look", label: "Designs" }} title={f.v.name || "New design"} sub="Nobody else sees this before you publish it." actions={<><Button onClick={() => f.setV({ name: f.v.name, tokens: start.tokens })}>Reset</Button><Button icon={<Save />} busy={f.busy} look={start.id ? "plain" : "primary"} onClick={() => void f.submit()}>Save draft</Button>{start.id && <Button look="primary" onClick={() => confirm({ title: `Use “${f.v.name}” for everyone?`, text: "It is saved first. The website and the staff application change at once, and you can undo it.", action: "Save and publish", run: async () => { await save(f.v); await api("POST", `/themes/${start.id ?? ""}/publish`); location.assign("/app/settings?tab=look"); } })}>Publish</Button>}</>} />
    <div className="grid items-start gap-x-8 gap-y-6 xl:grid-cols-[19rem_minmax(0,1fr)]">
      <Form label="Design" className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<Field label="Name" required error={f.errors.name}><Input value={f.v.name} onChange={(x) => f.set("name", x.target.value)} /></Field>{colour("primary", "Main colour", "Buttons, links and the chosen row")}{weak && <p className="-mt-2 text-sm text-warn">White text is hard to read on this. Buttons get dark text and links a darker shade.</p>}{colour("accent", "Second colour", "Progress and the travel leg")}{choice("sidebar", "Menu", [["brand", "Main colour"], ["dark", "Dark"], ["light", "Light"]])}{choice("nav", "Menu spacing", [["comfortable", "Roomy"], ["compact", "Tight"]])}{choice("density", "Rows in lists", [["comfortable", "Roomy"], ["standard", "Normal"], ["compact", "Tight"]])}{choice("font", "Typeface", [["plex", "Plex"], ["inter", "Inter"], ["noto", "Noto"], ["system", "Device"]])}<Field label={`Text size, ${t.fontSize} pixels`} error={f.errors.fontSize}><Slider min={13} max={16} marks={{ 13: "13", 14: "14", 15: "15", 16: "16" }} ariaLabelForHandle="Text size" value={t.fontSize} onChange={(x) => set({ fontSize: x })} /></Field><Field label={`Corners, ${t.radius} pixels`} error={f.errors.radius}><Slider min={0} max={16} ariaLabelForHandle="Corner radius" value={t.radius} onChange={(x) => set({ radius: x })} /></Field>{choice("mode", "People start in", [["light", "Light"], ["dark", "Dark"], ["system", "Device"]])}<p className="text-sm text-muted">Everyone can choose light or dark, row height and contrast for themselves. Their choice wins.</p></Form>
      <div className="min-w-0 xl:sticky xl:top-16"><div className="mb-3 flex flex-wrap items-center justify-between gap-2"><Segmented aria-label="Sample page" value={scene} onChange={setScene} options={[{ value: "work", label: "A list" }, { value: "form", label: "A form" }, { value: "site", label: "Website" }, { value: "signin", label: "Sign-in" }]} /><Segmented aria-label="Light or dark" value={dark ? "d" : "l"} onChange={(x) => setDark(x === "d")} options={[{ value: "l", label: "Light", icon: <Sun /> }, { value: "d", label: "Dark", icon: <Moon /> }]} /></div><Preview t={shown} dark={dark} scene={scene} name={office} /><p className="mt-2 text-sm text-muted">Sample pages with invented names.</p></div></div></>;
}
