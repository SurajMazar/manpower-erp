"use client";
import { FieldInput, toBody } from "@/components/fields";
import { useT } from "@/components/portal";
import { api, str, type Rec } from "@/lib/api";
import { date, words } from "@/lib/format";
import { Form, Button, Field, KeyValue, Loaded, Note, PageHeader, Panel } from "@/design-system";
import { useApi, useForm, useMe, type FieldDef } from "@/lib/session";
type Profile = Rec & { fields: FieldDef[] };
const NE: Record<string, string> = { name_ne: "नेपालीमा नाम", phone: "फोन", address: "ठेगाना", district: "जिल्ला", province: "प्रदेश", emergency_name: "आपत्कालीन सम्पर्क व्यक्ति", emergency_phone: "आपत्कालीन फोन", education: "शिक्षा", experience_years: "अनुभव (वर्ष)", skills: "सीप", languages: "भाषा", preferred_countries: "रोजेका देश" };
export default function ProfilePage() { const q = useApi<Profile>("/portal/profile"), t = useT(); return <><PageHeader title={t("My details", "मेरो विवरण")} /><Loaded q={q}>{(p) => <Editor key={str(p.version)} p={p} />}</Loaded></>; }
function Editor({ p }: { p: Profile }) {
  const t = useT(), { view } = useMe(), f = useForm<Rec>(Object.fromEntries(p.fields.map((d) => [d.name, p[d.name]])), (v) => api("PATCH", "/portal/profile", toBody(p.fields, v)), t("Saved", "सुरक्षित भयो"));
  return <div className="grid gap-5"><Panel title={t("As in your passport", "राहदानीअनुसार")}><KeyValue wide items={[[t("Name", "नाम"), str(p.full_name)], [t("Date of birth", "जन्म मिति"), date(p.date_of_birth, view)], [t("Gender", "लिङ्ग"), words(p.gender)], [t("Email", "इमेल"), str(p.email)], [t("Number", "नम्बर"), str(p.number)]]} /><p className="mt-3 text-sm text-muted">{t("Is something wrong here? Ask the office to correct it.", "यहाँ केही गलत छ? सच्याउन कार्यालयलाई भन्नुहोस्।")}</p></Panel><Panel><Form className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<div className="grid gap-4 sm:grid-cols-2">{p.fields.map((d) => <Field key={d.name} label={view.lang === "ne" ? (NE[d.name] ?? d.label) : d.label} required={d.required} help={d.help ?? undefined} error={f.errors[d.name]} className={d.kind === "long_text" ? "sm:col-span-2" : ""}><FieldInput def={d} value={f.v[d.name]} all={f.v} onChange={(v) => f.set(d.name, v)} /></Field>)}</div><Button type="submit" look="primary" busy={f.busy} className="justify-self-start">{t("Save", "सुरक्षित गर्नुहोस्")}</Button></Form></Panel></div>;
}
