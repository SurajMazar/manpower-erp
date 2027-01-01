import { expect, test } from "@playwright/test";
import { state } from "./help";

test("the journey on a phone keeps circles, numbers and names apart", async ({ browser, baseURL }) => {
  for (const width of [360, 390, 768]) {
    const c = await browser.newContext({ baseURL, storageState: state("manager"), viewport: { width, height: 800 } }), page = await c.newPage(); await page.goto("/app");
    const stops = page.getByRole("list", { name: "People at each step" }).getByRole("link"); await expect(stops.first()).toBeVisible();
    for (const r of await stops.evaluateAll((all) => all.map((a) => { const box = (e: Element | null | undefined) => e?.getBoundingClientRect(), dot = box(a.querySelector(".rounded-full")), num = a.querySelector(".font-mono"), text = document.createRange(); if (num) text.selectNodeContents(num); const n = text.getBoundingClientRect(), name = box(a.lastElementChild); return { gap: n.left - (dot?.right ?? 0), next: (name?.left ?? 0) - n.right, off: Math.abs((n.top + n.bottom) / 2 - ((name?.top ?? 0) + (name?.bottom ?? 0)) / 2) }; }))) {
      expect(r.gap, `circle and number at ${width}`).toBeGreaterThanOrEqual(5); expect(r.next, `number and name at ${width}`).toBeGreaterThanOrEqual(4); expect(r.off, `on one line at ${width}`).toBeLessThan(4);
    }
    await c.close();
  }
});
test("the website's menu stays beside the name on a phone", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 }); await page.goto("/");
  const menu = await page.getByRole("button", { name: "Menu" }).boundingBox(), name = await page.locator("header").getByRole("link").first().boundingBox();
  expect(menu && name && menu.x > name.x + name.width - 1 && menu.y < name.y + name.height).toBe(true);
});
