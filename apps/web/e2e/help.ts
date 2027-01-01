import { createHmac } from "node:crypto";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, type APIRequestContext, type Locator, type Page } from "@playwright/test";

export const ROOT = resolve(import.meta.dirname, "../../..");
const file = existsSync(`${ROOT}/.env`) ? readFileSync(`${ROOT}/.env`, "utf8") : "";
export const env = (k: string) => process.env[k] ?? new RegExp(`^${k}=(.*)$`, "m").exec(file)?.[1] ?? "";
export const ROLES = ["manager", "compliance", "custodian", "accountant", "recruiter", "auditor", "pokhara", "verifier"] as const;
export type Who = (typeof ROLES)[number] | "admin";
export const state = (who: Who) => `${ROOT}/.data/e2e-${who}.json`;
/** A name nobody else has, so that tests can run again on the same database. Letters only, as in a passport. */
export const unique = (first: string) => `${first} ${Date.now().toString(36).replace(/\d/g, (d) => "abcdefghij"[Number(d)] ?? "x").replace(/^./, (c) => c.toUpperCase())}`;
export const day = (n: number) => new Date(Date.now() + n * 864e5 + 5.75 * 36e5).toISOString().slice(0, 10);

/** The smallest PDF that a reader opens. */
export const PDF = Buffer.from("%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj 2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj 3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\nxref\n0 4\n0000000000 65535 f \n0000000009 00000 n \n0000000054 00000 n \n0000000105 00000 n \ntrailer<</Size 4/Root 1 0 R>>\nstartxref\n172\n%%EOF");

const SECRET = `${ROOT}/.data/admin-totp`;
export const adminSecret = { read: () => process.env.E2E_ADMIN_TOTP ?? (existsSync(SECRET) ? readFileSync(SECRET, "utf8") : ""), write: (s: string) => writeFileSync(SECRET, s, { mode: 0o600 }) };
export function totp(secret: string): string {
  const bits = [...secret].map((c) => "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".indexOf(c).toString(2).padStart(5, "0")).join("");
  const key = Buffer.from((bits.match(/.{8}/g) ?? []).map((b) => parseInt(b, 2))), step = Buffer.alloc(8);
  step.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000)));
  const h = createHmac("sha1", key).update(step).digest();
  return String((h.readUInt32BE((h[19] ?? 0) & 15) & 0x7fffffff) % 1e6).padStart(6, "0");
}

/** Calls the API with the cookies of this browser. Used to prepare records that a test is not about. */
export async function api<T = { id: string }>(request: APIRequestContext, method: string, path: string, data?: unknown): Promise<T> {
  const origin = env("E2E_URL") || "http://localhost:3220", me = (await (await request.get("/api/v1/auth/me")).json()) as { csrf: string };
  const r = await request.fetch(`/api/v1${path}`, { method, data: data as object, headers: { origin, "x-csrf-token": me.csrf, "x-confirm-duplicate": "1" } });
  if (!r.ok()) throw new Error(`${method} ${path} ${r.status()} ${await r.text()}`);
  return (r.status() === 204 ? null : await r.json()) as T;
}

/** Lists open in a layer of their own, outside the form. */
export const listed = (page: Page) => page.locator(".ant-select-dropdown:visible .ant-select-item-option");
/** Opens a picker, searches and chooses the first match. */
export async function pick(page: Page, label: string | RegExp, text: string) {
  await page.getByRole("combobox", { name: label }).first().click();
  await page.keyboard.type(text);
  await listed(page).filter({ hasText: new RegExp(text.replace(/[\\^$.*+?()[\]{}|]/g, "\\$&"), "i") }).first().click();
}

/** Chooses from a list that opens below its field. */
export async function choose(scope: Page | Locator, label: string | RegExp, option: string | RegExp) {
  const page = "page" in scope ? scope.page() : scope;
  await scope.getByRole("combobox", { name: label }).first().click();
  if (typeof option === "string") await page.keyboard.type(option).catch(() => undefined);
  await listed(page).filter({ hasText: option }).first().click();
}

/** Types a date and leaves the field, so that its calendar closes. */
export async function dated(scope: Page | Locator, label: string | RegExp, value: string) { const f = scope.getByLabel(label); await f.fill(value); await f.press("Tab"); }

/** The newest message to this address, as plain text. */
export async function mailTo(address: string): Promise<string> {
  const dir = process.env.MAIL_DIR ?? `${ROOT}/.data/mail`; let found = "";
  await expect.poll(() => { const hit = existsSync(dir) ? readdirSync(dir).sort().reverse().find((f) => readFileSync(`${dir}/${f}`, "utf8").startsWith(`X-To: ${address}`)) : undefined; if (hit) found = readFileSync(`${dir}/${hit}`, "utf8"); return !!hit; }, { timeout: 25_000, message: `mail to ${address}` }).toBe(true);
  return found.replace(/=\r?\n/g, "").replace(/=([0-9A-F]{2})/g, (_, x: string) => String.fromCharCode(parseInt(x, 16)));
}
