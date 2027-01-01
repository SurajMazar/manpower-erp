import { expect, test } from "@playwright/test";
import { api, day, pick, state, unique } from "./help";

test.use({ storageState: state("custodian") });
test("receive, dispatch and return a passport", async ({ page, browser, baseURL }) => {
  const m = await browser.newContext({ storageState: state("manager"), baseURL }), name = unique("Gita"), no = `T${String(Date.now()).slice(-7)}`;
  await api(m.request, "POST", "/candidates", { full_name: name, date_of_birth: "1990-09-09", gender: "female", phone: "9834567890" });
  await page.goto("/app/passports");
  await page.getByRole("button", { name: "Receive a passport" }).click();
  const d = page.getByRole("dialog");
  await pick(page, /^Candidate/, name); await d.getByLabel("Passport number").fill(no); await d.getByLabel("Name as printed").fill(name.toUpperCase()); await d.getByLabel("Issued on").fill("2022-01-10"); await d.getByLabel("Expires on").fill(day(2000));
  await d.getByRole("button", { name: "Receive passport" }).click();
  await expect(page.getByText("In the office", { exact: true }).first()).toBeVisible();
  // The list and the page show only the end of the number.
  await expect(page.getByText(no)).toHaveCount(0);
  await expect(page.getByText(`•••••${no.slice(-4)}`).first()).toBeVisible();
  await page.getByRole("button", { name: "Dispatch", exact: true }).click();
  await d.getByLabel("Person or desk that receives it").fill("Visa desk"); await d.getByLabel("Organization").fill("Visa centre (example)"); await d.getByLabel("Destination").fill("Kathmandu"); await d.getByLabel("Expected back on").fill(day(14)); await d.getByLabel("Tracking number").fill("TRACK-1"); await d.getByLabel("Reason").fill("Visa stamping");
  await d.getByRole("button", { name: "Upload a photo or receipt" }).click();
  await d.locator("input[type=file]").setInputFiles({ name: "receipt.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64") });
  await d.getByRole("button", { name: "Upload", exact: true }).click();
  await expect(d.getByRole("checkbox").first()).toBeChecked();
  await d.getByRole("button", { name: "Dispatch passport" }).click();
  await expect(page.getByText("Dispatched", { exact: true }).first()).toBeVisible();
  // A passport that is out cannot go out again.
  await expect(page.getByRole("button", { name: "Dispatch", exact: true })).toHaveCount(0);
  await page.getByRole("button", { name: /return/i }).first().click();
  await d.getByLabel("Passport number").fill(no); await d.getByRole("combobox", { name: /Storage place/ }).click(); await page.getByRole("listbox").getByRole("option").first().click(); await d.getByLabel("Returned by").fill("Courier"); await d.getByRole("button", { name: "Record the return" }).click();
  await expect(page.getByText("In the office", { exact: true }).first()).toBeVisible();
});
