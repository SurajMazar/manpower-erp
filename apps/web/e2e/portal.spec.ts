import { expect, test } from "@playwright/test";
import { ROOT, mailTo } from "./help";

test("a visitor registers, confirms the address, signs in and applies", async ({ page, request }) => {
  const email = `candidate.${Date.now()}@example.com`, password = `orbit ladder ${Date.now()} tulip`;
  await page.goto("/portal/register");
  await page.getByLabel(/Full name/).fill("Maya Example"); await page.getByLabel(/Date of birth/).fill("1997-03-21"); await page.getByLabel(/Gender/).selectOption("female"); await page.getByLabel(/Mobile number/).fill("9845678901"); await page.getByLabel("Email").fill(email); await page.getByLabel("Password").fill(password); await page.getByRole("checkbox").check();
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByText(/email/i).first()).toBeVisible();
  const link = /https?:\/\/[^\s"<>]+\/portal\/verify#[\w-]+/.exec(await mailTo(email))?.[0]; expect(link).toBeTruthy();
  await page.goto(link ?? ""); const go = page.getByRole("button"); if (await go.count()) await go.first().click().catch(() => undefined);
  await expect(page.getByText(/confirmed|verified/i).first()).toBeVisible();
  await page.goto("/portal/login"); await page.getByLabel("Email").fill(email); await page.getByLabel("Password").fill(password); await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("heading", { level: 1, name: /Maya/ })).toBeVisible();
  // A candidate account opens nothing in the office.
  expect((await page.request.get("/api/v1/candidates")).status()).toBe(403);
  const job = ((await (await request.get("/api/v1/public/jobs")).json()) as { items: { slug: string }[] }).items[0];
  await page.goto(`/jobs/${job?.slug}`); await page.getByRole("link", { name: "Apply for this job" }).first().click();
  await page.getByRole("button", { name: "Send application" }).click();
  await expect(page.getByText("Registration").first()).toBeVisible();
  await page.context().storageState({ path: `${ROOT}/.data/e2e-portal.json` });
});
