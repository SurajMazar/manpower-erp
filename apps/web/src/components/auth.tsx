"use client";
import Link from "next/link";
import Script from "next/script";
import { useSearchParams } from "next/navigation";
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { ApiError, api, setCsrf, str, type Rec } from "@/lib/api";
import { useApi } from "@/lib/session";
import { Button, Field, Input, LinkButton, Note, cn } from "./ui";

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
export function AuthFrame({ title, sub, children, wide, home = "/" }: { title: string; sub?: ReactNode; children: ReactNode; wide?: boolean; home?: string }) {
  const s = useApi<{ name: string; branding: { logo: unknown } }>("/public/site", { stale: 600_000 }).data;
  return <main className="grid min-h-dvh content-start justify-items-center px-4 py-10 sm:content-center"><div className={cn("w-full", wide ? "max-w-xl" : "max-w-sm")}><Link href={home} className="mb-7 flex min-h-8 items-center gap-2.5 font-semibold">{/* eslint-disable-next-line @next/next/no-img-element */}{s?.branding.logo ? <img src="/api/v1/branding/logo" alt="" className="h-9 max-w-32 object-contain" /> : null}{s?.name ?? " "}</Link><h1 className="text-2xl font-semibold tracking-tight">{title}</h1>{sub && <div className="mt-1.5 text-muted">{sub}</div>}<div className="mt-6">{children}</div></div></main>;
}
/** Secrets arrive after the # so they never reach a server log or a referrer header. */
export function useHash(): URLSearchParams | null { const [h, setH] = useState<URLSearchParams | null>(null); useEffect(() => { const raw = location.hash.slice(1); setH(new URLSearchParams(raw.includes("=") ? raw : `token=${raw}`)); if (raw) history.replaceState(null, "", location.pathname + location.search); }, []); return h; }
const safeNext = (n: string | null, base: string) => (n && /^\/(app|portal)(\/|\?|$)/.test(n) ? n : base);

type Step = { next: string; challenge?: string; secret?: string; url?: string; methods?: string[]; recoveryCodes?: string[]; csrf?: string };
export function LoginForm({ portal }: { portal: boolean }) {
  const params = useSearchParams(), hash = useHash(), to = safeNext(params.get("next"), portal ? "/portal" : "/app");
  const [email, setEmail] = useState(""), [password, setPassword] = useState(""), [captcha, setCaptcha] = useState(""), [error, setError] = useState(params.get("error") ?? ""), [busy, setBusy] = useState(false), [step, setStep] = useState<Step | null>(null), [code, setCode] = useState(""), [method, setMethod] = useState("totp"), [info, setInfo] = useState(""), [picture, setPicture] = useState("");
  const oidc = useApi<{ oidc: string | null }>("/auth/options", { stale: 600_000 }).data?.oidc;
  useEffect(() => { if (hash?.get("challenge")) setStep({ next: hash.get("secret") ? "mfa_enroll" : "mfa", challenge: str(hash.get("challenge")), secret: hash.get("secret") ?? "", methods: ["totp", "recovery"] }); }, [hash]);
  useEffect(() => { if (!step?.url) return; void import("./qr").then(async (m) => setPicture(await m.qr(step.url ?? ""))); }, [step]);
  const done = (s: Step) => { if (s.csrf) setCsrf(s.csrf); if (s.recoveryCodes?.length) setStep(s); else if (s.next === "done") location.assign(to); else { setStep(s); setCode(""); } };
  const run = async (e: FormEvent, path: string, body: Rec) => { e.preventDefault(); setBusy(true); setError(""); try { done(await api<Step>("POST", path, body, { quiet401: true })); } catch (x) { setError(fault(x)); } finally { setBusy(false); } };
  if (step?.recoveryCodes?.length) return <RecoveryCodes codes={step.recoveryCodes} done={() => location.assign(to)} />;
  if (step?.challenge) return <form className="grid gap-4" onSubmit={(e) => void run(e, "/auth/mfa", { challenge: step.challenge, code: code.trim(), ...(step.next === "mfa" ? { method } : {}) })}>
    {step.next === "mfa_enroll" ? <><p>Your account needs a second factor. Scan this with an authenticator app, then enter the code it shows.</p>{picture && <div className="w-44 rounded-md bg-white p-2" role="img" aria-label="QR code for your authenticator app" dangerouslySetInnerHTML={{ __html: picture }} />}<div><p className="text-sm text-muted">Or enter this key by hand</p><code className="num mt-1 block rounded-md bg-surface-2 px-3 py-2 tracking-wider [overflow-wrap:anywhere]">{step.secret?.match(/.{1,4}/g)?.join(" ")}</code></div></> : <p className="text-muted">{method === "totp" ? "Open your authenticator app and enter the current code." : method === "email" ? "Enter the code we sent to your email address." : "Enter one of the recovery codes you saved. Each works once."}</p>}
    <Field label={method === "recovery" ? "Recovery code" : "6-digit code"} required error={error}><Input autoFocus autoComplete="one-time-code" inputMode={method === "recovery" ? "text" : "numeric"} value={code} onChange={(e) => setCode(e.target.value)} className="num text-lg tracking-widest" /></Field>{info && <Note>{info}</Note>}
    <Button type="submit" look="primary" busy={busy}>Continue</Button>
    {step.next === "mfa" && <div className="flex flex-wrap gap-x-4 text-sm">{method !== "totp" && <button type="button" className="min-h-8 text-primary-text underline" onClick={() => { setMethod("totp"); setCode(""); setError(""); }}>Use the authenticator app</button>}{method !== "recovery" && <button type="button" className="min-h-8 text-primary-text underline" onClick={() => { setMethod("recovery"); setCode(""); setError(""); }}>Use a recovery code</button>}{step.methods?.includes("email") && method !== "email" && <button type="button" className="min-h-8 text-primary-text underline" onClick={() => void (async () => { try { await api("POST", "/auth/mfa/email", { challenge: step.challenge }, { quiet401: true }); setMethod("email"); setInfo("A code is on its way. It works for 10 minutes."); } catch (x) { setError(fault(x)); } })()}>Send a code by email</button>}</div>}
  </form>;
  return <form className="grid gap-4" onSubmit={(e) => void run(e, "/auth/login", { email, password, portal, ...(captcha ? { captcha } : {}) })}>{error && <Note tone="danger">{error}</Note>}<Field label="Email" required><Input type="email" autoComplete="username" required value={email} onChange={(e) => setEmail(e.target.value)} /></Field><Field label="Password" required><Input type="password" autoComplete="current-password" required value={password} onChange={(e) => setPassword(e.target.value)} /></Field><Captcha onToken={setCaptcha} /><Button type="submit" look="primary" busy={busy}>Sign in</Button>{!portal && oidc && <LinkButton href="/api/v1/auth/oidc/start" prefetch={false}>Sign in with {oidc}</LinkButton>}<div className="flex flex-wrap justify-between gap-x-4"><Link href="/forgot" className="inline-flex min-h-8 items-center text-primary-text underline">Forgot your password?</Link>{portal ? <Link href="/portal/register" className="inline-flex min-h-8 items-center text-primary-text underline">Create an account</Link> : <Link href="/portal/login" className="inline-flex min-h-8 items-center text-primary-text underline">Candidate sign-in</Link>}</div></form>;
}
export function RecoveryCodes({ codes, done }: { codes: string[]; done: () => void }) { const [saved, setSaved] = useState(false); return <div className="grid gap-4"><Note tone="warn">Save these recovery codes now. They are shown only once. Each one lets you sign in a single time if you lose your phone.</Note><ul className="num grid grid-cols-2 gap-x-4 gap-y-1 rounded-md bg-surface-2 p-4 text-lg">{codes.map((c) => <li key={c}>{c}</li>)}</ul><Button onClick={() => void navigator.clipboard.writeText(codes.join("\n"))}>Copy the codes</Button><label className="flex items-start gap-2.5"><input type="checkbox" className="mt-0.5 size-[18px] accent-[var(--primary)]" checked={saved} onChange={(e) => setSaved(e.target.checked)} />I have saved the codes in a safe place</label><Button look="primary" disabled={!saved} onClick={done}>Continue</Button></div>; }

export function ForgotForm() {
  const [email, setEmail] = useState(""), [captcha, setCaptcha] = useState(""), [sent, setSent] = useState(false), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  if (sent) return <Note tone="ok">If an account exists for that address, an email with a link is on its way. The link works for one hour.</Note>;
  return <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); setBusy(true); setError(""); void api("POST", "/auth/forgot", { email, ...(captcha ? { captcha } : {}) }, { quiet401: true }).then(() => setSent(true)).catch((x: unknown) => setError(fault(x))).finally(() => setBusy(false)); }}>{error && <Note tone="danger">{error}</Note>}<Field label="Email" required><Input type="email" autoComplete="username" required value={email} onChange={(e) => setEmail(e.target.value)} /></Field><Captcha onToken={setCaptcha} /><Button type="submit" look="primary" busy={busy}>Send the link</Button><Link href="/login" className="inline-flex min-h-8 items-center text-primary-text underline">Back to sign-in</Link></form>;
}
export function NewPasswordForm({ kind }: { kind: "reset" | "activate" }) {
  const hash = useHash(), [password, setPassword] = useState(""), [again, setAgain] = useState(""), [error, setError] = useState(""), [done, setDone] = useState(false), [busy, setBusy] = useState(false);
  if (!hash) return null; const token = hash.get("token") ?? "";
  if (done) return <div className="grid gap-4"><Note tone="ok">{kind === "reset" ? "Your password is changed. Every device was signed out." : "Your account is ready."}</Note><LinkButton look="primary" href="/login">Sign in</LinkButton></div>;
  if (!token) return <div className="grid gap-4"><Note tone="danger">This link is incomplete. Open it again from the email, or ask for a new one.</Note><LinkButton href="/forgot">Ask for a new link</LinkButton></div>;
  return <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); if (password !== again) { setError("The two passwords are not the same"); return; } setBusy(true); setError(""); void api("POST", `/auth/${kind}`, { token, password }, { quiet401: true }).then(() => setDone(true)).catch((x: unknown) => setError(fault(x))).finally(() => setBusy(false)); }}>{error && <Note tone="danger">{error}</Note>}<Field label="New password" required help={PASSWORD_HELP}><Input type="password" autoComplete="new-password" value={password} onChange={(e) => setPassword(e.target.value)} /></Field><Field label="New password again" required><Input type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} /></Field><Button type="submit" look="primary" busy={busy}>Save the password</Button></form>;
}
