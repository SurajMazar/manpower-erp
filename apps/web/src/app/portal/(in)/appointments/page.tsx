"use client";
import { useT } from "@/components/portal";
import { str, type Rec } from "@/lib/api";
import { time, words } from "@/lib/format";
import { Badge, Empty, Loaded, PageHeader, Panel } from "@/components/ui";
import { useApi, useMe } from "@/lib/session";
export default function Dates() {
  const q = useApi<{ items: Rec[] }>("/portal/appointments"), t = useT(), { view } = useMe(), now = new Date().toISOString();
  return <><PageHeader title={t("Dates", "मितिहरू")} sub={t("Times are Nepal time.", "समय नेपालको हो।")} /><Panel flush><Loaded q={q}>{(d) => d.items.length ? <ul className="divide-y">{d.items.map((x, i) => <li key={i} className={`px-4 py-3 ${str(x.starts_at) < now ? "text-muted" : ""}`}><p className="font-medium">{str(x.title)} <Badge>{words(x.status)}</Badge></p><p>{time(x.starts_at, view)}{x.location ? ` · ${str(x.location)}` : ""}</p>{/^https:\/\//.test(str(x.meeting_url)) && <a className="text-primary-text underline" href={str(x.meeting_url)} target="_blank" rel="noopener noreferrer">{t("Open the video call", "भिडियो कल खोल्नुहोस्")}</a>}</li>)}</ul> : <Empty title={t("No dates yet", "अहिले कुनै मिति छैन")}>{t("Interviews, medical checks and visa dates appear here.", "अन्तर्वार्ता, स्वास्थ्य परीक्षण र भिसाका मिति यहाँ देखिन्छन्।")}</Empty>}</Loaded></Panel></>;
}
