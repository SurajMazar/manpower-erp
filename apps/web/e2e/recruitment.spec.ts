import { expect, test } from "@playwright/test";
import { PDF, api, choose, dated, day, listed, pick, state, unique } from "./help";

test.describe("recruitment", () => {
  test.use({ storageState: state("manager") });

  test("register a candidate, with validation", async ({ page }) => {
    const name = unique("Sita");
    await api(page.request, "DELETE", "/drafts/candidate");
    await page.goto("/app/r/candidates");
    await page.getByRole("button", { name: "New candidate" }).click(); await page.waitForURL("**/app/candidates/new");
    const form = page.getByRole("main"), on = () => form.getByRole("button", { name: "Continue" }).click();
    await on(); await expect(form.getByText("This is required").first()).toBeVisible();
    await form.getByLabel("Full name").fill(name); await dated(form, "Date of birth", "1996-04-12"); await choose(form, /Gender/, "Female"); await on();
    await form.getByLabel("Phone", { exact: true }).fill(`98${String(Date.now()).slice(-8)}`);
    for (let i = 0; i < 7; i++) await on();
    await form.getByRole("button", { name: "Register", exact: false }).click();
    await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
    await page.getByRole("button", { name: "Activate", exact: true }).click(); await page.getByRole("dialog").getByRole("button", { name: "Activate" }).click();
    await expect(page.getByText("Active", { exact: true }).first()).toBeVisible();
  });

  test("a demand goes from draft to an approval with an LT number", async ({ page, request, browser, baseURL }) => {
    const title = unique("Welder"), employers = await api<{ items: { id: string; name: string }[] }>(request, "GET", "/employers?pageSize=1&status=verified"), employer = employers.items[0];
    await page.goto("/app/r/demands");
    await page.getByRole("button", { name: "New demand" }).click();
    const form = page.getByRole("dialog");
    await pick(page, /Employer/, employer?.name ?? "");
    await choose(form, /Country/, "Qatar"); await form.getByLabel("Job title").fill(title); await form.getByLabel("Job category").fill("Construction"); await form.getByLabel("Workers required").fill("5"); await form.getByLabel("Monthly salary").fill("1500"); await choose(form, /Currency/, /QAR/); await form.getByLabel("Contract length in months").fill("24");
    await form.getByRole("button", { name: /^(Save|Create|Add)/ }).click();
    await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
    await page.getByRole("button", { name: "Send for internal review" }).click(); await page.getByRole("dialog").getByRole("button", { name: "Send for internal review" }).click();
    await expect(page.getByText("Internal review", { exact: true }).first()).toBeVisible();
    const id = page.url().split("/").pop() ?? "";
    // Papers come from a colleague, and the compliance officer checks them.
    const c = await browser.newContext({ storageState: state("compliance"), baseURL }), types = (await api<{ items: { id: string; code: string }[] }>(request, "GET", "/lookup/document_types")).items;
    await api(c.request, "POST", `/demands/${id}/transition`, { to: "awaiting_documents" });
    const me = (await (await request.get("/api/v1/auth/me")).json()) as { csrf: string };
    for (const code of ["demand_letter", "power_of_attorney", "employment_contract"]) {
      const type = types.find((t) => t.code === code); if (!type) continue;
      const up = await request.post("/api/v1/documents", { headers: { origin: baseURL ?? "", "x-csrf-token": me.csrf }, multipart: { ownerType: "demands", ownerId: id, typeId: type.id, expiresOn: day(400), file: { name: `${code}.pdf`, mimeType: "application/pdf", buffer: PDF } } });
      expect(up.status(), await up.text()).toBe(201);
      const doc = (await up.json()) as { id: string };
      await expect.poll(async () => (await c.request.get(`/api/v1/documents/${doc.id}`)).json().then((d: { scan_status?: string }) => d.scan_status), { timeout: 20_000 }).toBe("clean");
      await api(c.request, "POST", `/documents/${doc.id}/review`, { approve: true });
    }
    await api(c.request, "POST", `/demands/${id}/transition`, { to: "ready" });
    const p2 = await c.newPage(); await p2.goto(`/app/r/demands/${id}`);
    await p2.getByRole("button", { name: "Record a submission" }).click();
    await p2.getByRole("dialog").getByLabel("Issuing authority").fill("Department (example)");
    await p2.getByRole("button", { name: "Record the submission" }).click(); await expect(p2.getByRole("dialog").getByText("This is required")).toBeVisible();
    await dated(p2, "Submitted on", day(0)); await p2.getByRole("button", { name: "Record the submission" }).click();
    await p2.getByRole("button", { name: "Record the decision" }).click();
    const d = p2.getByRole("dialog"); await d.getByLabel("LT or approval number").fill(`LT-${Date.now()}`); await dated(d, "Approved on", day(0)); await dated(d, "Valid until", day(120)); await d.getByLabel("Approved workers").fill("4");
    await d.getByRole("button", { name: "Upload the letter" }).click(); await d.locator("input[type=file]").setInputFiles({ name: "approval.pdf", mimeType: "application/pdf", buffer: PDF }); await d.getByRole("button", { name: "Upload", exact: true }).click(); await expect(d.getByRole("checkbox").first()).toBeChecked();
    await d.getByRole("button", { name: "Record the decision" }).click();
    await expect(p2.getByRole("dialog")).toHaveCount(0);
    await expect(p2.getByText("Approved", { exact: true }).first()).toBeVisible();
  });

  test("apply, move a step, and see what blocks the next one", async ({ page, request }) => {
    const name = unique("Hari"); await api(request, "POST", "/candidates", { full_name: name, date_of_birth: "1992-06-01", gender: "male", phone: "9823456789" });
    const v = (await api<{ items: { title: string }[] }>(request, "GET", "/vacancies?status=published&pageSize=1")).items[0];
    await page.goto("/app/pipeline");
    await page.getByRole("button", { name: "New application" }).click();
    await pick(page, /Candidate/, name); await page.getByRole("dialog").getByRole("combobox", { name: /Vacancy/ }).click(); await page.keyboard.type(v?.title ?? ""); await listed(page).first().click();
    await page.getByRole("dialog").getByRole("button", { name: /^(Save|Create|Add|New)/ }).click();
    await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
    await page.getByRole("button", { name: "Move to document collection" }).click();
    const sure = page.getByRole("dialog").getByRole("button", { name: /^Move/ }); if (await sure.count()) await sure.click();
    await expect(page.getByText("Document collection", { exact: true }).first()).toBeVisible();
    await expect(page.getByRole("heading", { name: /^Before the flight/ })).toBeVisible();
  });

  test("record a visa", async ({ page, request }) => {
    const a = (await api<{ items: { id: string }[] }>(request, "GET", "/applications?stage=visa&pageSize=1")).items[0]; test.skip(!a, "no application");
    await page.goto(`/app/pipeline/${a?.id}?tab=visas`);
    await page.getByRole("button", { name: /New visa/ }).click();
    const d = page.getByRole("dialog"); await d.getByLabel("Visa category").fill("Work visa (test)"); await choose(d, /Destination/, "Qatar");
    await d.getByRole("button", { name: /^(Save|Create|Add)/ }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });
});
