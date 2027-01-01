//! Sign-in, second factor, sessions, invitations, password reset and OpenID Connect.
//! Everything here uses the `erp_system` role because credentials are not readable by the request role.
use crate::{crypto, ctx::*, error::{Error, Result, bad, conflict, field}, mail};
use axum::{Json, Router, extract::{Path, Query, State}, http::{HeaderMap, HeaderValue, StatusCode}, response::{IntoResponse, Redirect, Response}, routing::{delete, get, post}};
use chrono::{Duration, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use totp_rs::{Builder, Secret, Totp};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/auth/login", post(login)).route("/auth/mfa", post(mfa)).route("/auth/mfa/email", post(mfa_email)).route("/auth/logout", post(logout)).route("/auth/me", get(me))
        .route("/auth/sessions", get(sessions)).route("/auth/sessions/{id}", delete(revoke)).route("/auth/sessions/revoke-others", post(revoke_others)).route("/auth/history", get(history))
        .route("/auth/step-up", post(step_up)).route("/auth/password", post(change_password)).route("/auth/forgot", post(forgot)).route("/auth/reset", post(reset)).route("/auth/activate", post(activate))
        .route("/auth/mfa/enroll", post(enroll)).route("/auth/mfa/confirm", post(confirm)).route("/auth/mfa/recovery-codes", post(new_codes))
        .route("/auth/oidc/start", get(oidc_start)).route("/auth/oidc/callback", get(oidc_callback)).route("/auth/identities", get(identities)).route("/auth/identities/{id}", delete(unlink))
        .route("/auth/options", get(options)).route("/portal/register", post(register)).route("/portal/verify-email", post(verify_email))
}

const WRONG: &str = "The email address or password is not correct";
fn wrong() -> Error { Error::Unauthorized(WRONG) }

fn totp(secret: &str, account: &str) -> Result<Totp> {
    let s = Secret::try_from_base32(secret).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    Builder::new().with_secret(s).with_skew(1).with_account_name(account.replace(':', " ")).with_issuer(Some("Manpower ERP")).build().map_err(|e| anyhow::anyhow!("{e:?}").into())
}
fn now() -> u64 { Utc::now().timestamp().max(0) as u64 }

async fn options(State(app): State<App>) -> Json<Value> {
    Json(json!({ "oidc": app.cfg.oidc.as_ref().map(|o| if o.issuer.contains("google") { "Google" } else { "single sign-on" }), "captchaSiteKey": app.cfg.captcha.as_ref().map(|c| &c.0) }))
}

pub async fn verify_captcha(app: &App, answer: Option<&str>) -> Result<()> {
    let Some((_, secret, url)) = &app.cfg.captcha else { return Ok(()) };
    let needed = || Error::Code(StatusCode::BAD_REQUEST, "captcha_required", "Confirm that you are not a robot".into());
    let answer = answer.filter(|a| !a.is_empty()).ok_or_else(needed)?;
    let r: Value = app.http.post(url).form(&[("secret", secret.as_str()), ("response", answer)]).send().await.map_err(anyhow::Error::from)?.json().await.map_err(anyhow::Error::from)?;
    if r["success"] == json!(true) { Ok(()) } else { Err(needed()) }
}

fn session_cookie(app: &App, token: &str, max_age: i64) -> Result<HeaderValue> {
    let secure = if app.cfg.production { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}", cookie_name(&app.cfg))).map_err(|e| anyhow::Error::from(e).into())
}

/// Creates a fresh session. The old token, if any, is never reused, which prevents session fixation.
async fn open_session(app: &App, user: Uuid, mfa: bool) -> Result<(HeaderValue, Uuid)> {
    let r = req();
    let token = crypto::token();
    let (org, email, name, hours): (Uuid, String, String, i64) = sqlx::query_as("select org_id, email, name, coalesce((select (value->>'sessionHours')::bigint from settings s where s.org_id = u.org_id and key = 'security'), 12) from users u where id = $1").bind(user).fetch_one(&app.sys).await?;
    let known: bool = sqlx::query_scalar("select exists(select 1 from sessions where user_id = $1 and ip = $2 and user_agent = $3) or not exists(select 1 from sessions where user_id = $1)").bind(user).bind(&r.ip).bind(&r.agent).fetch_one(&app.sys).await?;
    let id: Uuid = sqlx::query_scalar("insert into sessions (user_id, token_hash, expires_at, ip, user_agent, mfa_at, step_up_at) values ($1,$2, now() + make_interval(hours => $3::int), $4,$5, case when $6 then now() end, now()) returning id")
        .bind(user).bind(crypto::sha256(token.as_bytes())).bind(hours as i32).bind(&r.ip).bind(&r.agent).bind(mfa).fetch_one(&app.sys).await?;
    sqlx::query("update users set last_login_at = now() where id = $1").bind(user).execute(&app.sys).await?;
    sqlx::query("insert into login_events (user_id, ok, ip, user_agent) values ($1, true, $2, $3)").bind(user).bind(&r.ip).bind(&r.agent).execute(&app.sys).await?;
    audit_system(app, Some(org), Some((user, name.clone())), "auth.login", "ok", json!({"mfa": mfa})).await;
    if !known { mail::queue_secret(app, org, &email, "new_sign_in", json!({"name": name, "reference": format!("{} ({})", r.ip, r.agent)})).await?; }
    Ok((session_cookie(app, &token, hours * 3600)?, id))
}

async fn signed_in(app: &App, user: Uuid, mfa: bool, extra: Value) -> Result<Response> {
    let (cookie, session) = open_session(app, user, mfa).await?;
    let mut body = json!({"next": "done", "csrf": csrf_token(&app.cfg, session)?});
    if let (Some(b), Some(e)) = (body.as_object_mut(), extra.as_object()) { b.extend(e.clone()); }
    let mut r = Json(body).into_response();
    r.headers_mut().insert("set-cookie", cookie);
    Ok(r)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login { email: String, password: String, #[serde(default)] captcha: Option<String>, #[serde(default)] portal: bool }

#[derive(sqlx::FromRow)]
struct LoginRow { id: Uuid, org_id: Uuid, name: String, kind: String, status: String, is_super: bool, mfa_required: bool, hash: Option<String>, has_totp: bool }

async fn login(State(app): State<App>, headers: HeaderMap, Json(b): Json<Login>) -> Result<Response> {
    check_origin(&app.cfg, &headers)?;
    let r = req();
    let email = b.email.trim().to_lowercase();
    let email_hash = crypto::hmac(&app.cfg.index_key, format!("email:{email}").as_bytes())?;
    app.limit(&format!("login-ip:{}", r.ip), 50, 900).await?;
    app.limit(&format!("login-email:{}", hex::encode(&email_hash)), 10, 900).await?;
    let fails: i64 = sqlx::query_scalar("select count(*) from login_events where email_hash = $1 and not ok and at > now() - interval '15 minutes'").bind(&email_hash).fetch_one(&app.sys).await?;
    if fails >= 3 {
        verify_captcha(&app, b.captcha.as_deref()).await?;
        // A growing delay slows guessing without locking the real owner out.
        tokio::time::sleep(std::time::Duration::from_millis((fails as u64 * 250).min(3000))).await;
    }
    let row: Option<LoginRow> = sqlx::query_as("select u.id, u.org_id, u.name, u.kind, u.status, u.is_super, u.mfa_required, c.password_hash as hash, exists(select 1 from mfa_totp m where m.user_id = u.id and m.confirmed_at is not null) as has_totp from users u left join credentials c on c.user_id = u.id where u.email = $1").bind(&email).fetch_optional(&app.sys).await?;
    let ok = crypto::verify_password(b.password, row.as_ref().and_then(|u| u.hash.clone())).await?;
    let user = row.filter(|u| ok && u.status == "active" && (u.kind == "candidate") == b.portal);
    let Some(u) = user else {
        sqlx::query("insert into login_events (email_hash, ok, reason, ip, user_agent) values ($1, false, 'credentials', $2, $3)").bind(&email_hash).bind(&r.ip).bind(&r.agent).execute(&app.sys).await?;
        audit_system(&app, None, None, "auth.login", "failed", json!({"emailHash": hex::encode(&email_hash[..8])})).await;
        return Err(wrong());
    };
    next_factor(&app, u.id, u.org_id, &email, u.is_super || u.mfa_required, u.has_totp, u.is_super, &u.name).await
}

#[allow(clippy::too_many_arguments)]
async fn next_factor(app: &App, user: Uuid, org: Uuid, email: &str, required: bool, has_totp: bool, is_super: bool, _name: &str) -> Result<Response> {
    if !required && !has_totp { return signed_in(app, user, false, json!({})).await; }
    let (token, mut data, kind) = (crypto::token(), json!({}), if has_totp { "mfa" } else { "mfa_enroll" });
    let mut out = json!({"next": kind, "challenge": token});
    if has_totp {
        // Email codes are weaker than an authenticator app, so super administrators cannot use them.
        out["methods"] = if !is_super && mail::configured(app, org).await? { json!(["totp", "recovery", "email"]) } else { json!(["totp", "recovery"]) };
    } else {
        let secret = Secret::generate().to_base32();
        data["secret"] = crypto::seal(&app.cfg, &format!("totp:{user}"), &secret)?.into();
        out["secret"] = secret.clone().into();
        out["url"] = totp_url(&secret, email)?.into();
    }
    sqlx::query("insert into auth_challenges (user_id, kind, token_hash, data, expires_at) values ($1,$2,$3,$4, now() + interval '10 minutes')").bind(user).bind(kind).bind(crypto::sha256(token.as_bytes())).bind(data).execute(&app.sys).await?;
    Ok(Json(out).into_response())
}
fn totp_url(secret: &str, email: &str) -> Result<String> {
    let mut u = url::Url::parse("otpauth://totp/x").map_err(anyhow::Error::from)?;
    u.set_path(&format!("/Manpower ERP:{email}"));
    u.query_pairs_mut().append_pair("secret", secret).append_pair("issuer", "Manpower ERP");
    Ok(u.to_string())
}

/// Accepts a code once: the time step must be newer than the last one used.
async fn use_totp(app: &App, user: Uuid, code: &str) -> Result<bool> {
    let Some((enc,)): Option<(String,)> = sqlx::query_as("select secret_enc from mfa_totp where user_id = $1 and confirmed_at is not null").bind(user).fetch_optional(&app.sys).await? else { return Ok(false) };
    let secret = crypto::open(&app.cfg, &format!("totp:{user}"), &enc)?;
    let Some(step) = matched_step(&totp(&secret, "user")?, code) else { return Ok(false) };
    let n = sqlx::query("update mfa_totp set last_step = $2 where user_id = $1 and last_step < $2").bind(user).bind(step).execute(&app.sys).await?.rows_affected();
    Ok(n == 1)
}
fn matched_step(t: &Totp, code: &str) -> Option<i64> {
    let code: String = code.chars().filter(char::is_ascii_digit).collect();
    if code.len() != 6 { return None; }
    let time = now();
    [0i64, -1, 1].into_iter().find_map(|d| {
        let at = time.checked_add_signed(d * 30)?;
        crypto::same(t.generate(at).to_string().as_bytes(), code.as_bytes()).then_some((at / 30) as i64)
    })
}
async fn use_recovery(app: &App, user: Uuid, code: &str) -> Result<bool> {
    let code: String = code.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    Ok(sqlx::query("update recovery_codes set used_at = now() where user_id = $1 and code_hash = $2 and used_at is null").bind(user).bind(crypto::sha256(code.as_bytes())).execute(&app.sys).await?.rows_affected() == 1)
}
async fn make_codes(app: &App, user: Uuid) -> Result<Vec<String>> {
    let codes: Vec<String> = (0..10).map(|_| { let h = hex::encode(crypto::random::<8>()); format!("{}-{}", &h[..8], &h[8..]) }).collect();
    let mut tx = app.sys.begin().await?;
    sqlx::query("delete from recovery_codes where user_id = $1").bind(user).execute(&mut *tx).await?;
    for c in &codes { sqlx::query("insert into recovery_codes (user_id, code_hash) values ($1,$2)").bind(user).bind(crypto::sha256(c.replace('-', "").as_bytes())).execute(&mut *tx).await?; }
    tx.commit().await?;
    Ok(codes)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mfa { challenge: String, code: String, #[serde(default)] method: Option<String> }

/// Takes one attempt from the challenge before looking at the code, so parallel guesses cannot exceed the limit.
async fn take_attempt(app: &App, challenge: &str) -> Result<(Uuid, Uuid, String, Value, Option<Vec<u8>>)> {
    sqlx::query_as("update auth_challenges set attempts = attempts + 1 where token_hash = $1 and kind in ('mfa','mfa_enroll') and used_at is null and expires_at > now() and attempts < 5 returning id, user_id, kind, data, code_hash")
        .bind(crypto::sha256(challenge.as_bytes())).fetch_optional(&app.sys).await?.ok_or(Error::Unauthorized("This sign-in attempt has expired. Start again"))
}

async fn mfa(State(app): State<App>, headers: HeaderMap, Json(b): Json<Mfa>) -> Result<Response> {
    check_origin(&app.cfg, &headers)?;
    app.limit(&format!("mfa-ip:{}", req().ip), 50, 900).await?;
    let (id, user, kind, data, code_hash) = take_attempt(&app, &b.challenge).await?;
    let mut extra = json!({});
    let ok = if kind == "mfa_enroll" {
        let sealed = data["secret"].as_str().unwrap_or_default();
        let secret = crypto::open(&app.cfg, &format!("totp:{user}"), sealed)?;
        match matched_step(&totp(&secret, "user")?, &b.code) {
            Some(step) => {
                sqlx::query("insert into mfa_totp (user_id, secret_enc, confirmed_at, last_step) values ($1,$2,now(),$3) on conflict (user_id) do update set secret_enc = excluded.secret_enc, confirmed_at = now(), last_step = excluded.last_step where mfa_totp.confirmed_at is null").bind(user).bind(sealed).bind(step).execute(&app.sys).await?;
                extra = json!({"recoveryCodes": make_codes(&app, user).await?});
                true
            }
            None => false,
        }
    } else {
        match b.method.as_deref().unwrap_or("totp") {
            "totp" => use_totp(&app, user, &b.code).await?,
            "recovery" => use_recovery(&app, user, &b.code).await?,
            "email" => code_hash.is_some_and(|h| crypto::same(&h, &crypto::sha256(b.code.trim().as_bytes()))),
            _ => false,
        }
    };
    if !ok {
        audit_system(&app, None, Some((user, String::new())), "auth.mfa", "failed", json!({"kind": kind})).await;
        return Err(Error::Unauthorized("This code is not correct or was already used"));
    }
    let used = sqlx::query("update auth_challenges set used_at = now() where id = $1 and used_at is null").bind(id).execute(&app.sys).await?.rows_affected();
    if used != 1 { return Err(Error::Unauthorized("This sign-in attempt has expired. Start again")); }
    signed_in(&app, user, true, extra).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Challenge { challenge: String }
async fn mfa_email(State(app): State<App>, headers: HeaderMap, Json(b): Json<Challenge>) -> Result<StatusCode> {
    check_origin(&app.cfg, &headers)?;
    let code = format!("{:06}", rand::random_range(0..1_000_000u32));
    let (user, org, email, name): (Uuid, Uuid, String, String) = sqlx::query_as("update auth_challenges c set code_hash = $2 from users u where c.token_hash = $1 and c.kind = 'mfa' and c.used_at is null and c.expires_at > now() and c.attempts < 5 and c.code_hash is null and u.id = c.user_id and not u.is_super returning u.id, u.org_id, u.email, u.name")
        .bind(crypto::sha256(b.challenge.as_bytes())).bind(crypto::sha256(code.as_bytes())).fetch_optional(&app.sys).await?.ok_or(Error::Unauthorized("A code was already sent, or this sign-in attempt has expired"))?;
    app.limit(&format!("mfa-email:{user}"), 5, 3600).await?;
    mail::queue_secret(&app, org, &email, "sign_in_code", json!({"name": name, "reference": code})).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn logout(State(app): State<App>, Anyone(a): Anyone) -> Result<Response> {
    sqlx::query("update sessions set revoked_at = now() where id = $1").bind(a.session).execute(&app.sys).await?;
    audit_system(&app, Some(a.org), Some((a.user, a.name)), "auth.logout", "ok", json!({})).await;
    let mut r = StatusCode::NO_CONTENT.into_response();
    r.headers_mut().insert("set-cookie", session_cookie(&app, "", 0)?);
    Ok(r)
}

async fn me(State(app): State<App>, Anyone(a): Anyone) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let org = crate::row!(&mut tx, "select id, slug, name, name_ne, currency from organizations where id = $1", a.org)?;
    let prefs: Value = sqlx::query_scalar("select prefs from users where id = $1").bind(a.user).fetch_one(&mut *tx).await?;
    let mfa: bool = sqlx::query_scalar("select exists(select 1 from mfa_totp where user_id = $1 and confirmed_at is not null)").bind(a.user).fetch_one(&app.sys).await?;
    let permissions: Vec<String> = if a.is_super { erp_domain::permissions::catalogue().into_keys().collect() } else { a.grants.keys().cloned().collect() };
    Ok(Json(json!({"id": a.user, "name": a.name, "email": a.email, "kind": if a.candidate { "candidate" } else { "staff" }, "isSuper": a.is_super, "branchId": a.branch, "locale": a.locale, "permissions": permissions, "organization": org, "prefs": prefs, "mfa": mfa, "csrf": csrf_token(&app.cfg, a.session)?})))
}

async fn sessions(State(app): State<App>, Anyone(a): Anyone) -> Result<Json<Value>> {
    let rows: Vec<Value> = sqlx::query_scalar("select to_jsonb(q) from (select id, created_at, last_seen_at, ip, user_agent, id = $2 as current from sessions where user_id = $1 and revoked_at is null and expires_at > now() order by last_seen_at desc) q").bind(a.user).bind(a.session).fetch_all(&app.sys).await?;
    Ok(Json(json!({"items": rows})))
}
async fn history(State(app): State<App>, Anyone(a): Anyone) -> Result<Json<Value>> {
    let rows: Vec<Value> = sqlx::query_scalar("select to_jsonb(q) from (select at, ip, user_agent, ok from login_events where user_id = $1 order by at desc limit 50) q").bind(a.user).fetch_all(&app.sys).await?;
    Ok(Json(json!({"items": rows})))
}
async fn revoke(State(app): State<App>, Anyone(a): Anyone, Path(id): Path<Uuid>) -> Result<StatusCode> {
    let n = sqlx::query("update sessions set revoked_at = now() where id = $1 and user_id = $2 and revoked_at is null").bind(id).bind(a.user).execute(&app.sys).await?.rows_affected();
    if n == 0 { return Err(Error::NotFound); }
    audit_system(&app, Some(a.org), Some((a.user, a.name)), "auth.session.revoke", "ok", json!({"session": id})).await;
    Ok(StatusCode::NO_CONTENT)
}
async fn revoke_others(State(app): State<App>, Anyone(a): Anyone) -> Result<StatusCode> {
    sqlx::query("update sessions set revoked_at = now() where user_id = $1 and id <> $2 and revoked_at is null").bind(a.user).bind(a.session).execute(&app.sys).await?;
    audit_system(&app, Some(a.org), Some((a.user, a.name)), "auth.session.revoke_others", "ok", json!({})).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepUp { #[serde(default)] password: Option<String>, #[serde(default)] code: Option<String> }
/// Accounts with a second factor must use it here; a password alone is not enough for them.
async fn step_up(State(app): State<App>, Anyone(a): Anyone, Json(b): Json<StepUp>) -> Result<StatusCode> {
    app.limit(&format!("step-up:{}", a.user), 8, 900).await?;
    let (hash, has_totp): (Option<String>, bool) = sqlx::query_as("select (select password_hash from credentials where user_id = $1), exists(select 1 from mfa_totp where user_id = $1 and confirmed_at is not null)").bind(a.user).fetch_one(&app.sys).await?;
    let ok = if has_totp { match b.code { Some(c) => use_totp(&app, a.user, &c).await?, None => return field("code", "Enter the code from your authenticator app") } } else { crypto::verify_password(b.password.unwrap_or_default(), hash).await? };
    audit_system(&app, Some(a.org), Some((a.user, a.name)), "auth.step_up", if ok { "ok" } else { "failed" }, json!({})).await;
    if !ok { return if has_totp { field("code", "This code is not correct or was already used") } else { field("password", "This password is not correct") }; }
    sqlx::query("update sessions set step_up_at = now() where id = $1").bind(a.session).execute(&app.sys).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn store_password(app: &App, user: Uuid, email: &str, password: String, keep: Option<Uuid>) -> Result<()> {
    if let Some(p) = crypto::password_problem(&password, email) { return field("password", p); }
    let hash = crypto::hash_password(password).await?;
    let mut tx = app.sys.begin().await?;
    sqlx::query("insert into credentials (user_id, password_hash) values ($1,$2) on conflict (user_id) do update set password_hash = excluded.password_hash, changed_at = now()").bind(user).bind(hash).execute(&mut *tx).await?;
    sqlx::query("update sessions set revoked_at = now() where user_id = $1 and revoked_at is null and id is distinct from $2").bind(user).bind(keep).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change { current: String, password: String }
async fn change_password(State(app): State<App>, Anyone(a): Anyone, Json(b): Json<Change>) -> Result<StatusCode> {
    app.limit(&format!("password:{}", a.user), 8, 900).await?;
    let hash: Option<String> = sqlx::query_scalar("select password_hash from credentials where user_id = $1").bind(a.user).fetch_optional(&app.sys).await?;
    if !crypto::verify_password(b.current, hash).await? { return field("current", "This password is not correct"); }
    store_password(&app, a.user, &a.email, b.password, Some(a.session)).await?;
    audit_system(&app, Some(a.org), Some((a.user, a.name.clone())), "auth.password.change", "ok", json!({})).await;
    mail::queue_secret(&app, a.org, &a.email, "password_changed", json!({"name": a.name})).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn issue_token(app: &App, user: Uuid, purpose: &str, hours: i32) -> Result<String> {
    let token = crypto::token();
    let mut tx = app.sys.begin().await?;
    sqlx::query("update auth_tokens set used_at = now() where user_id = $1 and purpose = $2 and used_at is null").bind(user).bind(purpose).execute(&mut *tx).await?;
    sqlx::query("insert into auth_tokens (user_id, purpose, token_hash, expires_at) values ($1,$2,$3, now() + make_interval(hours => $4))").bind(user).bind(purpose).bind(crypto::sha256(token.as_bytes())).bind(hours).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(token)
}
/// Marks the token as used and returns its owner. A second call with the same token finds nothing.
async fn spend_token(app: &App, token: &str, purpose: &str) -> Result<(Uuid, Uuid, String, String)> {
    sqlx::query_as("update auth_tokens t set used_at = now() from users u where t.token_hash = $1 and t.purpose = $2 and t.used_at is null and t.expires_at > now() and u.id = t.user_id and u.status <> 'suspended' returning u.id, u.org_id, u.email, u.name")
        .bind(crypto::sha256(token.as_bytes())).bind(purpose).fetch_optional(&app.sys).await?.ok_or_else(|| Error::Bad("This link has expired or was already used. Ask for a new one".into()))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forgot { email: String, #[serde(default)] captcha: Option<String> }
/// Always answers the same way, whether or not the account exists.
async fn forgot(State(app): State<App>, headers: HeaderMap, Json(b): Json<Forgot>) -> Result<StatusCode> {
    check_origin(&app.cfg, &headers)?;
    app.limit(&format!("forgot-ip:{}", req().ip), 10, 3600).await?;
    verify_captcha(&app, b.captcha.as_deref()).await?;
    let email = b.email.trim().to_lowercase();
    let found: Option<(Uuid, Uuid, String)> = sqlx::query_as("select id, org_id, name from users where email = $1 and status = 'active'").bind(&email).fetch_optional(&app.sys).await?;
    if let Some((id, org, name)) = found && app.limit(&format!("forgot:{id}"), 3, 3600).await.is_ok() {
        let t = issue_token(&app, id, "reset", 1).await?;
        mail::queue_secret(&app, org, &email, "password_reset", json!({"name": name, "link": format!("{}/reset#{t}", app.cfg.public_url)})).await?;
        audit_system(&app, Some(org), Some((id, name)), "auth.password.reset_requested", "ok", json!({})).await;
    }
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spend { token: String, password: String }
async fn password_from_token(app: &App, headers: &HeaderMap, b: Spend, purpose: &str) -> Result<(Uuid, Uuid, String)> {
    check_origin(&app.cfg, headers)?;
    app.limit(&format!("token-ip:{}", req().ip), 20, 3600).await?;
    // Checked first so that a weak password does not burn the link.
    let email: Option<String> = sqlx::query_scalar("select u.email from auth_tokens t join users u on u.id = t.user_id where t.token_hash = $1").bind(crypto::sha256(b.token.as_bytes())).fetch_optional(&app.sys).await?;
    if let Some(p) = crypto::password_problem(&b.password, &email.unwrap_or_default()) { return field("password", p); }
    let (id, org, email, name) = spend_token(app, &b.token, purpose).await?;
    store_password(app, id, &email, b.password, None).await?;
    Ok((id, org, name))
}
async fn reset(State(app): State<App>, headers: HeaderMap, Json(b): Json<Spend>) -> Result<StatusCode> {
    let (id, org, name) = password_from_token(&app, &headers, b, "reset").await?;
    audit_system(&app, Some(org), Some((id, name)), "auth.password.reset", "ok", json!({})).await;
    Ok(StatusCode::NO_CONTENT)
}
async fn activate(State(app): State<App>, headers: HeaderMap, Json(b): Json<Spend>) -> Result<StatusCode> {
    let (id, org, name) = password_from_token(&app, &headers, b, "invite").await?;
    sqlx::query("update users set status = 'active', updated_at = now() where id = $1 and status = 'invited'").bind(id).execute(&app.sys).await?;
    audit_system(&app, Some(org), Some((id, name)), "user.activate", "ok", json!({})).await;
    Ok(StatusCode::NO_CONTENT)
}

// ---- second factor for signed-in users ----
async fn enroll(State(app): State<App>, Anyone(a): Anyone) -> Result<Json<Value>> {
    a.require_step_up()?;
    let secret = Secret::generate().to_base32();
    let sealed = crypto::seal(&app.cfg, &format!("totp:{}", a.user), &secret)?;
    let n = sqlx::query("insert into mfa_totp (user_id, secret_enc) values ($1,$2) on conflict (user_id) do update set secret_enc = excluded.secret_enc where mfa_totp.confirmed_at is null").bind(a.user).bind(sealed).execute(&app.sys).await?.rows_affected();
    if n == 0 { return conflict("An authenticator app is already set up"); }
    Ok(Json(json!({"secret": secret, "url": totp_url(&secret, &a.email)?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code { code: String }
async fn confirm(State(app): State<App>, Anyone(a): Anyone, Json(b): Json<Code>) -> Result<Json<Value>> {
    app.limit(&format!("mfa-confirm:{}", a.user), 10, 900).await?;
    let enc: String = sqlx::query_scalar("select secret_enc from mfa_totp where user_id = $1 and confirmed_at is null").bind(a.user).fetch_one(&app.sys).await?;
    let Some(step) = matched_step(&totp(&crypto::open(&app.cfg, &format!("totp:{}", a.user), &enc)?, "user")?, &b.code) else { return field("code", "This code is not correct") };
    sqlx::query("update mfa_totp set confirmed_at = now(), last_step = $2 where user_id = $1").bind(a.user).bind(step).execute(&app.sys).await?;
    audit_system(&app, Some(a.org), Some((a.user, a.name)), "auth.mfa.enroll", "ok", json!({})).await;
    Ok(Json(json!({"recoveryCodes": make_codes(&app, a.user).await?})))
}
async fn new_codes(State(app): State<App>, Anyone(a): Anyone) -> Result<Json<Value>> {
    a.require_step_up()?;
    audit_system(&app, Some(a.org), Some((a.user, a.name.clone())), "auth.mfa.recovery_codes", "ok", json!({})).await;
    Ok(Json(json!({"recoveryCodes": make_codes(&app, a.user).await?})))
}

// ---- OpenID Connect ----
#[derive(Deserialize)]
struct Discovery { issuer: String, authorization_endpoint: String, token_endpoint: String, jwks_uri: String }
async fn discover(app: &App, issuer: &str) -> Result<Discovery> {
    let d: Discovery = app.http.get(format!("{issuer}/.well-known/openid-configuration")).send().await.map_err(anyhow::Error::from)?.json().await.map_err(anyhow::Error::from)?;
    if d.issuer.trim_end_matches('/') != issuer { return bad("The sign-in provider is not set up correctly"); }
    Ok(d)
}
#[derive(Deserialize)]
struct Start { #[serde(default)] link: bool }
/// Linking is only possible for someone who is already signed in and recently confirmed their identity.
/// A matching email address alone never links or creates an account.
async fn oidc_start(State(app): State<App>, headers: HeaderMap, Query(q): Query<Start>) -> Result<Response> {
    let Some(o) = &app.cfg.oidc else { return bad("Single sign-on is not set up") };
    let user = if q.link { let a = authenticate(&app, &headers, &axum::http::Method::GET).await?; a.require_step_up()?; Some(a.user) } else { None };
    app.limit(&format!("oidc:{}", req().ip), 30, 900).await?;
    let d = discover(&app, &o.issuer).await?;
    let (state, nonce, verifier) = (crypto::token(), crypto::token(), crypto::token());
    sqlx::query("insert into auth_challenges (user_id, kind, token_hash, data, expires_at) values ($1,'oidc',$2,$3, now() + interval '10 minutes')").bind(user).bind(crypto::sha256(state.as_bytes()))
        .bind(json!({"nonce": nonce, "verifier": crypto::seal(&app.cfg, "oidc", &verifier)?})).execute(&app.sys).await?;
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let mut u = url::Url::parse(&d.authorization_endpoint).map_err(anyhow::Error::from)?;
    u.query_pairs_mut().append_pair("response_type", "code").append_pair("client_id", &o.client_id).append_pair("redirect_uri", &format!("{}/api/v1/auth/oidc/callback", app.cfg.public_url)).append_pair("scope", "openid email").append_pair("state", &state).append_pair("nonce", &nonce)
        .append_pair("code_challenge", &URL_SAFE_NO_PAD.encode(crypto::sha256(verifier.as_bytes()))).append_pair("code_challenge_method", "S256");
    let mut r = Redirect::to(u.as_str()).into_response();
    let secure = if app.cfg.production { "; Secure" } else { "" };
    r.headers_mut().insert("set-cookie", HeaderValue::from_str(&format!("erp_oidc={state}; Path=/api/v1/auth/oidc; HttpOnly; SameSite=Lax; Max-Age=600{secure}")).map_err(anyhow::Error::from)?);
    Ok(r)
}
#[derive(Deserialize)]
struct Callback { #[serde(default)] code: String, #[serde(default)] state: String }
#[derive(Deserialize)]
struct IdClaims { iss: String, sub: String, nonce: Option<String>, email: Option<String>, #[serde(default)] email_verified: bool }
async fn oidc_callback(State(app): State<App>, headers: HeaderMap, Query(q): Query<Callback>) -> Response {
    let to = |path: &str| Redirect::to(&format!("{}{path}", app.cfg.public_url)).into_response();
    match oidc_finish(&app, &headers, q).await {
        Ok(r) => r,
        Err(Error::Code(_, c, _)) => to(&format!("/login?error={c}")),
        Err(e) => { tracing::warn!(error = ?e, "single sign-on failed"); to("/login?error=sso_failed") }
    }
}
async fn oidc_finish(app: &App, headers: &HeaderMap, q: Callback) -> Result<Response> {
    let o = app.cfg.oidc.as_ref().ok_or(Error::NotFound)?;
    // The state must come back in the same browser that started the sign-in.
    if q.state.is_empty() || cookie(headers, "erp_oidc").as_deref() != Some(q.state.as_str()) { return bad("state mismatch"); }
    let (link_user, data): (Option<Uuid>, Value) = sqlx::query_as("update auth_challenges set used_at = now() where token_hash = $1 and kind = 'oidc' and used_at is null and expires_at > now() returning user_id, data").bind(crypto::sha256(q.state.as_bytes())).fetch_one(&app.sys).await?;
    let d = discover(app, &o.issuer).await?;
    let verifier = crypto::open(&app.cfg, "oidc", data["verifier"].as_str().unwrap_or_default())?;
    let redirect = format!("{}/api/v1/auth/oidc/callback", app.cfg.public_url);
    let t: Value = app.http.post(&d.token_endpoint).form(&[("grant_type", "authorization_code"), ("code", &q.code), ("redirect_uri", &redirect), ("client_id", &o.client_id), ("client_secret", &o.client_secret), ("code_verifier", &verifier)]).send().await.map_err(anyhow::Error::from)?.error_for_status().map_err(anyhow::Error::from)?.json().await.map_err(anyhow::Error::from)?;
    let id_token = t["id_token"].as_str().unwrap_or_default();
    let keys: jsonwebtoken::jwk::JwkSet = app.http.get(&d.jwks_uri).send().await.map_err(anyhow::Error::from)?.json().await.map_err(anyhow::Error::from)?;
    let header = jsonwebtoken::decode_header(id_token).map_err(anyhow::Error::from)?;
    // Only asymmetric algorithms: an HMAC token would let anyone with the public key sign.
    if !matches!(header.alg, jsonwebtoken::Algorithm::RS256 | jsonwebtoken::Algorithm::ES256) { return bad("unexpected algorithm"); }
    let jwk = header.kid.as_deref().and_then(|k| keys.find(k)).ok_or_else(|| Error::Bad("unknown signing key".into()))?;
    let mut v = jsonwebtoken::Validation::new(header.alg);
    v.set_audience(&[&o.client_id]);
    v.set_issuer(&[d.issuer.as_str()]);
    let c = jsonwebtoken::decode::<IdClaims>(id_token, &jsonwebtoken::DecodingKey::from_jwk(jwk).map_err(anyhow::Error::from)?, &v).map_err(anyhow::Error::from)?.claims;
    if c.nonce.as_deref() != data["nonce"].as_str() { return bad("nonce mismatch"); }
    if !c.email_verified { return Err(Error::Code(StatusCode::FORBIDDEN, "email_not_verified", "The provider has not verified this email address".into())); }
    if let Some(user) = link_user {
        sqlx::query("insert into identities (user_id, issuer, subject, email) values ($1,$2,$3,$4)").bind(user).bind(&c.iss).bind(&c.sub).bind(&c.email).execute(&app.sys).await.map_err(|_| Error::Code(StatusCode::CONFLICT, "identity_in_use", String::new()))?;
        let (org, name): (Uuid, String) = sqlx::query_as("select org_id, name from users where id = $1").bind(user).fetch_one(&app.sys).await?;
        audit_system(app, Some(org), Some((user, name)), "auth.identity.link", "ok", json!({"issuer": c.iss})).await;
        return Ok(Redirect::to(&format!("{}/app/account?linked=1", app.cfg.public_url)).into_response());
    }
    let found: Option<LoginRow> = sqlx::query_as("select u.id, u.org_id, u.name, u.kind, u.status, u.is_super, u.mfa_required, null::text as hash, exists(select 1 from mfa_totp m where m.user_id = u.id and m.confirmed_at is not null) as has_totp from identities i join users u on u.id = i.user_id where i.issuer = $1 and i.subject = $2 and u.status = 'active'").bind(&c.iss).bind(&c.sub).fetch_optional(&app.sys).await?;
    let Some(u) = found else {
        audit_system(app, None, None, "auth.login", "failed", json!({"reason": "identity_not_linked"})).await;
        return Err(Error::Code(StatusCode::FORBIDDEN, "account_not_registered", String::new()));
    };
    let home = if u.kind == "candidate" { "/portal" } else { "/app" };
    // The organization's own second factor still applies after single sign-on.
    if u.is_super || u.mfa_required || u.has_totp {
        let r = next_factor(app, u.id, u.org_id, c.email.as_deref().unwrap_or("account"), true, u.has_totp, u.is_super, &u.name).await?;
        let body: Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 10_000).await.map_err(anyhow::Error::from)?)?;
        return Ok(Redirect::to(&format!("{}/login#{}", app.cfg.public_url, url::form_urlencoded::Serializer::new(String::new()).append_pair("next", body["next"].as_str().unwrap_or_default()).append_pair("challenge", body["challenge"].as_str().unwrap_or_default()).append_pair("secret", body["secret"].as_str().unwrap_or_default()).append_pair("url", body["url"].as_str().unwrap_or_default()).finish())).into_response());
    }
    let (cookie, _) = open_session(app, u.id, false).await?;
    let mut r = Redirect::to(&format!("{}{home}", app.cfg.public_url)).into_response();
    r.headers_mut().insert("set-cookie", cookie);
    Ok(r)
}
async fn identities(State(app): State<App>, Anyone(a): Anyone) -> Result<Json<Value>> {
    let rows: Vec<Value> = sqlx::query_scalar("select to_jsonb(q) from (select id, issuer, email, created_at from identities where user_id = $1) q").bind(a.user).fetch_all(&app.sys).await?;
    Ok(Json(json!({"items": rows})))
}
async fn unlink(State(app): State<App>, Anyone(a): Anyone, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require_step_up()?;
    sqlx::query("delete from identities where id = $1 and user_id = $2").bind(id).bind(a.user).execute(&app.sys).await?;
    audit_system(&app, Some(a.org), Some((a.user, a.name)), "auth.identity.unlink", "ok", json!({})).await;
    Ok(StatusCode::NO_CONTENT)
}

// ---- candidate self-registration ----
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Register { name: String, email: String, phone: String, date_of_birth: NaiveDate, gender: String, password: String, accept_notice: bool, #[serde(default)] captcha: Option<String> }
async fn register(State(app): State<App>, headers: HeaderMap, Json(b): Json<Register>) -> Result<StatusCode> {
    check_origin(&app.cfg, &headers)?;
    app.limit(&format!("register:{}", req().ip), 10, 3600).await?;
    verify_captcha(&app, b.captcha.as_deref()).await?;
    let def = app.resource("candidates")?;
    let body = json!({"full_name": b.name, "email": b.email, "phone": b.phone, "date_of_birth": b.date_of_birth, "gender": b.gender});
    let v = erp_domain::fields::validate(&def.fields, body.as_object().ok_or(Error::NotFound)?, true).map_err(Error::Fields)?;
    if b.date_of_birth > (Utc::now() - Duration::days(365 * 18 + 4)).date_naive() { return field("date_of_birth", "You must be at least 18 years old"); }
    if !b.accept_notice { return field("acceptNotice", "Accept the privacy notice to register"); }
    let email = v["email"].as_str().unwrap_or_default().to_string();
    if let Some(p) = crypto::password_problem(&b.password, &email) { return field("password", p); }
    let hash = crypto::hash_password(b.password).await?;
    let org: Uuid = sqlx::query_scalar("select id from organizations where slug = $1").bind(&app.cfg.public_org).fetch_one(&app.sys).await?;
    let exists: Option<(Uuid, String)> = sqlx::query_as("select id, name from users where email = $1").bind(&email).fetch_optional(&app.sys).await?;
    if let Some((_, name)) = exists {
        // Same answer as a new registration, so the form cannot be used to look up accounts.
        mail::queue_secret(&app, org, &email, "already_registered", json!({"name": name, "link": format!("{}/forgot", app.cfg.public_url)})).await?;
        return Ok(StatusCode::ACCEPTED);
    }
    let mut tx = app.sys.begin().await?;
    sqlx::query("select set_config('app.org_id', $1, true)").bind(org.to_string()).execute(&mut *tx).await?;
    let user: Uuid = sqlx::query_scalar("insert into users (org_id, kind, email, name) values ($1,'candidate',$2,$3) returning id").bind(org).bind(&email).bind(v["full_name"].as_str()).fetch_one(&mut *tx).await?;
    sqlx::query("insert into credentials (user_id, password_hash) values ($1,$2)").bind(user).bind(hash).execute(&mut *tx).await?;
    let number = next_number(&mut tx, org, "candidates", "CAN").await?;
    let head: Option<Uuid> = sqlx::query_scalar("select id from branches where org_id = $1 and archived_at is null order by is_head_office desc, created_at limit 1").bind(org).fetch_optional(&mut *tx).await?;
    let id: Uuid = sqlx::query_scalar("insert into candidates (org_id, branch_id, number, status, full_name, email, phone, date_of_birth, gender, source, user_id) values ($1,$2,$3,'registered',$4,$5,$6,$7,$8,'website',$9) returning id")
        .bind(org).bind(head).bind(&number).bind(v["full_name"].as_str()).bind(&email).bind(v["phone"].as_str()).bind(b.date_of_birth).bind(v["gender"].as_str()).bind(user).fetch_one(&mut *tx).await?;
    let notice: Option<Value> = setting(&mut tx, org, "privacy").await?;
    sqlx::query("insert into consents (org_id, candidate_id, user_id, purpose, notice_version) values ($1,$2,$3,'recruitment',$4)").bind(org).bind(id).bind(user).bind(notice.as_ref().and_then(|n| n["noticeVersion"].as_str()).unwrap_or("1")).execute(&mut *tx).await?;
    notify(&mut tx, org, Notice { event: "candidate_registered", category: "recruitment", title: format!("New candidate registration {number}"), link: format!("/app/r/candidates/{id}"), permission: Some("candidate.update"), users: vec![], branch: head, key: format!("candidate:{id}") }).await?;
    tx.commit().await?;
    let t = issue_token(&app, user, "verify_email", 48).await?;
    mail::queue_secret(&app, org, &email, "verify_email", json!({"name": v["full_name"], "link": format!("{}/portal/verify#{t}", app.cfg.public_url)})).await?;
    Ok(StatusCode::ACCEPTED)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenOnly { token: String }
async fn verify_email(State(app): State<App>, headers: HeaderMap, Json(b): Json<TokenOnly>) -> Result<StatusCode> {
    check_origin(&app.cfg, &headers)?;
    app.limit(&format!("token-ip:{}", req().ip), 20, 3600).await?;
    let (id, org, _, name) = spend_token(&app, &b.token, "verify_email").await?;
    sqlx::query("update users set status = 'active' where id = $1 and status = 'invited'").bind(id).execute(&app.sys).await?;
    audit_system(&app, Some(org), Some((id, name)), "user.activate", "ok", json!({"portal": true})).await;
    Ok(StatusCode::NO_CONTENT)
}
