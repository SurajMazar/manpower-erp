"use client";
import { Bars, X } from "@/design-system/icons";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import { api } from "@/lib/api";
import type { Lang } from "@/lib/format";
import { useForm } from "@/lib/session";
import { Captcha } from "./auth";
import { Form, Button, Field, Input, LinkButton, Note, Textarea, cn } from "@/design-system";
export function SiteNav({ links, lang, apply, signIn }: { links: [string, string][]; lang: Lang; apply: string; signIn: string }) {
  const path = usePathname(), router = useRouter(), [open, setOpen] = useState(false); useEffect(() => setOpen(false), [path]);
  const flip = () => { document.cookie = `lang=${lang === "ne" ? "en" : "ne"};path=/;max-age=31536000;samesite=lax`; router.refresh(); };
  const list = links.map(([href, label]) => <Link key={href} href={href} aria-current={path === href || (href !== "/" && path.startsWith(`${href}/`)) ? "page" : undefined} className="flex min-h-11 items-center rounded-md px-3 font-medium hover:bg-surface-2 aria-[current=page]:text-primary-text">{label}</Link>);
  return <><nav aria-label={lang === "ne" ? "मुख्य" : "Main"} className="hidden lg:flex">{list}</nav><div className="flex items-center gap-2"><button type="button" onClick={flip} lang={lang === "ne" ? "en" : "ne"} className="min-h-11 rounded-md px-3 font-medium hover:bg-surface-2">{lang === "ne" ? "English" : "नेपाली"}</button><LinkButton href="/portal/login" className="max-sm:hidden">{signIn}</LinkButton><button type="button" aria-expanded={open} aria-controls="site-menu" aria-label={lang === "ne" ? "मेनु" : "Bars"} className="grid size-11 place-items-center rounded-md hover:bg-surface-2 lg:hidden" onClick={() => setOpen(!open)}>{open ? <X className="size-5" /> : <Bars className="size-5" />}</button></div><div id="site-menu" className={cn("w-full border-t pt-2 pb-3 lg:hidden", !open && "hidden")}>{list}<div className="mt-2 grid gap-2 px-3 sm:hidden"><LinkButton href="/portal/login">{signIn}</LinkButton><LinkButton href="/portal/register" look="primary">{apply}</LinkButton></div></div></>;
}
export function ContactForm({ lang }: { lang: Lang }) {
  const t = (en: string, ne: string) => (lang === "ne" ? ne : en), [sent, setSent] = useState(false), f = useForm({ name: "", contact: "", subject: "", message: "", captcha: "" }, (v) => api("POST", "/public/contact", { name: v.name, contact: v.contact, subject: v.subject, message: v.message, ...(v.captcha ? { captcha: v.captcha } : {}) }, { quiet401: true }), undefined, () => setSent(true));
  if (sent) return <Note tone="ok">{t("Thank you. Your message reached the office. They answer by phone or email.", "धन्यवाद। तपाईंको सन्देश कार्यालयमा पुग्यो। उहाँहरूले फोन वा इमेलबाट जवाफ दिनुहुनेछ।")}</Note>;
  return <Form className="grid gap-4" onSubmit={() => void f.submit()}>{f.error && <Note tone="danger">{f.error}</Note>}<div className="grid gap-4 sm:grid-cols-2"><Field label={t("Your name", "तपाईंको नाम")} required error={f.errors.name}><Input autoComplete="name" value={f.v.name} onChange={(e) => f.set("name", e.target.value)} /></Field><Field label={t("Phone or email", "फोन वा इमेल")} required error={f.errors.contact}><Input value={f.v.contact} onChange={(e) => f.set("contact", e.target.value)} /></Field></div><Field label={t("Subject", "विषय")} required error={f.errors.subject}><Input value={f.v.subject} onChange={(e) => f.set("subject", e.target.value)} /></Field><Field label={t("Message", "सन्देश")} required error={f.errors.message} help={t("Do not send passport numbers here.", "यहाँ राहदानी नम्बर नपठाउनुहोस्।")}><Textarea rows={6} value={f.v.message} onChange={(e) => f.set("message", e.target.value)} /></Field><Captcha onToken={(c) => f.set("captcha", c)} /><Button type="submit" look="primary" busy={f.busy} className="justify-self-start">{t("Send message", "सन्देश पठाउनुहोस्")}</Button></Form>;
}
