import { existsSync } from "node:fs";
import { expect, test as setup, type APIRequestContext } from "@playwright/test";
import { ROLES, adminSecret, api, env, state, totp } from "./help";

setup("sign in once per role", async ({ browser, baseURL }) => {
  setup.setTimeout(90_000);
  for (const who of ROLES) {
    const old = existsSync(state(who)) ? await browser.newContext({ storageState: state(who), baseURL }) : null;
    if (old && (await old.request.get("/api/v1/auth/me")).ok()) { await old.close(); continue; }
    const c = await browser.newContext({ baseURL }), page = await c.newPage();
    await page.goto("/login");
    await page.getByLabel("Email").fill(`${who}@example.com`);
    await page.getByLabel("Password").fill(env("DEMO_PASSWORD"));
    await page.getByRole("button", { name: "Sign in" }).click();
    await expect(page).toHaveURL(/\/app/);
    await c.storageState({ path: state(who) });
    await c.close();
  }
});

setup("the administrator needs a second factor, then sets up mail", async ({ browser, baseURL }) => {
  // Repeated runs keep the session, because the server limits sign-ins. A fresh checkout always takes the whole path.
  const old = existsSync(state("admin")) ? await browser.newContext({ storageState: state("admin"), baseURL }) : null;
  if (old && (await old.request.get("/api/v1/auth/me")).ok()) {
    // Settings ask for a recent confirmation, also in a session that is still valid.
    await api(old.request, "POST", "/auth/step-up", { password: env("DEMO_PASSWORD"), code: totp(adminSecret.read()) });
    await mail(old.request); await old.close(); return;
  }
  const c = await browser.newContext({ baseURL }), page = await c.newPage();
  await page.goto("/login");
  await page.getByLabel("Email").fill("admin@example.com");
  await page.getByLabel("Password").fill(env("DEMO_PASSWORD"));
  await page.getByRole("button", { name: "Sign in" }).click();
  const code = page.getByLabel(/code/i).first();
  await expect(code).toBeVisible();
  // The password alone opens nothing.
  expect((await c.request.get("/api/v1/auth/me")).status()).toBe(401);
  const shown = page.locator("code");
  if (await shown.count()) adminSecret.write((await shown.first().innerText()).replace(/\s/g, ""));
  await code.fill(totp(adminSecret.read()));
  await page.getByRole("button", { name: "Continue" }).click();
  const saved = page.getByRole("checkbox");
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText(/code|second/i);
  if (await saved.count() && !page.url().includes("/app")) { await saved.check(); await page.getByRole("button", { name: "Continue" }).click(); }
  await expect(page).toHaveURL(/\/app/);
  await mail(c.request);
  await c.storageState({ path: state("admin") });
  await c.close();
});

const mail = (request: APIRequestContext) => api(request, "PUT", "/settings/smtp", { settings: { host: "127.0.0.1", port: Number(process.env.MAIL_PORT ?? 2525), username: "", tls: "none", senderName: "Example Recruitment (demo)", senderEmail: "office@example.com" } });
