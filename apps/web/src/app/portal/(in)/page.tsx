"use client";
import Link from "next/link";
import { useT } from "@/components/portal";
import { str, type Rec } from "@/lib/api";
import { time } from "@/lib/format";
import { LinkButton, Loaded, PageHeader, Panel } from "@/components/ui";
import { useApi, useMe } from "@/lib/session";
type Overview = { number: string; full_name: string; profile_complete: boolean; active_applications: number; rejected_documents: number; passport_registered: boolean; missingDocuments: (string | Rec)[]; nextAppointment: Rec | null };
export default function PortalHome() {
  const q = useApi<Overview>("/portal/overview"), t = useT(), { view } = useMe();
  return <Loaded q={q}>{(o) => { const todo: [string, string][] = [...(!o.profile_complete ? [[t("Complete your details", "आफ्नो विवरण पूरा गर्नुहोस्"), "/portal/profile"] as [string, string]] : []), ...(o.rejected_documents ? [[t(`${o.rejected_documents} papers were not accepted. Add a better copy`, `${o.rejected_documents} कागजात स्वीकृत भएन। राम्रो प्रति थप्नुहोस्`), "/portal/documents"] as [string, string]] : []), ...o.missingDocuments.map((d): [string, string] => [`${t("Add", "थप्नुहोस्")}: ${typeof d === "string" ? d : str(d.name)}`, "/portal/documents"])];
    return <><PageHeader title={`${t("Hello", "नमस्ते")}, ${o.full_name.split(" ")[0] ?? ""}`} sub={`${t("Your number at the office", "कार्यालयमा तपाईंको नम्बर")}: ${o.number}`} /><div className="grid gap-5">{o.nextAppointment?.starts_at ? <section className="rounded-lg border-2 border-primary bg-surface p-5"><p className="text-muted">{t("Your next date", "तपाईंको अर्को मिति")}</p><p className="text-xl font-semibold">{str(o.nextAppointment.title)}</p><p>{time(o.nextAppointment.starts_at, view)}{o.nextAppointment.location ? ` · ${str(o.nextAppointment.location)}` : ""}</p></section> : null}
      <Panel title={t("What to do next", "अब के गर्ने")} flush>{todo.length ? <ul className="divide-y">{todo.map(([l, h]) => <li key={l}><Link href={h} className="flex min-h-12 items-center px-4 py-2 font-medium hover:bg-surface-2">{l}</Link></li>)}</ul> : <p className="p-4 text-muted">{o.active_applications ? t("Nothing is missing. The office contacts you about the next step.", "केही छुटेको छैन। अर्को चरणका लागि कार्यालयले सम्पर्क गर्नेछ।") : t("Your details are complete. Find a job and apply.", "विवरण पूरा छ। जागिर खोजेर आवेदन दिनुहोस्।")}</p>}</Panel>
      <div className="flex flex-wrap gap-3"><LinkButton look="primary" href="/jobs">{t("Find a job", "जागिर खोज्नुहोस्")}</LinkButton><LinkButton href="/portal/applications">{t("My applications", "मेरा आवेदन")} ({o.active_applications})</LinkButton></div>{!o.passport_registered && <p className="text-sm text-muted">{t("The office has not registered your passport yet.", "कार्यालयले तपाईंको राहदानी अझै दर्ता गरेको छैन।")}</p>}</div></>; }}</Loaded>;
}
