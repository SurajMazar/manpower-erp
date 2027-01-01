import { expect, test } from "@playwright/test";
import { api, state } from "./help";

test.describe("entries that are not saved", () => {
  test("a settings page asks before it is left", async ({ browser, baseURL }) => {
    const c = await browser.newContext({ storageState: state("admin"), baseURL }), page = await c.newPage(); await page.goto("/app/settings");
    const name = page.getByLabel("Name in Nepali"); await name.fill("परीक्षण"); await page.getByRole("link", { name: "Workflows" }).first().click();
    const ask = page.getByRole("dialog"); await ask.getByRole("button", { name: "Cancel" }).click();
    await expect(name).toHaveValue("परीक्षण"); await expect(page).toHaveURL(/settings/);
    await page.getByRole("link", { name: "Workflows" }).first().click(); await ask.getByRole("button", { name: "Leave the page" }).click();
    await expect(page).toHaveURL(/workflows/); await c.close();
  });
  test("a new voucher keeps its last words as a draft", async ({ browser, baseURL }) => {
    const c = await browser.newContext({ storageState: state("accountant"), baseURL }), page = await c.newPage();
    await api(c.request, "DELETE", "/drafts/voucher"); await page.goto("/app/accounting/vouchers/new");
    await page.getByLabel("Narration").fill("Half a sentence"); await page.getByRole("link", { name: "Invoices" }).first().click(); await expect(page).toHaveURL(/invoices/);
    await expect.poll(async () => ((await (await c.request.get("/api/v1/drafts/voucher")).json()) as { body: { narration?: string } | null }).body?.narration).toBe("Half a sentence");
    await api(c.request, "DELETE", "/drafts/voucher"); await c.close();
  });
});
