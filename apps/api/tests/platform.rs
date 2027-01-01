//! Services around the records: email, mailbox, storage, exports, schedules, settings, themes, sign-on.
//! External services are local stand-ins that speak the same protocol; nothing leaves this computer.
mod common;
use axum::{Json, Router, extract::{Path, State}, http::{HeaderMap, Method, StatusCode, header}, response::IntoResponse, routing::{any, get, post}};
use common::*;
use std::{collections::HashMap, sync::{Arc, Mutex}, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
async fn t() -> T { start("platform", 4).await }
async fn serve(r: Router) -> String { let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let a = l.local_addr().unwrap(); tokio::spawn(async move { axum::serve(l, r).await.unwrap() }); format!("http://{a}") }
/// Works through the queue until `done` holds. Other tests may take jobs as well.
async fn until(t: &T, what: &str, done: impl AsyncFn() -> bool) { for _ in 0..200 { if done().await { return; }
    if !erp_api::jobs::step(&t.app).await.unwrap() { tokio::time::sleep(Duration::from_millis(50)).await; } } panic!("{what} did not happen"); }
type Box_ = Arc<Mutex<Vec<String>>>;
async fn smtp(out: Box_) -> u16 {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let port = l.local_addr().unwrap().port();
    tokio::spawn(async move { loop { let (s, _) = l.accept().await.unwrap(); let out = out.clone(); tokio::spawn(async move {
        let (r, mut w) = s.into_split(); let mut r = BufReader::new(r).lines(); let _ = w.write_all(b"220 test\r\n").await; let (mut data, mut text) = (false, String::new());
        while let Ok(Some(l)) = r.next_line().await {
            if data { if l == "." { data = false; out.lock().unwrap().push(std::mem::take(&mut text)); let _ = w.write_all(b"250 ok\r\n").await; } else { text.push_str(&l); text.push('\n'); } continue; }
            let a: &[u8] = if l.starts_with("DATA") { data = true; b"354 go\r\n" } else if l.starts_with("QUIT") { b"221 bye\r\n" } else { b"250 ok\r\n" };
            let _ = w.write_all(a).await;
        } }); } });
    port
}
fn plain(mail: &str) -> String { mail.replace("=\n", "").replace("=3D", "=") }

#[tokio::test(flavor = "multi_thread")]
async fn email_carries_links_and_settings_never_return_secrets() {
    let t = t().await;
    let admin = t.demo("admin").await;
    let inbox = Box_::default();
    let port = smtp(inbox.clone()).await;
    let s = json!({"host": "127.0.0.1", "port": port, "username": "", "tls": "none", "senderName": "Example", "senderEmail": "office@example.com"});
    t.put(&admin, "/settings/smtp", json!({"settings": s, "password": "smtp-secret-1"})).await.ok();
    let back = t.get(&admin, "/settings/smtp").await.ok();
    assert!(back["hasPassword"] == true && !back.to_string().contains("smtp-secret-1"));
    assert!(!t.one::<String>("select value_enc from secrets where key = 'smtp'").await.contains("smtp-secret-1"), "encrypted at rest");
    t.post(&admin, "/settings/smtp/test", Value::Null).await.ok();
    t.send(None, "POST", "/auth/forgot", json!({"email": "custodian@example.com"})).await.ok();
    let queued: String = t.one("select payload::text from jobs where kind = 'email' order by created_at desc limit 1").await;
    assert!(!queued.contains("/reset#") && !queued.contains("custodian@"), "the link is not readable in the queue");
    until(&t, "the reset email", async || inbox.lock().unwrap().iter().any(|m| m.contains("/reset#"))).await;
    let mail = inbox.lock().unwrap().iter().find(|m| m.contains("/reset#")).map(|m| plain(m)).unwrap();
    let token = mail.split("/reset#").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    let before = t.demo("custodian").await;
    t.send(None, "POST", "/auth/reset", json!({"token": token, "password": "brand-New-phrase-55"})).await.ok();
    assert_eq!(t.get(&before, "/auth/me").await.status, 401, "a new password ends every session");
    assert!(!mail.to_lowercase().contains("password is"), "no password is ever sent");
    t.delete(&admin, "/settings/smtp").await.ok();
}
#[tokio::test(flavor = "multi_thread")]
async fn notifications_arrive_once_and_follow_choices() {
    let t = t().await;
    let (m, v, k) = (t.demo("manager").await, t.demo("verifier").await, t.demo("custodian").await);
    t.put(&k, "/notifications/preferences", json!({"notifications": {"passport": {"app": false}}})).await;
    let p = t.passport(&m, t.candidate(&m).await, "physical").await;
    until(&t, "the notification", async || t.get(&v, "/notifications").await.ok().to_string().contains(&p.to_string())).await;
    let n: i64 = sqlx::query_scalar("select count(*) from notifications where user_id = $1 and link like '%' || $2").bind(v.id).bind(p.to_string()).fetch_one(&t.app.sys).await.unwrap();
    assert_eq!(n, 1);
    let d = t.get(&v, "/notifications/digest").await.ok().to_string();
    assert!(!d.contains("PA"), "the spoken digest holds counts only: {d}");
    t.post(&v, "/notifications/read", json!({"all": true})).await.ok();
    assert_eq!(t.get(&v, "/notifications").await.ok()["unread"], 0);
}
#[tokio::test(flavor = "multi_thread")]
async fn exports_are_private_files_with_safe_cells() {
    let t = t().await;
    let (m, a, r) = (t.demo("manager").await, t.demo("accountant").await, t.demo("recruiter").await);
    t.post(&m, "/candidates", json!({"full_name": "=HYPERLINK(1)", "date_of_birth": "1990-01-01", "gender": "male", "phone": "9800000009"})).await.ok();
    assert_eq!(t.post(&r, "/exports", json!({"report": "list:candidates", "format": "csv"})).await.status, 403);
    for (u, report, format, magic) in [(&m, "list:candidates", "csv", "\u{feff}"), (&m, "list:candidates", "xlsx", "PK"), (&a, "trial-balance", "pdf", "%PDF"), (&a, "daybook", "xlsx", "PK")] {
        let id = t.post(u, "/exports", json!({"report": report, "format": format, "params": {"lang": "ne", "calendar": "bs"}})).await.id();
        let state = async || t.get(u, "/exports").await.ok()["items"].as_array().unwrap().iter().find(|x| x["id"] == id.to_string()).unwrap().clone();
        until(&t, report, async || ["done", "failed"].contains(&state().await["status"].as_str().unwrap())).await;
        assert_eq!(state().await["status"], "done", "{report} {format}: {}", state().await);
        let url = t.post(u, &format!("/exports/{id}/access"), Value::Null).await.ok()["url"].as_str().unwrap().split("/api/v1").nth(1).unwrap().to_string();
        let f = t.get(u, &url).await;
        assert!(f.bytes.starts_with(magic.as_bytes()) || format == "csv", "{report} {format}: {} {}", f.status, String::from_utf8_lossy(&f.bytes[..f.bytes.len().min(300)]));
        if format == "csv" { let s = String::from_utf8_lossy(&f.bytes).to_string(); assert!(s.contains("'=HYPERLINK") && !s.contains(",=HYPERLINK"), "{s}"); }
        assert_eq!(t.post(&r, &format!("/exports/{id}/access"), Value::Null).await.status, 404);
    }
}
type Bucket = Arc<Mutex<HashMap<String, Vec<u8>>>>;
async fn s3(State(b): State<Bucket>, m: Method, Path(k): Path<String>, h: HeaderMap, body: axum::body::Bytes) -> axum::response::Response {
    if !h.get("authorization").is_some_and(|a| a.to_str().unwrap().starts_with("AWS4-HMAC-SHA256")) { return StatusCode::FORBIDDEN.into_response(); }
    let head = [(header::ETAG, "\"1\"".to_string()), (header::LAST_MODIFIED, "Wed, 21 Oct 2026 07:28:00 GMT".into())];
    let mut b = b.lock().unwrap();
    match m { Method::POST => { let x = String::from_utf8_lossy(&body).to_string(); let mut done = String::new(); for k in x.split("<Key>").skip(1) { let k = k.split("</Key>").next().unwrap(); b.retain(|n, _| !n.ends_with(k)); done += &format!("<Deleted><Key>{k}</Key></Deleted>"); } format!("<?xml version=\"1.0\"?><DeleteResult>{done}</DeleteResult>").into_response() } Method::PUT => { b.insert(k, body.to_vec()); (head, "").into_response() } Method::DELETE => { b.remove(&k); StatusCode::NO_CONTENT.into_response() } _ => match b.get(&k) { Some(v) => (head, v.clone()).into_response(), None => StatusCode::NOT_FOUND.into_response() } }
}
#[tokio::test(flavor = "multi_thread")]
async fn storage_moves_are_verified_and_can_be_undone() {
    let t = t().await;
    let (admin, m) = (t.demo("admin").await, t.demo("manager").await);
    let bucket = Bucket::default();
    let url = serve(Router::new().route("/{*key}", any(s3)).with_state(bucket.clone())).await;
    let c = t.candidate(&m).await.to_string();
    let ty = t.doc_type(m.org, "photo").await;
    let bytes = jpeg(600, 400);
    let d = t.upload(&m, "/documents", &[("ownerType", "candidates"), ("ownerId", &c), ("typeId", &ty)], "p.jpg", &bytes).await.id();
    let open = async || { let u = t.post(&m, &format!("/documents/{d}/access"), json!({})).await.ok()["url"].as_str().unwrap().split("/api/v1").nth(1).unwrap().to_string(); t.get(&m, &u).await };
    let first = open().await.bytes;
    let list = t.get(&admin, "/storage/providers").await.ok();
    let source = list["items"].as_array().unwrap().iter().find(|p| p["is_active"] == true).unwrap()["id"].clone();
    let target = t.post(&admin, "/storage/providers", json!({"name": "Bucket", "kind": "s3", "bucket": "erp", "region": "auto", "endpoint": url, "accessKeyId": "AK", "secret": "s3-secret-9"})).await.id();
    assert!(!t.get(&admin, "/storage/providers").await.ok().to_string().contains("s3-secret-9"));
    t.post(&admin, &format!("/storage/providers/{target}/test"), Value::Null).await.ok();
    // A finished export has to open after the switch as well: it stays where it was written.
    let x = t.post(&m, "/exports", json!({"report": "list:candidates", "format": "csv", "params": {}})).await.id();
    until(&t, "the export", async || t.get(&m, "/exports").await.ok()["items"].as_array().unwrap().iter().any(|e| e["id"] == x.to_string() && e["status"] == "done")).await;
    let export = async || { let u = t.post(&m, &format!("/exports/{x}/access"), Value::Null).await.ok()["url"].as_str().unwrap().split("/api/v1").nth(1).unwrap().to_string(); t.get(&m, &u).await.status };
    assert_eq!(export().await, 200);
    let pair = json!({"sourceId": source, "targetId": target});
    assert!(t.post(&admin, "/storage/migrations/preview", pair.clone()).await.ok()["files"].as_i64().unwrap() >= 1);
    let id = t.post(&admin, "/storage/migrations", pair).await.id();
    assert_eq!(t.post(&admin, &format!("/storage/migrations/{id}/switch"), Value::Null).await.status, 409, "nothing is switched before it is verified");
    let state = async || t.get(&admin, "/storage/migrations").await.ok()["items"].as_array().unwrap().iter().find(|x| x["id"] == id.to_string()).unwrap().clone();
    until(&t, "the migration", async || ["verified", "failed"].contains(&state().await["status"].as_str().unwrap())).await;
    assert_eq!(state().await["status"], "verified", "{}", state().await);
    t.post(&admin, &format!("/storage/migrations/{id}/switch"), Value::Null).await.ok();
    assert_eq!(open().await.bytes, first, "the same file from the new place");
    assert_eq!(export().await, 200, "an export from before the switch");
    // Exports of the tests that run beside this one stay.
    bucket.lock().unwrap().retain(|k, _| k.contains("exports/"));
    assert!(open().await.status >= 400);
    t.post(&admin, &format!("/storage/migrations/{id}/rollback"), Value::Null).await.ok();
    assert_eq!(open().await.bytes, first, "the source was kept");
}
#[tokio::test(flavor = "multi_thread")]
async fn a_connected_mailbox_is_read_only_and_personal() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B};
    let body = B.encode("<p>Salary &amp; visa</p><script>steal()</script>");
    let headers = json!([{"name": "From", "value": "Embassy <visa@embassy.example>"}, {"name": "Subject", "value": "Visa ready"}]);
    let msg = json!({"id": "m1", "threadId": "t1", "snippet": "Visa", "labelIds": ["INBOX", "UNREAD"], "internalDate": "1767225600000", "payload": {"mimeType": "text/html", "headers": headers, "body": {"data": body}}});
    let one = msg.clone();
    let api = serve(Router::new().route("/token", post(|| async { Json(json!({"access_token": "at", "refresh_token": "rt-secret", "scope": "https://www.googleapis.com/auth/gmail.readonly"})) })).route("/revoke", post(|| async { "" }))
        .route("/gmail/v1/users/me/profile", get(|| async { Json(json!({"emailAddress": "office@gmail.example", "historyId": "5"})) })).route("/gmail/v1/users/me/messages", get(|| async { Json(json!({"messages": [{"id": "m1"}]})) }))
        .route("/gmail/v1/users/me/messages/{id}", get(move || async move { Json(one) })).route("/gmail/v1/users/me/threads/{id}", get(move || async move { Json(json!({"messages": [msg]})) })).route("/gmail/v1/users/me/history", get(|| async { Json(json!({})) }))).await;
    let t = start_with("platform", 4, |c| { c.gmail = Some(("cid".into(), "csecret".into())); c.gmail_api = api.clone(); c.google_token_url = format!("{api}/token"); }).await;
    let admin = t.demo("admin").await;
    let r = t.get(&admin, "/mailboxes/connect").await;
    let (to, ck) = (r.headers["location"].to_str().unwrap().to_string(), r.headers["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string());
    assert!(to.contains("gmail.readonly") && to.contains("code_challenge_method=S256") && !to.contains("gmail.send"));
    let state = ck.split('=').nth(1).unwrap();
    let back = |cookie: String| { let q = t.request(None, "GET", &format!("/mailboxes/callback?code=c&state={state}")).header("cookie", cookie).body(axum::body::Body::empty()).unwrap(); t.raw(q, admin.ip) };
    assert!(back(admin.cookie.clone()).await.headers["location"].to_str().unwrap().contains("error"), "another browser cannot finish the connection");
    let done = back(format!("{}; {ck}", admin.cookie)).await;
    assert!(done.headers["location"].to_str().unwrap().contains("connected"), "{:?}", done.headers);
    let id = t.get(&admin, "/mailboxes").await.ok()["items"][0]["id"].as_str().unwrap().to_string();
    // Run here and not through the shared queue: only this server knows the stand-in's address.
    erp_api::gmail::sync(&t.app, id.parse().unwrap()).await.unwrap();
    until(&t, "the first sync", async || t.get(&admin, &format!("/mailboxes/{id}/threads")).await.ok()["total"] == 1).await;
    let th = t.get(&admin, &format!("/mailboxes/{id}/threads/t1")).await.ok();
    assert_eq!(th["messages"][0]["text"], "Salary & visa");
    assert_eq!(t.get(&admin, &format!("/mailboxes/{id}/threads?q=ready")).await.ok()["total"], 1);
    assert!(t.get(&t.demo("manager").await, &format!("/mailboxes/{id}/threads")).await.status >= 403);
    let c = t.candidate(&admin).await;
    t.post(&admin, &format!("/mailboxes/{id}/threads/t1/link"), json!({"subjectType": "candidates", "subjectId": c})).await.ok();
    assert!(!t.one::<String>("select token_enc from mailboxes").await.contains("rt-secret"));
    t.delete(&admin, &format!("/mailboxes/{id}")).await.ok();
    assert_eq!(t.one::<i64>("select count(*) from email_messages").await, 0);
}
#[tokio::test(flavor = "multi_thread")]
async fn single_sign_on_never_creates_or_merges_accounts() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B};
    let sh = |a: &[&str], input: &[u8]| { use std::io::Write; let mut c = std::process::Command::new("openssl").args(a).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().unwrap(); c.stdin.take().unwrap().write_all(input).unwrap(); c.wait_with_output().unwrap().stdout };
    let pem = sh(&["genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"], b"");
    let modulus = String::from_utf8(sh(&["rsa", "-noout", "-modulus"], &pem)).unwrap();
    let n = B.encode(hex::decode(modulus.trim().trim_start_matches("Modulus=")).unwrap());
    let (nonce, base): (Arc<Mutex<String>>, Arc<Mutex<String>>) = Default::default();
    let (n1, b1, b2) = (nonce.clone(), base.clone(), base.clone());
    let url = serve(Router::new().route("/.well-known/openid-configuration", get(move || { let u = b1.lock().unwrap().clone(); async move { Json(json!({"issuer": u, "authorization_endpoint": format!("{u}/auth"), "token_endpoint": format!("{u}/token"), "jwks_uri": format!("{u}/jwks")})) } }))
        .route("/jwks", get(move || { let n = n.clone(); async move { Json(json!({"keys": [{"kty": "RSA", "kid": "k", "use": "sig", "alg": "RS256", "n": n, "e": "AQAB"}]})) } }))
        .route("/token", post(move || { let (k, nonce, u) = (jsonwebtoken::EncodingKey::from_rsa_pem(&pem).unwrap(), n1.lock().unwrap().clone(), b2.lock().unwrap().clone()); async move {
            let mut h = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256); h.kid = Some("k".into());
            Json(json!({"id_token": jsonwebtoken::encode(&h, &json!({"iss": u, "aud": "erp", "sub": "s-1", "nonce": nonce, "email": "manager@example.com", "email_verified": true, "exp": chrono::Utc::now().timestamp() + 300, "iat": chrono::Utc::now().timestamp()}), &k).unwrap()})) } }))).await;
    *base.lock().unwrap() = url.clone();
    let t = start_with("platform", 4, |c| c.oidc = Some(erp_api::config::Oidc { issuer: url.clone(), client_id: "erp".into(), client_secret: "x".into() })).await;
    let m = t.demo("manager").await;
    let run = async |link: bool, bad_nonce: bool| {
        let r = t.raw(t.request(link.then_some(&m), "GET", if link { "/auth/oidc/start?link=true" } else { "/auth/oidc/start" }).body(axum::body::Body::empty()).unwrap(), m.ip).await;
        let to = url::Url::parse(r.headers["location"].to_str().unwrap()).unwrap();
        let q: HashMap<String, String> = to.query_pairs().into_owned().collect();
        *nonce.lock().unwrap() = if bad_nonce { "other".into() } else { q["nonce"].clone() };
        let ck = r.headers["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
        let b = t.request(None, "GET", &format!("/auth/oidc/callback?code=c&state={}", q["state"])).header("cookie", ck).body(axum::body::Body::empty()).unwrap();
        let r = t.raw(b, m.ip).await; (r.headers["location"].to_str().unwrap().to_string(), r.headers.contains_key("set-cookie"))
    };
    let users: i64 = t.one("select count(*) from users").await;
    let (to, cookie) = run(false, false).await;
    assert!(to.contains("account_not_registered") && !cookie, "the same email address is not enough: {to}");
    assert_eq!(t.one::<i64>("select count(*) from users").await, users);
    assert!(run(true, true).await.0.contains("error"), "a replayed token is refused");
    assert!(run(true, false).await.0.contains("linked=1"));
    let (to, cookie) = run(false, false).await;
    assert!(cookie && to.ends_with("/app"), "{to}");
}
#[tokio::test(flavor = "multi_thread")]
async fn settings_themes_and_the_public_site() {
    let t = t().await;
    let (admin, m) = (t.demo("admin").await, t.demo("manager").await);
    let g = t.get(&admin, "/settings").await.ok();
    assert!(g["groups"].as_array().unwrap().len() >= 7);
    assert_eq!(t.put(&m, "/settings/website", json!({})).await.status, 403);
    assert_eq!(t.put(&admin, "/settings/security", json!({"idleMinutes": 0, "sessionHours": 12})).await.status, 422);
    t.put(&admin, "/settings/website", json!({"tagline": "Work abroad, safely", "phone": "+977 1 0000000"})).await.ok();
    let img = t.get(&admin, "/settings/images").await.ok();
    assert!(img.to_string().contains("1920"), "{img}");
    let site = t.send(None, "GET", "/public/site", Value::Null).await.ok();
    assert_eq!(site["website"]["tagline"], "Work abroad, safely");
    let bad = json!({"name": "X", "tokens": {"primary": "red;}", "accent": "#0f766e", "radius": 8, "density": "compact", "font": "inter", "sidebar": "dark"}});
    assert_eq!(t.post(&admin, "/themes", bad).await.status, 422);
    let mk = |c: &str| json!({"name": format!("Theme {c}"), "tokens": {"primary": c, "accent": "#0f766e", "radius": 8, "density": "compact", "font": "inter", "sidebar": "dark"}});
    let (a, b) = (t.post(&admin, "/themes", mk("#123456")).await.id(), t.post(&admin, "/themes", mk("#654321")).await.id());
    let now = async || t.send(None, "GET", "/public/site", Value::Null).await.ok()["theme"]["primary"].clone();
    for (id, c) in [(a, "#123456"), (b, "#654321")] { t.post(&admin, &format!("/themes/{id}/publish"), Value::Null).await.ok(); assert_eq!(now().await, c); }
    assert_eq!(t.delete(&admin, &format!("/themes/{b}")).await.status, 409);
    t.post(&admin, "/themes/rollback", Value::Null).await.ok();
    assert_eq!(now().await, "#123456");
    let mut png = std::io::Cursor::new(Vec::new()); image::RgbaImage::new(900, 300).write_to(&mut png, image::ImageFormat::Png).unwrap();
    t.upload(&admin, "/branding/logo", &[], "logo.png", png.get_ref()).await.ok();
    let logo = t.send(None, "GET", "/branding/logo", Value::Null).await;
    assert_eq!((logo.status, logo.headers["content-type"].to_str().unwrap()), (200, "image/png"));
    for p in ["/public/pages", "/public/pages/about", "/public/jobs", "/auth/options"] { t.send(None, "GET", p, Value::Null).await.ok(); }
    assert_eq!(t.send(None, "GET", "/public/jobs/none", Value::Null).await.status, 404);
    t.send(None, "POST", "/public/contact", json!({"name": "A", "contact": "a@b.example", "subject": "Hi", "message": "Hello"})).await.ok();
    let mut last = 0; for _ in 0..6 { last = t.send(None, "POST", "/public/contact", json!({"name": "A", "contact": "a@b.example", "subject": "Hi", "message": "Hello"})).await.status; }
    assert_eq!(last, 429);
    assert!(t.get(&admin, "/audit?resource=themes").await.ok()["items"].as_array().unwrap().len() >= 4);
}
#[tokio::test(flavor = "multi_thread")]
async fn schedules_run_and_every_list_answers() {
    let t = t().await;
    let (admin, other) = (t.demo("admin").await, t.demo("manager").await);
    for s in erp_api::setup::SCHEDULES { erp_api::jobs::scheduled(&t.app, s.0).await.unwrap_or_else(|e| panic!("{}: {e:?}", s.0)); }
    assert!(t.get(&other, "/schedules").await.status == 403);
    t.get(&admin, "/schedules").await.ok();
    let meta = t.get(&admin, "/meta").await.ok();
    for r in &t.app.resources { let x = t.get(&admin, &format!("/{}?q=test&sort=created_at", r.name)).await; assert!(x.status == 200 || r.managed, "{}: {} {}", r.name, x.status, x.body); }
    for p in ["/dashboard", "/reports", "/jobs", "/workflows", "/applications", "/applications/board", "/passports", "/passports/summary", "/passports/inventory", "/passports/dispatches", "/lt-register", "/users", "/roles", "/permissions", "/documents", "/accounting/accounts", "/accounting/vouchers", "/accounting/invoices", "/accounting/settlements", "/accounting/bank/statements", "/accounting/parties/candidates", "/accounting/posting-rules", "/notifications", "/notifications/preferences", "/organization", "/themes", "/audit", "/mailboxes", "/auth/sessions", "/auth/history", "/auth/identities", "/settings/images", "/storage/providers", "/storage/migrations", "/saved-views/candidates"] { let x = t.get(&admin, p).await; assert_eq!(x.status, 200, "{p}: {}", x.body); }
    assert!(meta.to_string().len() > 10_000);
    for o in ["approval-expiry", "candidates-source", "visa-status", "medical-results", "complaints"] { t.get(&admin, &format!("/reports/{o}")).await.ok(); }
}
/// Speaks the INSTREAM protocol of clamd and calls everything that holds the word `harmful` infected.
async fn clamd() -> String {
    use tokio::io::AsyncReadExt;
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let at = l.local_addr().unwrap().to_string();
    tokio::spawn(async move { loop {
        let (mut s, _) = l.accept().await.unwrap();
        let mut cmd = [0u8; 10]; s.read_exact(&mut cmd).await.unwrap(); assert_eq!(&cmd, b"zINSTREAM\0");
        let mut all = Vec::new();
        loop { let n = s.read_u32().await.unwrap() as usize; if n == 0 { break; } let mut b = vec![0; n]; s.read_exact(&mut b).await.unwrap(); all.extend(b); }
        s.write_all(if all.windows(7).any(|w| w == b"harmful") { b"stream: Test-Signature FOUND\0" } else { b"stream: OK\0" }).await.unwrap();
    } });
    at
}
#[tokio::test(flavor = "multi_thread")]
async fn the_virus_scanner_decides_and_its_absence_is_not_a_pass() {
    let (on, gone) = (clamd().await, { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); l.local_addr().unwrap().to_string() });
    let t = start_with("platform", 4, move |c| c.clamav = Some(on)).await;
    let m = t.demo("manager").await;
    let (c, ty) = (t.candidate(&m).await.to_string(), t.doc_type(m.org, "cv").await);
    let f = [("ownerType", "candidates"), ("ownerId", c.as_str()), ("typeId", ty.as_str())];
    assert_eq!(t.upload(&m, "/documents", &f, "cv.pdf", &pdf()).await.ok()["scanStatus"], "clean");
    let mut bad = pdf(); bad.extend_from_slice(b"\n%harmful");
    let r = t.upload(&m, "/documents", &f, "cv.pdf", &bad).await;
    assert!(r.status == 422 && r.body.to_string().contains("malware"), "{} {}", r.status, r.body);
    assert!(t.one::<String>("select details::text from audit_logs where action = 'document.infected' order by at desc limit 1").await.contains("Test-Signature"));
    let t = start_with("platform", 4, move |c| c.clamav = Some(gone)).await;
    let r = t.upload(&m, "/documents", &f, "cv.pdf", &pdf()).await.ok();
    assert_eq!(r["scanStatus"], "quarantined", "{r}");
    assert_eq!(t.post(&m, &format!("/documents/{}/access", r["id"].as_str().unwrap()), json!({})).await.status, 409);
}

/// Every combination of rights builds its own query, so each role is asked for every part of the home screen.
#[tokio::test]
async fn the_home_screen_opens_for_every_role() {
    let t = t().await;
    for who in ["admin", "manager", "recruiter", "custodian", "verifier", "compliance", "accountant", "cashier", "auditor", "pokhara"] {
        let u = t.demo(who).await;
        for w in ["queue", "journey", "today", "tasks", "custody", "approvals", "activity", "visas", "departures", "money", "result", "branches", "system"] {
            let r = t.get(&u, &format!("/desk/widget/{w}")).await;
            assert!(matches!(r.status, 200 | 403), "{who} {w}: {} {}", r.status, r.body);
        }
    }
    let c = t.demo("compliance").await;
    t.get(&c, "/desk/widget/today").await.is(200);
}
#[tokio::test(flavor = "multi_thread")]
async fn coming_up_counts_what_does_not_fit_and_leaves_out_what_was_cancelled() {
    let t = t().await;
    let m = t.demo("manager").await;
    let count = |v: &Value| v["counts"].as_array().unwrap().iter().find(|c| c["kind"] == "appointment").map_or(0, |c| c["n"].as_i64().unwrap());
    let before = count(&t.get(&m, "/desk/widget/today").await.ok());
    let mut last = None;
    for i in 0..11 { last = Some(t.post(&m, "/appointments", json!({"title": format!("Visit {i}"), "starts_at": at(1), "location": "Front desk"})).await.id()); }
    let now = t.get(&m, "/desk/widget/today").await.ok();
    assert_eq!(now["items"].as_array().unwrap().len(), 9);
    assert!(count(&now) >= before + 11, "{}", now["counts"]);
    let seen = count(&now);
    t.post(&m, &format!("/appointments/{}/transition", last.unwrap()), json!({"to": "cancelled"})).await.ok();
    assert_eq!(count(&t.get(&m, "/desk/widget/today").await.ok()), seen - 1);
}
