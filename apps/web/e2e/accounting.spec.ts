import { expect, test } from "@playwright/test";
import { state, unique } from "./help";

test("a voucher needs balance, a second person, and is only ever reversed", async ({ browser, baseURL }) => {
  const a = await browser.newContext({ storageState: state("accountant"), baseURL }), page = await a.newPage(), text = unique("Stationery");
  await page.goto("/app/accounting/vouchers/new");
  await page.getByLabel("Narration").fill(text);
  const line = (n: number) => page.getByRole("group", { name: `Line ${n}, account` });
  await line(1).getByRole("combobox").click(); await page.keyboard.type("office"); await page.getByRole("listbox").getByRole("option").first().click();
  await line(2).getByRole("combobox").click(); await page.keyboard.type("Cash in hand"); await page.getByRole("listbox").getByRole("option", { name: /Cash in hand/ }).first().click();
  await page.getByLabel("Line 1, debit").fill("1250.50"); await page.getByLabel("Line 2, credit").fill("1250");
  await expect(page.getByRole("button", { name: "Save as draft" })).toBeDisabled();
  await page.getByLabel("Line 2, credit").fill("1250.50");
  await page.getByRole("button", { name: "Save as draft" }).click();
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText("New voucher");
  await page.getByRole("button", { name: /submit|send for approval/i }).click();
  await expect(page.getByText("Submitted", { exact: true }).first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Approve" })).toHaveCount(0);
  const m = await browser.newContext({ storageState: state("admin"), baseURL }), boss = await m.newPage(); await boss.goto(page.url());
  await boss.getByRole("button", { name: "Approve" }).click();
  await expect(boss.getByText("Approved", { exact: true }).first()).toBeVisible();
  await page.reload(); await page.getByRole("button", { name: /^Post/ }).click(); await page.getByRole("dialog").getByRole("button", { name: /^Post/ }).click();
  await expect(page.getByText("Posted", { exact: true }).first()).toBeVisible();
  await expect(page.getByRole("button", { name: /^(Edit|Delete)/ })).toHaveCount(0);
  await page.goto("/app/reports/trial-balance");
  const total = page.getByRole("row", { name: /^Total/ }).last(); await expect(total).toBeVisible();
  const cells = (await total.getByRole("cell").allInnerTexts()).map((x) => x.trim()).filter((x) => /\d/.test(x));
  expect(cells.length).toBeGreaterThanOrEqual(2); expect(cells.at(-1)).toBe(cells.at(-2));
});
