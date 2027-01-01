"use client";
import Link from "next/link";
import Script from "next/script";
import { useSearchParams } from "next/navigation";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ApiError, api, setCsrf, str, type Rec } from "@/lib/api";
import { bsLong } from "@/lib/calendar";
import { today, type Lang } from "@/lib/format";
import { useApi } from "@/lib/session";
import { Form, Button, Field, Input, LinkButton, Note, cn } from "@/design-system";
import { LEG_BG, LEG_NAME, LEG_NE } from "@/design-system/patterns/legs";
import { LEGS } from "@/design-system/tokens";

export const PASSWORD_HELP = "At least 12 characters. A few unrelated words work well.";
export const fault = (e: unknown) => (e instanceof ApiError ? (Object.values(e.fields)[0] ?? e.message) : "This did not work. Try again");
export const fields = (e: unknown) => (e instanceof ApiError ? e.fields : {});
type Turnstile = { render: (el: HTMLElement, o: Rec) => string; reset: (id?: string) => void };
/** Shown only when the server has a CAPTCHA provider configured. */
export function Captcha({ onToken }: { onToken: (t: string) => void }) {
  const key = useApi<{ captchaSiteKey: string | null }>("/auth/options", { stale: 600_000 }).data?.captchaSiteKey, box = useRef<HTMLDivElement>(null), [ready, setReady] = useState(false);
  useEffect(() => { const t = (window as unknown as { turnstile?: Turnstile }).turnstile; if (ready && key && box.current && t && !box.current.childElementCount) t.render(box.current, { sitekey: key, callback: onToken }); }, [ready, key, onToken]);
  return key ? <><Script src="https://challenges.cloudflare.com/turnstile/v0/api.js" onReady={() => setReady(true)} /><div ref={box} /></> : null;
}
/** The way in. Staff see the office calendar on the wall, candidates see the journey that starts here. */
export function AuthFrame({ title, sub, children, wide, home = "/", portal, lang = "en" }: { title: string; sub?: ReactNode; children: ReactNode; wide?: boolean; home?: string; portal?: boolean; lang?: Lang }) {
  const s = useApi<{ name: string; name_ne: string | null; branding: { logo: unknown } }>("/public/site", { stale: 600_000 }).data, name = (lang === "ne" && s?.name_ne) || s?.name || "\u00a0";
  return <div lang={lang} className="site-page grid min-h-dvh max-lg:grid-rows-[auto_1fr] lg:grid-cols-[minmax(0,4fr)_minmax(0,6fr)]"><div className="flex flex-col justify-between gap-10 bg-side px-5 py-4 text-side-ink lg:p-10"><Link href={home} className="flex min-h-11 items-center gap-2.5 self-start text-xl leading-tight font-semibold">{ }{s?.branding.logo ? <img src="/api/v1/branding/logo" alt="" className="h-9 max-w-32 rounded-sm bg-white object-contain p-0.5" /> : null}{name}</Link><div className="max-lg:hidden">{portal ? <JourneyList lang={lang} /> : <WallCalendar />}</div></div>
    <main className="grid content-start justify-items-center px-5 py-10 lg:content-center"><div className={cn("w-full", wide ? "max-w-xl" : "max-w-sm")}><h1 className="title">{title}</h1>{sub && <div className="mt-2 text-muted">{sub}</div>}<div className="mt-7">{children}</div></div></main></div>;
}
const JourneyList = ({ lang }: { lang: Lang }) => <ol className="grid gap-5">{LEGS.map((l, i) => <li key={l} className="flex items-center gap-4 text-xl font-semibold"><span aria-hidden className={cn("h-2 w-12", LEG_BG[l])} style={{ width: `${3 + i * 1.5}rem` }} />{lang === "ne" ? LEG_NE[l] : LEG_NAME[l]}</li>)}</ol>;
// Not every browser knows the Nepali names of the days.
const DAYS_NE = ["आइतबार", "सोमबार", "मंगलबार", "बुधबार", "बिहीबार", "शुक्रबार", "शनिबार"];
/** Today in both calendars, the larger one in the calendar the office lives by. Drawn in the browser, so it is never a cached yesterday. */
function WallCalendar() {
  const [day, setDay] = useState(""); useEffect(() => setDay(today()), []);
  const [d = "", month = "", year = ""] = day ? bsLong(day, "ne").split(" ") : [];
  return <div className="min-h-64">{day && <><p lang="ne" className="text-3xl font-semibold">{DAYS_NE[new Date(`${day}T00:00:00Z`).getUTCDay()]}</p><p lang="ne" className="flap text-[11rem] leading-[1.05] font-semibold tracking-tight">{d}</p><p lang="ne" className="text-3xl font-semibold">{month} {year}</p><p className="mt-2 text-side-muted">{new Intl.DateTimeFormat("en-GB", { weekday: "long", day: "numeric", month: "long", year: "numeric", timeZone: "UTC" }).format(new Date(`${day}T00:00:00Z`))}</p></>}</div>;
}
/** Secrets arrive after the # so they never reach a server log or a referrer header. */
/** The secret part of a link from an email. It leaves the address bar at once, and is kept here in case the page draws again. */
let secret = "";
export function useHash(): URLSearchParams | null { const [h, setH] = useState<URLSearchParams | null>(null); useEffect(() => { const raw = location.hash.slice(1); if (raw) { secret = raw; history.replaceState(null, "", location.pathname + location.search); } setH(new URLSearchParams(secret.includes("=") ? secret : `token=${secret}`)); }, []); return h; }
const safeNext = (n: string | null, base: string) => (n && /^\/(app|portal)(\/|\?|$)/.test(n) ? n : base);

type Step = { next: string; challenge?: string; secret?: string; url?: string; methods?: string[]; recoveryCodes?: string[]; csrf?: string };
export function LoginForm({ portal, lang = "en" }: { portal: boolean; lang?: Lang }) {
  const t = (en: string, ne: string) => (lang === "ne" ? ne : en);
  const params = useSearchParams(), hash = useHash(), to = safeNext(params.get("next"), portal ? "/portal" : "/app");
  const [email, setEmail] = useState(""), [password, setPassword] = useState(""), [captcha, setCaptcha] = useState(""), [error, setError] = useState(params.get("error") ?? ""), [busy, setBusy] = useState(false), [step, setStep] = useState<Step | null>(null), [code, setCode] = useState(""), [method, setMethod] = useState("totp"), [info, setInfo] = useState(""), [picture, setPicture] = useState("");
  const oidc = useApi<{ oidc: string | null }>("/auth/options", { stale: 600_000 }).data?.oidc;
  useEffect(() => { if (hash?.get("challenge")) setStep({ next: hash.get("secret") ? "mfa_enroll" : "mfa", challenge: str(hash.get("challenge")), secret: hash.get("secret") ?? "", methods: ["totp", "recovery"] }); }, [hash]);
  useEffect(() => { if (!step?.url) return; void import("./qr").then(async (m) => setPicture(await m.qr(step.url ?? ""))); }, [step]);
  const done = (s: Step) => { if (s.csrf) setCsrf(s.csrf); if (s.recoveryCodes?.length) setStep(s); else if (s.next === "done") location.assign(to); else { setStep(s); setCode(""); } };
  const run = async (path: string, body: Rec) => { setBusy(true); setError(""); try { done(await api<Step>("POST", path, body, { quiet401: true })); } catch (x) { setError(fault(x)); } finally { setBusy(false); } };
  if (step?.recoveryCodes?.length) return <RecoveryCodes codes={step.recoveryCodes} done={() => location.assign(to)} />;
  if (step?.challenge) return <Form className="grid gap-4" onSubmit={() => void run("/auth/mfa", { challenge: step.challenge, code: code.trim(), ...(step.next === "mfa" ? { method } : {}) })}>
    {step.next === "mfa_enroll" ? <><p>Your account needs a second factor. Scan this with an authenticator app, then enter the code it shows.</p>{picture && <div className="w-44 rounded-md bg-white p-2" role="img" aria-label="QR code for your authenticator app" dangerouslySetInnerHTML={{ __html: picture }} />}<div><p className="text-sm text-muted">Or enter this key by hand</p><code className="num mt-1 block rounded-md bg-surface-2 px-3 py-2 tracking-wider [overflow-wrap:anywhere]">{step.secret?.match(/.{1,4}/g)?.join(" ")}</code></div></> : <p className="text-muted">{method === "totp" ? "Open your authenticator app and enter the current code." : method === "email" ? "Enter the code we sent to your email address." : "Enter one of the recovery codes you saved. Each works once."}</p>}
    <Field label={method === "recovery" ? "Recovery code" : "6-digit code"} required error={error}><Input autoFocus autoComplete="one-time-code" inputMode={method === "recovery" ? "text" : "numeric"} value={code} onChange={(e) => setCode(e.target.value)} className="num text-lg tracking-widest" /></Field>{info && <Note>{info}</Note>}
    <Button type="submit" look="primary" busy={busy}>Continue</Button>
    {step.next === "mfa" && <div className="flex flex-wrap gap-x-4 text-sm">{method !== "totp" && <button type="button" className="min-h-8 text-primary-text underline" onClick={() => { setMethod("totp"); setCode(""); setError(""); }}>Use the authenticator app</button>}{method !== "recovery" && <button type="button" className="min-h-8 text-primary-text underline" onClick={() => { setMethod("recovery"); setCode(""); setError(""); }}>Use a recovery code</button>}{step.methods?.includes("email") && method !== "email" && <button type="button" className="min-h-8 text-primary-text underline" onClick={() => void (async () => { try { await api("POST", "/auth/mfa/email", { challenge: step.challenge }, { quiet401: true }); setMethod("email"); setInfo("A code is on its way. It works for 10 minutes."); } catch (x) { setError(fault(x)); } })()}>Send a code by email</button>}</div>}
  </Form>;
  return <Form className="grid gap-4" onSubmit={() => void run("/auth/login", { email, password, portal, ...(captcha ? { captcha } : {}) })}>{error && <Note tone="danger">{error}</Note>}<Field label={t("Email", "इमेल")} required><Input type="email" autoComplete="username" required value={email} onChange={(e) => setEmail(e.target.value)} /></Field><Field label={t("Password", "पासवर्ड")} required><Input type="password" autoComplete="current-password" required value={password} onChange={(e) => setPassword(e.target.value)} /></Field><Captcha onToken={setCaptcha} /><Button type="submit" look="primary" busy={busy}>{t("Sign in", "लगइन गर्नुहोस्")}</Button>{!portal && oidc && <LinkButton href="/api/v1/auth/oidc/start">Sign in with {oidc}</LinkButton>}<div className="flex flex-wrap justify-between gap-x-4"><Link href={portal ? "/forgot?portal=1" : "/forgot"} className="inline-flex min-h-11 items-center text-primary-text underline">{t("Forgot your password?", "पासवर्ड बिर्सनुभयो?")}</Link>{portal ? <Link href="/portal/register" className="inline-flex min-h-11 items-center text-primary-text underline">{t("Create an account", "खाता खोल्नुहोस्")}</Link> : <Link href="/portal/login" className="inline-flex min-h-11 items-center text-primary-text underline">{t("Candidate sign-in", "उम्मेदवार लगइन")}</Link>}</div></Form>;
}
export function RecoveryCodes({ codes, done }: { codes: string[]; done: () => void }) { const [saved, setSaved] = useState(false); return <div className="grid gap-4"><Note tone="warn">Save these recovery codes now. They are shown only once. Each one lets you sign in a single time if you lose your phone.</Note><ul className="num grid grid-cols-2 gap-x-4 gap-y-1 rounded-md bg-surface-2 p-4 text-lg">{codes.map((c) => <li key={c}>{c}</li>)}</ul><Button onClick={() => void navigator.clipboard.writeText(codes.join("\n"))}>Copy the codes</Button><label className="flex items-start gap-2.5"><input type="checkbox" className="mt-0.5 size-[18px] accent-[var(--primary)]" checked={saved} onChange={(e) => setSaved(e.target.checked)} />I have saved the codes in a safe place</label><Button look="primary" disabled={!saved} onClick={done}>Continue</Button></div>; }

export function ForgotForm({ lang = "en" }: { lang?: Lang }) {
  const t = (en: string, ne: string) => (lang === "ne" ? ne : en), back = useSearchParams().get("portal") ? "/portal/login" : "/login";
  const [email, setEmail] = useState(""), [captcha, setCaptcha] = useState(""), [sent, setSent] = useState(false), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  if (sent) return <Note tone="ok">{t("If an account exists for that address, an email with a link is on its way. The link works for one hour.", "यो ठेगानामा खाता भए लिंकसहितको इमेल आउँदैछ। लिंक एक घण्टासम्म काम गर्छ।")}</Note>;
  return <Form className="grid gap-4" onSubmit={() => {  setBusy(true); setError(""); void api("POST", "/auth/forgot", { email, ...(captcha ? { captcha } : {}) }, { quiet401: true }).then(() => setSent(true)).catch((x: unknown) => setError(fault(x))).finally(() => setBusy(false)); }}>{error && <Note tone="danger">{error}</Note>}<Field label={t("Email", "इमेल")} required><Input type="email" autoComplete="username" required value={email} onChange={(e) => setEmail(e.target.value)} /></Field><Captcha onToken={setCaptcha} /><Button type="submit" look="primary" busy={busy}>{t("Send the link", "लिंक पठाउनुहोस्")}</Button><Link href={back} className="inline-flex min-h-11 items-center text-primary-text underline">{t("Back to sign-in", "लगइनमा फर्कनुहोस्")}</Link></Form>;
}
export function NewPasswordForm({ kind, lang = "en" }: { kind: "reset" | "activate"; lang?: Lang }) {
  const t = (en: string, ne: string) => (lang === "ne" ? ne : en);
  const hash = useHash(), [password, setPassword] = useState(""), [again, setAgain] = useState(""), [error, setError] = useState(""), [done, setDone] = useState(false), [busy, setBusy] = useState(false);
  if (!hash) return null; const token = hash.get("token") ?? "";
  if (done) return <div className="grid gap-4"><Note tone="ok">{kind === "reset" ? t("Your password is changed. Every device was signed out.", "पासवर्ड बदलियो। सबै उपकरणबाट बाहिर निस्कियो।") : t("Your account is ready.", "तपाईंको खाता तयार छ।")}</Note><LinkButton look="primary" href="/login">{t("Sign in", "लगइन गर्नुहोस्")}</LinkButton>{kind === "reset" && <LinkButton href="/portal/login">{t("I am a candidate", "म उम्मेदवार हुँ")}</LinkButton>}</div>;
  if (!token) return <div className="grid gap-4"><Note tone="danger">{t("This link is incomplete. Open it again from the email, or ask for a new one.", "लिंक अधुरो छ। इमेलबाट फेरि खोल्नुहोस् वा नयाँ माग्नुहोस्।")}</Note><LinkButton href="/forgot">{t("Ask for a new link", "नयाँ लिंक माग्नुहोस्")}</LinkButton></div>;
  return <Form className="grid gap-4" onSubmit={() => {  if (password !== again) { setError(t("The two passwords are not the same", "दुई पासवर्ड मिलेनन्")); return; } setBusy(true); setError(""); void api("POST", `/auth/${kind}`, { token, password }, { quiet401: true }).then(() => setDone(true)).catch((x: unknown) => setError(fault(x))).finally(() => setBusy(false)); }}>{error && <Note tone="danger">{error}</Note>}<Field label={t("New password", "नयाँ पासवर्ड")} required help={t(PASSWORD_HELP, "कम्तीमा १२ अक्षर।")}><Input type="password" autoComplete="new-password" value={password} onChange={(e) => setPassword(e.target.value)} /></Field><Field label={t("New password again", "नयाँ पासवर्ड फेरि")} required><Input type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} /></Field><Button type="submit" look="primary" busy={busy}>{t("Save the password", "पासवर्ड सुरक्षित गर्नुहोस्")}</Button></Form>;
}
