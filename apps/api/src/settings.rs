//! Organization settings, appearance, audit log and privacy requests.
use crate::{crypto, ctx::*, documents, error::{Error, Result, bad, conflict, field}, images, mail, row, rows, storage};
use axum::{Json, Router, extract::{DefaultBodyLimit, Multipart, Path, Query, State}, http::StatusCode, response::{IntoResponse, Response}, routing::{get, patch, post, put}};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new().route("/settings", get(all)).route("/settings/{key}", put(save)).route("/organization", get(organization).patch(rename))
        .route("/themes", get(themes).post(create_theme)).route("/themes/{id}", patch(update_theme).delete(drop_theme)).route("/themes/{id}/publish", post(publish_theme)).route("/themes/rollback", post(rollback_theme))
        .route("/branding/{kind}", get(brand_image).post(save_brand).delete(drop_brand).layer(DefaultBodyLimit::max(6 * 1024 * 1024)))
        .route("/audit", get(audit_log)).route("/candidates/{id}/legal-hold", post(legal_hold)).route("/privacy-requests/{id}/export", get(export_person)).route("/privacy-requests/{id}/erase", post(erase))
}

#[derive(Serialize, Clone, Copy)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind { Bool { default: bool }, Int { min: i64, max: i64, default: i64 }, Amount { default: i64 }, Text { max: usize, default: &'static str }, Email { default: &'static str } }
#[derive(Serialize)]
pub struct Entry { pub name: &'static str, pub label: &'static str, pub help: &'static str, #[serde(flatten)] pub kind: Kind }
#[derive(Serialize)]
pub struct Group { pub key: &'static str, pub label: &'static str, pub description: &'static str, pub sensitive: bool, pub fields: &'static [Entry] }
const fn e(name: &'static str, label: &'static str, help: &'static str, kind: Kind) -> Entry { Entry { name, label, help, kind } }
const fn text(max: usize) -> Kind { Kind::Text { max, default: "" } }

/// Every setting with its limits and default. The settings page is drawn from this list.
pub const GROUPS: &[Group] = &[
    Group { key: "security", label: "Sign-in and sessions", description: "How long people stay signed in.", sensitive: true, fields: &[e("idleMinutes", "Sign out after minutes without activity", "", Kind::Int { min: 5, max: 480, default: 60 }), e("sessionHours", "Longest session in hours", "", Kind::Int { min: 1, max: 168, default: 12 })] },
    Group { key: "accounting", label: "Accounting approval", description: "Amounts are in base currency.", sensitive: true, fields: &[e("autoApproveUpTo", "Vouchers up to this amount need no approval", "0 means every voucher needs a second person", Kind::Amount { default: 0 }), e("secondApprovalAbove", "Two approvals above", "", Kind::Amount { default: 1_000_000 }), e("paymentApprovalAbove", "Payments and refunds above this amount wait for approval", "", Kind::Amount { default: 50_000 })] },
    Group { key: "custody", label: "Passport custody", description: "Rules for physical passports.", sensitive: true, fields: &[e("dispatchApproval", "A second person approves every dispatch", "", Kind::Bool { default: false })] },
    Group { key: "recruitment", label: "Applications", description: "Rules for new applications.", sensitive: false, fields: &[e("reapplyAfterDays", "Days before a candidate can apply for the same vacancy again", "", Kind::Int { min: 0, max: 730, default: 30 }), e("maxActiveApplications", "Active applications per candidate", "", Kind::Int { min: 1, max: 50, default: 5 })] },
    Group { key: "privacy", label: "Privacy", description: "Raise the version when the privacy notice changes.", sensitive: false, fields: &[e("noticeVersion", "Version of the privacy notice", "Stored with each consent", Kind::Text { max: 20, default: "1" })] },
    Group { key: "numbering", label: "Number prefixes", description: "New records only. Existing numbers stay as they are.", sensitive: false, fields: &[e("candidates", "Candidates", "", Kind::Text { max: 10, default: "CAN" }), e("passports", "Passports", "", Kind::Text { max: 10, default: "PP" }), e("applications", "Applications", "", Kind::Text { max: 10, default: "APP" }), e("demands", "Demands", "", Kind::Text { max: 10, default: "DEM" }), e("employers", "Employers", "", Kind::Text { max: 10, default: "EMP" }), e("invoice_sales", "Sales invoices", "", Kind::Text { max: 10, default: "INV" }), e("settlement_receipt", "Receipts", "", Kind::Text { max: 10, default: "REC" }), e("settlement_payment", "Payments", "", Kind::Text { max: 10, default: "PAY" })] },
    Group { key: "website", label: "Public website", description: "Shown on the website and the candidate portal.", sensitive: false, fields: &[e("tagline", "Headline", "", text(160)), e("intro", "Introduction", "", text(600)), e("licenceNo", "Licence number", "", text(60)), e("phone", "Phone", "", text(40)), e("email", "Email", "", Kind::Email { default: "" }), e("address", "Address", "", text(200)), e("officeHours", "Office hours", "", text(120)), e("showSalary", "Show salaries in job advertisements", "", Kind::Bool { default: true })] },
];
fn default(k: Kind) -> Value { match k { Kind::Bool { default } => default.into(), Kind::Int { default, .. } => default.into(), Kind::Amount { default } => default.to_string().into(), Kind::Text { default, .. } | Kind::Email { default } => default.into() } }
pub fn with_defaults(g: &Group, v: Option<&Value>) -> Value { g.fields.iter().map(|f| (f.name.to_string(), v.and_then(|v| v.get(f.name)).cloned().unwrap_or_else(|| default(f.kind)))).collect::<Map<_, _>>().into() }
pub fn check(g: &Group, body: &Map<String, Value>) -> std::result::Result<Value, erp_domain::fields::Errors> {
    let (mut out, mut bad) = (Map::new(), erp_domain::fields::Errors::new());
    for k in body.keys().filter(|k| !g.fields.iter().any(|f| f.name == *k)) { bad.insert(k.clone(), "This setting does not exist".into()); }
    for f in g.fields {
        let v = body.get(f.name).cloned().unwrap_or_else(|| default(f.kind));
        let r: std::result::Result<Value, String> = match f.kind {
            Kind::Bool { .. } => v.as_bool().map(Value::from).ok_or_else(|| "Choose yes or no".into()),
            Kind::Int { min, max, .. } => v.as_i64().filter(|n| (min..=max).contains(n)).map(Value::from).ok_or_else(|| format!("Enter a whole number from {min} to {max}")),
            Kind::Amount { .. } => v.as_str().and_then(|s| s.parse::<Decimal>().ok()).filter(|d| *d >= Decimal::ZERO && d.scale() <= 2 && *d < Decimal::from(1_000_000_000_000_i64)).map(|d| d.normalize().to_string().into()).ok_or_else(|| "Enter an amount of zero or more".into()),
            Kind::Text { max, .. } => v.as_str().map(str::trim).filter(|s| s.chars().count() <= max).map(Value::from).ok_or_else(|| format!("Use at most {max} characters")),
            Kind::Email { .. } => v.as_str().map(str::trim).filter(|s| s.is_empty() || s.parse::<lettre::Address>().is_ok()).map(Value::from).ok_or_else(|| "Enter an email address".into()),
        };
        match r { Ok(v) => { out.insert(f.name.into(), v); } Err(m) => { bad.insert(f.name.into(), m); } }
    }
    if g.key == "numbering" { for (k, v) in &out { if !v.as_str().is_some_and(|s| (1..=10).contains(&s.len()) && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())) { bad.insert(k.clone(), "Use 1 to 10 capital letters or digits".into()); } } }
    if bad.is_empty() { Ok(out.into()) } else { Err(bad) }
}
async fn all(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("settings.view")?;
    let mut tx = app.tx(a.org).await?;
    let saved: Vec<(String, Value)> = sqlx::query_as("select key, value from settings").fetch_all(&mut *tx).await?;
    let groups: Vec<Value> = GROUPS.iter().map(|g| json!({"key": g.key, "label": g.label, "description": g.description, "sensitive": g.sensitive, "fields": g.fields, "value": with_defaults(g, saved.iter().find(|s| s.0 == g.key).map(|s| &s.1))})).collect();
    Ok(Json(json!({"groups": groups})))
}
async fn save(State(app): State<App>, a: Auth, Path(key): Path<String>, Json(b): Json<Map<String, Value>>) -> Result<StatusCode> {
    a.require("settings.manage")?;
    let g = GROUPS.iter().find(|g| g.key == key).ok_or(Error::NotFound)?;
    if g.sensitive { a.require_step_up()?; }
    let v = check(g, &b).map_err(Error::Fields)?;
    let mut tx = app.tx(a.org).await?;
    let before = setting(&mut tx, a.org, g.key).await?;
    mail::put_setting(&mut tx, &a, g.key, &v).await?;
    audit(&mut tx, &a, "settings.update", "settings", None, json!({"key": g.key, "before": before, "after": v})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn organization(State(app): State<App>, a: Auth) -> Result<Json<Value>> { let mut tx = app.tx(a.org).await?; Ok(Json(row!(&mut tx, "select slug, name, name_ne, currency, country, timezone from organizations where id = $1", a.org)?)) }
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Rename { name: String, #[serde(default)] name_ne: Option<String> }
async fn rename(State(app): State<App>, a: Auth, Json(b): Json<Rename>) -> Result<StatusCode> {
    a.require("settings.manage")?;
    if b.name.trim().is_empty() || b.name.chars().count() > 120 { return field("name", "Enter a name of at most 120 characters"); }
    let mut tx = app.tx(a.org).await?;
    sqlx::query("update organizations set name = $2, name_ne = $3 where id = $1").bind(a.org).bind(b.name.trim()).bind(b.name_ne.filter(|n| !n.trim().is_empty())).execute(&mut *tx).await?;
    audit(&mut tx, &a, "organization.update", "organizations", Some(a.org), json!({"name": b.name})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- appearance ----
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Tokens {
    pub primary: String, pub accent: String, pub radius: u8, pub density: String, pub font: String, pub sidebar: String,
    // Added later: designs saved before keep working with these values.
    #[serde(default = "font_size")] pub font_size: u8, #[serde(default = "comfortable")] pub nav: String, #[serde(default = "light")] pub mode: String,
}
fn font_size() -> u8 { 14 }
fn comfortable() -> String { "comfortable".into() }
fn light() -> String { "light".into() }
impl Tokens {
    fn problem(&self) -> Option<(&'static str, &'static str)> {
        let hex = |s: &str| s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !hex(&self.primary) { return Some(("primary", "Enter a colour such as #1d4ed8")); }
        if !hex(&self.accent) { return Some(("accent", "Enter a colour such as #0f766e")); }
        if self.radius > 16 { return Some(("radius", "Use 0 to 16 pixels")); }
        if !["compact", "standard", "comfortable"].contains(&self.density.as_str()) { return Some(("density", "Choose a density")); }
        if !["plex", "inter", "noto", "system"].contains(&self.font.as_str()) { return Some(("font", "Choose a font")); }
        if !["light", "dark", "brand"].contains(&self.sidebar.as_str()) { return Some(("sidebar", "Choose a sidebar style")); }
        if !(13..=16).contains(&self.font_size) { return Some(("fontSize", "Use 13 to 16 pixels")); }
        if !["compact", "comfortable"].contains(&self.nav.as_str()) { return Some(("nav", "Choose how tight the menu is")); }
        if !["light", "dark", "system"].contains(&self.mode.as_str()) { return Some(("mode", "Choose light, dark or system")); }
        None
    }
}
fn preset(primary: &str, accent: &str, radius: u8, density: &str, font: &str, sidebar: &str) -> Value { json!({"primary": primary, "accent": accent, "radius": radius, "density": density, "font": font, "sidebar": sidebar, "fontSize": 14, "nav": "comfortable", "mode": "light"}) }
fn presets() -> Value { json!([{"name": "Ink and paper", "tokens": preset("#1f4a8c", "#0f766e", 4, "comfortable", "plex", "brand")}, {"name": "Pine", "tokens": preset("#166a4f", "#b45309", 4, "comfortable", "plex", "brand")}, {"name": "Plum", "tokens": preset("#7c3a72", "#1f5fa8", 6, "comfortable", "noto", "light")}, {"name": "Ledger", "tokens": preset("#334155", "#1f5fa8", 2, "compact", "plex", "dark")}, {"name": "Clay", "tokens": preset("#a8442a", "#166a4f", 8, "standard", "inter", "brand")}]) }
pub async fn published(tx: &mut Tx) -> Result<Value> { Ok(sqlx::query_scalar("select tokens from themes where status = 'published'").fetch_optional(&mut **tx).await?.unwrap_or_else(|| presets()[0]["tokens"].clone())) }
async fn themes(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("theme.manage")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"presets": presets(), "items": rows!(&mut tx, "select id, name, tokens, status, published_at, updated_at from themes order by updated_at desc")?, "branding": setting(&mut tx, a.org, "branding").await?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeBody { name: String, tokens: Tokens }
fn theme_ok(b: &ThemeBody) -> Result<()> { if b.name.trim().is_empty() || b.name.chars().count() > 60 { return field("name", "Enter a name of at most 60 characters"); } match b.tokens.problem() { Some((f, m)) => field(f, m), None => Ok(()) } }
async fn create_theme(State(app): State<App>, a: Auth, Json(b): Json<ThemeBody>) -> Result<(StatusCode, Json<Value>)> {
    a.require("theme.manage")?; theme_ok(&b)?;
    let mut tx = app.tx(a.org).await?;
    let id: Uuid = sqlx::query_scalar("insert into themes (org_id, name, tokens, created_by) values ($1,$2,$3,$4) returning id").bind(a.org).bind(b.name.trim()).bind(serde_json::to_value(&b.tokens)?).bind(a.user).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "theme.create", "themes", Some(id), json!({"name": b.name})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
async fn update_theme(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<ThemeBody>) -> Result<StatusCode> {
    a.require("theme.manage")?; theme_ok(&b)?;
    let mut tx = app.tx(a.org).await?;
    let n = sqlx::query("update themes set name = $2, tokens = $3, updated_at = now() where id = $1 and status = 'draft'").bind(id).bind(b.name.trim()).bind(serde_json::to_value(&b.tokens)?).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return conflict("Only a draft can be changed. Copy the theme to change it"); }
    audit(&mut tx, &a, "theme.update", "themes", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn drop_theme(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("theme.manage")?;
    let mut tx = app.tx(a.org).await?;
    let n = sqlx::query("delete from themes where id = $1 and status = 'draft'").bind(id).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return conflict("Only a draft can be deleted"); }
    audit(&mut tx, &a, "theme.delete", "themes", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn publish_theme(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("theme.manage")?;
    let mut tx = app.tx(a.org).await?;
    row!(&mut tx, "select 1 as ok from themes where id = $1", id)?;
    sqlx::query("update themes set status = 'draft' where status = 'previous' and id <> $1").bind(id).execute(&mut *tx).await?;
    sqlx::query("update themes set status = 'previous' where status = 'published' and id <> $1").bind(id).execute(&mut *tx).await?;
    sqlx::query("update themes set status = 'published', published_at = now(), updated_at = now() where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "theme.publish", "themes", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn rollback_theme(State(app): State<App>, a: Auth) -> Result<StatusCode> {
    a.require("theme.manage")?;
    let mut tx = app.tx(a.org).await?;
    let now: Option<Uuid> = sqlx::query_scalar("select id from themes where status = 'published' for update").fetch_optional(&mut *tx).await?;
    let before: Option<Uuid> = sqlx::query_scalar("select id from themes where status = 'previous' for update").fetch_optional(&mut *tx).await?;
    if now.is_none() { return conflict("No theme is published"); }
    sqlx::query("update themes set status = 'draft' where id = $1").bind(now).execute(&mut *tx).await?;
    if before.is_some() { sqlx::query("update themes set status = 'published', published_at = now() where id = $1").bind(before).execute(&mut *tx).await?; }
    audit(&mut tx, &a, "theme.rollback", "themes", before, json!({"from": now})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
fn brand_kind(k: &str) -> Result<u32> { match k { "logo" => Ok(512), "favicon" => Ok(128), _ => Err(Error::NotFound) } }
/// Always drawn again as a PNG: nothing of the uploaded file itself reaches visitors.
async fn save_brand(State(app): State<App>, a: Auth, Path(kind): Path<String>, m: Multipart) -> Result<Json<Value>> {
    a.require("theme.manage")?;
    let size = brand_kind(&kind)?;
    let u = documents::read_multipart(m).await?;
    let out = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> { let (mut i, o, _) = images::decode(&u.bytes)?; i.apply_orientation(o); let mut v = std::io::Cursor::new(Vec::new()); i.thumbnail(size, size).write_to(&mut v, image::ImageFormat::Png)?; Ok(v.into_inner()) }).await.map_err(anyhow::Error::from)?;
    let Ok(png) = out else { return field("file", "Upload a PNG, JPEG or WebP picture") };
    let key = format!("branding/{}", Uuid::new_v4());
    let (provider, st) = storage::active(&app, a.org).await?;
    st.upload(&key, png).await?;
    let mut tx = app.tx(a.org).await?;
    let mut v = setting(&mut tx, a.org, "branding").await?.unwrap_or_else(|| json!({}));
    v[&kind] = json!({"key": key, "provider": provider, "version": chrono::Utc::now().timestamp()});
    mail::put_setting(&mut tx, &a, "branding", &v).await?;
    audit(&mut tx, &a, "theme.branding", "settings", None, json!({"kind": kind})).await?;
    tx.commit().await?;
    Ok(Json(json!({"version": v[&kind]["version"]})))
}
async fn drop_brand(State(app): State<App>, a: Auth, Path(kind): Path<String>) -> Result<StatusCode> {
    a.require("theme.manage")?; brand_kind(&kind)?;
    let mut tx = app.tx(a.org).await?;
    let mut v = setting(&mut tx, a.org, "branding").await?.unwrap_or_else(|| json!({}));
    if let Some(o) = v.as_object_mut() { o.remove(&kind); }
    mail::put_setting(&mut tx, &a, "branding", &v).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Public: the logo is part of the website.
async fn brand_image(State(app): State<App>, Path(kind): Path<String>) -> Result<Response> {
    brand_kind(&kind)?;
    let org = crate::portal::public_org(&app).await?;
    let mut tx = app.tx(org).await?;
    let v = setting(&mut tx, org, "branding").await?.ok_or(Error::NotFound)?;
    drop(tx);
    let (key, p) = (v[&kind]["key"].as_str().ok_or(Error::NotFound)?, v[&kind]["provider"].as_str().and_then(|p| p.parse().ok()).ok_or(Error::NotFound)?);
    let bytes = storage::provider(&app, org, p).await?.download(key).await?;
    Ok(([("content-type", "image/png"), ("cache-control", "public, max-age=86400")], bytes).into_response())
}

// ---- audit log ----
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuditQ { #[serde(default)] q: String, resource: Option<String>, resource_id: Option<Uuid>, actor_id: Option<Uuid>, result: Option<String>, from: Option<NaiveDate>, to: Option<NaiveDate>, before: Option<i64> }
async fn audit_log(State(app): State<App>, a: Auth, Query(q): Query<AuditQ>) -> Result<Json<Value>> {
    a.require("audit.view")?;
    let mut tx = app.tx(a.org).await?;
    let items = rows!(&mut tx, "select seq, actor_id, actor_name, action, resource, resource_id, result, request_id, ip, details, at from audit_logs where ($1 = '' or action ilike '%' || $1 || '%' or actor_name ilike '%' || $1 || '%' or request_id = $1) and ($2::text is null or resource = $2) and ($3::uuid is null or resource_id = $3) and ($4::uuid is null or actor_id = $4) and ($5::text is null or result = $5) and ($6::date is null or at >= $6) and ($7::date is null or at < $7 + 1) and ($8::bigint is null or seq < $8) order by seq desc limit 50", q.q.trim(), &q.resource, q.resource_id, q.actor_id, &q.result, q.from, q.to, q.before)?;
    let next = if items.len() == 50 { items.last().map(|i| i["seq"].clone()) } else { None };
    Ok(Json(json!({"items": items, "next": next})))
}

// ---- privacy ----
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hold { reason: Option<String> }
/// A hold stops erasure and archiving, for example during a dispute.
async fn legal_hold(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Hold>) -> Result<StatusCode> {
    a.require("privacy.manage")?;
    let reason = b.reason.map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
    if reason.is_none() { a.require_step_up()?; }
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "candidate.view", "candidates", id).await?;
    sqlx::query("update candidates set legal_hold = $2, updated_at = now() where id = $1").bind(id).bind(&reason).execute(&mut *tx).await?;
    audit(&mut tx, &a, if reason.is_some() { "privacy.hold" } else { "privacy.hold_released" }, "candidates", Some(id), json!({"reason": reason})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn request(tx: &mut Tx, a: &Auth, id: Uuid, kind: &str) -> Result<Uuid> {
    a.require("privacy.manage")?; a.require_step_up()?;
    let (c, k, status): (Uuid, String, String) = sqlx::query_as("select candidate_id, kind, status from privacy_requests where id = $1 for update").bind(id).fetch_one(&mut **tx).await?;
    if k != kind { return bad("This request is of another kind"); }
    if status != "in_progress" { return conflict("Start the request first"); }
    Ok(c)
}
/// Everything stored about one person, in a form that can be handed over.
async fn export_person(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Response> {
    let mut tx = app.tx(a.org).await?;
    let c = request(&mut tx, &a, id, "access").await?;
    let mut p = row!(&mut tx, "select to_jsonb(c) - 'org_id' - 'notes' - 'citizenship_no' - 'legal_hold' as candidate from candidates c where c.id = $1", c)?;
    for (k, sql) in [("passports", "select number, holder_name, '•••••' || number_last as passport_number, issuing_country, issued_on, expires_on, custody_state from passports where candidate_id = $1"), ("custody", "select e.kind, e.to_state, e.occurred_at, e.recipient, e.recipient_org from custody_events e join passports p on p.id = e.passport_id where p.candidate_id = $1 order by e.occurred_at"), ("applications", "select a.number, v.title, a.stage, a.created_at from applications a join vacancies v on v.id = a.vacancy_id where a.candidate_id = $1"), ("documents", "select d.title, d.status, d.expires_on, d.created_at from documents d where d.owner_type = 'candidates' and d.owner_id = $1"), ("consents", "select purpose, notice_version, given_at, withdrawn_at from consents where candidate_id = $1"), ("payments", "select number, kind, date, trim_scale(amount)::text as amount, currency from settlements where party_type = 'candidates' and party_id = $1"), ("education", "select level, institution, field_of_study, completed_year, result from candidate_education where candidate_id = $1"), ("work_history", "select position, employer, country, started_on, ended_on, duties from candidate_experience where candidate_id = $1"), ("complaints", "select number, category, description, resolution, status from complaints where candidate_id = $1"), ("appointments", "select title, starts_at, location from appointments where candidate_id = $1")] { p[k] = rows!(&mut tx, sql, c)?.into(); }
    audit(&mut tx, &a, "privacy.export", "candidates", Some(c), json!({"request": id})).await?;
    tx.commit().await?;
    Ok(documents::serve(serde_json::to_vec_pretty(&p)?, "application/json", "personal-data.json", true))
}
/// Removes what identifies the person. Ledger, custody and audit entries stay, without the personal details.
async fn erase(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let c = request(&mut tx, &a, id, "erasure").await?;
    let (hold, active, held, owed, user): (bool, bool, bool, bool, Option<Uuid>) = sqlx::query_as("select legal_hold is not null, exists(select 1 from applications where candidate_id = c.id and stage_kind in ('start','normal','selected')), exists(select 1 from passports where candidate_id = c.id and custody_state in ('in_office','checked_out','dispatched')), exists(select 1 from invoices where party_type = 'candidates' and party_id = c.id and status = 'posted' and settled < total), user_id from candidates c where id = $1 for update").bind(c).fetch_one(&mut *tx).await?;
    for (stop, m) in [(hold, "This person is under a legal hold"), (active, "This person has an active application"), (held, "A passport of this person is still in custody"), (owed, "This person has an unpaid invoice")] { if stop { return conflict(m); } }
    let files: Vec<(Uuid, Uuid, String, Option<String>)> = sqlx::query_as("select v.id, v.provider_id, v.storage_key, v.original_key from document_versions v join documents d on d.id = v.document_id where v.erased_at is null and ((d.owner_type = 'candidates' and d.owner_id = $1) or (d.owner_type = 'passports' and d.owner_id in (select id from passports where candidate_id = $1)) or (d.owner_type = 'applications' and d.owner_id in (select id from applications where candidate_id = $1)))").bind(c).fetch_all(&mut *tx).await?;
    sqlx::query("update candidates set full_name = 'Erased person', name_ne = null, date_of_birth = make_date(extract(year from date_of_birth)::int, 1, 1), phone = null, email = null, address = null, district = null, province = null, emergency_name = null, emergency_phone = null, citizenship_no = null, education = null, skills = null, languages = null, notes = null, user_id = null, status = 'inactive', archived_at = coalesce(archived_at, now()), erased_at = now(), updated_at = now() where id = $1").bind(c).execute(&mut *tx).await?;
    let passports: Vec<Uuid> = sqlx::query_scalar("select id from passports where candidate_id = $1").bind(c).fetch_all(&mut *tx).await?;
    for p in passports { sqlx::query("update passports set holder_name = 'Erased person', number_enc = $2, number_hash = $3, number_last = '', place_of_issue = null, notes = null, archived_at = coalesce(archived_at, now()), updated_at = now() where id = $1").bind(p).bind(crypto::seal(&app.cfg, &format!("passport:{p}"), &crypto::token())?).bind(crypto::random::<32>().to_vec()).execute(&mut *tx).await?; }
    for q in ["delete from document_comments where document_id in (select id from documents where (owner_type = 'candidates' and owner_id = $1) or (owner_type = 'passports' and owner_id in (select id from passports where candidate_id = $1)) or (owner_type = 'applications' and owner_id in (select id from applications where candidate_id = $1)))", "delete from candidate_education where candidate_id = $1", "delete from candidate_experience where candidate_id = $1"] { sqlx::query(q).bind(c).execute(&mut *tx).await?; }
    sqlx::query("update applications set cover_note = null where candidate_id = $1").bind(c).execute(&mut *tx).await?;
    sqlx::query("update tickets set contact_name = null, contact = null, body = 'Erased' where candidate_id = $1").bind(c).execute(&mut *tx).await?;
    sqlx::query("update documents set title = 'Erased document', tags = '{}', archived_at = coalesce(archived_at, now()), updated_at = now() where (owner_type = 'candidates' and owner_id = $1) or (owner_type = 'passports' and owner_id in (select id from passports where candidate_id = $1)) or (owner_type = 'applications' and owner_id in (select id from applications where candidate_id = $1))").bind(c).execute(&mut *tx).await?;
    // Files go first: if the disk refuses, nothing is recorded as erased and the request can be repeated.
    for (v, p, key, original) in &files {
        let st = storage::provider(&app, a.org, *p).await?;
        for k in std::iter::once(key).chain(original) { if st.size(k).await?.is_some() { st.delete(k).await?; } }
        sqlx::query("update document_versions set erased_at = now(), scan_status = 'erased' where id = $1").bind(v).execute(&mut *tx).await?;
    }
    sqlx::query("update privacy_requests set status = 'completed', outcome = coalesce(outcome, 'Personal data erased'), updated_at = now() where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "privacy.erase", "candidates", Some(c), json!({"request": id, "files": files.len()})).await?;
    tx.commit().await?;
    if let Some(u) = user {
        let mut s = app.sys.begin().await?;
        for q in ["delete from credentials where user_id = $1", "delete from sessions where user_id = $1", "delete from identities where user_id = $1", "delete from notifications where user_id = $1", "update users set email = 'erased-' || id || '@invalid', name = 'Erased person', status = 'suspended', prefs = '{}' where id = $1"] { sqlx::query(q).bind(u).execute(&mut *s).await?; }
        s.commit().await?;
    }
    Ok(Json(json!({"files": files.len()})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_pass_their_own_checks() { for g in GROUPS { let v = with_defaults(g, None); assert!(check(g, v.as_object().unwrap()).is_ok(), "{}", g.key); } }
    #[test]
    fn wrong_values_are_named() {
        let g = &GROUPS[0];
        let e = check(g, json!({"idleMinutes": 1, "sessionHours": 12, "other": true}).as_object().unwrap()).unwrap_err();
        assert!(e.contains_key("idleMinutes") && e.contains_key("other") && !e.contains_key("sessionHours"));
    }
    #[test]
    fn presets_are_valid() { for p in presets().as_array().unwrap() { let t: Tokens = serde_json::from_value(p["tokens"].clone()).unwrap(); assert_eq!(t.problem(), None); } }
}
