import { expect, test, type Page } from "@playwright/test";
import { state, type Who } from "./help";

/**
 * Compares screens that do not depend on today's records with a picture of how they should look.
 * Text is drawn a little differently on each system, so the pictures belong to macOS and the test runs there only.
 * After an intended change: pnpm --filter @erp/web exec playwright test visual --update-snapshots
 */
test.skip(process.platform !== "darwin", "the pictures were taken on macOS");
const today = (page: Page) => [page.locator("time, [data-today]"), page.locator("header .num, header p"), page.getByRole("button", { name: /notifications/i })];
const SHOTS: [string, Who | null, string, number, boolean?][] = [
  ["sign-in", null, "/portal/login", 1440], ["sign-in-phone", null, "/portal/login", 390], ["services", null, "/services", 1440], ["services-phone", null, "/services", 390],
  ["register-candidate", "recruiter", "/app/candidates/new", 1440], ["register-candidate-phone", "recruiter", "/app/candidates/new", 390], ["register-candidate-dark", "recruiter", "/app/candidates/new", 1440, true],
  ["design-studio", "admin", "/app/settings/design", 1440], ["reports", "auditor", "/app/reports", 1440], ["accounts-phone", "auditor", "/app/accounting/years", 390],
];
for (const [name, who, path, width, dark] of SHOTS) {
  test(`${name} looks as intended`, async ({ browser, baseURL }) => {
    const c = await browser.newContext({ baseURL, viewport: { width, height: 900 }, reducedMotion: "reduce", colorScheme: dark ? "dark" : "light", ...(who ? { storageState: state(who) } : {}) }), page = await c.newPage();
    if (dark) await c.addCookies([{ name: "look", value: "dark.normal..dark", url: baseURL ?? "" }]);
    await page.goto(path); await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1); await expect(page.locator("[aria-label='Loading']")).toHaveCount(0);
    await page.evaluate(() => document.fonts.ready); await page.addStyleTag({ content: "nextjs-portal { display: none }" });
    await expect(page).toHaveScreenshot(`${name}.png`, { mask: today(page), maxDiffPixelRatio: 0.005, animations: "disabled" });
    await c.close();
  });
}
