import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";
import { api, state, type Who } from "./help";

/** What has to hold on every screen, whatever the data: nothing wider than the window, one title, no errors, and no known accessibility fault. */
const PAGES: [Who | null, string][] = [
  [null, "/"], [null, "/jobs"], [null, "/login"], [null, "/portal/register"],
  ["manager", "/app"], ["manager", "/app/r/candidates"], ["manager", "{candidates}"], ["manager", "/app/candidates/new"], ["manager", "/app/pipeline"], ["manager", "{applications}"], ["manager", "/app/r/demands"], ["manager", "/app/lt-register"], ["manager", "/app/documents"],
  ["custodian", "/app/passports"], ["custodian", "{passports}"],
  ["accountant", "/app/accounting"], ["accountant", "/app/accounting/vouchers"], ["accountant", "{accounting/vouchers}"], ["accountant", "/app/accounting/vouchers/new"], ["accountant", "/app/reports/trial-balance"],
  ["admin", "/app/settings"], ["admin", "/app/roles"], ["admin", "/app/workflows"],
];
const HOME: Record<string, string> = { candidates: "/app/r/candidates", applications: "/app/pipeline", passports: "/app/passports", "accounting/vouchers": "/app/accounting/vouchers" };

for (const [who, path] of PAGES) {
  test(`${path} holds together at every width`, async ({ browser, baseURL }) => {
    const c = await browser.newContext({ baseURL, ...(who ? { storageState: state(who) } : {}) }), page = await c.newPage(), faults: string[] = [];
    page.on("pageerror", (e) => faults.push(e.message));
    page.on("console", (m) => { if (m.type() === "error" && !/Permissions-Policy/.test(m.text())) faults.push(m.text().slice(0, 300)); });
    const kind = /^\{(.+)\}$/.exec(path)?.[1], first = kind ? (await api<{ items: { id: string }[] }>(c.request, "GET", `/${kind}?pageSize=1`)).items[0] : undefined;
    if (kind) expect(first, `a record of ${kind}`).toBeTruthy();
    const url = kind ? `${HOME[kind]}/${first?.id}` : path;
    for (const width of [1440, 1024, 768, 390, 360]) {
      await page.setViewportSize({ width, height: width < 500 ? 800 : 900 });
      if (width === 1440 || width === 390) await page.goto(url);
      await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
      await expect(page.locator("[aria-label='Loading']")).toHaveCount(0);
      await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth), { message: `too wide at ${width}` }).toBeLessThanOrEqual(1);
      // Asked again if something was still fading in. What stays is a fault.
      if (width === 1440 || width === 390) await expect.poll(async () => (await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"]).analyze()).violations.map((v) => `${v.id}: ${v.nodes[0]?.target.join(" ")}`), { message: `accessibility at ${width}` }).toEqual([]);
    }
    expect(faults).toEqual([]);
    await c.close();
  });
}
