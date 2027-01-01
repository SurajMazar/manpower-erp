//! From an employer's demand to a departed candidate, plus the passport register.
mod common;
use common::*;
/// The approval rule is a setting of the whole organization, so the two tests that depend on it take turns.
static CUSTODY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
async fn t() -> T { start("recruitment", 1).await }

/// Employer, demand, government approval and a published vacancy.
async fn vacancy(t: &T, workers: i32) -> (Uuid, Uuid, String) {
    let (m, c) = (t.demo("manager").await, t.demo("compliance").await);
    let e = t.post(&m, "/employers", json!({"name": format!("Gulf Works {}", unique()), "country": "QA"})).await.id();
    t.verified(&m, &c, "employers", e, "employer_registration").await;
    for to in ["under_verification", "verified"] { t.post(&c, &format!("/employers/{e}/transition"), json!({"to": to})).await.ok(); }
    let d = t.post(&m, "/demands", json!({"employer_id": e, "country": "QA", "job_title": "Mason", "workers": workers, "salary": "1800.00", "currency": "QAR", "contract_months": 24, "hours_per_day": "8", "days_per_week": 6, "accommodation": "provided", "food": "provided"})).await.id();
    let mv = |u: U, to: &'static str| async move { t.post(&u, &format!("/demands/{d}/transition"), json!({"to": to})).await };
    mv(m.clone(), "internal_review").await.ok();
    assert_eq!(mv(m.clone(), "awaiting_documents").await.status, 400, "the creator cannot approve the own demand");
    mv(c.clone(), "awaiting_documents").await.ok();
    assert!(mv(m.clone(), "ready").await.is(409)["message"].as_str().unwrap().contains("missing"));
    for code in ["demand_letter", "power_of_attorney", "employment_contract"] { t.verified(&m, &c, "demands", d, code).await; }
    mv(m.clone(), "ready").await.ok();
    let submit = json!({"office": "Department of Foreign Employment", "issuingAuthority": "Department of Foreign Employment", "submittedOn": today(0)});
    let a = t.post(&c, &format!("/demands/{d}/approvals"), submit).await.id();
    let v = json!({"demand_id": d, "title": format!("Mason {}", unique()), "category": "Construction", "openings": workers, "apply_by": today(30), "description": "Masonry work"});
    assert_eq!(t.post(&m, "/vacancies", v.clone()).await.status, 409, "no approval, no vacancy");
    let proof = t.verified(&m, &c, "demands", d, "government_approval").await;
    let ok = json!({"decision": "approved", "ltNumber": format!("LT-{}", unique()), "approvedOn": today(0), "validUntil": today(180), "approvedWorkers": workers, "evidence": [proof]});
    let mut none = ok.clone(); none["evidence"] = json!([]);
    assert_eq!(t.post(&c, &format!("/demands/{d}/approvals/{a}/decision"), none).await.status, 422, "an approval needs evidence");
    t.post(&c, &format!("/demands/{d}/approvals/{a}/decision"), ok).await.ok();
    let vid = t.post(&m, "/vacancies", v).await.id();
    t.post(&m, &format!("/vacancies/{vid}/transition"), json!({"to": "published"})).await.ok();
    let slug = t.get(&m, &format!("/vacancies/{vid}")).await.ok()["slug"].as_str().unwrap().to_string();
    (d, vid, slug)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_candidate_goes_from_application_to_departure() {
    let t = t().await;
    let (m, c) = (t.demo("manager").await, t.demo("compliance").await);
    let (d, v, _) = vacancy(&t, 1).await;
    let who = t.candidate(&m).await;
    let a = t.post(&m, "/applications", json!({"candidateId": who, "vacancyId": v})).await.id();
    assert_eq!(t.post(&m, "/applications", json!({"candidateId": who, "vacancyId": v})).await.status, 409, "one active application per vacancy");
    let go = |to: &'static str| { let (t, m) = (&t, m.clone()); async move { t.post(&m, &format!("/applications/{a}/move"), json!({"to": to})).await } };
    assert_eq!(go("deployed").await.status, 409, "stages cannot be skipped");
    go("documents").await.ok();
    assert_eq!(go("screening").await.status, 409, "a passport is required");
    let p = t.passport(&m, who, "physical").await;
    t.verified(&m, &c, "candidates", who, "passport_scan").await;
    t.post(&t.demo("verifier").await, &format!("/passports/{p}/verify"), json!({"approve": true})).await.ok();
    go("screening").await.ok(); go("interview").await.ok();
    assert_eq!(go("shortlisted").await.status, 409);
    let i = t.post(&m, "/interviews", json!({"application_id": a, "round_name": "First round", "starts_at": at(0), "mode": "in_person", "result": "pass"})).await.id();
    t.post(&m, &format!("/interviews/{i}/transition"), json!({"to": "completed"})).await.ok();
    for s in ["shortlisted", "selected", "medical"] { go(s).await.ok(); }
    let md = t.post(&m, "/medicals", json!({"application_id": a, "provider": "City Clinic", "result_on": today(0), "expires_on": today(90)})).await.id();
    for to in ["pending", "fit"] { t.post(&m, &format!("/medicals/{md}/transition"), json!({"to": to})).await.ok(); }
    go("training").await.ok();
    let tr = t.post(&m, "/trainings", json!({"application_id": a, "course": "Orientation", "provider": "Training Centre", "starts_on": today(0)})).await.id();
    for to in ["attending", "completed"] { t.post(&m, &format!("/trainings/{tr}/transition"), json!({"to": to})).await.ok(); }
    go("visa").await.ok();
    let vs = t.post(&m, "/visas", json!({"application_id": a, "country": "QA", "category": "Work", "submitted_on": today(0), "visa_no": "V-123456", "issued_on": today(0), "expires_on": today(365)})).await.id();
    for code in ["photo", "medical_report", "passport_scan"] { t.verified(&m, &c, "applications", a, code).await; }
    t.post(&m, &format!("/visas/{vs}/transition"), json!({"to": "submitted"})).await.ok();
    assert_eq!(go("contract").await.status, 409, "the visa is not approved yet");
    t.post(&m, &format!("/visas/{vs}/transition"), json!({"to": "approved"})).await.ok();
    go("contract").await.ok();
    let k = t.post(&m, "/contracts", json!({"application_id": a, "kind": "employment", "salary": "1700.00", "currency": "QAR", "contract_months": 24, "signed_on": today(0)})).await.id();
    t.post(&m, &format!("/contracts/{k}/transition"), json!({"to": "sent"})).await.ok();
    assert_eq!(t.post(&m, &format!("/contracts/{k}/transition"), json!({"to": "signed"})).await.status, 409, "the signed file is missing");
    t.verified(&m, &c, "contracts", k, "contract_signed").await;
    t.post(&m, &format!("/contracts/{k}/transition"), json!({"to": "signed"})).await.ok();
    let cmp = t.get(&m, &format!("/applications/{a}/comparison")).await.ok().to_string();
    assert!(cmp.contains("1700") && cmp.contains("1800"), "the lower salary in the contract is visible: {cmp}");
    go("travel_ready").await.ok();
    let tv = t.post(&m, "/travels", json!({"application_id": a, "airline": "Example Air", "flight_no": "EX 101", "ticket_no": "T-1", "departs_at": at(3), "from_airport": "KTM", "to_airport": "DOH"})).await.id();
    assert_eq!(go("deployed").await.status, 409);
    t.post(&m, &format!("/travels/{tv}/transition"), json!({"to": "booked"})).await.ok();
    // Nobody leaves without the papers the checklist names, neither through the workflow nor through the flight.
    for r in [go("deployed").await, t.post(&m, &format!("/travels/{tv}/transition"), json!({"to": "departed"})).await] {
        assert_eq!(r.status, 409);
        for paper in ["Visa", "Air ticket", "Insurance policy", "Orientation certificate"] { assert!(r.body.to_string().contains(&format!("“{paper}” is missing")), "{paper}: {}", r.body); }
        assert!(!r.body.to_string().contains("Signed contract"), "the file on the contract counts: {}", r.body);
    }
    t.verified(&m, &c, "visas", vs, "visa_copy").await;
    t.verified(&m, &c, "travels", tv, "ticket").await;
    t.verified(&m, &c, "applications", a, "orientation_certificate").await;
    let r = go("deployed").await;
    assert!(r.status == 409 && r.body.to_string().contains("Insurance policy") && !r.body.to_string().contains("Air ticket"), "{}", r.body);
    t.verified(&m, &c, "applications", a, "insurance").await;
    t.post(&m, &format!("/travels/{tv}/transition"), json!({"to": "departed"})).await.ok();
    go("deployed").await.ok();
    let h = t.get(&m, &format!("/applications/{a}")).await.ok();
    assert_eq!(h["history"].as_array().unwrap().len(), 12, "{}", h["history"]);
    assert!(t.get(&m, &format!("/demands/{d}/capacity")).await.ok().to_string().contains('1'));
}
#[tokio::test(flavor = "multi_thread")]
async fn places_cannot_be_oversold_at_the_same_moment() {
    let t = t().await;
    let (m, c) = (t.demo("manager").await, t.demo("compliance").await);
    let (_, v, _) = vacancy(&t, 1).await;
    let mut apps = vec![];
    for _ in 0..2 {
        let who = t.candidate(&m).await;
        let p = t.passport(&m, who, "virtual").await;
        t.verified(&m, &c, "candidates", who, "passport_scan").await;
        t.post(&t.demo("verifier").await, &format!("/passports/{p}/verify"), json!({"approve": true})).await.ok();
        let a = t.post(&m, "/applications", json!({"candidateId": who, "vacancyId": v})).await.id();
        let i = t.post(&m, "/interviews", json!({"application_id": a, "round_name": "First round", "starts_at": at(0), "mode": "in_person", "result": "pass"})).await.id();
        t.post(&m, &format!("/interviews/{i}/transition"), json!({"to": "completed"})).await.ok();
        for s in ["documents", "screening", "interview", "shortlisted"] { t.post(&m, &format!("/applications/{a}/move"), json!({"to": s})).await.ok(); }
        apps.push(a);
    }
    let paths: Vec<String> = apps.iter().map(|a| format!("/applications/{a}/move")).collect();
    let (x, y) = tokio::join!(t.post(&m, &paths[0], json!({"to": "selected"})), t.post(&m, &paths[1], json!({"to": "selected"})));
    let mut s = [x.status, y.status]; s.sort_unstable();
    assert_eq!(s, [200, 409], "{} {}", x.body, y.body);
}
#[tokio::test(flavor = "multi_thread")]
async fn passport_custody_is_complete_and_cannot_be_rewritten() {
    let _turn = CUSTODY.lock().await;
    let t = t().await;
    let (k, v, m) = (t.demo("custodian").await, t.demo("verifier").await, t.demo("manager").await);
    let who = t.candidate(&m).await;
    let number = format!("PA{}", unique());
    let p = t.post(&k, "/passports", passport(who, "physical", &number)).await.id();
    let other = t.candidate(&m).await;
    let mut blank = passport(other, "physical", "PB000001"); blank["expiresOn"] = "".into();
    assert_eq!(t.post(&k, "/passports", blank).await.is(422)["fields"]["expiresOn"], "This is required", "an empty date is explained at its field");
    assert_eq!(t.post(&k, "/passports", passport(other, "physical", &number.to_lowercase())).await.status, 409, "the same number again");
    let l = t.get(&k, "/passports").await.ok().to_string();
    assert!(!l.contains(&number), "lists never show the full number");
    assert_eq!(t.get(&k, &format!("/passports?q={number}")).await.ok()["total"], 1, "but the full number finds it");
    assert_eq!(t.post(&k, &format!("/passports/{p}/number"), Value::Null).await.ok()["number"], number.as_str());
    assert_eq!(t.post(&t.demo("recruiter").await, &format!("/passports/{p}/number"), Value::Null).await.status, 403);
    let drawer = t.one::<Uuid>("select id from storage_locations where number = 'LOC-000002'").await;
    t.post(&k, &format!("/passports/{p}/events"), json!({"kind": "location_changed", "locationId": drawer})).await.ok();
    let body = json!({"recipientKind": "embassy", "recipient": "Visa desk", "recipientOrg": "Embassy", "method": "courier", "destination": "Kathmandu", "trackingNo": "TR-1", "dispatchedOn": today(0), "expectedReturnOn": today(10), "reason": "Visa stamping", "proof": []});
    let r = t.post(&k, &format!("/passports/{p}/dispatches"), body.clone()).await.is(422);
    assert!(r["fields"]["proof"].is_string(), "{r}");
    let proof = t.upload(&k, "/documents", &[("ownerType", "passports"), ("ownerId", &p.to_string()), ("typeId", &t.doc_type(k.org, "dispatch_proof").await)], "receipt.pdf", &pdf()).await.id();
    let mut body = body; body["proof"] = json!([proof]);
    let path = format!("/passports/{p}/dispatches");
    let (a, b) = tokio::join!(t.post(&k, &path, body.clone()), t.post(&m, &path, body.clone()));
    let mut s = [a.status, b.status]; s.sort_unstable();
    assert_eq!(s, [201, 409], "two people cannot send the same passport");
    let d = if a.status == 201 { a.id() } else { b.id() };
    let receipt = t.get(&k, &format!("/passports/dispatches/{d}/receipt")).await;
    assert!(receipt.bytes.starts_with(b"%PDF"), "{}", receipt.body);
    assert!(t.one::<i64>("select count(*) from tasks where subject_type = 'passports'").await > 0, "a follow-up task is opened");
    t.post(&k, &format!("/passports/dispatches/{d}/acknowledge"), json!({"by": "Visa desk"})).await.ok();
    let ret = json!({"number": number, "condition": "Good", "locationId": drawer});
    let mut wrong = ret.clone(); wrong["number"] = json!("PA0000000");
    assert!(t.post(&k, &format!("/passports/dispatches/{d}/return"), wrong).await.status >= 400, "another booklet came back");
    t.post(&k, &format!("/passports/dispatches/{d}/return"), ret).await.ok();
    assert_eq!(t.get(&v, &format!("/passports/{p}")).await.ok()["custody_state"], "in_office");
    assert!(t.get(&k, &format!("/passports/{p}/events")).await.ok()["items"].as_array().unwrap().len() >= 4);
    for q in ["update custody_events set reason = 'x'", "delete from custody_events", "delete from passports"] {
        let mut tx = t.app.tx(k.org).await.unwrap();
        assert!(sqlx::query(q).execute(&mut *tx).await.is_err(), "the database itself refuses: {q}");
    }
    let labels = t.post(&k, "/passports/labels", json!({"ids": [p]})).await;
    assert!(labels.bytes.starts_with(b"%PDF"));
}
#[tokio::test(flavor = "multi_thread")]
async fn dispatch_approval_needs_a_second_person() {
    let _turn = CUSTODY.lock().await;
    let t = t().await;
    let admin = t.demo("admin").await;
    let (k, m) = (t.demo("custodian").await, t.demo("manager").await);
    let who = t.candidate(&m).await;
    let p = t.passport(&m, who, "physical").await;
    let proof = t.upload(&m, "/documents", &[("ownerType", "passports"), ("ownerId", &p.to_string()), ("typeId", &t.doc_type(k.org, "dispatch_proof").await)], "receipt.pdf", &pdf()).await.id();
    // Only this passport's request is made while the rule is on; the setting is put back at once.
    t.put(&admin, "/settings/custody", json!({"dispatchApproval": true})).await.ok();
    let r = t.post(&m, &format!("/passports/{p}/dispatches"), json!({"recipientKind": "candidate", "recipient": "Owner", "method": "hand", "destination": "Office", "dispatchedOn": today(0), "reason": "Returned to owner", "proof": [proof]})).await;
    t.put(&admin, "/settings/custody", json!({"dispatchApproval": false})).await.ok();
    let r = r.ok();
    assert_eq!(r["status"], "awaiting_approval");
    let path = format!("/passports/dispatches/{}/approve", r["id"].as_str().unwrap());
    assert_eq!(t.post(&m, &path, json!({"approve": true})).await.status, 400, "not by the person who asked");
    assert_eq!(t.post(&k, &path, json!({"approve": true})).await.status, 403, "not without the permission");
    t.post(&admin, &path, json!({"approve": true})).await.ok();
    assert_eq!(t.get(&m, &format!("/passports/{p}")).await.ok()["custody_state"], "dispatched");
}
#[tokio::test(flavor = "multi_thread")]
async fn inventory_finds_missing_and_unexpected_passports() {
    let t = t().await;
    let (k, m) = (t.demo("custodian").await, t.demo("manager").await);
    let drawer = t.one::<Uuid>("select id from storage_locations where number = 'LOC-000003'").await;
    let mut codes = vec![];
    for _ in 0..2 {
        let p = t.passport(&k, t.candidate(&m).await, "physical").await;
        t.post(&k, &format!("/passports/{p}/events"), json!({"kind": "location_changed", "locationId": drawer})).await.ok();
        codes.push(t.get(&k, &format!("/passports/{p}")).await.ok()["number"].as_str().unwrap().to_string());
    }
    let branch = t.one::<Uuid>("select b.id from branches b join organizations o on o.id = b.org_id where code = 'HO' and o.slug <> 'other'").await;
    let c = t.post(&k, "/passports/inventory", json!({"branchId": branch, "locationId": drawer})).await.id();
    t.post(&k, &format!("/passports/inventory/{c}/scans"), json!({"code": codes[0]})).await.ok();
    t.post(&k, &format!("/passports/inventory/{c}/finish"), Value::Null).await.ok();
    let r = t.get(&k, &format!("/passports/inventory/{c}")).await.ok().to_string();
    assert!(r.contains(&codes[1]), "the passport that was not scanned is reported: {r}");
}
#[tokio::test(flavor = "multi_thread")]
async fn published_workflows_keep_their_version() {
    let t = t().await;
    let (admin, m) = (t.demo("admin").await, t.demo("manager").await);
    let (_, v, _) = vacancy(&t, 2).await;
    let a = t.post(&m, "/applications", json!({"candidateId": t.candidate(&m).await, "vacancyId": v})).await.id();
    let w = t.get(&admin, "/workflows").await.ok()["items"][0]["id"].as_str().unwrap().to_string();
    let one = t.get(&admin, &format!("/workflows/{w}")).await.ok();
    let mut graph = one["versions"][0]["graph"].clone();
    graph["stages"][1]["name"] = json!("Papers");
    t.put(&admin, &format!("/workflows/{w}/draft"), graph.clone()).await.ok();
    let before = t.get(&m, &format!("/applications/{a}")).await.ok()["stages"].to_string();
    t.post(&admin, &format!("/workflows/{w}/publish"), Value::Null).await.ok();
    let after = t.get(&m, &format!("/applications/{a}")).await.ok()["stages"].to_string();
    assert_eq!(before, after, "a running application keeps the version it started with");
    let mut broken = graph.clone(); broken["transitions"] = json!([]);
    let r = t.put(&admin, &format!("/workflows/{w}/draft"), broken).await;
    assert!(r.status >= 400 || t.post(&admin, &format!("/workflows/{w}/publish"), Value::Null).await.status >= 400, "a broken graph cannot be published");
}
#[tokio::test(flavor = "multi_thread")]
async fn edits_do_not_overwrite_each_other_and_repeats_are_recognised() {
    let t = t().await;
    let m = t.demo("manager").await;
    let c = t.candidate(&m).await;
    let v = t.get(&m, &format!("/candidates/{c}")).await.ok()["version"].clone();
    t.patch(&m, &format!("/candidates/{c}"), json!({"version": v, "district": "Kaski"})).await.ok();
    assert_eq!(t.patch(&m, &format!("/candidates/{c}"), json!({"version": v, "district": "Lalitpur"})).await.status, 409);
    let n = unique();
    let body = json!({"full_name": format!("Repeat {n}"), "date_of_birth": "1990-01-01", "gender": "male", "phone": "9800000001"});
    let send = |b: Value| { let r = t.request(Some(&m), "POST", "/candidates").header("content-type", "application/json").header("idempotency-key", &n).body(b.to_string().into()).unwrap(); t.raw(r, m.ip) };
    let (a, b) = (send(body.clone()).await.ok(), send(body.clone()).await.ok());
    assert_eq!(a["id"], b["id"]);
    let mut other = body.clone(); other["gender"] = json!("female");
    assert_eq!(send(other).await.status, 409);
    let dup = t.post(&m, "/candidates", body).await.is(409);
    assert_eq!(dup["code"], "possible_duplicate");
    let csv = format!("full_name,date_of_birth,gender,phone\nImport {n},1991-02-03,male,9811111111\nBad row,not-a-date,male,98\n");
    let r = t.raw(t.request(Some(&m), "POST", "/import/candidates").header("content-type", "text/csv").body(csv.into()).unwrap(), m.ip).await.ok();
    assert!(r.to_string().contains("date_of_birth"), "{r}");
}
#[tokio::test(flavor = "multi_thread")]
async fn imports_save_everything_or_nothing() {
    let t = t().await;
    let (m, r) = (t.demo("manager").await, t.demo("auditor").await);
    let n = unique();
    let send = async |u: &U, path: &str, csv: String| t.raw(t.request(Some(u), "POST", path).header("content-type", "text/csv").body(axum::body::Body::from(csv)).unwrap(), u.ip).await;
    let count = async || -> i64 { sqlx::query_scalar("select count(*) from candidates where full_name like $1").bind(format!("%{n}")).fetch_one(&t.app.sys).await.unwrap() };
    let head = "full_name,date_of_birth,gender,phone";
    let bad = format!("{head}\nAsha {n},1996-02-03,female,9811111111\nBina {n},not-a-date,female,9822222222\n");
    let out = send(&m, "/import/candidates?commit=true", bad).await.ok();
    assert_eq!((&out["valid"], &out["saved"], &out["problems"][0]["row"]), (&json!(1), &json!(false), &json!(3)), "{out}");
    assert_eq!(count().await, 0, "one wrong row keeps the whole file out");
    let good = format!("\u{feff}{head}\nAsha {n},1996-02-03,female,9811111111\nBina {n},1997-02-03,female,9822222222\n");
    assert_eq!(send(&m, "/import/candidates", good.clone()).await.ok()["saved"], false);
    assert_eq!(count().await, 0, "a check alone saves nothing");
    assert_eq!(send(&m, "/import/candidates?commit=true", good.clone()).await.ok()["saved"], true);
    assert_eq!(count().await, 2);
    assert_eq!(send(&m, "/import/candidates?commit=true", format!("{head},org_id\nX,1996-02-03,female,98,{}\n", m.org)).await.status, 400);
    assert_eq!(send(&r, "/import/candidates?commit=true", good).await.status, 403);
}
#[tokio::test(flavor = "multi_thread")]
async fn labels_and_packets_are_real_pdfs() {
    let t = t().await;
    let (m, v, a) = (t.demo("manager").await, t.demo("verifier").await, t.demo("accountant").await);
    let c = t.candidate(&m).await;
    let p = t.passport(&m, c, "physical").await;
    let number = t.get(&m, &format!("/passports/{p}")).await.ok()["number"].as_str().unwrap().to_string();
    let l = t.post(&m, "/passports/labels", json!({"ids": [p]})).await;
    assert!(l.status == 200 && lopdf::Document::load_mem(&l.bytes).unwrap().get_pages().len() == 1);
    // A hand scanner types the code of the label, in any case.
    assert_eq!(t.get(&m, &format!("/passports/scan/{}", number.to_lowercase())).await.ok()["id"], json!(p));
    assert_eq!(t.get(&m, "/passports/scan/PP-999999").await.status, 404);
    let (one, two) = (t.verified(&m, &v, "candidates", c, "passport_scan").await, t.verified(&m, &v, "candidates", c, "cv").await);
    let k = t.post(&m, "/documents/packet", json!({"ids": [one, two], "title": "File for the embassy", "watermark": "COPY"})).await;
    assert_eq!(k.status, 200, "{}", k.body);
    assert_eq!(lopdf::Document::load_mem(&k.bytes).unwrap().get_pages().len(), 3, "a cover and both documents");
    assert_eq!(t.post(&a, "/documents/packet", json!({"ids": [one], "title": "x"})).await.status, 403);
}
