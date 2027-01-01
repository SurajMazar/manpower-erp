//! Staff accounts, roles and temporary permissions.
use crate::{auth, ctx::*, error::{Error, Result, bad, conflict, field}, mail, row, rows};
use axum::{Json, Router, extract::{Path, Query, State}, http::StatusCode, routing::{delete, get, patch, post}};
use chrono::{DateTime, Utc};
use erp_domain::permissions::{Scope, catalogue};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/users", get(list).post(invite)).route("/users/{id}", get(one).patch(update)).route("/users/{id}/status", post(status)).route("/users/{id}/invite", post(reinvite)).route("/users/{id}/revoke-sessions", post(revoke_sessions)).route("/users/{id}/reset-mfa", post(reset_mfa))
        .route("/users/{id}/roles", post(assign)).route("/users/{id}/roles/{assignment}", delete(unassign)).route("/users/{id}/grants", post(grant)).route("/users/{id}/grants/{grant}", delete(ungrant))
        .route("/roles", get(roles).post(create_role)).route("/roles/{id}", patch(update_role).delete(archive_role)).route("/permissions", get(permissions))
        .route("/account/preferences", axum::routing::put(preferences))
}

/// Permissions that control access itself. Only someone who holds them may pass them on.
fn administrative(p: &str) -> bool { ["user.", "role.", "integration.", "storage.manage", "settings.manage", "audit.", "privacy."].iter().any(|x| p.starts_with(x)) }
fn may_give<'a>(a: &Auth, permissions: impl IntoIterator<Item = &'a String>) -> Result<()> {
    match permissions.into_iter().find(|p| administrative(p) && !a.can(p)) { Some(p) => Err(Error::Denied(p.clone())), None => Ok(()) }
}
async fn target(tx: &mut Tx, a: &Auth, id: Uuid) -> Result<(String, String, String, bool)> {
    let t: (String, String, String, bool) = sqlx::query_as("select email, name, status, is_super from users where id = $1 and kind = 'staff'").bind(id).fetch_one(&mut **tx).await?;
    if t.3 && !a.is_super { return Err(Error::Denied("super-administrator".into())); }
    Ok(t)
}
fn not_self(a: &Auth, id: Uuid) -> Result<()> { if a.user == id { bad("You cannot change your own access. Ask another administrator") } else { Ok(()) } }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQ { #[serde(default)] q: String, #[serde(default)] page: i64, role_id: Option<Uuid>, status: Option<String> }
async fn list(State(app): State<App>, a: Auth, Query(q): Query<ListQ>) -> Result<Json<Value>> {
    a.require("user.view")?;
    let mut tx = app.tx(a.org).await?;
    let page = q.page.clamp(1, 10_000);
    let mut items = rows!(&mut tx, "select u.id, u.email, u.name, u.status, u.is_super, u.mfa_required, u.last_login_at, u.created_at, b.name as branch_name, (select coalesce(array_agg(distinct r.name), '{}') from user_roles ur join roles r on r.id = ur.role_id where ur.user_id = u.id) as roles from users u left join branches b on b.id = u.branch_id where u.kind = 'staff' and ($1 = '' or u.name ilike '%' || $1 || '%' or u.email ilike '%' || $1 || '%') and ($3::uuid is null or exists (select 1 from user_roles x where x.user_id = u.id and x.role_id = $3)) and ($4::text is null or u.status::text = $4) order by u.name limit 50 offset $2", q.q.trim(), (page - 1) * 50, q.role_id, &q.status)?;
    let ids: Vec<Uuid> = items.iter().filter_map(|u| u["id"].as_str()?.parse().ok()).collect();
    let with: Vec<Uuid> = sqlx::query_scalar("select user_id from mfa_totp where confirmed_at is not null and user_id = any($1)").bind(&ids).fetch_all(&app.sys).await?;
    for u in &mut items { let on = u["id"].as_str().and_then(|x| x.parse().ok()).is_some_and(|x: Uuid| with.contains(&x)); u["mfa"] = on.into(); }
    let total: i64 = sqlx::query_scalar("select count(*) from users u where u.kind = 'staff' and ($1 = '' or u.name ilike '%' || $1 || '%' or u.email ilike '%' || $1 || '%') and ($2::uuid is null or exists (select 1 from user_roles x where x.user_id = u.id and x.role_id = $2)) and ($3::text is null or u.status::text = $3)").bind(q.q.trim()).bind(q.role_id).bind(&q.status).fetch_one(&mut *tx).await?;
    Ok(Json(json!({"items": items, "total": total, "page": page, "pageSize": 50})))
}
async fn one(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("user.view")?;
    let mut tx = app.tx(a.org).await?;
    let mut u = row!(&mut tx, "select id, email, name, status, is_super, mfa_required, locale, branch_id, department_id, last_login_at, created_at from users where id = $1 and kind = 'staff'", id)?;
    u["roles"] = rows!(&mut tx, "select ur.id, ur.role_id, r.name as role_name, ur.branch_id, b.name as branch_name, ur.starts_at, ur.expires_at from user_roles ur join roles r on r.id = ur.role_id left join branches b on b.id = ur.branch_id where ur.user_id = $1 order by r.name", id)?.into();
    u["grants"] = rows!(&mut tx, "select id, permission, scope, branch_id, expires_at, reason from user_permissions where user_id = $1 order by expires_at desc", id)?.into();
    let (mfa, sessions): (bool, i64) = sqlx::query_as("select exists(select 1 from mfa_totp where user_id = $1 and confirmed_at is not null), (select count(*) from sessions where user_id = $1 and revoked_at is null and expires_at > now())").bind(id).fetch_one(&app.sys).await?;
    u["mfa"] = mfa.into(); u["sessions"] = sessions.into();
    Ok(Json(u))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Invite { email: String, name: String, #[serde(default)] branch_id: Option<Uuid>, #[serde(default)] department_id: Option<Uuid>, #[serde(default)] staff_id: Option<Uuid>, role_ids: Vec<Uuid>, #[serde(default)] mfa_required: bool }
async fn role_permissions(tx: &mut Tx, role: Uuid) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar("with recursive t(id) as (select id from roles where id = $1 and archived_at is null union select r.parent_id from t join roles r on r.id = t.id where r.parent_id is not null) select distinct permission from role_permissions where role_id in (select id from t)").bind(role).fetch_all(&mut **tx).await?)
}
async fn invite(State(app): State<App>, a: Auth, Json(b): Json<Invite>) -> Result<(StatusCode, Json<Value>)> {
    a.require("user.invite")?;
    if !b.role_ids.is_empty() { a.require("role.assign")?; }
    let f = erp_domain::fields::validate(&app.resource("staff")?.fields, json!({"email": b.email, "full_name": b.name}).as_object().ok_or(Error::NotFound)?, false).map_err(Error::Fields)?;
    let (email, name) = (f["email"].as_str().unwrap_or_default().to_string(), f["full_name"].as_str().unwrap_or_default().to_string());
    if email.is_empty() { return field("email", "Email is required"); }
    let mut tx = app.tx(a.org).await?;
    let id = Uuid::new_v4();
    sqlx::query("insert into users (id, org_id, kind, email, name, branch_id, department_id, staff_id, mfa_required, created_by) values ($1,$2,'staff',$3,$4,$5,$6,$7,$8,$9)").bind(id).bind(a.org).bind(&email).bind(&name).bind(b.branch_id).bind(b.department_id).bind(b.staff_id).bind(b.mfa_required).bind(a.user).execute(&mut *tx).await?;
    for r in &b.role_ids {
        may_give(&a, &role_permissions(&mut tx, *r).await?)?;
        sqlx::query("insert into user_roles (org_id, user_id, role_id, branch_id, granted_by) values ($1,$2,$3,$4,$5)").bind(a.org).bind(id).bind(r).bind(None::<Uuid>).bind(a.user).execute(&mut *tx).await?;
    }
    audit(&mut tx, &a, "user.invite", "users", Some(id), json!({"roles": b.role_ids})).await?;
    tx.commit().await?;
    let link = send_invite(&app, &a, id, &email, &name).await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id, "activationLink": link}))))
}
/// The link is shown to the administrator only when the organization has no email server to deliver it.
async fn send_invite(app: &App, a: &Auth, id: Uuid, email: &str, name: &str) -> Result<Option<String>> {
    let link = format!("{}/activate#{}", app.cfg.public_url, auth::issue_token(app, id, "invite", 72).await?);
    if mail::configured(app, a.org).await? { mail::queue_secret(app, a.org, email, "staff_invitation", json!({"name": name, "link": link})).await?; Ok(None) } else { Ok(Some(link)) }
}
async fn reinvite(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("user.invite")?;
    let mut tx = app.tx(a.org).await?;
    let (email, name, status, _) = target(&mut tx, &a, id).await?;
    if status != "invited" { return conflict("This account is already active"); }
    audit(&mut tx, &a, "user.reinvite", "users", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({"activationLink": send_invite(&app, &a, id, &email, &name).await?})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Update { name: String, branch_id: Option<Uuid>, department_id: Option<Uuid>, mfa_required: bool }
async fn update(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Update>) -> Result<StatusCode> {
    a.require("user.update")?;
    let mut tx = app.tx(a.org).await?;
    target(&mut tx, &a, id).await?;
    if b.name.trim().is_empty() || b.name.chars().count() > 200 { return field("name", "Enter a name of at most 200 characters"); }
    // The home branch decides what branch-wide roles reach.
    let before: (Option<Uuid>, bool) = sqlx::query_as("select branch_id, mfa_required from users where id = $1").bind(id).fetch_one(&mut *tx).await?;
    if before != (b.branch_id, b.mfa_required) { not_self(&a, id)?; a.require_step_up()?; }
    sqlx::query("update users set name = $2, branch_id = $3, department_id = $4, mfa_required = $5, updated_at = now() where id = $1").bind(id).bind(b.name.trim()).bind(b.branch_id).bind(b.department_id).bind(b.mfa_required).execute(&mut *tx).await?;
    audit(&mut tx, &a, "user.update", "users", Some(id), json!({"branch": {"from": before.0, "to": b.branch_id}, "mfaRequired": b.mfa_required})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Status { status: String, reason: String }
async fn status(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Status>) -> Result<StatusCode> {
    a.require("user.update")?;
    not_self(&a, id)?;
    let mut tx = app.tx(a.org).await?;
    let (_, _, now, _) = target(&mut tx, &a, id).await?;
    if !matches!((now.as_str(), b.status.as_str()), ("active" | "invited", "suspended") | ("suspended", "active")) { return conflict(format!("An account that is {now} cannot become {}", b.status)); }
    if b.reason.trim().is_empty() { return field("reason", "Give a reason"); }
    sqlx::query("update users set status = $2, updated_at = now() where id = $1").bind(id).bind(&b.status).execute(&mut *tx).await?;
    audit(&mut tx, &a, &format!("user.{}", if b.status == "suspended" { "suspend" } else { "restore" }), "users", Some(id), json!({"reason": b.reason.trim()})).await?;
    tx.commit().await?;
    if b.status == "suspended" { sqlx::query("update sessions set revoked_at = now() where user_id = $1 and revoked_at is null").bind(id).execute(&app.sys).await?; }
    Ok(StatusCode::NO_CONTENT)
}
async fn revoke_sessions(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("user.revoke_sessions")?;
    let mut tx = app.tx(a.org).await?;
    target(&mut tx, &a, id).await?;
    audit(&mut tx, &a, "user.revoke_sessions", "users", Some(id), json!({})).await?;
    tx.commit().await?;
    sqlx::query("update sessions set revoked_at = now() where user_id = $1 and revoked_at is null").bind(id).execute(&app.sys).await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Removes the second factor and signs the person out. They must set it up again at the next sign-in.
async fn reset_mfa(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("user.reset_mfa")?; a.require_step_up()?; not_self(&a, id)?;
    let mut tx = app.tx(a.org).await?;
    let (email, name, _, _) = target(&mut tx, &a, id).await?;
    sqlx::query("update users set mfa_required = true where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "user.reset_mfa", "users", Some(id), json!({})).await?;
    tx.commit().await?;
    sqlx::query("delete from mfa_totp where user_id = $1").bind(id).execute(&app.sys).await?;
    sqlx::query("delete from recovery_codes where user_id = $1").bind(id).execute(&app.sys).await?;
    sqlx::query("update sessions set revoked_at = now() where user_id = $1 and revoked_at is null").bind(id).execute(&app.sys).await?;
    mail::queue_secret(&app, a.org, &email, "mfa_reset", json!({"name": name})).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Assign { role_id: Uuid, #[serde(default)] branch_id: Option<Uuid>, #[serde(default)] department_id: Option<Uuid>, #[serde(default)] starts_at: Option<DateTime<Utc>>, #[serde(default)] expires_at: Option<DateTime<Utc>> }
async fn assign(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Assign>) -> Result<(StatusCode, Json<Value>)> {
    a.require("role.assign")?; a.require_step_up()?; not_self(&a, id)?;
    if b.expires_at.is_some_and(|e| e <= b.starts_at.unwrap_or_else(Utc::now)) { return field("expiresAt", "The end must be after the start"); }
    let mut tx = app.tx(a.org).await?;
    target(&mut tx, &a, id).await?;
    may_give(&a, &role_permissions(&mut tx, b.role_id).await?)?;
    let n: Uuid = sqlx::query_scalar("insert into user_roles (org_id, user_id, role_id, branch_id, department_id, starts_at, expires_at, granted_by) values ($1,$2,$3,$4,$5,coalesce($6, now()),$7,$8) returning id").bind(a.org).bind(id).bind(b.role_id).bind(b.branch_id).bind(b.department_id).bind(b.starts_at).bind(b.expires_at).bind(a.user).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "role.assign", "users", Some(id), json!({"role": b.role_id, "branch": b.branch_id, "expires": b.expires_at})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": n}))))
}
async fn unassign(State(app): State<App>, a: Auth, Path((id, assignment)): Path<(Uuid, Uuid)>) -> Result<StatusCode> {
    a.require("role.assign")?; a.require_step_up()?; not_self(&a, id)?;
    let mut tx = app.tx(a.org).await?;
    target(&mut tx, &a, id).await?;
    let role: Uuid = sqlx::query_scalar("delete from user_roles where id = $1 and user_id = $2 returning role_id").bind(assignment).bind(id).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "role.unassign", "users", Some(id), json!({"role": role})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Temporary { permission: String, scope: Scope, #[serde(default)] branch_id: Option<Uuid>, expires_at: DateTime<Utc>, reason: String }
async fn grant(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Temporary>) -> Result<(StatusCode, Json<Value>)> {
    a.require("role.assign")?; a.require_step_up()?; not_self(&a, id)?;
    if !catalogue().contains_key(&b.permission) { return field("permission", "This permission does not exist"); }
    if b.expires_at <= Utc::now() || b.expires_at > Utc::now() + chrono::Duration::days(90) { return field("expiresAt", "Temporary access ends within 90 days"); }
    if b.reason.trim().is_empty() { return field("reason", "Give a reason"); }
    may_give(&a, [&b.permission])?;
    let mut tx = app.tx(a.org).await?;
    target(&mut tx, &a, id).await?;
    let g: Uuid = sqlx::query_scalar("insert into user_permissions (org_id, user_id, permission, scope, branch_id, expires_at, reason, granted_by) values ($1,$2,$3,$4,$5,$6,$7,$8) returning id").bind(a.org).bind(id).bind(&b.permission).bind(serde_json::to_value(b.scope)?.as_str()).bind(b.branch_id).bind(b.expires_at).bind(b.reason.trim()).bind(a.user).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "permission.grant", "users", Some(id), json!({"permission": b.permission, "scope": b.scope, "expires": b.expires_at, "reason": b.reason.trim()})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": g}))))
}
async fn ungrant(State(app): State<App>, a: Auth, Path((id, g)): Path<(Uuid, Uuid)>) -> Result<StatusCode> {
    a.require("role.assign")?; not_self(&a, id)?;
    let mut tx = app.tx(a.org).await?;
    let p: String = sqlx::query_scalar("delete from user_permissions where id = $1 and user_id = $2 returning permission").bind(g).bind(id).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "permission.revoke", "users", Some(id), json!({"permission": p})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn permissions(a: Auth) -> Result<Json<Value>> { a.require("role.view")?; Ok(Json(json!(catalogue()))) }
async fn roles(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    if !a.can("role.view") { a.require("user.view")?; }
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select r.id, r.name, r.description, r.parent_id, r.is_builtin, (select coalesce(jsonb_object_agg(permission, scope), '{}') from role_permissions where role_id = r.id) as permissions, (select count(*) from user_roles where role_id = r.id) as users from roles r where r.archived_at is null order by r.name")?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RoleBody { name: String, #[serde(default)] description: Option<String>, #[serde(default)] parent_id: Option<Uuid>, permissions: BTreeMap<String, Scope> }
async fn save_role(tx: &mut Tx, a: &Auth, id: Option<Uuid>, b: &RoleBody) -> Result<Uuid> {
    let all = catalogue();
    if let Some(p) = b.permissions.keys().find(|p| !all.contains_key(*p)) { return bad(format!("The permission {p} does not exist")); }
    if b.name.trim().is_empty() || b.name.chars().count() > 80 { return field("name", "Enter a name of at most 80 characters"); }
    may_give(a, b.permissions.keys())?;
    if let Some(p) = b.parent_id {
        may_give(a, &role_permissions(tx, p).await?)?;
        if let Some(id) = id {
            let chain: Vec<Uuid> = sqlx::query_scalar("with recursive t(id) as (select $1::uuid union select r.parent_id from t join roles r on r.id = t.id where r.parent_id is not null) select id from t").bind(p).fetch_all(&mut **tx).await?;
            if chain.contains(&id) { return field("parentId", "A role cannot inherit from itself"); }
        }
    }
    let id = match id {
        Some(id) => {
            let mine: HashSet<Uuid> = sqlx::query_scalar("select role_id from user_roles where user_id = $1").bind(a.user).fetch_all(&mut **tx).await?.into_iter().collect();
            if mine.contains(&id) && !a.is_super { return bad("You cannot change a role that you hold"); }
            let n = sqlx::query("update roles set name = $2, description = $3, parent_id = $4, updated_at = now() where id = $1 and archived_at is null").bind(id).bind(b.name.trim()).bind(&b.description).bind(b.parent_id).execute(&mut **tx).await?.rows_affected();
            if n == 0 { return Err(Error::NotFound); }
            sqlx::query("delete from role_permissions where role_id = $1").bind(id).execute(&mut **tx).await?;
            id
        }
        None => sqlx::query_scalar("insert into roles (org_id, name, description, parent_id, created_by) values ($1,$2,$3,$4,$5) returning id").bind(a.org).bind(b.name.trim()).bind(&b.description).bind(b.parent_id).bind(a.user).fetch_one(&mut **tx).await?,
    };
    for (p, s) in &b.permissions { sqlx::query("insert into role_permissions (role_id, org_id, permission, scope) values ($1,$2,$3,$4)").bind(id).bind(a.org).bind(p).bind(serde_json::to_value(s)?.as_str()).execute(&mut **tx).await?; }
    Ok(id)
}
async fn create_role(State(app): State<App>, a: Auth, Json(b): Json<RoleBody>) -> Result<(StatusCode, Json<Value>)> {
    a.require("role.manage")?; a.require_step_up()?;
    let mut tx = app.tx(a.org).await?;
    let id = save_role(&mut tx, &a, None, &b).await?;
    audit(&mut tx, &a, "role.create", "roles", Some(id), json!({"name": b.name, "permissions": b.permissions})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
async fn update_role(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<RoleBody>) -> Result<StatusCode> {
    a.require("role.manage")?; a.require_step_up()?;
    let mut tx = app.tx(a.org).await?;
    let before = row!(&mut tx, "select (select coalesce(jsonb_object_agg(permission, scope), '{}') from role_permissions where role_id = r.id) as permissions from roles r where id = $1", id)?;
    save_role(&mut tx, &a, Some(id), &b).await?;
    audit(&mut tx, &a, "role.update", "roles", Some(id), json!({"from": before["permissions"], "to": b.permissions})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn archive_role(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("role.manage")?; a.require_step_up()?;
    let mut tx = app.tx(a.org).await?;
    let used: i64 = sqlx::query_scalar("select count(*) from user_roles where role_id = $1").bind(id).fetch_one(&mut *tx).await?;
    if used > 0 { return conflict(format!("{used} people still have this role")); }
    sqlx::query("update roles set archived_at = now(), name = name || ' (archived ' || to_char(now(), 'YYYY-MM-DD HH24:MI:SS') || ')' where id = $1 and archived_at is null").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "role.archive", "roles", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Prefs { locale: String, prefs: Value }
async fn preferences(State(app): State<App>, Anyone(a): Anyone, Json(b): Json<Prefs>) -> Result<StatusCode> {
    if !b.prefs.is_object() || b.prefs.to_string().len() > 8_000 { return bad("These preferences are not valid"); }
    if !["en", "ne"].contains(&b.locale.as_str()) { return field("locale", "Choose English or Nepali"); }
    let mut tx = app.tx(a.org).await?;
    sqlx::query("update users set prefs = $2, locale = $3, updated_at = now() where id = $1").bind(a.user).bind(b.prefs).bind(b.locale).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
