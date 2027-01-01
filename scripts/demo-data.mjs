// Fills the demo organization with fictional records through the API, exactly as staff would enter them.
// Development only. Run after `pnpm bootstrap` with the API running: node scripts/demo-data.mjs
import { readFileSync } from "node:fs";
const env = Object.fromEntries(readFileSync(new URL("../.env", import.meta.url), "utf8").split("\n").filter((l) => /^[A-Z_]+=/.test(l)).map((l) => [l.slice(0, l.indexOf("=")), l.slice(l.indexOf("=") + 1)]));
Object.assign(env, Object.fromEntries(["API_BIND", "PUBLIC_URL"].filter((k) => process.env[k]).map((k) => [k, process.env[k]])));
const API = `http://${env.API_BIND || "127.0.0.1:3210"}/api/v1`, ORIGIN = env.PUBLIC_URL;
if (env.APP_ENV !== "development") throw new Error("demo data is for development only");
const day = (n) => new Date(Date.now() + n * 864e5).toISOString().slice(0, 10), at = (n, h = 10) => new Date(new Date(day(n)).getTime() + (h - 5.75) * 36e5).toISOString();
async function login(name) {
  const r = await fetch(`${API}/auth/login`, { method: "POST", headers: { "content-type": "application/json", origin: ORIGIN }, body: JSON.stringify({ email: `${name}@example.com`, password: env.DEMO_PASSWORD }) });
  const b = await r.json(); if (b.next !== "done") throw new Error(`${name}: ${JSON.stringify(b)}`);
  const cookie = r.headers.getSetCookie()[0].split(";")[0];
  const call = async (method, path, body) => {
    const form = body instanceof FormData;
    const r = await fetch(API + path, { method, headers: { origin: ORIGIN, cookie, "x-csrf-token": b.csrf, ...(form ? {} : { "content-type": "application/json", "x-confirm-duplicate": "1" }) }, body: form ? body : body === undefined ? undefined : JSON.stringify(body) });
    const t = await r.text(); if (!r.ok) throw new Error(`${method} ${path} ${r.status} ${t}`); return t ? JSON.parse(t) : null;
  };
  return { get: (p) => call("GET", p), post: (p, b) => call("POST", p, b), patch: (p, b) => call("PATCH", p, b) };
}
const [m, c, v, k, a, r] = [await login("manager"), await login("compliance"), await login("verifier"), await login("custodian"), await login("accountant"), await login("recruiter")];
if ((await m.get("/candidates")).total > 5) { console.log("The demo data is already there."); process.exit(0); }
const types = Object.fromEntries((await m.get("/lookup/document_types")).items.map((t) => [t.code, t.id]));
const pdf = (text) => { const body = `BT /F1 18 Tf 60 740 Td (${text}) Tj ET`; const o = ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1>>", "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>", `<</Length ${body.length}>>stream\n${body}\nendstream`, "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"]; let s = "%PDF-1.4\n"; const x = o.map((t, i) => { const p = s.length; s += `${i + 1} 0 obj${t}endobj\n`; return p; }); const at = s.length; return new Blob([`${s}xref\n0 6\n0000000000 65535 f \n${x.map((p) => `${String(p).padStart(10, "0")} 00000 n \n`).join("")}trailer<</Size 6/Root 1 0 R>>\nstartxref\n${at}\n%%EOF`]); };
async function doc(who, owner, id, code, check = true) {
  const f = new FormData(); f.set("ownerType", owner); f.set("ownerId", id); f.set("typeId", types[code]); f.set("expiresOn", day(600)); f.set("file", pdf(`Example ${code} ${id.slice(0, 8)}`), `${code}.pdf`);
  const d = await who.post("/documents", f); if (check) await (who === c ? m : c).post(`/documents/${d.id}/review`, { approve: true }); return d.id;
}
const move = async (who, res, id, ...to) => { for (const t of to) await who.post(`/${res}/${id}/transition`, { to: t }); };
const demands = [];
for (const [name, country, cur, jobs] of [["Al Noor Facilities (example)", "QA", "QAR", [["Cleaner", "Facility services", 20, "1300"], ["Security guard", "Security", 12, "1800"]]], ["Desert Line Construction (example)", "AE", "AED", [["Mason", "Construction", 30, "1700"], ["Steel fixer", "Construction", 15, "1650"]]], ["Baltic Foods (example)", "PL", "PLN", [["Production worker", "Manufacturing", 8, "4300"]]], ["Selangor Gloves (example)", "MY", "MYR", [["Machine operator", "Manufacturing", 25, "1700"]]]]) {
  const e = (await m.post("/employers", { name, country })).id; await doc(m, "employers", e, "employer_registration"); await move(c, "employers", e, "under_verification", "verified");
  await m.post("/employer_contacts", { employer_id: e, name: "Example Contact", position: "HR Manager", email: "hr@example.com" }).catch(() => null);
  for (const [job, category, n, salary] of jobs) {
    const d = (await m.post("/demands", { employer_id: e, country, job_title: job, category, workers: n, salary, currency: cur, contract_months: 24, hours_per_day: "8", days_per_week: 6, accommodation: "provided", food: country === "PL" ? "allowance" : "provided", transport: "provided", min_age: 21, max_age: 45 }).catch(() => m.post("/demands", { employer_id: e, country, job_title: job, category, workers: n, salary, currency: cur, contract_months: 24, hours_per_day: "8", days_per_week: 6, min_age: 21, max_age: 45 }))).id;
    await move(m, "demands", d, "internal_review");
    if (job === "Steel fixer") continue;
    await move(c, "demands", d, "awaiting_documents");
    for (const x of ["demand_letter", "power_of_attorney", "employment_contract"]) await doc(m, "demands", d, x);
    await move(m, "demands", d, "ready");
    if (country === "MY") continue;
    const s = await c.post(`/demands/${d}/approvals`, { office: "Department of Foreign Employment", issuingAuthority: "Department of Foreign Employment", submittedOn: day(-20) });
    const ev = await doc(m, "demands", d, "government_approval");
    await c.post(`/demands/${d}/approvals/${s.id}/decision`, { decision: "approved", ltNumber: `EXAMPLE-${1000 + demands.length}`, approvedOn: day(-10), validUntil: day(job === "Cleaner" ? 21 : 170), approvedWorkers: n, evidence: [ev] });
    const vac = (await m.post("/vacancies", { demand_id: d, title: job, category, openings: n, apply_by: day(job === "Cleaner" ? 18 : 35), description: `We are looking for ${n} people for the position of ${job.toLowerCase()}. This is a fictional advertisement for demonstration.`, requirements: "- Between 21 and 45 years old\n- Medically fit\n- Valid passport for at least 18 months" })).id;
    await move(m, "vacancies", vac, "published"); demands.push({ d, vac, country });
  }
}
const first = ["Sita", "Ram", "Gita", "Hari", "Maya", "Bikash", "Sunita", "Dipak", "Anita", "Kiran", "Laxmi", "Prakash", "Nirmala", "Rajesh", "Sarita", "Suresh", "Kabita", "Ganesh", "Puja", "Mohan", "Rekha", "Naresh", "Bimala", "Tek Bahadur"], last = ["Gurung", "Tamang", "Shrestha", "Rai", "Magar", "Chaudhary", "Karki", "Limbu"], where = [["Kaski", "Gandaki"], ["Jhapa", "Koshi"], ["Chitwan", "Bagmati"], ["Dang", "Lumbini"], ["Dhanusha", "Madhesh"]];
const people = [];
for (const [i, f] of first.entries()) {
  const id = (await r.post("/candidates", { full_name: `${f} ${last[i % last.length]}`, date_of_birth: `${1984 + (i % 16)}-0${1 + (i % 9)}-1${i % 9}`, gender: i % 2 ? "male" : "female", phone: `98${String(40000000 + i * 1234567).slice(0, 8)}`, district: where[i % 5][0], province: where[i % 5][1], experience_years: i % 7, source: ["walk_in", "referral", "facebook", "website"][i % 4] }).catch(() => r.post("/candidates", { full_name: `${f} ${last[i % last.length]}`, date_of_birth: `${1984 + (i % 16)}-0${1 + (i % 9)}-1${i % 9}`, gender: i % 2 ? "male" : "female", phone: `98${String(40000000 + i * 1234567).slice(0, 8)}` }))).id;
  const p = { id, apps: [] }; people.push(p);
  if (i < 17) p.passport = (await k.post("/passports", { candidateId: id, number: `NX${String(7100000 + i * 137)}`, holderName: `${last[i % last.length]} ${f}`.toUpperCase(), issuingCountry: "NP", issuedOn: day(-900), expiresOn: day(i === 14 ? 120 : 1500 + i * 20), receipt: i % 6 === 5 ? "virtual" : "physical", source: "Candidate in person", condition: "Good", receivedAt: at(-30 + i) })).id;
  if (i < 15) { await doc(m, "candidates", id, "passport_scan"); await v.post(`/passports/${p.passport}/verify`, { approve: true }); }
  if (i < 20) p.app = (await r.post("/applications", { candidateId: id, vacancyId: demands[i % demands.length].vac })).id;
}
const go = async (p, ...to) => { for (const t of to) await m.post(`/applications/${p.app}/move`, { to: t }); };
for (const [i, p] of people.slice(0, 15).entries()) {
  await go(p, "documents"); if (i > 13) continue;
  await go(p, "screening", "interview");
  const iv = (await m.post("/interviews", { application_id: p.app, round_name: "First round", starts_at: at(i > 10 ? i - 10 : -5), mode: "in_person", location: "Head office", ...(i > 10 ? {} : { result: "pass" }) })).id;
  if (i > 10) continue;
  await move(m, "interviews", iv, "completed"); await go(p, "shortlisted", "selected", "medical");
  if (i > 7) continue;
  const md = (await m.post("/medicals", { application_id: p.app, provider: "Example Clinic", result_on: day(-3), expires_on: day(80) })).id; await move(m, "medicals", md, "pending", "fit"); await go(p, "training");
  const tr = (await m.post("/trainings", { application_id: p.app, course: "Pre-departure orientation", provider: "Example Training Centre", starts_on: day(-2) })).id; await move(m, "trainings", tr, "attending", "completed"); await go(p, "visa");
  const country = demands[i % demands.length].country;
  const vs = (await m.post("/visas", { application_id: p.app, country, category: "Work", submitted_on: day(-2), appointment_at: at(4), ...(i < 4 ? { visa_no: `EX-${900 + i}`, issued_on: day(-1), expires_on: day(300) } : {}) })).id;
  for (const x of ["photo", "medical_report", "passport_scan"]) await doc(m, "applications", p.app, x); await move(m, "visas", vs, "submitted"); if (i > 3) continue;
  await move(m, "visas", vs, "approved"); await go(p, "contract");
  const ct = (await m.post("/contracts", { application_id: p.app, kind: "employment", salary: country === "PL" ? "4300" : "1700", currency: ({ AE: "AED", PL: "PLN" })[country] ?? "QAR", contract_months: 24, signed_on: day(0) })).id; await move(m, "contracts", ct, "sent"); await doc(m, "contracts", ct, "contract_signed"); await move(m, "contracts", ct, "signed"); await go(p, "travel_ready");
  const tv = (await m.post("/travels", { application_id: p.app, airline: "Example Air", flight_no: `EX ${110 + i}`, ticket_no: `T-${i}`, departs_at: at(i < 2 ? -1 : 5, 21), from_airport: "KTM", to_airport: ({ AE: "DXB", PL: "WAW" })[country] ?? "DOH" })).id; await move(m, "travels", tv, "booked"); if (i < 2) { for (const [on, id, x] of [["visas", vs, "visa_copy"], ["travels", tv, "ticket"], ["applications", p.app, "insurance"], ["applications", p.app, "orientation_certificate"]]) await doc(m, on, id, x); await move(m, "travels", tv, "departed"); await go(p, "deployed"); }
}
const drawer = (await k.get("/storage_locations?pageSize=50")).items.find((l) => l.number === "LOC-000002").id;
for (const p of people.slice(0, 12)) await k.post(`/passports/${p.passport}/events`, { kind: "location_changed", locationId: drawer }).catch(() => null);
for (const [i, p] of people.slice(6, 9).entries()) { const proof = await doc(k, "passports", p.passport, "dispatch_proof", false); await k.post(`/passports/${p.passport}/dispatches`, { recipientKind: "embassy", recipient: "Visa section", recipientOrg: "Example Embassy", method: "courier", destination: "Kathmandu", trackingNo: `EX-TR-${i}`, dispatchedOn: day(-12), expectedReturnOn: day(i ? 6 : -2), reason: "Visa stamping", proof: [proof] }); }
const acc = Object.fromEntries((await a.get("/accounting/accounts")).items.map((x) => [x.code, x.id]));
for (const [i, p] of people.slice(0, 9).entries()) {
  const iv = (await a.post("/accounting/invoices", { kind: "sales", partyType: "candidates", partyId: p.id, date: day(-25 + i), dueOn: day(-10 + i), currency: "NPR", lines: [{ description: "Service fee", accountId: acc["4200"], quantity: "1", unitPrice: "10000" }] })).id; await a.post(`/accounting/invoices/${iv}/post`);
  if (i < 6) await a.post("/accounting/settlements", { kind: "receipt", partyType: "candidates", partyId: p.id, date: day(-20 + i), accountId: acc[i % 2 ? "1210" : "1110"], currency: "NPR", amount: i === 4 ? "4000" : "10000", method: i % 2 ? "bank_transfer" : "cash", reference: i % 2 ? `EX-${i}` : undefined, purpose: "invoice", allocations: [{ invoiceId: iv, amount: i === 4 ? "4000" : "10000" }] });
}
for (const [n, x, y] of [["Office rent", "5200", "35000"], ["Internet and electricity", "5210", "4800.50"]]) { const j = (await a.post("/accounting/vouchers", { type: "journal", date: day(-3), narration: n, lines: [{ accountId: acc[x], debit: y }, { accountId: acc["1310"], credit: y }] })).id; if (x === "5200") await a.post(`/accounting/vouchers/${j}/submit`); }
await m.post("/tasks", { title: "Call candidates about the interview day", due_on: day(1), priority: "normal" }); await m.post("/tickets", { subject: "Question about documents", body: "Which photo size is needed?" }).catch(() => null);
await m.post("/complaints", { category: "salary", severity: "high", description: "Salary of the first month was late.", candidate_id: people[0].id }).catch((e) => console.warn(String(e)));
console.log(`Added ${people.length} fictional candidates with their applications, passports and payments.`);
