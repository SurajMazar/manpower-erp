import { expect, test } from "@playwright/test";

/** On a slow phone people type before the scripts have arrived. Nothing of that may disappear. */
for (const [path, label, text] of [["/portal/register", /Full name/, "Maya Example"], ["/portal/login", "Email", "maya@example.com"], ["/login", "Email", "office@example.com"], ["/contact", "Message", "Is the job still open?"]] as const) {
  for (const motion of ["reduce", "no-preference"] as const) test(`what is typed early at ${path} stays, motion ${motion}`, async ({ browser, baseURL }) => {
    const c = await browser.newContext({ baseURL, reducedMotion: motion }), page = await c.newPage();
    let go = () => {}; const ready = new Promise<void>((r) => { go = r; });
    await page.route(/\/_next\/static\/.*\.js/, async (r) => { await ready; await r.continue(); });
    await page.goto(path, { waitUntil: "commit" }); const field = page.getByLabel(label).first(); await field.fill(text);
    go(); await page.waitForLoadState("networkidle"); await expect(field).toHaveValue(text);
    // The form knows the text too: writing in another field must not bring the old state back.
    await page.getByRole("textbox").last().fill("x"); await expect(field).toHaveValue(path === "/contact" ? "x" : text); await c.close();
  });
}
