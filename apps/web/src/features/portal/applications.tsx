"use client";
import { useRouter, useSearchParams } from "next/navigation";
import { Part, Ticket, Title, going } from "./parts";
import { useT } from "./shell";
import { api, str, type Rec } from "@/lib/api";
import { Form, Button, Dialog, Empty, Field, LinkButton, Loaded, Note, Textarea } from "@/design-system";
import { useApi, useForm } from "@/lib/session";
export function Applications() {
  const q = useApi<{ items: Rec[] }>("/portal/applications"), t = useT(), sp = useSearchParams(), router = useRouter(), job = sp.get("apply");
  return <><Title action={<LinkButton look="primary" href="/jobs">{t("Find a job", "जागिर खोज्नुहोस्")}</LinkButton>}>{t("Your jobs", "तपाईंका जागिर")}</Title><Loaded q={q}>{(d) => { const live = d.items.filter(going), rest = d.items.filter((a) => !going(a)), list = (x: Rec[]) => <ul className="grid gap-3">{x.map((a) => <li key={str(a.id)}><Ticket a={a} /></li>)}</ul>; return d.items.length ? <>{list(live)}{rest.length > 0 && <Part title={t("Finished", "सकिएका")}><div className="pt-3">{list(rest)}</div></Part>}</> : <Empty title={t("No applications yet", "अहिलेसम्म आवेदन छैन")} action={<LinkButton look="primary" href="/jobs">{t("See open jobs", "खुला जागिर हेर्नुहोस्")}</LinkButton>} />; }}</Loaded>{job && <Apply id={job} title={sp.get("title") ?? ""} close={() => router.replace("/portal/applications")} />}</>;
}
function Apply({ id, title, close }: { id: string; title: string; close: () => void }) {
  const t = useT(), router = useRouter(), f = useForm({ note: "" }, (v) => api("POST", "/portal/applications", { vacancyId: id, note: v.note || null }), t("Application sent", "आवेदन पठाइयो"), (r) => router.replace(`/portal/applications/${str((r as Rec).id)}`));
  return <Dialog open onClose={close} title={`${t("Apply", "आवेदन")}: ${title}`} description={t("The office sees your details and your papers.", "कार्यालयले तपाईंको विवरण र कागजात देख्नेछ।")}><Form className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<Field label={t("Anything the office should know", "कार्यालयले जान्नुपर्ने कुरा")} error={f.errors.note}><Textarea value={f.v.note} onChange={(e) => f.set("note", e.target.value)} /></Field><div className="flex justify-end gap-2"><Button onClick={close}>{t("Cancel", "रद्द")}</Button><Button type="submit" look="primary" busy={f.busy}>{t("Send application", "आवेदन पठाउनुहोस्")}</Button></div></Form></Dialog>;
}
