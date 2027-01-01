//! Documents: checked and optimized on upload, versioned, and only readable through short-lived links
//! that are bound to one session.
use crate::{crypto, ctx::*, error::{Error, Result, bad, conflict, field}, images, mail, pdf, row, rows, scan::{self, Verdict}, storage};
use axum::{Json, Router, extract::{DefaultBodyLimit, Multipart, Path, Query, State}, http::{HeaderValue, StatusCode, header}, response::{IntoResponse, Response}, routing::{get, post}};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use std::collections::HashMap;
use uuid::Uuid;

const MAX_BYTES: usize = 25 * 1024 * 1024;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/documents", get(list).post(upload).layer(DefaultBodyLimit::max(MAX_BYTES + 64 * 1024))).route("/documents/{id}", get(one)).route("/documents/{id}/versions", post(new_version).layer(DefaultBodyLimit::max(MAX_BYTES + 64 * 1024)))
        .route("/documents/{id}/access", post(access)).route("/documents/{id}/comments", get(comments).post(comment)).route("/documents/{id}/review", post(review)).route("/documents/{id}/archive", post(archive)).route("/documents/{id}/release", post(release)).route("/documents/packet", post(packet)).route("/files/{token}", get(file))
        .route("/settings/images", get(image_settings).put(save_images)).route("/settings/images/preview", post(image_preview).layer(DefaultBodyLimit::max(MAX_BYTES + 64 * 1024)))
}

/// Table and permission prefix of everything a document can belong to.
fn owner(app: &App, kind: &str) -> Result<(&'static str, &'static str)> {
    Ok(match kind {
        "passports" => ("passports", "passport"), "applications" => ("applications", "application"),
        "vouchers" => ("vouchers", "accounting"), "invoices" => ("invoices", "accounting"), "settlements" => ("settlements", "accounting"),
        k => { let d = app.resources.iter().find(|d| d.name == k && ["candidates", "employers", "employer_contracts", "demands", "medicals", "trainings", "visas", "contracts", "travels", "complaints", "staff", "expense_claims", "incidents", "communications"].contains(&d.name)).ok_or_else(|| Error::Bad("Documents cannot be attached to this kind of record".into()))?; (d.name, d.permission) }
    })
}
async fn owner_visible(app: &App, tx: &mut Tx, a: &Auth, kind: &str, id: Uuid) -> Result<Option<Uuid>> {
    let (table, p) = owner(app, kind)?;
    visible(tx, a, &format!("{p}.view"), table, id).await?;
    Ok(sqlx::query_scalar(AssertSqlSafe(format!("select branch_id from {table} where id = $1"))).bind(id).fetch_one(&mut **tx).await?)
}
fn may_read(a: &Auth, d: &Value) -> bool { d["classification"] != "highly_confidential" || a.can("document.view_confidential") || d["created_by"].as_str() == Some(&a.user.to_string()) }

const COLS: &str = "d.id, d.owner_type, d.owner_id, d.title, d.tags, d.classification, d.status, d.status_reason, d.expires_on, d.current_version, d.created_by, d.created_at, d.type_id, t.name as type_name, t.code as type_code, u.name as uploaded_by_name, v.file_name, v.mime, v.size, v.original_size, v.optimized, v.width, v.height, v.scan_status, v.scan_detail";
const JOIN: &str = "documents d join document_types t on t.id = d.type_id join document_versions v on v.document_id = d.id and v.version = d.current_version left join users u on u.id = d.created_by";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQ { owner_type: Option<String>, owner_id: Option<Uuid>, status: Option<String>, scan: Option<String>, #[serde(default)] q: String, #[serde(default)] page: i64 }
async fn list(State(app): State<App>, a: Auth, Query(q): Query<ListQ>) -> Result<Json<Value>> {
    a.require("document.view")?;
    let mut tx = app.tx(a.org).await?;
    let page = q.page.clamp(1, 100_000);
    let scope = match (&q.owner_type, q.owner_id) {
        (Some(t), Some(id)) => { owner_visible(&app, &mut tx, &a, t, id).await?; "true".to_string() }
        // Without an owner, only documents of record types the caller can open, in the branches they can open.
        _ => {
            let kinds = ["candidates", "passports", "employers", "demands", "applications", "medicals", "visas", "contracts", "staff", "travels", "trainings", "complaints", "expense_claims", "vouchers", "invoices", "settlements", "employer_contracts", "incidents", "communications"];
            let parts: Vec<String> = kinds.iter().filter_map(|k| { let (t, p) = owner(&app, k).ok()?; let p = format!("{p}.view"); a.can(&p).then(|| format!("(d.owner_type = '{k}' and exists (select 1 from {t} o where o.id = d.owner_id and {}))", a.scope_sql(&p, "o"))) }).collect();
            if parts.is_empty() { "false".into() } else { format!("({})", parts.join(" or ")) }
        }
    };
    let conf = if a.can("document.view_confidential") { "true".to_string() } else { format!("(d.classification <> 'highly_confidential' or d.created_by = '{}')", a.user) };
    let wh = format!("where d.archived_at is null and {scope} and {conf} and ($1::text is null or d.owner_type = $1) and ($2::uuid is null or d.owner_id = $2) and ($3::text is null or d.status = $3) and ($4::text is null or v.scan_status = $4) and ($5 = '' or d.title ilike '%' || $5 || '%' or t.name ilike '%' || $5 || '%')");
    let items = rows!(&mut tx, format!("select {COLS} from {JOIN} {wh} order by d.created_at desc limit 50 offset {}", (page - 1) * 50), &q.owner_type, q.owner_id, &q.status, &q.scan, q.q.trim())?;
    let total = row!(&mut tx, format!("select count(*) as n from {JOIN} {wh}"), &q.owner_type, q.owner_id, &q.status, &q.scan, q.q.trim())?;
    Ok(Json(json!({"items": items, "total": total["n"], "page": page, "pageSize": 50})))
}
async fn fetch(app: &App, tx: &mut Tx, a: &Auth, id: Uuid) -> Result<Value> {
    a.require("document.view")?;
    let d = row!(tx, format!("select {COLS}, d.archived_at from {JOIN} where d.id = $1"), id)?;
    owner_visible(app, tx, a, d["owner_type"].as_str().unwrap_or_default(), d["owner_id"].as_str().and_then(|s| s.parse().ok()).ok_or(Error::NotFound)?).await?;
    if may_read(a, &d) { Ok(d) } else { Err(Error::Denied("document.view_confidential".into())) }
}
async fn one(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let mut d = fetch(&app, &mut tx, &a, id).await?;
    d["versions"] = rows!(&mut tx, "select v.version, v.file_name, v.mime, v.size, v.original_size, v.optimized, v.scan_status, v.created_at, encode(v.sha256, 'hex') as sha256, p.name as provider, u.name as uploaded_by from document_versions v join storage_providers p on p.id = v.provider_id left join users u on u.id = v.uploaded_by where v.document_id = $1 order by v.version desc", id)?.into();
    Ok(Json(d))
}

// ---- upload ----
pub struct Upload { pub name: String, pub bytes: Vec<u8>, pub fields: HashMap<String, String> }
fn cut_off(e: axum::extract::multipart::MultipartError) -> Error {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE { Error::Code(StatusCode::PAYLOAD_TOO_LARGE, "too_large", "Files can be at most 25 MB".into()) } else { Error::Bad("The upload was interrupted".into()) }
}
pub async fn read_multipart(mut m: Multipart) -> Result<Upload> {
    let (mut file, mut fields) = (None, HashMap::new());
    while let Some(f) = m.next_field().await.map_err(cut_off)? {
        let name = f.name().unwrap_or_default().to_string();
        if name == "file" {
            let n = f.file_name().unwrap_or("file").to_string();
            let b = f.bytes().await.map_err(cut_off)?;
            if b.len() > MAX_BYTES { return Err(Error::Code(StatusCode::PAYLOAD_TOO_LARGE, "too_large", "Files can be at most 25 MB".into())); }
            file = Some((n, b.to_vec()));
        } else if fields.len() < 20 {
            let v = f.text().await.map_err(|_| Error::Bad("The form could not be read".into()))?;
            if v.len() > 2000 { return bad("A form field is too long"); }
            fields.insert(name, v);
        }
    }
    let Some((name, bytes)) = file.filter(|f| !f.1.is_empty()) else { return field("file", "Choose a file") };
    Ok(Upload { name, bytes, fields })
}
pub async fn image_config(app: &App, org: Uuid) -> Result<images::Settings> {
    let v: Option<Value> = sqlx::query_scalar("select value from settings where org_id = $1 and key = 'images'").bind(org).fetch_optional(&app.sys).await?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
}
pub struct Stored { provider: Uuid, key: String, name: String, mime: String, size: i64, sha: Vec<u8>, original_size: i64, original_mime: String, original_sha: Vec<u8>, width: Option<i32>, height: Option<i32>, optimized: bool, original_key: Option<String>, scan: &'static str, detail: String }

/// Checks the content, scans the file exactly as it was sent, optimizes images, then stores the result
/// under a random name.
pub async fn store(app: &App, org: Uuid, u: &Upload, profile: &str) -> Result<Stored> {
    let Some(mime) = scan::real_type(&u.bytes) else { return field("file", "Upload a PDF, JPEG, PNG, WebP, TIFF, Word or Excel file") };
    let (scan, detail) = match scan::check(&app.cfg, &u.bytes, mime).await? { Verdict::Clean(d) => ("clean", d), Verdict::Quarantine(d) => ("quarantined", d), Verdict::Infected(d) => { audit_system(app, Some(org), None, "document.infected", "failed", json!({"detail": d})).await; return field("file", "This file contains malware and was not saved"); } };
    let s = image_config(app, org).await?;
    let (mut bytes, mut out_mime, mut dims, mut optimized) = (None, mime, None, false);
    if images::is_image(mime) {
        let (src, cfg, p) = (u.bytes.clone(), s.clone(), if profile == "web" { s.web.clone() } else { s.scan.clone() });
        let o = tokio::task::spawn_blocking(move || images::optimize(&src, mime, &cfg, &p)).await.map_err(anyhow::Error::from)?;
        let Ok(o) = o else { return field("file", "This image is damaged or too large to open") };
        dims = Some((o.width as i32, o.height as i32)); optimized = o.changed; out_mime = o.mime;
        bytes = Some(o.bytes);
    }
    let (provider, st) = storage::active(app, org).await?;
    let base = format!("{}/{}", chrono::Utc::now().format("%Y/%m"), Uuid::new_v4());
    let original_key = (optimized && s.keep_original).then(|| format!("{base}.original"));
    if let Some(k) = &original_key { st.upload(k, u.bytes.clone()).await?; }
    let final_bytes = bytes.unwrap_or_else(|| u.bytes.clone());
    let (size, sha) = (final_bytes.len() as i64, crypto::sha256(&final_bytes));
    st.upload(&base, final_bytes).await?;
    let stem = scan::safe_name(&u.name);
    let stem = stem.rsplit_once('.').map_or(stem.as_str(), |x| x.0).to_string();
    Ok(Stored { provider, key: base, name: format!("{stem}.{}", scan::extension(out_mime)), mime: out_mime.into(), size, sha, original_size: u.bytes.len() as i64, original_mime: mime.into(), original_sha: crypto::sha256(&u.bytes), width: dims.map(|d| d.0), height: dims.map(|d| d.1), optimized, original_key, scan, detail })
}
async fn add_version(tx: &mut Tx, org: Uuid, doc: Uuid, version: i32, s: &Stored, user: Uuid) -> Result<()> {
    sqlx::query("insert into document_versions (org_id, document_id, version, provider_id, storage_key, file_name, mime, size, sha256, original_size, original_mime, original_sha256, width, height, optimized, original_key, scan_status, scan_detail, uploaded_by) values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19)")
        .bind(org).bind(doc).bind(version).bind(s.provider).bind(&s.key).bind(&s.name).bind(&s.mime).bind(s.size).bind(&s.sha).bind(s.original_size).bind(&s.original_mime).bind(&s.original_sha).bind(s.width).bind(s.height).bind(s.optimized).bind(&s.original_key).bind(s.scan).bind(&s.detail).bind(user).execute(&mut **tx).await?;
    Ok(())
}
pub struct Attach<'a> { pub org: Uuid, pub user: Uuid, pub branch: Option<Uuid>, pub owner_type: &'a str, pub owner_id: Uuid, pub type_id: Uuid, pub portal: bool }
pub async fn attach(app: &App, tx: &mut Tx, t: Attach<'_>, u: &Upload) -> Result<Value> {
    app.limit(&format!("upload:{}", t.user), 300, 3600).await?;
    let (type_name, class, has_expiry, profile, portal): (String, String, bool, String, bool) = sqlx::query_as("select name, classification, has_expiry, image_profile, portal_upload from document_types where id = $1 and archived_at is null").bind(t.type_id).fetch_optional(&mut **tx).await?.ok_or_else(|| Error::Bad("Choose a document type".into()))?;
    if t.portal && !portal { return Err(Error::Denied("portal_upload".into())); }
    let expires: Option<NaiveDate> = match u.fields.get("expiresOn").filter(|s| !s.is_empty()) { Some(s) => Some(s.parse().map_err(|_| Error::Bad("Enter the expiry date as YYYY-MM-DD".into()))?), None if has_expiry => return field("expiresOn", "This document type needs an expiry date"), None => None };
    let s = store(app, t.org, u, &profile).await?;
    let title = u.fields.get("title").map(|t| t.trim()).filter(|t| !t.is_empty()).unwrap_or(&type_name).chars().take(200).collect::<String>();
    let tags: Vec<String> = u.fields.get("tags").map(|t| t.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).take(20).collect()).unwrap_or_default();
    let dup: i64 = sqlx::query_scalar("select count(*) from document_versions where original_sha256 = $1").bind(&s.original_sha).fetch_one(&mut **tx).await?;
    let id: Uuid = sqlx::query_scalar("insert into documents (org_id, branch_id, type_id, owner_type, owner_id, title, tags, classification, expires_on, created_by) values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) returning id").bind(t.org).bind(t.branch).bind(t.type_id).bind(t.owner_type).bind(t.owner_id).bind(title).bind(tags).bind(class).bind(expires).bind(t.user).fetch_one(&mut **tx).await?;
    add_version(tx, t.org, id, 1, &s, t.user).await?;
    Ok(json!({"id": id, "fileName": s.name, "size": s.size, "originalSize": s.original_size, "optimized": s.optimized, "width": s.width, "height": s.height, "scanStatus": s.scan, "scanDetail": s.detail, "alreadyUploaded": dup > 0}))
}
async fn upload(State(app): State<App>, a: Auth, m: Multipart) -> Result<(StatusCode, Json<Value>)> {
    a.require("document.upload")?;
    let u = read_multipart(m).await?;
    let g = |k: &str| u.fields.get(k).cloned().unwrap_or_default();
    let (kind, id) = (g("ownerType"), g("ownerId").parse::<Uuid>().map_err(|_| Error::Bad("Choose the record this document belongs to".into()))?);
    let type_id = g("typeId").parse().map_err(|_| Error::Fields([("typeId".to_string(), "Choose a document type".to_string())].into()))?;
    let mut tx = app.tx(a.org).await?;
    let branch = owner_visible(&app, &mut tx, &a, &kind, id).await?;
    let out = attach(&app, &mut tx, Attach { org: a.org, user: a.user, branch, owner_type: owner(&app, &kind)?.0, owner_id: id, type_id, portal: false }, &u).await?;
    let doc = out["id"].as_str().and_then(|s| s.parse().ok());
    audit(&mut tx, &a, "document.upload", "documents", doc, json!({"owner": kind, "ownerId": id, "size": out["size"], "optimized": out["optimized"], "scan": out["scanStatus"]})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}
async fn new_version(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, m: Multipart) -> Result<(StatusCode, Json<Value>)> {
    a.require("document.upload")?;
    let u = read_multipart(m).await?;
    let mut tx = app.tx(a.org).await?;
    let d = fetch(&app, &mut tx, &a, id).await?;
    if !d["archived_at"].is_null() { return conflict("This document is archived"); }
    app.limit(&format!("upload:{}", a.user), 300, 3600).await?;
    let profile: String = sqlx::query_scalar("select image_profile from document_types where id = $1::uuid").bind(d["type_id"].as_str()).fetch_one(&mut *tx).await?;
    let s = store(&app, a.org, &u, &profile).await?;
    let v: i32 = sqlx::query_scalar("update documents set current_version = current_version + 1, status = 'pending', status_reason = null, verified_by = null, verified_at = null, expires_on = coalesce($2::date, expires_on), updated_at = now() where id = $1 returning current_version").bind(id).bind(u.fields.get("expiresOn").filter(|s| !s.is_empty())).fetch_one(&mut *tx).await?;
    add_version(&mut tx, a.org, id, v, &s, a.user).await?;
    audit(&mut tx, &a, "document.new_version", "documents", Some(id), json!({"version": v})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id, "version": v, "size": s.size, "originalSize": s.original_size, "optimized": s.optimized, "scanStatus": s.scan}))))
}

// ---- reading ----
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Access { #[serde(default)] version: Option<i32>, #[serde(default)] download: bool }
async fn access(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Access>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let d = fetch(&app, &mut tx, &a, id).await?;
    if b.download { a.require("document.download")?; }
    app.limit(&format!("doc-access:{}", a.user), 400, 3600).await?;
    let out = link(&app, &mut tx, a.session, id, b.version, b.download).await?;
    audit(&mut tx, &a, if b.download { "document.download" } else { "document.preview" }, "documents", Some(id), json!({"owner": d["owner_type"], "ownerId": d["owner_id"], "version": b.version})).await?;
    tx.commit().await?;
    Ok(Json(out))
}
pub async fn link(app: &App, tx: &mut Tx, session: Uuid, doc: Uuid, version: Option<i32>, download: bool) -> Result<Value> {
    let (v, scan, mime): (Uuid, String, String) = sqlx::query_as("select v.id, v.scan_status, v.mime from document_versions v join documents d on d.id = v.document_id where d.id = $1 and v.version = coalesce($2, d.current_version)").bind(doc).bind(version).fetch_one(&mut **tx).await?;
    if scan != "clean" { return conflict("This file is in quarantine until its security check is complete"); }
    let (t, until) = crypto::sign_link(&app.cfg, "file", &format!("{v}|{session}|{}", if download { "d" } else { "i" }), 60)?;
    Ok(json!({"url": format!("/api/v1/files/{t}"), "mime": mime, "expiresAt": until}))
}
/// The link alone is not enough: it must be opened by the session it was made for, within a minute.
async fn file(State(app): State<App>, Anyone(a): Anyone, Path(token): Path<String>) -> Result<Response> {
    let p = crypto::check_link(&app.cfg, "file", &token).ok_or(Error::NotFound)?;
    let parts: Vec<&str> = p.split('|').collect();
    let [v, s, mode] = parts[..] else { return Err(Error::NotFound) };
    if s != a.session.to_string() { return Err(Error::NotFound); }
    let mut tx = app.tx(a.org).await?;
    let (provider, key, name, mime, sha): (Uuid, String, String, String, Vec<u8>) = sqlx::query_as("select provider_id, storage_key, file_name, mime, sha256 from document_versions where id = $1::uuid and scan_status = 'clean'").bind(v).fetch_one(&mut *tx).await?;
    drop(tx);
    let bytes = storage::provider(&app, a.org, provider).await?.download(&key).await?;
    if crypto::sha256(&bytes) != sha { return Err(Error::Internal(anyhow::anyhow!("stored file {v} does not match its checksum"))); }
    Ok(serve(bytes, &mime, &name, mode == "d"))
}
/// Sandboxed and never cached, so an opened document leaves nothing behind in the browser.
pub fn serve(bytes: Vec<u8>, mime: &str, name: &str, download: bool) -> Response {
    let inline = !download && (mime == "application/pdf" || mime.starts_with("image/"));
    let ascii: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || " .-_()".contains(c) { c } else { '_' }).collect();
    let encoded: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>().replace('+', "%20");
    let disposition = format!("{}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}", if inline { "inline" } else { "attachment" });
    let h = |s: &str| HeaderValue::from_str(s).unwrap_or(HeaderValue::from_static("application/octet-stream"));
    ([(header::CONTENT_TYPE, h(mime)), (header::CONTENT_DISPOSITION, h(&disposition)), (header::CACHE_CONTROL, HeaderValue::from_static("private, no-store")), (header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")), (header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; object-src 'self'; frame-ancestors 'self'"))], bytes).into_response()
}

async fn comments(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    a.require("document.view")?;
    fetch(&app, &mut tx, &a, id).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select c.id, c.body, c.created_at, u.name as author from document_comments c join users u on u.id = c.author_id where c.document_id = $1 order by c.created_at limit 200", id)?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Comment { body: String }
async fn comment(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Comment>) -> Result<StatusCode> {
    a.require("document.view")?;
    let body = b.body.trim();
    if body.is_empty() || body.chars().count() > 2000 { return field("body", "Write up to 2,000 characters"); }
    let mut tx = app.tx(a.org).await?;
    fetch(&app, &mut tx, &a, id).await?;
    sqlx::query("insert into document_comments (org_id, document_id, author_id, body) values ($1,$2,$3,$4)").bind(a.org).bind(id).bind(a.user).bind(body).execute(&mut *tx).await?;
    audit(&mut tx, &a, "document.comment", "documents", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review { approve: bool, #[serde(default)] reason: Option<String> }
async fn review(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Review>) -> Result<StatusCode> {
    a.require("document.verify")?;
    let mut tx = app.tx(a.org).await?;
    let d = fetch(&app, &mut tx, &a, id).await?;
    if d["scan_status"] != "clean" { return conflict("This file is still in quarantine"); }
    let reason = b.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
    if !b.approve && reason.is_none() { return field("reason", "Give a reason"); }
    sqlx::query("update documents set status = $2, status_reason = $3, verified_by = $4, verified_at = now(), updated_at = now() where id = $1").bind(id).bind(if b.approve { "verified" } else { "rejected" }).bind(reason).bind(a.user).execute(&mut *tx).await?;
    audit(&mut tx, &a, if b.approve { "document.verify" } else { "document.reject" }, "documents", Some(id), json!({"reason": reason})).await?;
    if !b.approve && let Some(u) = d["created_by"].as_str().and_then(|s| s.parse::<Uuid>().ok()).filter(|u| *u != a.user) {
        let portal: bool = sqlx::query_scalar("select kind = 'candidate' from users where id = $1").bind(u).fetch_one(&mut *tx).await?;
        notify(&mut tx, a.org, Notice { event: "document_rejected", category: "documents", title: format!("{} was rejected: {}", d["title"].as_str().unwrap_or("A document"), reason.unwrap_or_default()), link: if portal { "/portal/documents".into() } else { "/app/documents".into() }, permission: None, users: vec![u], branch: None, key: format!("doc-rejected:{id}:{}", d["current_version"]) }).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn archive(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("document.archive")?;
    let mut tx = app.tx(a.org).await?;
    fetch(&app, &mut tx, &a, id).await?;
    let evidence: bool = sqlx::query_scalar("select exists(select 1 from custody_events where $1 = any(evidence)) or exists(select 1 from passport_dispatches where $1 = any(proof)) or exists(select 1 from demand_approvals where $1 = any(evidence))").bind(id).fetch_one(&mut *tx).await?;
    if evidence { return conflict("This document is evidence for a custody event or an approval, so it must stay"); }
    sqlx::query("update documents set archived_at = now(), updated_at = now() where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "document.archive", "documents", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
/// A person with this permission takes responsibility for a file that could not be checked automatically.
async fn release(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Review>) -> Result<StatusCode> {
    a.require("document.release")?; a.require_step_up()?;
    let mut tx = app.tx(a.org).await?;
    let d = fetch(&app, &mut tx, &a, id).await?;
    let Some(reason) = b.reason.as_deref().map(str::trim).filter(|r| !r.is_empty()) else { return field("reason", "Explain how you checked this file") };
    if d["created_by"].as_str() == Some(&a.user.to_string()) { return bad("Someone else must release a file that you uploaded"); }
    let n = sqlx::query("update document_versions set scan_status = 'clean', scan_detail = 'Released after manual review' where document_id = $1 and version = $2 and scan_status = 'quarantined'").bind(id).bind(d["current_version"].as_i64().unwrap_or(0) as i32).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return conflict("This file is not in quarantine"); }
    audit(&mut tx, &a, "document.release", "documents", Some(id), json!({"reason": reason, "was": d["scan_detail"]})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Packet { ids: Vec<Uuid>, title: String, #[serde(default)] watermark: String }
/// Combines PDFs and images into one PDF with a cover page and an optional watermark.
async fn packet(State(app): State<App>, a: Auth, Json(b): Json<Packet>) -> Result<Response> {
    a.require("document.export")?; a.require("document.download")?;
    if b.ids.is_empty() || b.ids.len() > 40 { return field("ids", "Choose 1 to 40 documents"); }
    let mut tx = app.tx(a.org).await?;
    let (mut parts, mut files, mut total) = (Vec::new(), Vec::new(), 0usize);
    for (i, id) in b.ids.iter().enumerate() {
        let d = fetch(&app, &mut tx, &a, *id).await?;
        let mime = d["mime"].as_str().unwrap_or_default().to_string();
        if d["scan_status"] != "clean" { return conflict("One of the documents is in quarantine"); }
        if mime != "application/pdf" && !mime.starts_with("image/") { return bad(format!("“{}” is not a PDF or image", d["title"].as_str().unwrap_or_default())); }
        let (provider, key): (Uuid, String) = sqlx::query_as("select provider_id, storage_key from document_versions where document_id = $1 and version = $2").bind(id).bind(d["current_version"].as_i64().unwrap_or(1) as i32).fetch_one(&mut *tx).await?;
        let bytes = storage::provider(&app, a.org, provider).await?.download(&key).await?;
        total += bytes.len();
        if total > 120 * 1024 * 1024 { return bad("These documents are too large for one packet"); }
        let pages = if mime == "application/pdf" { lopdf::Document::load_mem(&bytes).map(|p| p.get_pages().len()).unwrap_or(1).min(300) } else { 1 };
        let name = format!("f{i}.{}", scan::extension(&mime));
        parts.push(json!({"file": name, "pages": pages, "pdf": mime == "application/pdf", "title": d["title"], "type": d["type_name"]}));
        files.push((name, bytes));
    }
    audit(&mut tx, &a, "document.packet", "documents", None, json!({"ids": b.ids, "title": b.title})).await?;
    tx.commit().await?;
    let out = pdf::render("packet", json!({"title": b.title, "watermark": b.watermark, "parts": parts, "made": chrono::Utc::now().format("%Y-%m-%d").to_string()}), files).await?;
    Ok(serve(out, "application/pdf", &format!("{}.pdf", scan::safe_name(&b.title)), true))
}

// ---- checklists and evidence ----
pub async fn checklist(tx: &mut Tx, owner_type: &str, id: Uuid, subject: &str, country: Option<&str>) -> Result<Vec<Value>> {
    rows!(tx, "with codes as (select distinct unnest(document_codes) as code from checklists where subject = $3 and archived_at is null and (country is null or country = $4))
      select c.code, coalesce(t.name, c.code) as name, t.id as type_id, coalesce(bool_or(d.status = 'verified' and (d.expires_on is null or d.expires_on >= current_date)), false) as done, count(d.id) as documents
      from codes c left join document_types t on t.code = c.code left join documents d on d.type_id = t.id and d.archived_at is null and ((d.owner_type = $1 and d.owner_id = $2)
        or ($1 = 'applications' and d.owner_type = 'candidates' and d.owner_id = (select candidate_id from applications where id = $2))
        or ($1 = 'applications' and d.owner_type = 'passports' and d.owner_id in (select p.id from passports p join applications x on x.candidate_id = p.candidate_id where x.id = $2))
        or ($1 = 'applications' and d.owner_type = 'visas' and d.owner_id in (select id from visas where application_id = $2 and archived_at is null and status not in ('rejected','cancelled','expired')))
        or ($1 = 'applications' and d.owner_type = 'contracts' and d.owner_id in (select id from contracts where application_id = $2 and archived_at is null and status not in ('superseded','cancelled')))
        or ($1 = 'applications' and d.owner_type = 'travels' and d.owner_id in (select id from travels where application_id = $2 and archived_at is null and status not in ('no_show','cancelled')))
        or ($1 = 'applications' and d.owner_type = 'trainings' and d.owner_id in (select id from trainings where application_id = $2 and archived_at is null and status not in ('failed','cancelled')))
        or ($1 = 'applications' and d.owner_type = 'medicals' and d.owner_id in (select id from medicals where application_id = $2 and archived_at is null and status not in ('unfit','expired'))))
      group by c.code, t.name, t.id order by name", owner_type, id, subject, country)
}
pub async fn missing(tx: &mut Tx, owner_type: &str, id: Uuid, subject: &str, country: Option<&str>) -> Result<Vec<String>> {
    Ok(checklist(tx, owner_type, id, subject, country).await?.iter().filter(|c| c["done"] != json!(true)).map(|c| c["name"].as_str().unwrap_or_default().to_string()).collect())
}
/// Evidence must be a clean file that is attached to the same record.
pub async fn require_evidence(tx: &mut Tx, owner_type: &str, id: Uuid, docs: &[Uuid]) -> Result<()> {
    if docs.is_empty() { return field("evidence", "Attach at least one document as evidence"); }
    let n: i64 = sqlx::query_scalar("select count(distinct d.id) from documents d join document_versions v on v.document_id = d.id and v.version = d.current_version where d.id = any($1) and d.owner_type = $2 and d.owner_id = $3 and d.archived_at is null and v.scan_status = 'clean'").bind(docs).bind(owner_type).bind(id).fetch_one(&mut **tx).await?;
    if n as usize == docs.iter().collect::<std::collections::HashSet<_>>().len() { Ok(()) } else { field("evidence", "The evidence must be a checked document attached to this record") }
}

// ---- image settings ----
async fn image_settings(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("settings.view")?;
    Ok(Json(json!({"settings": image_config(&app, a.org).await?, "defaults": images::Settings::default()})))
}
async fn save_images(State(app): State<App>, a: Auth, Json(s): Json<images::Settings>) -> Result<StatusCode> {
    a.require("settings.manage")?;
    if let Some((f, m)) = s.problem() { return field(f, m); }
    let mut tx = app.tx(a.org).await?;
    mail::put_setting(&mut tx, &a, "images", &serde_json::to_value(&s)?).await?;
    audit(&mut tx, &a, "settings.update", "settings", None, json!({"key": "images", "value": s})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Runs a sample through unsaved settings and returns the result, so that the effect can be judged by eye.
async fn image_preview(State(app): State<App>, a: Auth, m: Multipart) -> Result<Response> {
    a.require("settings.manage")?;
    app.limit(&format!("image-preview:{}", a.user), 120, 600).await?;
    let u = read_multipart(m).await?;
    let s: images::Settings = serde_json::from_str(u.fields.get("settings").map_or("", String::as_str)).map_err(|_| Error::Bad("The settings are not complete".into()))?;
    if let Some((f, t)) = s.problem() { return field(f, t); }
    let Some(mime) = scan::real_type(&u.bytes).filter(|m| images::is_image(m)) else { return field("file", "Choose a JPEG, PNG, WebP, TIFF or BMP image") };
    let p = if u.fields.get("profile").is_some_and(|p| p == "scan") { s.scan.clone() } else { s.web.clone() };
    let before = u.bytes.len();
    let o = tokio::task::spawn_blocking(move || images::optimize(&u.bytes, mime, &s, &p)).await.map_err(anyhow::Error::from)?;
    let Ok(o) = o else { return field("file", "This image is damaged or too large to open") };
    let info = json!({"before": before, "after": o.bytes.len(), "width": o.width, "height": o.height, "mime": o.mime, "changed": o.changed}).to_string();
    let mut r = serve(o.bytes, o.mime, "preview", false);
    r.headers_mut().insert("x-image-result", HeaderValue::from_str(&info).map_err(anyhow::Error::from)?);
    Ok(r)
}
