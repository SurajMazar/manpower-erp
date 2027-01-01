//! Request context: who is calling, what they may reach, and the transaction that enforces it.
use crate::{config::Config, crypto, error::{Error, Result}};
use axum::{extract::FromRequestParts, http::{HeaderMap, Method, request::Parts}};
use erp_domain::permissions::Scope;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool, Postgres, Transaction};
use std::{collections::HashMap, sync::{Arc, Mutex}};
use uuid::Uuid;

pub type Tx = Transaction<'static, Postgres>;

pub struct Inner {
    pub cfg: Config,
    pub pool: PgPool,
    /// Role `erp_system`: credentials, sessions and the worker. Never used with names taken from a request.
    pub sys: PgPool,
    pub redis: redis::aio::ConnectionManager,
    pub http: reqwest::Client,
    pub resources: Vec<erp_domain::resources::Resource>,
    pub live: tokio::sync::broadcast::Sender<(Uuid, String)>,
}
#[derive(Clone)]
pub struct App(pub Arc<Inner>);
impl std::ops::Deref for App { type Target = Inner; fn deref(&self) -> &Inner { &self.0 } }

impl App {
    pub async fn connect(cfg: Config) -> anyhow::Result<Self> {
        let opts = || sqlx::postgres::PgPoolOptions::new().max_connections(20).acquire_timeout(std::time::Duration::from_secs(10));
        let pool = opts().after_connect(|c, _| Box::pin(async move { sqlx::query("set statement_timeout = '30s'").execute(c).await?; Ok(()) })).connect(&cfg.database_url).await?;
        let sys = opts().connect(&cfg.system_url).await?;
        let redis = redis::aio::ConnectionManager::new(redis::Client::open(cfg.redis_url.as_str())?).await?;
        // Redirects are never followed: a provider must not be able to send us to an internal address.
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).user_agent("manpower-erp").build()?;
        Ok(Self(Arc::new(Inner { cfg, pool, sys, redis, http, resources: erp_domain::resources::all(), live: tokio::sync::broadcast::channel(256).0 })))
    }
    /// A transaction that only sees the caller's organization.
    pub async fn tx(&self, org: Uuid) -> Result<Tx> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("select set_config('app.org_id', $1, true)").bind(org.to_string()).execute(&mut *tx).await?;
        Ok(tx)
    }
    pub fn resource(&self, name: &str) -> Result<&erp_domain::resources::Resource> { self.resources.iter().find(|r| r.name == name).ok_or(Error::NotFound) }
    /// Fixed-window limit in Redis. Returns an error once `max` is passed.
    pub async fn limit(&self, key: &str, max: i64, seconds: i64) -> Result<()> {
        let mut r = self.redis.clone();
        let k = format!("limit:{key}");
        let (n, ttl): (i64, i64) = redis::pipe().atomic().incr(&k, 1).cmd("EXPIRE").arg(&k).arg(seconds).arg("NX").ignore().ttl(&k).query_async(&mut r).await?;
        if n > max { Err(Error::Rate(ttl.max(1) as u64)) } else { Ok(()) }
    }
}

// ---- request information for logs and audit ----
#[derive(Clone, Default)]
pub struct ReqInfo { pub id: String, pub ip: String, pub agent: String, pub actor: Arc<Mutex<Option<(Uuid, Uuid, String)>>> }
tokio::task_local! { pub static REQ: ReqInfo; }
pub fn req() -> ReqInfo { REQ.try_with(Clone::clone).unwrap_or_default() }
pub fn request_id() -> String { req().id }

// ---- caller ----
#[derive(Clone, Debug)]
pub struct Grant { pub scope: Scope, pub branch: Option<Uuid>, pub department: Option<Uuid> }

#[derive(Clone)]
pub struct Auth {
    pub user: Uuid, pub org: Uuid, pub session: Uuid, pub name: String, pub email: String, pub candidate: bool, pub is_super: bool,
    pub branch: Option<Uuid>, pub department: Option<Uuid>, pub locale: String, pub step_up: bool, pub grants: Arc<HashMap<String, Vec<Grant>>>,
}

impl Auth {
    pub fn can(&self, p: &str) -> bool { !self.candidate && (self.is_super || self.grants.contains_key(p)) }
    pub fn require(&self, p: &str) -> Result<()> { if self.can(p) { Ok(()) } else { Err(Error::Denied(p.into())) } }
    /// The permission must also cover this branch.
    pub fn require_in(&self, p: &str, branch: Option<Uuid>) -> Result<()> {
        self.require(p)?;
        let ok = self.is_super || self.grants.get(p).is_some_and(|g| g.iter().any(|g| match g.scope {
            Scope::Org => g.branch.is_none() || g.branch == branch,
            Scope::Branch => branch.is_some() && g.branch.or(self.branch) == branch,
            Scope::Department | Scope::Assigned | Scope::Own => branch.is_none() || branch == g.branch.or(self.branch),
        }));
        if ok { Ok(()) } else { Err(Error::Denied(p.into())) }
    }
    /// Recent password or second-factor check, for actions that must not be possible from an unattended screen.
    pub fn require_step_up(&self) -> Result<()> {
        if self.step_up { Ok(()) } else { Err(Error::Code(axum::http::StatusCode::FORBIDDEN, "step_up_required", "Confirm it is you to continue".into())) }
    }
    /// SQL predicate for the rows this permission reaches. Built only from typed ids, so it is safe to inline.
    /// `alias` must be a table with the base columns.
    pub fn scope_sql(&self, p: &str, alias: &str) -> String {
        if self.candidate { return "false".into(); }
        if self.is_super { return "true".into(); }
        let parts: Vec<String> = self.grants.get(p).into_iter().flatten().map(|g| {
            let own = match g.scope {
                Scope::Org => "true".to_string(),
                Scope::Branch => match g.branch.or(self.branch) { Some(b) => format!("{alias}.branch_id = '{b}'"), None => "false".into() },
                Scope::Department => match g.department.or(self.department) { Some(d) => format!("{alias}.department_id = '{d}'"), None => "false".into() },
                Scope::Assigned => format!("({alias}.assigned_to = '{0}' or {alias}.created_by = '{0}')", self.user),
                Scope::Own => format!("{alias}.created_by = '{}'", self.user),
            };
            match g.branch { Some(b) if g.scope != Scope::Branch => format!("({own} and {alias}.branch_id = '{b}')"), _ => own }
        }).collect();
        if parts.is_empty() { "false".into() } else if parts.iter().any(|p| p == "true") { "true".into() } else { format!("({})", parts.join(" or ")) }
    }
}

pub const COOKIE: &str = "erp_session";
pub fn cookie_name(cfg: &Config) -> String { if cfg.production { format!("__Host-{COOKIE}") } else { COOKIE.into() } }
pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all("cookie").iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|p| p.trim().split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v.to_string()))
}
pub fn csrf_token(cfg: &Config, session: Uuid) -> Result<String> { Ok(hex::encode(crypto::hmac(&cfg.signing_key, format!("csrf:{session}").as_bytes())?)) }

/// Browsers always send Origin with cross-site writes, so a wrong one is refused even before a session is checked.
pub fn check_origin(cfg: &Config, headers: &HeaderMap) -> Result<()> {
    match headers.get("origin").and_then(|v| v.to_str().ok()) { Some(o) if o != cfg.public_url => Err(Error::Denied("same-origin".into())), _ => Ok(()) }
}

const SESSION_SQL: &str = "select s.id as session, u.id, u.org_id, u.kind, u.email, u.name, u.is_super, u.branch_id, u.department_id, u.locale,
  coalesce(s.step_up_at > now() - interval '10 minutes', false) as step_up, s.last_seen_at < now() - interval '1 minute' as stale
  from sessions s join users u on u.id = s.user_id
  where s.token_hash = $1 and s.revoked_at is null and s.expires_at > now() and u.status = 'active'
    and s.last_seen_at > now() - make_interval(mins => coalesce((select (value->>'idleMinutes')::int from settings where org_id = u.org_id and key = 'security'), 60))";

#[derive(sqlx::FromRow)]
struct SessionRow { session: Uuid, id: Uuid, org_id: Uuid, kind: String, email: String, name: String, is_super: bool, branch_id: Option<Uuid>, department_id: Option<Uuid>, locale: String, step_up: bool, stale: bool }

pub async fn load_grants(app: &App, user: Uuid) -> Result<HashMap<String, Vec<Grant>>> {
    let rows: Vec<(String, String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as("select permission, scope, branch_id, department_id from user_grants where user_id = $1").bind(user).fetch_all(&app.sys).await?;
    let mut out: HashMap<String, Vec<Grant>> = HashMap::new();
    for (p, s, branch, department) in rows { out.entry(p).or_default().push(Grant { scope: serde_json::from_value(Value::String(s))?, branch, department }); }
    Ok(out)
}

pub async fn authenticate(app: &App, headers: &HeaderMap, method: &Method) -> Result<Auth> {
    let token = cookie(headers, &cookie_name(&app.cfg)).ok_or(Error::Unauthorized("Sign in to continue"))?;
    let s: SessionRow = sqlx::query_as(SESSION_SQL).bind(crypto::sha256(token.as_bytes())).fetch_optional(&app.sys).await?.ok_or(Error::Unauthorized("Your session has ended. Sign in again"))?;
    if !matches!(*method, Method::GET | Method::HEAD) {
        check_origin(&app.cfg, headers)?;
        let sent = headers.get("x-csrf-token").and_then(|v| v.to_str().ok()).unwrap_or_default();
        if !crypto::same(sent.as_bytes(), csrf_token(&app.cfg, s.session)?.as_bytes()) { return Err(Error::Denied("csrf-token".into())); }
    }
    if s.stale { sqlx::query("update sessions set last_seen_at = now() where id = $1").bind(s.session).execute(&app.sys).await?; }
    let candidate = s.kind == "candidate";
    let grants = if candidate || s.is_super { HashMap::new() } else { load_grants(app, s.id).await? };
    if let Ok(mut a) = req().actor.lock() { *a = Some((s.org_id, s.id, s.name.clone())); }
    Ok(Auth { user: s.id, org: s.org_id, session: s.session, name: s.name, email: s.email, candidate, is_super: s.is_super, branch: s.branch_id, department: s.department_id, locale: s.locale, step_up: s.step_up, grants: Arc::new(grants) })
}

/// Staff caller. Candidates are refused here, so no staff route can be reached from the portal.
impl FromRequestParts<App> for Auth {
    type Rejection = Error;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let a = authenticate(app, &parts.headers, &parts.method).await?;
        if a.candidate { Err(Error::Denied("staff".into())) } else { Ok(a) }
    }
}
/// Any signed-in person.
pub struct Anyone(pub Auth);
impl FromRequestParts<App> for Anyone {
    type Rejection = Error;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> { Ok(Self(authenticate(app, &parts.headers, &parts.method).await?)) }
}
/// Candidate portal caller with the id of their own record.
pub struct Candidate { pub auth: Auth, pub id: Uuid }
impl FromRequestParts<App> for Candidate {
    type Rejection = Error;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let auth = authenticate(app, &parts.headers, &parts.method).await?;
        if !auth.candidate { return Err(Error::Denied("candidate".into())); }
        let mut tx = app.tx(auth.org).await?;
        let id = sqlx::query_scalar("select id from candidates where user_id = $1").bind(auth.user).fetch_one(&mut *tx).await?;
        Ok(Self { auth, id })
    }
}

// ---- audit, numbers, events ----
pub async fn audit(tx: &mut Tx, a: &Auth, action: &str, resource: &str, id: Option<Uuid>, details: Value) -> Result<()> {
    let r = req();
    sqlx::query("insert into audit_logs (org_id, actor_id, actor_name, action, resource, resource_id, request_id, ip, details) values ($1,$2,$3,$4,$5,$6,$7,$8,$9)")
        .bind(a.org).bind(a.user).bind(&a.name).bind(action).bind(resource).bind(id).bind(r.id).bind(r.ip).bind(details).execute(&mut **tx).await?;
    Ok(())
}
/// Written outside any transaction, for failures and events without a signed-in caller.
pub async fn audit_system(app: &App, org: Option<Uuid>, actor: Option<(Uuid, String)>, action: &str, result: &str, details: Value) {
    let r = req();
    let (id, name) = actor.map_or((None, None), |(i, n)| (Some(i), Some(n)));
    let done = sqlx::query("insert into audit_logs (org_id, actor_id, actor_name, action, result, request_id, ip, details) values ($1,$2,$3,$4,$5,$6,$7,$8)")
        .bind(org).bind(id).bind(name).bind(action).bind(result).bind(&r.id).bind(&r.ip).bind(details).execute(&app.sys).await;
    if let Err(e) = done { tracing::error!(error = ?e, action, "audit entry could not be written"); }
}

/// Gapless number such as CAN-000012. The row lock is held until the transaction ends.
pub async fn next_number(tx: &mut Tx, org: Uuid, key: &str, prefix: &str) -> Result<String> {
    let n: i64 = sqlx::query_scalar("insert into number_sequences (org_id, key, next) values ($1, $2, 2) on conflict (org_id, key) do update set next = number_sequences.next + 1 returning next - 1").bind(org).bind(key).fetch_one(&mut **tx).await?;
    let custom: Option<Value> = setting(tx, org, "numbering").await?;
    let prefix = custom.as_ref().and_then(|v| v.get(key)).and_then(Value::as_str).unwrap_or(prefix);
    Ok(format!("{prefix}-{n:06}"))
}
pub async fn setting(tx: &mut Tx, org: Uuid, key: &str) -> Result<Option<Value>> {
    Ok(sqlx::query_scalar("select value from settings where org_id = $1 and key = $2").bind(org).bind(key).fetch_optional(&mut **tx).await?)
}

/// Something happened that people may want to hear about. Delivered by the worker after commit.
pub struct Notice<'a> { pub event: &'a str, pub category: &'a str, pub title: String, pub link: String, pub permission: Option<&'a str>, pub users: Vec<Uuid>, pub branch: Option<Uuid>, pub key: String }
pub async fn notify(tx: &mut Tx, org: Uuid, n: Notice<'_>) -> Result<()> {
    debug_assert!(crate::jobs::CATEGORIES.contains(&n.category), "nobody could filter or mute the category {}", n.category);
    enqueue(tx, org, "notify", json!({"event": n.event, "category": n.category, "title": n.title, "link": n.link, "permission": n.permission, "users": n.users, "branch": n.branch, "key": n.key}), Some(format!("notify:{}", n.key))).await
}
pub async fn enqueue(tx: &mut Tx, org: Uuid, kind: &str, payload: Value, dedupe: Option<String>) -> Result<()> {
    sqlx::query("insert into jobs (org_id, kind, payload, dedupe_key) values ($1,$2,$3,$4) on conflict (dedupe_key) do nothing").bind(org).bind(kind).bind(payload).bind(dedupe.map(|d| format!("{org}:{d}"))).execute(&mut **tx).await?;
    Ok(())
}

/// Runs a query whose text was assembled from typed ids and static names, and returns rows as JSON.
/// Money must be cast to text in the query: JSON numbers lose precision.
#[macro_export]
macro_rules! rows {
    ($tx:expr, $sql:expr $(, $bind:expr)* $(,)?) => {
        sqlx::query_scalar::<_, serde_json::Value>(sqlx::AssertSqlSafe(format!("select to_jsonb(q) from ({}) q", $sql)))$(.bind($bind))*.fetch_all(&mut **$tx).await.map_err($crate::error::Error::from)
    };
}
#[macro_export]
macro_rules! row {
    ($tx:expr, $sql:expr $(, $bind:expr)* $(,)?) => {
        sqlx::query_scalar::<_, serde_json::Value>(sqlx::AssertSqlSafe(format!("select to_jsonb(q) from ({}) q", $sql)))$(.bind($bind))*.fetch_optional(&mut **$tx).await.map_err($crate::error::Error::from)?.ok_or($crate::error::Error::NotFound)
    };
}
/// The record must exist and be inside the reach of the permission; otherwise it does not exist for the caller.
pub async fn visible(tx: &mut Tx, a: &Auth, permission: &str, table: &'static str, id: Uuid) -> Result<()> {
    a.require(permission)?;
    let ok: Option<i32> = sqlx::query_scalar(AssertSqlSafe(format!("select 1 from {table} t where t.id = $1 and {}", a.scope_sql(permission, "t")))).bind(id).fetch_optional(&mut **tx).await?;
    ok.map(|_| ()).ok_or(Error::NotFound)
}
/// Returns the first answer again when a critical write is repeated with the same key.
pub async fn replay(tx: &mut Tx, a: &Auth, headers: &HeaderMap, body: &Value) -> Result<Option<Value>> {
    let Some(key) = headers.get("idempotency-key").and_then(|v| v.to_str().ok()) else { return Ok(None) };
    if key.len() > 100 { return crate::error::bad("The idempotency key is too long"); }
    // Serialises two requests that carry the same key.
    sqlx::query("select pg_advisory_xact_lock(hashtextextended($1, 0))").bind(format!("{}:{}:{key}", a.org, a.user)).execute(&mut **tx).await?;
    let found: Option<(Vec<u8>, Value)> = sqlx::query_as("select fingerprint, response from idempotency_keys where org_id = $1 and user_id = $2 and key = $3").bind(a.org).bind(a.user).bind(key).fetch_optional(&mut **tx).await?;
    match found {
        Some((f, r)) if f == crypto::sha256(body.to_string().as_bytes()) => Ok(Some(r)),
        Some(_) => crate::error::conflict("This idempotency key was already used for a different request"),
        None => Ok(None),
    }
}
pub async fn remember(tx: &mut Tx, a: &Auth, headers: &HeaderMap, body: &Value, response: &Value) -> Result<()> {
    let Some(key) = headers.get("idempotency-key").and_then(|v| v.to_str().ok()) else { return Ok(()) };
    sqlx::query("insert into idempotency_keys (org_id, user_id, key, fingerprint, response) values ($1,$2,$3,$4,$5)").bind(a.org).bind(a.user).bind(key).bind(crypto::sha256(body.to_string().as_bytes())).bind(response).execute(&mut **tx).await?;
    Ok(())
}
