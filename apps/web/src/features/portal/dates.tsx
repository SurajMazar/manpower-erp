"use client";
import { Empty, Loaded } from "@/design-system";
import type { Rec } from "@/lib/api";
import { str } from "@/lib/api";
import { useApi } from "@/lib/session";
import { Leaf, Part, Title } from "./parts";
import { useT } from "./shell";
export function Dates() {
  const q = useApi<{ items: Rec[] }>("/portal/appointments"), t = useT(), now = Date.now(), past = (x: Rec) => new Date(str(x.starts_at)).getTime() < now;
  const list = (items: Rec[]) => <ul className="divide-y">{items.map((x) => <li key={`${str(x.kind)}${str(x.starts_at)}`} className="py-5"><Leaf x={x} /></li>)}</ul>;
  return <><Title sub={t("All times are Nepal time.", "सबै समय नेपालको हो।")}>{t("Your dates", "तपाईंका मिति")}</Title><Loaded q={q}>{(d) => { const next = d.items.filter((x) => !past(x)), old = d.items.filter(past); return d.items.length ? <>{next.length ? <div className="border-t-2 border-ink">{list(next)}</div> : <p className="border-y py-5 text-muted">{t("Nothing is planned right now.", "अहिले केही तोकिएको छैन।")}</p>}{old.length > 0 && <Part title={t("Already over", "सकिएका")}>{list(old)}</Part>}</> : <Empty title={t("No dates yet", "अहिले कुनै मिति छैन")}>{t("Interviews, medical checks and visa dates appear here.", "अन्तर्वार्ता, स्वास्थ्य परीक्षण र भिसाका मिति यहाँ देखिन्छन्।")}</Empty>; }}</Loaded></>;
}
