//! Who may do what, and what an attacker may not.
mod common;
use axum::body::Body;
use common::*;
async fn t() -> T { start("security", 3).await }
fn password() -> String { erp_api::config::opt("DEMO_PASSWORD").unwrap() }
fn code(secret: &str, back: u64) -> String {
    let s = totp_rs::Secret::try_from_base32(secret).unwrap();
    let t = totp_rs::Builder::new().with_secret(s).with_skew(1).with_account_name("x").with_issuer(Some("x")).build().unwrap();
    t.generate(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() - back * 30).to_string()
}
fn from(r: &R, t: &T) -> U { U { id: Uuid::nil(), org: Uuid::nil(), cookie: r.headers["set-cookie"].to_str().unwrap().split(';').next().unwrap().into(), csrf: r.body["csrf"].as_str().unwrap().into(), ip: [203, 0, 113, if t.origin.is_empty() { 1 } else { 7 }] } }

#[tokio::test(flavor = "multi_thread")]
async fn administrators_cannot_sign_in_without_a_second_factor() {
    let t = t().await;
    let login = |p: String| t.send(None, "POST", "/auth/login", json!({"email": "admin@example.com", "password": p}));
    let wrong = login("wrong-password".into()).await.is(401);
    let none = t.send(None, "POST", "/auth/login", json!({"email": "nobody@example.com", "password": "wrong-password"})).await.is(401);
    assert_eq!((&wrong["code"], &wrong["message"]), (&none["code"], &none["message"]), "the answer does not tell which accounts exist");
    let r = login(password()).await;
    assert!(r.headers.get("set-cookie").is_none(), "no session before the second factor");
    let b = r.ok();
    assert_eq!(b["next"], "mfa_enroll");
    let (ch, secret) = (b["challenge"].as_str().unwrap(), b["secret"].as_str().unwrap().to_string());
    assert_eq!(t.send(None, "POST", "/auth/mfa", json!({"challenge": ch, "code": "000000"})).await.status, 401);
    let done = t.send(None, "POST", "/auth/mfa", json!({"challenge": ch, "code": code(&secret, 1)})).await;
    let codes = done.body["recoveryCodes"].as_array().unwrap().clone();
    assert_eq!(codes.len(), 10);
    let cookie = done.headers["set-cookie"].to_str().unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"));
    let u = from(&done, &t);
    assert_eq!(t.get(&u, "/auth/me").await.ok()["isSuper"], true);
    assert_eq!(t.send(None, "POST", "/auth/mfa", json!({"challenge": ch, "code": code(&secret, 0)})).await.status, 401, "a challenge works once");
    let next = || async { login(password()).await.ok()["challenge"].as_str().unwrap().to_string() };
    let c = next().await;
    assert_eq!(t.send(None, "POST", "/auth/mfa", json!({"challenge": c, "code": code(&secret, 1)})).await.status, 401, "a code works once");
    t.send(None, "POST", "/auth/mfa", json!({"challenge": c, "code": code(&secret, 0)})).await.ok();
    let (c, rc) = (next().await, codes[0].as_str().unwrap());
    t.send(None, "POST", "/auth/mfa", json!({"challenge": c, "code": rc, "method": "recovery"})).await.ok();
    let c = next().await;
    assert_eq!(t.send(None, "POST", "/auth/mfa", json!({"challenge": c, "code": rc, "method": "recovery"})).await.status, 401, "a recovery code works once");
    for _ in 0..4 { t.send(None, "POST", "/auth/mfa", json!({"challenge": c, "code": "111111"})).await.is(401); }
    assert_eq!(t.send(None, "POST", "/auth/mfa", json!({"challenge": c, "code": codes[1], "method": "recovery"})).await.status, 401, "five attempts per challenge");
}
#[tokio::test(flavor = "multi_thread")]
async fn guessing_passwords_is_limited() {
    let t = t().await;
    let mut last = 0;
    for _ in 0..11 { last = t.send(None, "POST", "/auth/login", json!({"email": "auditor@example.com", "password": "guess"})).await.status; if last == 429 { break; } }
    assert_eq!(last, 429);
}
#[tokio::test(flavor = "multi_thread")]
async fn sessions_end_when_they_should() {
    let t = t().await;
    let r = t.send(None, "POST", "/auth/login", json!({"email": "recruiter@example.com", "password": password()})).await;
    let u = from(&r, &t);
    t.get(&u, "/auth/me").await.ok();
    t.post(&u, "/auth/logout", Value::Null).await.ok();
    assert_eq!(t.get(&u, "/auth/me").await.status, 401, "signing out ends the session on the server");
    let (a, b) = (t.demo("recruiter").await, t.demo("recruiter").await);
    t.post(&a, "/auth/sessions/revoke-others", Value::Null).await.ok();
    assert_eq!((t.get(&a, "/auth/me").await.status, t.get(&b, "/auth/me").await.status), (200, 401));
    sqlx::query("update sessions set last_seen_at = now() - interval '61 minutes' where user_id = $1").bind(a.id).execute(&t.app.sys).await.unwrap();
    assert_eq!(t.get(&a, "/auth/me").await.status, 401, "idle too long");
    let (admin, p) = (t.demo("admin").await, t.demo("cashier").await);
    t.post(&admin, &format!("/users/{}/status", p.id), json!({"status": "suspended", "reason": "Left"})).await.ok();
    assert_eq!(t.get(&p, "/auth/me").await.status, 401, "a suspended person is out at once");
    t.post(&admin, &format!("/users/{}/status", p.id), json!({"status": "active", "reason": "Back"})).await.ok();
}
#[tokio::test(flavor = "multi_thread")]
async fn other_sites_cannot_act_for_a_signed_in_person() {
    let t = t().await;
    let m = t.demo("manager").await;
    let go = |origin: &str, csrf: &str| { let r = axum::http::Request::builder().method("POST").uri("/api/v1/tasks").header("origin", origin).header("cookie", &m.cookie).header("x-csrf-token", csrf).header("content-type", "application/json").body(Body::from(json!({"title": "x"}).to_string())).unwrap(); t.raw(r, m.ip) };
    assert_eq!(go("https://evil.example", &m.csrf).await.status, 403);
    assert_eq!(go(&t.origin, "").await.status, 403);
    assert_eq!(go(&t.origin, &m.csrf).await.status, 201);
    let r = t.get(&m, "/auth/me").await;
    assert_eq!((r.headers["x-content-type-options"].to_str().unwrap(), r.headers["cache-control"].to_str().unwrap()), ("nosniff", "no-store"));
}
#[tokio::test(flavor = "multi_thread")]
async fn organizations_and_branches_are_separate() {
    let t = t().await;
    sqlx::query("update users set status = 'active' where email = 'owner@other.example'").execute(&t.app.sys).await.unwrap();
    let (m, other, p) = (t.demo("manager").await, t.user("owner@other.example").await, t.demo("pokhara").await);
    let c = t.candidate(&m).await;
    let pp = t.passport(&m, c, "physical").await;
    let d = t.upload(&m, "/documents", &[("ownerType", "candidates"), ("ownerId", &c.to_string()), ("typeId", &t.doc_type(m.org, "cv").await)], "cv.pdf", &pdf()).await.id();
    for who in [&other, &p] {
        for path in [format!("/candidates/{c}"), format!("/passports/{pp}"), format!("/documents/{d}"), format!("/passports/{pp}/events"), format!("/candidates/{c}/history")] { let r = t.get(who, &path).await; assert!([403, 404].contains(&r.status), "{path}: {}", r.status); }
        assert!([403, 404].contains(&t.post(who, &format!("/documents/{d}/access"), json!({})).await.status));
        assert!([403, 404].contains(&t.patch(who, &format!("/candidates/{c}"), json!({"version": 1, "district": "X"})).await.status));
        assert!([403, 404].contains(&t.post(who, &format!("/passports/{pp}/events"), json!({"kind": "checked_out", "recipient": "x", "reason": "x"})).await.status));
    }
    assert!(!t.get(&p, "/candidates").await.ok().to_string().contains(&c.to_string()));
    let mut tx = t.app.tx(other.org).await.unwrap();
    let n: i64 = sqlx::query_scalar("select count(*) from candidates where id = $1").bind(c).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(n, 0, "the database hides other organizations even if a query forgets to");
    let n: i64 = sqlx::query_scalar("select count(*) from candidates").fetch_one(&t.app.pool).await.unwrap();
    assert_eq!(n, 0, "and shows nothing without an organization");
    assert!(sqlx::query("insert into tasks (org_id, title) values ($1, 'x')").bind(m.org).execute(&mut *tx).await.is_err());
}
#[tokio::test(flavor = "multi_thread")]
async fn nobody_raises_their_own_rights() {
    let t = t().await;
    let (admin, m, a) = (t.demo("admin").await, t.demo("manager").await, t.demo("auditor").await);
    let roles = t.get(&admin, "/roles").await.ok();
    let role = |n: &str| roles["items"].as_array().unwrap().iter().find(|r| r["name"] == n).unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(t.post(&m, &format!("/users/{}/roles", m.id), json!({"roleId": role("Accountant")})).await.status, 403);
    assert!(t.post(&admin, &format!("/users/{}/roles", admin.id), json!({"roleId": role("Accountant")})).await.status >= 400, "not even an administrator changes their own access");
    assert_eq!(t.post(&a, "/candidates", json!({"full_name": "X", "date_of_birth": "1990-01-01", "gender": "male"})).await.status, 403);
    let c = t.candidate(&m).await;
    for (k, v) in [("org_id", json!(Uuid::new_v4())), ("status", json!("placed")), ("number", json!("CAN-1")), ("created_by", json!(m.id)), ("legal_hold", json!("x"))] { let r = t.patch(&m, &format!("/candidates/{c}"), json!({"version": 1, k: v})).await; assert!(r.status >= 400, "{k} was accepted"); }
    let id = t.post(&admin, &format!("/users/{}/grants", a.id), json!({"permission": "candidate.create", "scope": "org", "expires_at": at(1), "expiresAt": at(1), "reason": "Cover"})).await;
    let id = if id.status == 201 { id } else { t.post(&admin, &format!("/users/{}/grants", a.id), json!({"permission": "candidate.create", "scope": "org", "expiresAt": at(1), "reason": "Cover"})).await }.id();
    t.post(&a, "/candidates", json!({"full_name": format!("Granted {}", unique()), "date_of_birth": "1990-01-01", "gender": "male"})).await;
    sqlx::query("update user_permissions set expires_at = now() - interval '1 minute' where id = $1").bind(id).execute(&t.app.sys).await.unwrap();
    assert_eq!(t.post(&a, "/candidates", json!({"full_name": "Y", "date_of_birth": "1990-01-01", "gender": "male"})).await.status, 403, "a temporary right ends by itself");
    sqlx::query("update sessions set step_up_at = now() - interval '11 minutes' where user_id = $1").bind(admin.id).execute(&t.app.sys).await.unwrap();
    let r = t.put(&admin, "/settings/accounting", json!({})).await.is(403);
    assert_eq!(r["code"], "step_up_required", "{r}");
    assert!(t.one::<i64>("select count(*) from audit_logs where action = 'access.denied'").await > 0, "refusals are recorded");
}
#[tokio::test(flavor = "multi_thread")]
async fn uploads_are_checked_and_links_expire() {
    let t = t().await;
    let (m, r) = (t.demo("manager").await, t.demo("recruiter").await);
    let c = t.candidate(&m).await.to_string();
    let ty = t.doc_type(m.org, "photo").await;
    let f = [("ownerType", "candidates"), ("ownerId", c.as_str()), ("typeId", ty.as_str())];
    for (n, b) in [("photo.jpg", b"<html><script>alert(1)</script></html>".to_vec()), ("photo.png", b"MZ\x90\x00\x03\x00\x00\x00".to_vec()), ("x.svg", b"<svg onload=alert(1)>".to_vec())] { assert_eq!(t.upload(&m, "/documents", &f, n, &b).await.status, 422, "{n}"); }
    assert_eq!(t.upload(&m, "/documents", &f, "big.pdf", &vec![b'x'; 26 * 1024 * 1024]).await.status, 413);
    let mut bomb = jpeg(50, 50); bomb.truncate(bomb.len() / 3);
    assert_eq!(t.upload(&m, "/documents", &f, "cut.jpg", &bomb).await.status, 422);
    let big = jpeg(3000, 2000);
    let up = t.upload(&m, "/documents", &f, "../../etc/passwd.jpg", &big).await.ok();
    assert_eq!((&up["width"], &up["height"], &up["optimized"]), (&json!(1920), &json!(1280), &json!(true)), "{up}");
    assert!(up["size"].as_i64().unwrap() < big.len() as i64 && up["fileName"] == "passwd.webp", "{up}");
    let id = up["id"].as_str().unwrap();
    let url = t.post(&m, &format!("/documents/{id}/access"), json!({})).await.ok()["url"].as_str().unwrap().to_string();
    let path = url.split("/api/v1").nth(1).unwrap().to_string();
    let got = t.get(&m, &path).await;
    assert!(got.status == 200 && got.headers["content-type"] == "image/webp" && got.bytes.starts_with(b"RIFF"));
    assert_eq!(image::load_from_memory(&got.bytes).unwrap().to_rgb8().dimensions(), (1920, 1280));
    assert!([401, 403, 404].contains(&t.get(&r, &path).await.status), "a link belongs to the session that asked for it");
    let mut forged = path.clone(); forged.pop(); forged.push(if path.ends_with('A') { 'B' } else { 'A' });
    assert!(t.get(&m, &forged).await.status >= 400);
    let pdf_type = t.doc_type(m.org, "cv").await;
    let js = String::from_utf8_lossy(&pdf()).replace("/Type/Catalog", "/Type/Catalog/OpenAction<</S/JavaScript/JS(app.alert(1))>>").into_bytes();
    let q = t.upload(&m, "/documents", &[("ownerType", "candidates"), ("ownerId", &c), ("typeId", &pdf_type)], "cv.pdf", &js).await.ok();
    assert_eq!(q["scanStatus"], "quarantined", "{q}");
    assert_eq!(t.post(&m, &format!("/documents/{}/access", q["id"].as_str().unwrap()), json!({})).await.status, 409);
    assert!(t.get(&m, "/documents/..%2F..%2Fetc%2Fpasswd").await.status >= 400);
}
#[tokio::test(flavor = "multi_thread")]
async fn candidates_see_only_their_own_records() {
    let t = t().await;
    let reg = |mail: String| json!({"name": "Sita Gurung", "email": mail, "phone": "9812345678", "dateOfBirth": "1996-02-03", "gender": "female", "password": "a-long-Passphrase-77", "acceptNotice": true});
    let (one, two) = (format!("c{}@example.org", unique().to_lowercase()), format!("c{}@example.org", unique().to_lowercase()));
    for m in [&one, &two, &one] { assert_eq!(t.send(None, "POST", "/portal/register", reg(m.clone())).await.status, 202, "registering twice gives the same answer"); }
    let mut weak = reg(format!("w{}@example.org", unique())); weak["password"] = json!("password123");
    assert_eq!(t.send(None, "POST", "/portal/register", weak).await.status, 422);
    let login = |mail: String, portal: bool| t.send(None, "POST", "/auth/login", json!({"email": mail, "password": "a-long-Passphrase-77", "portal": portal}));
    assert_eq!(login(one.clone(), true).await.status, 401, "the address must be confirmed first");
    for m in [&one, &two] {
        let id: Uuid = sqlx::query_scalar("select id from users where email = $1").bind(m).fetch_one(&t.app.sys).await.unwrap();
        let tok = erp_api::auth::issue_token(&t.app, id, "verify_email", 1).await.unwrap_or_else(|e| panic!("{e:?}"));
        t.send(None, "POST", "/portal/verify-email", json!({"token": tok})).await.ok();
        assert_eq!(t.send(None, "POST", "/portal/verify-email", json!({"token": tok})).await.status, 400, "the link works once");
    }
    assert_eq!(login(one.clone(), false).await.status, 401, "candidates cannot use the staff sign-in");
    let (a, b) = (from(&login(one.clone(), true).await, &t), from(&login(two.clone(), true).await, &t));
    for p in ["/candidates", "/passports", "/documents", "/users", "/reports", "/dashboard", "/settings", "/accounting/vouchers", "/meta", "/jobs", "/audit"] { assert_eq!(t.get(&a, p).await.status, 403, "{p}"); }
    assert_eq!(t.patch(&a, "/portal/profile", json!({"full_name": "Other"})).await.status, 422);
    t.patch(&a, "/portal/profile", json!({"district": "Kaski", "address": "Pokhara"})).await.ok();
    assert_eq!(t.get(&a, "/portal/profile").await.ok()["district"], "Kaski");
    let org: Uuid = t.one("select id from organizations where slug <> 'other'").await;
    let d = t.upload(&a, "/portal/documents", &[("typeId", &t.doc_type(org, "photo").await)], "me.jpg", &jpeg(400, 300)).await.id();
    assert_eq!(t.upload(&a, "/portal/documents", &[("typeId", &t.doc_type(org, "contract_signed").await)], "c.pdf", &pdf()).await.status, 403);
    t.post(&a, &format!("/portal/documents/{d}/access"), json!({})).await.ok();
    assert_eq!(t.post(&b, &format!("/portal/documents/{d}/access"), json!({})).await.status, 404);
    let k = t.post(&a, "/portal/tickets", json!({"subject": "Question", "message": "When?"})).await.ok();
    assert!(!t.get(&b, "/portal/tickets").await.ok().to_string().contains(k["number"].as_str().unwrap()));
    t.post(&a, "/portal/privacy/requests", json!({"kind": "erasure"})).await.ok();
    assert_eq!(t.post(&a, "/portal/privacy/requests", json!({"kind": "erasure"})).await.status, 409);
    let consent = t.get(&a, "/portal/privacy").await.ok()["consents"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(t.post(&b, &format!("/portal/consents/{consent}/withdraw"), Value::Null).await.status, 404);
    t.post(&a, &format!("/portal/consents/{consent}/withdraw"), Value::Null).await.ok();
    for p in ["overview", "document-types", "documents", "applications", "appointments"] { t.get(&a, &format!("/portal/{p}")).await.ok(); }
    // Erasure by the office, after the person asked for it.
    let c = t.demo("compliance").await;
    let (cid, rid): (Uuid, Uuid) = sqlx::query_as("select c.id, r.id from candidates c join privacy_requests r on r.candidate_id = c.id where c.email = $1").bind(&one).fetch_one(&t.app.sys).await.unwrap();
    t.post(&c, &format!("/privacy_requests/{rid}/transition"), json!({"to": "in_progress"})).await.ok();
    t.post(&c, &format!("/candidates/{cid}/legal-hold"), json!({"reason": "Dispute"})).await.ok();
    assert_eq!(t.post(&c, &format!("/privacy-requests/{rid}/erase"), Value::Null).await.status, 409, "a legal hold stops erasure");
    t.post(&c, &format!("/candidates/{cid}/legal-hold"), json!({"reason": null})).await.ok();
    assert_eq!(t.post(&c, &format!("/privacy-requests/{rid}/erase"), Value::Null).await.ok()["files"], 1);
    assert_eq!(t.get(&a, "/auth/me").await.status, 401);
    let left: String = sqlx::query_scalar("select full_name || coalesce(email, '') || coalesce(phone, '') from candidates where id = $1").bind(cid).fetch_one(&t.app.sys).await.unwrap();
    assert_eq!(left, "Erased person");
    erp_api::jobs::storage_check(&t.app).await.unwrap();
}
#[tokio::test(flavor = "multi_thread")]
async fn invitations_and_resets_use_single_links() {
    let t = t().await;
    let admin = t.demo("admin").await;
    let role = t.get(&admin, "/roles").await.ok()["items"].as_array().unwrap().iter().find(|r| r["name"] == "Cashier").unwrap()["id"].clone();
    let mail = format!("new{}@example.com", unique().to_lowercase());
    let branch: Uuid = t.one("select b.id from branches b join organizations o on o.id = b.org_id where code = 'HO' and o.slug <> 'other'").await;
    let id = t.post(&admin, "/users", json!({"email": mail, "name": "New Person", "roleIds": [role], "branchId": branch})).await.id();
    let tok = erp_api::auth::issue_token(&t.app, id, "invite", 72).await.unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(t.send(None, "POST", "/auth/reset", json!({"token": tok, "password": "another-Good-phrase-1"})).await.status, 400, "a link only works for its purpose");
    t.send(None, "POST", "/auth/activate", json!({"token": tok, "password": "another-Good-phrase-1"})).await.ok();
    assert_eq!(t.send(None, "POST", "/auth/activate", json!({"token": tok, "password": "another-Good-phrase-2"})).await.status, 400);
    t.send(None, "POST", "/auth/login", json!({"email": mail, "password": "another-Good-phrase-1"})).await.ok();
    for m in [mail.as_str(), "nobody@example.com"] { assert_eq!(t.send(None, "POST", "/auth/forgot", json!({"email": m})).await.status, 204); }
}
#[tokio::test(flavor = "multi_thread")]
async fn every_table_of_an_organization_is_protected() {
    let t = t().await;
    let open: Vec<String> = sqlx::query_scalar("select c.relname::text from pg_class c join pg_attribute a on a.attrelid = c.oid and a.attname = 'org_id' and not a.attisdropped
        where c.relkind = 'r' and c.relnamespace = 'public'::regnamespace and (not c.relrowsecurity or not exists (select 1 from pg_policy p where p.polrelid = c.oid))
        and has_table_privilege('erp_app', c.oid, 'select')").fetch_all(&t.app.sys).await.unwrap();
    assert!(open.is_empty(), "no row protection: {open:?}");
    let (owner, bypass): (i64, bool) = sqlx::query_as("select (select count(*) from pg_class c join pg_roles r on r.oid = c.relowner where r.rolname = 'erp_app'), (select rolbypassrls or rolsuper from pg_roles where rolname = 'erp_app')").fetch_one(&t.app.sys).await.unwrap();
    assert_eq!((owner, bypass), (0, false), "the role of the requests must not be able to lift the protection");
    let none: i64 = sqlx::query_scalar("select count(*) from candidates").fetch_one(&t.app.pool).await.unwrap();
    assert_eq!(none, 0, "without an organization there are no rows");
}
