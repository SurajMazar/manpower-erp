"use client";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useT } from "@/components/portal";
import { api, str, type Rec } from "@/lib/api";
import { country } from "@/lib/countries";
import { date } from "@/lib/format";
import { Form, Badge, Button, Dialog, Empty, Field, LinkButton, Loaded, Note, PageHeader, Panel, Textarea } from "@/design-system";
import { useApi, useForm, useMe } from "@/lib/session";
const stageTone = (k: unknown) => (k === "deployed" || k === "selected" ? "ok" : k === "rejected" ? "danger" : k === "withdrawn" ? "muted" : "info");
export default function Applications() {
  const q = useApi<{ items: Rec[] }>("/portal/applications"), t = useT(), { view } = useMe(), sp = useSearchParams(), router = useRouter(), job = sp.get("apply");
  return <><PageHeader title={t("Applications", "आवेदन")} actions={<LinkButton look="primary" href="/jobs">{t("Find a job", "जागिर खोज्नुहोस्")}</LinkButton>} /><Panel flush><Loaded q={q}>{(d) => d.items.length ? <ul className="divide-y">{d.items.map((a) => <li key={str(a.id)} className="relative flex flex-wrap items-center justify-between gap-2 px-4 py-4 hover:bg-surface-2"><div><Link href={`/portal/applications/${str(a.id)}`} className="font-semibold after:absolute after:inset-0">{view.lang === "ne" && a.title_ne ? str(a.title_ne) : str(a.title)}</Link><p className="text-muted">{country(str(a.country), view.lang)} · {str(a.number)} · {date(a.created_at, view)}</p></div><Badge tone={stageTone(a.stage_kind)}>{str(a.stage)}</Badge></li>)}</ul> : <Empty title={t("No applications yet", "अहिलेसम्म आवेदन छैन")} action={<LinkButton look="primary" href="/jobs">{t("See open jobs", "खुला जागिर हेर्नुहोस्")}</LinkButton>} />}</Loaded></Panel>{job && <Apply id={job} title={sp.get("title") ?? ""} close={() => router.replace("/portal/applications")} />}</>;
}
function Apply({ id, title, close }: { id: string; title: string; close: () => void }) {
  const t = useT(), router = useRouter(), f = useForm({ note: "" }, (v) => api("POST", "/portal/applications", { vacancyId: id, note: v.note || null }), t("Application sent", "आवेदन पठाइयो"), (r) => router.replace(`/portal/applications/${str((r as Rec).id)}`));
  return <Dialog open onClose={close} title={`${t("Apply", "आवेदन")}: ${title}`} description={t("The office sees your details and your papers.", "कार्यालयले तपाईंको विवरण र कागजात देख्नेछ।")}><Form className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<Field label={t("Anything the office should know", "कार्यालयले जान्नुपर्ने कुरा")} error={f.errors.note}><Textarea value={f.v.note} onChange={(e) => f.set("note", e.target.value)} /></Field><div className="flex justify-end gap-2"><Button onClick={close}>{t("Cancel", "रद्द")}</Button><Button type="submit" look="primary" busy={f.busy}>{t("Send application", "आवेदन पठाउनुहोस्")}</Button></div></Form></Dialog>;
}
