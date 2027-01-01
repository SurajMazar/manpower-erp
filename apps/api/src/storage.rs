//! Storage providers behind one interface, and the verified migration between them.
use crate::{crypto, ctx::*, error::{Error, Result, bad, conflict, field}, mail, net, row, rows};
use axum::{Json, Router, extract::{Path, State}, http::StatusCode, routing::{get, post}};
use object_store::{ObjectStore, ObjectStoreExt, PutPayload, aws::AmazonS3Builder, gcp::GoogleCloudStorageBuilder, local::LocalFileSystem, path::Path as Key};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new().route("/storage/providers", get(list).post(create)).route("/storage/providers/{id}/test", post(test)).route("/storage/providers/{id}/activate", post(activate)).route("/storage/migrations", get(migrations).post(start)).route("/storage/migrations/preview", post(preview)).route("/storage/migrations/{id}/switch", post(switch)).route("/storage/migrations/{id}/rollback", post(rollback))
}

#[derive(Clone)]
pub struct Store(Arc<dyn ObjectStore>);
impl Store {
    pub async fn upload(&self, key: &str, bytes: Vec<u8>) -> anyhow::Result<()> { self.0.put(&Key::parse(key)?, PutPayload::from(bytes)).await?; Ok(()) }
    pub async fn download(&self, key: &str) -> anyhow::Result<Vec<u8>> { Ok(self.0.get(&Key::parse(key)?).await?.bytes().await?.to_vec()) }
    pub async fn delete(&self, key: &str) -> anyhow::Result<()> { self.0.delete(&Key::parse(key)?).await?; Ok(()) }
    pub async fn size(&self, key: &str) -> anyhow::Result<Option<u64>> { match self.0.head(&Key::parse(key)?).await { Ok(m) => Ok(Some(m.size)), Err(object_store::Error::NotFound { .. }) => Ok(None), Err(e) => Err(e.into()) } }
}
pub fn build(app: &App, org: Uuid, kind: &str, cfg: &Value, secret: Option<&str>) -> anyhow::Result<Store> {
    let s = |k: &str| cfg[k].as_str().unwrap_or_default().to_string();
    Ok(Store(match kind {
        "local" => { let dir = app.cfg.storage_dir.join(org.to_string()); std::fs::create_dir_all(&dir)?; Arc::new(LocalFileSystem::new_with_prefix(dir)?) }
        "s3" => {
            let mut b = AmazonS3Builder::new().with_bucket_name(s("bucket")).with_region(if s("region").is_empty() { "auto".into() } else { s("region") }).with_access_key_id(s("accessKeyId")).with_secret_access_key(secret.unwrap_or_default());
            if !s("endpoint").is_empty() { b = b.with_endpoint(s("endpoint")).with_virtual_hosted_style_request(false).with_allow_http(!app.cfg.production); }
            Arc::new(b.build()?)
        }
        "gcs" => Arc::new(GoogleCloudStorageBuilder::new().with_bucket_name(s("bucket")).with_service_account_key(secret.unwrap_or_default()).build()?),
        k => anyhow::bail!("unknown storage kind {k}"),
    }))
}
pub async fn provider(app: &App, org: Uuid, id: Uuid) -> Result<Store> {
    let (kind, cfg): (String, Value) = sqlx::query_as("select kind, config from storage_providers where id = $1 and org_id = $2").bind(id).bind(org).fetch_one(&app.sys).await?;
    let enc: Option<String> = sqlx::query_scalar("select value_enc from secrets where org_id = $1 and key = $2").bind(org).bind(format!("storage:{id}")).fetch_optional(&app.sys).await?;
    let secret = enc.map(|e| crypto::open(&app.cfg, &format!("secret:{org}:storage:{id}"), &e)).transpose()?;
    Ok(build(app, org, &kind, &cfg, secret.as_deref())?)
}
pub async fn active(app: &App, org: Uuid) -> Result<(Uuid, Store)> {
    let id: Option<Uuid> = sqlx::query_scalar("select id from storage_providers where org_id = $1 and is_active").bind(org).fetch_optional(&app.sys).await?;
    let Some(id) = id else { return conflict("No storage provider is active") };
    Ok((id, provider(app, org, id).await?))
}

async fn list(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("storage.manage")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select p.id, p.name, p.kind, p.config, p.is_active, p.tested_at, exists(select 1 from secrets s where s.key = 'storage:' || p.id) as has_secret, (select count(*) from document_versions v where v.provider_id = p.id) as files, (select coalesce(sum(size), 0)::bigint from document_versions v where v.provider_id = p.id) as bytes from storage_providers p order by p.created_at")?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct New { name: String, kind: String, #[serde(default)] bucket: String, #[serde(default)] region: String, #[serde(default)] endpoint: String, #[serde(default)] access_key_id: String, #[serde(default)] secret: String }
async fn create(State(app): State<App>, a: Auth, Json(b): Json<New>) -> Result<(StatusCode, Json<Value>)> {
    a.require("storage.manage")?; a.require_step_up()?;
    if b.name.trim().is_empty() { return field("name", "Enter a name"); }
    if !["local", "s3", "gcs"].contains(&b.kind.as_str()) { return field("kind", "Choose a storage type"); }
    if b.kind != "local" && (b.bucket.is_empty() || b.secret.is_empty()) { return field("bucket", "Enter the bucket and its secret"); }
    if !b.endpoint.is_empty() {
        let u = url::Url::parse(&b.endpoint).map_err(|_| Error::Bad("The endpoint is not a valid address".into()))?;
        if app.cfg.production && (u.scheme() != "https" || !net::is_public_host(u.host_str().unwrap_or_default()).await) { return field("endpoint", "Use a public https address"); }
    }
    let cfg = if b.kind == "local" { json!({}) } else { json!({"bucket": b.bucket, "region": b.region, "endpoint": b.endpoint.trim_end_matches('/'), "accessKeyId": b.access_key_id}) };
    let mut tx = app.tx(a.org).await?;
    let id: Uuid = sqlx::query_scalar("insert into storage_providers (org_id, name, kind, config, created_by) values ($1,$2,$3,$4,$5) returning id").bind(a.org).bind(b.name.trim()).bind(&b.kind).bind(cfg).bind(a.user).fetch_one(&mut *tx).await?;
    if !b.secret.is_empty() { mail::put_secret(&app, &mut tx, &a, &format!("storage:{id}"), &b.secret).await?; }
    audit(&mut tx, &a, "storage.create", "storage_providers", Some(id), json!({"kind": b.kind, "name": b.name})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
/// Writes, reads back and removes a small object.
async fn check_provider(app: &App, org: Uuid, id: Uuid) -> Result<()> {
    let run = async {
        let s = provider(app, org, id).await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let (key, data) = (format!("check/{}", Uuid::new_v4()), crypto::random::<64>().to_vec());
        s.upload(&key, data.clone()).await?;
        let back = s.download(&key).await?;
        s.delete(&key).await?;
        if back == data { Ok(()) } else { Err(anyhow::anyhow!("content differs")) }
    };
    if let Err(e) = run.await { tracing::warn!(error = ?e, "storage check failed"); return bad("The storage did not accept a test file. Check the bucket, address and credentials"); }
    sqlx::query("update storage_providers set tested_at = now() where id = $1").bind(id).execute(&app.sys).await?;
    Ok(())
}
async fn exists(app: &App, a: &Auth, id: Uuid) -> Result<()> { let mut tx = app.tx(a.org).await?; row!(&mut tx, "select 1 as ok from storage_providers where id = $1", id)?; Ok(()) }
async fn test(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("storage.manage")?; exists(&app, &a, id).await?;
    check_provider(&app, a.org, id).await?;
    Ok(Json(json!({"ok": true})))
}
/// New uploads go to the chosen provider. Existing files stay where they are until they are migrated.
async fn activate(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("storage.manage")?; a.require_step_up()?; exists(&app, &a, id).await?;
    check_provider(&app, a.org, id).await?;
    let mut tx = app.tx(a.org).await?;
    set_active(&mut tx, id).await?;
    audit(&mut tx, &a, "storage.activate", "storage_providers", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn set_active(tx: &mut Tx, id: Uuid) -> Result<()> {
    sqlx::query("update storage_providers set is_active = false where is_active").execute(&mut **tx).await?;
    sqlx::query("update storage_providers set is_active = true where id = $1").bind(id).execute(&mut **tx).await?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Pair { source_id: Uuid, target_id: Uuid }
async fn preview(State(app): State<App>, a: Auth, Json(b): Json<Pair>) -> Result<Json<Value>> {
    a.require("storage.manage")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(row!(&mut tx, "select count(*) as files, coalesce(sum(size), 0)::bigint as bytes, count(original_key) as originals from document_versions where provider_id = $1 and erased_at is null", b.source_id)?))
}
async fn start(State(app): State<App>, a: Auth, Json(b): Json<Pair>) -> Result<(StatusCode, Json<Value>)> {
    a.require("storage.manage")?; a.require_step_up()?;
    if b.source_id == b.target_id { return field("targetId", "Choose a different target"); }
    exists(&app, &a, b.source_id).await?; exists(&app, &a, b.target_id).await?;
    check_provider(&app, a.org, b.target_id).await?;
    let mut tx = app.tx(a.org).await?;
    let busy: bool = sqlx::query_scalar("select exists(select 1 from storage_migrations where status in ('queued','copying'))").fetch_one(&mut *tx).await?;
    if busy { return conflict("Another migration is still running"); }
    let id: Uuid = sqlx::query_scalar("insert into storage_migrations (org_id, source_id, target_id, created_by) values ($1,$2,$3,$4) returning id").bind(a.org).bind(b.source_id).bind(b.target_id).bind(a.user).fetch_one(&mut *tx).await?;
    enqueue(&mut tx, a.org, "storage_migration", json!({"id": id}), Some(format!("migration:{id}"))).await?;
    audit(&mut tx, &a, "storage.migrate", "storage_migrations", Some(id), json!({"source": b.source_id, "target": b.target_id})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
async fn migrations(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("storage.manage")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select m.*, s.name as source_name, t.name as target_name from storage_migrations m join storage_providers s on s.id = m.source_id join storage_providers t on t.id = m.target_id order by m.created_at desc limit 50")?})))
}
/// Copies every object, reads it back and compares it with the checksum taken at upload. Runs in the worker
/// and can be repeated: objects that are already at the target and correct are not copied again.
pub async fn run_migration(app: &App, org: Uuid, id: Uuid) -> anyhow::Result<()> {
    let e = |e: Error| anyhow::anyhow!("{e:?}");
    let (source, target): (Uuid, Uuid) = sqlx::query_as("update storage_migrations set status = 'copying' where id = $1 and org_id = $2 and status in ('queued','copying','failed') returning source_id, target_id").bind(id).bind(org).fetch_one(&app.sys).await?;
    let (from, to) = (provider(app, org, source).await.map_err(e)?, provider(app, org, target).await.map_err(e)?);
    let files: Vec<(Uuid, String, Vec<u8>, Option<String>, Vec<u8>)> = sqlx::query_as("select id, storage_key, sha256, original_key, original_sha256 from document_versions where org_id = $1 and provider_id = $2 and erased_at is null order by created_at").bind(org).bind(source).fetch_all(&app.sys).await?;
    let (mut copied, mut bytes, mut problems) = (0i32, 0i64, Vec::new());
    sqlx::query("update storage_migrations set total = $2 where id = $1").bind(id).bind(files.len() as i32).execute(&app.sys).await?;
    for (vid, key, sum, okey, osum) in &files {
        let one = async |key: &str, sum: &[u8]| -> anyhow::Result<usize> {
            if to.size(key).await?.is_some() && crypto::sha256(&to.download(key).await?) == sum { return Ok(0); }
            let data = from.download(key).await?;
            if crypto::sha256(&data) != sum { anyhow::bail!("the source file does not match its checksum"); }
            let n = data.len();
            to.upload(key, data).await?;
            if crypto::sha256(&to.download(key).await?) != sum { anyhow::bail!("the copy does not match its checksum"); }
            Ok(n)
        };
        let r = async { let mut n = one(key, sum).await?; if let Some(k) = okey { n += one(k, osum).await?; } Ok::<_, anyhow::Error>(n) }.await;
        match r { Ok(n) => { copied += 1; bytes += n as i64; } Err(e) => problems.push(json!({"file": vid, "problem": e.to_string()})) }
        sqlx::query("update storage_migrations set copied = $2, failed = $3, bytes = $4 where id = $1").bind(id).bind(copied).bind(problems.len() as i32).bind(bytes).execute(&app.sys).await?;
    }
    let ok = problems.is_empty() && copied as usize == files.len();
    sqlx::query("update storage_migrations set status = $2, finished_at = now(), report = $3 where id = $1").bind(id).bind(if ok { "verified" } else { "failed" }).bind(json!({"expected": files.len(), "verified": copied, "problems": problems})).execute(&app.sys).await?;
    Ok(())
}
/// Points the files at the target. Source files are kept, which is what makes the rollback possible.
async fn switch(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("storage.manage")?; a.require_step_up()?;
    let mut tx = app.tx(a.org).await?;
    let (source, target, total, finished): (Uuid, Uuid, i32, chrono::DateTime<chrono::Utc>) = sqlx::query_as("select source_id, target_id, total, finished_at from storage_migrations where id = $1 and status = 'verified' for update").bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| Error::Conflict("Only a verified migration can be switched".into()))?;
    let n = sqlx::query("update document_versions set provider_id = $2 where provider_id = $1 and erased_at is null and created_at <= $3").bind(source).bind(target).bind(finished).execute(&mut *tx).await?.rows_affected();
    if n != total as u64 { return conflict("New files arrived after the migration. Run it again, then switch"); }
    set_active(&mut tx, target).await?;
    sqlx::query("update storage_migrations set status = 'switched', switched_at = now() where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "storage.switch", "storage_migrations", Some(id), json!({"files": n})).await?;
    tx.commit().await?;
    Ok(Json(json!({"files": n})))
}
async fn rollback(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("storage.manage")?; a.require_step_up()?;
    let mut tx = app.tx(a.org).await?;
    let (source, target, at): (Uuid, Uuid, chrono::DateTime<chrono::Utc>) = sqlx::query_as("select source_id, target_id, switched_at from storage_migrations where id = $1 and status = 'switched' for update").bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| Error::Conflict("Only a switched migration can be rolled back".into()))?;
    // Files uploaded after the switch only exist at the target, so they stay there.
    let n = sqlx::query("update document_versions set provider_id = $1 where provider_id = $2 and erased_at is null and created_at <= $3").bind(source).bind(target).bind(at).execute(&mut *tx).await?.rows_affected();
    set_active(&mut tx, source).await?;
    sqlx::query("update storage_migrations set status = 'rolled_back' where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "storage.rollback", "storage_migrations", Some(id), json!({"files": n})).await?;
    tx.commit().await?;
    Ok(Json(json!({"files": n})))
}
