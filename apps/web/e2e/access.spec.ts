import { expect, test } from "@playwright/test";
import { api, env, state, unique } from "./help";

test("a wrong password says nothing about the account", async ({ page }) => {
  await page.goto("/login");
  for (const email of ["auditor@example.com", "nobody@example.com"]) {
    await page.getByLabel("Email").fill(email); await page.getByLabel("Password").fill("not the password at all");
    await page.getByRole("button", { name: "Sign in" }).click();
    await expect(page.getByText("The email address or password is not correct")).toBeVisible();
  }
});

test("signed-out visitors are sent to the sign-in page", async ({ page }) => {
  await page.goto("/app/r/candidates");
  await expect(page).toHaveURL(/\/login/);
});

test.describe("an auditor", () => {
  test.use({ storageState: state("auditor") });
  test("reads the books but cannot write", async ({ page, request }) => {
    await page.goto("/app/accounting/vouchers");
    await expect(page.getByRole("heading", { level: 1, name: "Vouchers" })).toBeVisible();
    await expect(page.getByRole("link", { name: "New voucher" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Settings" })).toHaveCount(0);
    await expect(api(request, "POST", "/candidates", { full_name: "No Access" })).rejects.toThrow(/403/);
  });
  test("sees an explanation on a page without permission", async ({ page }) => {
    await page.goto("/app/r/pages");
    await expect(page.getByRole("heading", { level: 1, name: "You do not have access to this" })).toBeVisible();
  });
});

test("another branch does not see this branch's candidate", async ({ browser, baseURL }) => {
  const head = await browser.newContext({ storageState: state("manager"), baseURL }), other = await browser.newContext({ storageState: state("pokhara"), baseURL });
  const name = unique("Hidden"), c = await api(head.request, "POST", "/candidates", { full_name: name, date_of_birth: "1994-02-03", gender: "female", phone: "9801234567" });
  expect((await other.request.get(`/api/v1/candidates/${c.id}`)).status()).toBe(404);
  const page = await other.newPage(); await page.goto(`/app/r/candidates?q=${encodeURIComponent(name)}`);
  await expect(page.getByRole("heading", { level: 1, name: "Candidates" })).toBeVisible();
  await expect(page.getByRole("link", { name })).toHaveCount(0);
});

test("signing out ends the session on the server", async ({ browser, baseURL }) => {
  const c = await browser.newContext({ baseURL }), page = await c.newPage();
  await page.goto("/login"); await page.getByLabel("Email").fill("cashier@example.com"); await page.getByLabel("Password").fill(env("DEMO_PASSWORD")); await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(/\/app/);
  const cookies = await c.cookies();
  await page.getByRole("button", { name: "Your account" }).click(); await page.getByRole("menuitem", { name: "Sign out" }).click();
  await expect(page).toHaveURL(/\/login/);
  const again = await browser.newContext({ baseURL }); await again.addCookies(cookies);
  expect((await again.request.get("/api/v1/auth/me")).status()).toBe(401);
});
