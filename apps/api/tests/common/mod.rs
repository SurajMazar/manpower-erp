//! Runs the real router against a fresh database. Each test file has its own database and Redis number,
//! so files can run at the same time.
#![allow(dead_code)]
use axum::{Router, body::Body, extract::ConnectInfo, http::{HeaderMap, Request, StatusCode}};
use erp_api::{config::{self, Config}, crypto, ctx::{self, App}, setup};
use http_body_util::BodyExt;
pub use serde_json::{Value, json};
use std::{net::SocketAddr, sync::OnceLock};
use tower::ServiceExt;
pub use uuid::Uuid;

static READY: OnceLock<()> = OnceLock::new();
pub struct T { pub app: App, router: Router, pub origin: String }
#[derive(Clone)]
pub struct U { pub id: Uuid, pub org: Uuid, pub cookie: String, pub csrf: String, pub ip: [u8; 4] }
#[derive(Debug)]
pub struct R { pub status: u16, pub body: Value, pub bytes: Vec<u8>, pub headers: HeaderMap }
impl R {
    #[track_caller]
    pub fn ok(self) -> Value { assert!((200..300).contains(&self.status), "{} {}", self.status, self.body); self.body }
    #[track_caller]
    pub fn is(self, status: u16) -> Value { assert_eq!(self.status, status, "{}", self.body); self.body }
    #[track_caller]
    pub fn id(self) -> Uuid { let b = self.ok(); b["id"].as_str().unwrap_or_else(|| panic!("no id in {b}")).parse().unwrap() }
}
fn cfg(name: &str, redis: u8) -> Config {
    std::env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
    config::load_file();
    let mut c = Config::from_env().unwrap();
    let swap = |u: &str| format!("{}/erp_t_{name}", u.rsplit_once('/').unwrap().0);
    (c.database_url, c.system_url, c.owner_url) = (swap(&c.database_url), swap(&c.system_url), c.owner_url.as_deref().map(swap));
    c.redis_url = format!("{}/{redis}", c.redis_url.trim_end_matches('/'));
    c.storage_dir = format!(".data/test-files/{name}").into();
    c.clamav = None; c.captcha = None; c.oidc = None; c.gmail = None;
    c
}
pub async fn start(name: &'static str, redis: u8) -> T { start_with(name, redis, |_| ()).await }
pub async fn start_with(name: &'static str, redis: u8, change: impl FnOnce(&mut Config)) -> T {
    tokio::task::spawn_blocking(move || READY.get_or_init(|| std::thread::spawn(move || tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async move {
        let c = cfg(name, redis);
        let (base, _) = c.owner_url.as_deref().unwrap().rsplit_once('/').unwrap();
        let p = sqlx::PgPool::connect(&format!("{base}/postgres")).await.unwrap();
        for q in ["drop database if exists", "create database"] { sqlx::query(sqlx::AssertSqlSafe(format!("{q} erp_t_{name}{}", if q.starts_with("drop") { " with (force)" } else { "" }))).execute(&p).await.unwrap(); }
        let _ = std::fs::remove_dir_all(&c.storage_dir);
        setup::migrate(&c).await.unwrap();
        let app = App::connect(c).await.unwrap();
        redis::cmd("FLUSHDB").query_async::<()>(&mut app.redis.clone()).await.unwrap();
        setup::demo_seed(&app).await.unwrap();
        setup::create_org(&app, setup::NewOrg { slug: "other", name: "Other Agency", email: "owner@other.example", admin: "Other Owner", password: None }).await.unwrap_or_else(|e| panic!("{e:?}"));
    })).join().unwrap())).await.unwrap();
    // RUST_LOG=warn shows what the server logged.
    if std::env::var("RUST_LOG").is_ok() { let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).with_test_writer().try_init(); }
    let mut c = cfg(name, redis);
    change(&mut c);
    let app = App::connect(c).await.unwrap();
    T { router: erp_api::http::router(app.clone()), origin: app.cfg.public_url.clone(), app }
}
pub fn today(days: i64) -> String { (chrono::Utc::now().date_naive() + chrono::Duration::days(days)).to_string() }
pub fn at(days: i64) -> String { (chrono::Utc::now() + chrono::Duration::days(days)).to_rfc3339() }
pub fn unique() -> String { Uuid::new_v4().simple().to_string()[..8].to_uppercase() }

impl T {
    /// A signed-in session without going through the login form, which has its own tests.
    pub async fn user(&self, email: &str) -> U {
        let (id, org): (Uuid, Uuid) = sqlx::query_as("select id, org_id from users where email = $1").bind(email).fetch_one(&self.app.sys).await.unwrap_or_else(|e| panic!("{email}: {e}"));
        let token = crypto::token();
        let s: Uuid = sqlx::query_scalar("insert into sessions (user_id, token_hash, expires_at, mfa_at, step_up_at) values ($1,$2, now() + interval '1 hour', now(), now()) returning id").bind(id).bind(crypto::sha256(token.as_bytes())).fetch_one(&self.app.sys).await.unwrap();
        let r = crypto::random::<2>();
        U { id, org, cookie: format!("{}={token}", ctx::cookie_name(&self.app.cfg)), csrf: ctx::csrf_token(&self.app.cfg, s).unwrap_or_else(|e| panic!("{e:?}")), ip: [203, 0, r[0], r[1]] }
    }
    pub async fn demo(&self, name: &str) -> U { self.user(&format!("{name}@example.com")).await }
    pub async fn raw(&self, mut r: Request<Body>, ip: [u8; 4]) -> R {
        r.extensions_mut().insert(ConnectInfo(SocketAddr::from((ip, 5000))));
        let res = self.router.clone().oneshot(r).await.unwrap();
        let (status, headers) = (res.status().as_u16(), res.headers().clone());
        let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        R { status, body: serde_json::from_slice(&bytes).unwrap_or(Value::Null), bytes, headers }
    }
    pub fn request(&self, u: Option<&U>, method: &str, path: &str) -> axum::http::request::Builder {
        let mut b = Request::builder().method(method).uri(format!("/api/v1{path}")).header("origin", &self.origin);
        if let Some(u) = u { b = b.header("cookie", &u.cookie).header("x-csrf-token", &u.csrf); }
        b
    }
    pub async fn send(&self, u: Option<&U>, method: &str, path: &str, body: Value) -> R {
        let b = self.request(u, method, path).header("content-type", "application/json");
        self.raw(b.body(if body.is_null() { Body::empty() } else { Body::from(body.to_string()) }).unwrap(), u.map_or([198, 51, 100, 9], |u| u.ip)).await
    }
    pub async fn get(&self, u: &U, path: &str) -> R { self.send(Some(u), "GET", path, Value::Null).await }
    pub async fn post(&self, u: &U, path: &str, body: Value) -> R { self.send(Some(u), "POST", path, body).await }
    pub async fn patch(&self, u: &U, path: &str, body: Value) -> R { self.send(Some(u), "PATCH", path, body).await }
    pub async fn put(&self, u: &U, path: &str, body: Value) -> R { self.send(Some(u), "PUT", path, body).await }
    pub async fn delete(&self, u: &U, path: &str) -> R { self.send(Some(u), "DELETE", path, Value::Null).await }
    pub async fn upload(&self, u: &U, path: &str, fields: &[(&str, &str)], name: &str, bytes: &[u8]) -> R {
        let mut b = Vec::new();
        for (k, v) in fields { b.extend(format!("--XX\r\ncontent-disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").into_bytes()); }
        b.extend(format!("--XX\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{name}\"\r\ncontent-type: application/octet-stream\r\n\r\n").into_bytes());
        b.extend_from_slice(bytes); b.extend(b"\r\n--XX--\r\n");
        self.raw(self.request(Some(u), "POST", path).header("content-type", "multipart/form-data; boundary=XX").body(Body::from(b)).unwrap(), u.ip).await
    }
    pub async fn one<X: Send + Unpin + for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>>(&self, sql: &'static str) -> X { sqlx::query_scalar(sql).fetch_one(&self.app.sys).await.unwrap_or_else(|e| panic!("{sql}: {e}")) }
    pub async fn doc_type(&self, org: Uuid, code: &str) -> String { sqlx::query_scalar::<_, Uuid>("select id from document_types where org_id = $1 and code = $2").bind(org).bind(code).fetch_one(&self.app.sys).await.unwrap_or_else(|e| panic!("{code}: {e}")).to_string() }
    /// Uploads a file to a record and has it verified by someone else.
    pub async fn verified(&self, by: &U, checker: &U, owner: &str, id: Uuid, code: &str) -> Uuid {
        let t = self.doc_type(by.org, code).await;
        let d = self.upload(by, "/documents", &[("ownerType", owner), ("ownerId", &id.to_string()), ("typeId", &t), ("expiresOn", &today(700))], "scan.pdf", &pdf()).await;
        let d = d.id();
        self.post(checker, &format!("/documents/{d}/review"), json!({"approve": true})).await.ok();
        d
    }
    pub async fn candidate(&self, by: &U) -> Uuid {
        let n = unique();
        self.post(by, "/candidates", json!({"full_name": format!("Test Person {n}"), "date_of_birth": "1995-05-05", "gender": "female", "phone": format!("98{:08}", u32::from_str_radix(&n[..6], 16).unwrap())})).await.id()
    }
    pub async fn passport(&self, by: &U, candidate: Uuid, receipt: &str) -> Uuid { self.post(by, "/passports", passport(candidate, receipt, &format!("PA{}", unique()))).await.id() }
}
pub fn passport(candidate: Uuid, receipt: &str, number: &str) -> Value { json!({"candidateId": candidate, "number": number, "holderName": "TEST PERSON", "issuingCountry": "NP", "issuedOn": "2022-01-01", "expiresOn": today(1500), "receipt": receipt, "source": "Candidate in person", "condition": "Good"}) }
pub fn pdf() -> Vec<u8> {
    use lopdf::{Document, Object, dictionary};
    let mut d = Document::with_version("1.5");
    let pages = d.new_object_id();
    let page = d.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()] });
    d.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
    let root = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages, "Nonce" => Object::string_literal(unique()) });
    d.trailer.set("Root", root);
    let mut out = Vec::new(); d.save_to(&mut out).unwrap(); out
}
pub fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let i = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7 % 256) as u8, (y * 5 % 256) as u8, ((x ^ y) % 256) as u8]));
    let mut o = std::io::Cursor::new(Vec::new()); i.write_to(&mut o, image::ImageFormat::Jpeg).unwrap(); o.into_inner()
}
pub const OK: StatusCode = StatusCode::OK;
