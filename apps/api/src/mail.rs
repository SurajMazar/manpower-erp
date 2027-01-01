//! Outgoing email: templates, SMTP settings and delivery. Message variables that carry links or codes
//! are encrypted while they wait in the queue.
use crate::{crypto, ctx::*, error::{Error, Result, field}};
use axum::{Json, Router, extract::State, routing::get};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::Mailbox, transport::smtp::{authentication::Credentials, client::{Tls, TlsParameters}}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

/// Built-in texts. An organization can replace any of them with an email template record.
pub const TEMPLATES: &[(&str, &str, &str)] = &[
    ("staff_invitation", "Your account is ready to activate", "Hello {{name}},\n\nAn account was created for you. Choose your password here:\n{{link}}\n\nThe link works once and expires in 72 hours."),
    ("password_reset", "Reset your password", "Hello {{name}},\n\nChoose a new password here:\n{{link}}\n\nThe link works once and expires in one hour. If you did not ask for this, ignore this message."),
    ("password_changed", "Your password was changed", "Hello {{name}},\n\nThe password of your account was changed. If this was not you, contact your administrator now."),
    ("verify_email", "Confirm your email address", "Hello {{name}},\n\nConfirm your email address to start using the candidate portal:\n{{link}}"),
    ("already_registered", "You already have an account", "Hello {{name}},\n\nSomeone tried to register with this email address. You already have an account. If you forgot your password, reset it here:\n{{link}}"),
    ("sign_in_code", "Your sign-in code", "Hello {{name}},\n\nYour sign-in code is {{reference}}. It expires in 10 minutes. Nobody from the office will ever ask you for it."),
    ("new_sign_in", "New sign-in to your account", "Hello {{name}},\n\nYour account was used from a new device: {{reference}}. If this was not you, change your password and contact your administrator."),
    ("mfa_reset", "Your second factor was removed", "Hello {{name}},\n\nAn administrator removed the second factor of your account. You will set up a new one at the next sign-in."),
    ("notification", "{{reference}}", "Hello {{name}},\n\n{{reference}}\n\nOpen it here: {{link}}"),
    ("test", "Test message", "Email delivery from your ERP works."),
];

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Smtp { pub host: String, pub port: u16, #[serde(default)] pub username: String, pub tls: String, pub sender_name: String, pub sender_email: String }

pub fn routes() -> Router<App> { Router::new().route("/settings/smtp", get(read).put(save).delete(remove)).route("/settings/smtp/test", axum::routing::post(test)) }

pub async fn configured(app: &App, org: Uuid) -> Result<bool> { Ok(sqlx::query_scalar("select exists(select 1 from settings where org_id = $1 and key = 'smtp')").bind(org).fetch_one(&app.sys).await?) }

/// Queues a message whose variables must not be readable in the database.
pub async fn queue_secret(app: &App, org: Uuid, to: &str, event: &str, vars: Value) -> Result<()> {
    if !configured(app, org).await? { tracing::warn!(event, "email not sent: no email server is configured"); return Ok(()); }
    let sealed = crypto::seal(&app.cfg, "mail", &json!({"to": to, "vars": vars}).to_string())?;
    sqlx::query("insert into jobs (org_id, kind, payload) values ($1,'email',$2)").bind(org).bind(json!({"event": event, "sealed": sealed})).execute(&app.sys).await?;
    Ok(())
}
fn fill(text: &str, vars: &Value) -> String {
    ["name", "reference", "link"].iter().fold(text.to_string(), |t, k| t.replace(&format!("{{{{{k}}}}}"), vars[*k].as_str().unwrap_or_default()))
}
fn transport(s: &Smtp, password: &str) -> anyhow::Result<AsyncSmtpTransport<Tokio1Executor>> {
    let tls = TlsParameters::new(s.host.clone())?;
    let mut b = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&s.host).port(s.port).timeout(Some(std::time::Duration::from_secs(15))).tls(match s.tls.as_str() { "tls" => Tls::Wrapper(tls), "starttls" => Tls::Required(tls), _ => Tls::None });
    if !s.username.is_empty() { b = b.credentials(Credentials::new(s.username.clone(), password.to_string())); }
    Ok(b.build())
}
async fn load(app: &App, org: Uuid) -> anyhow::Result<(Smtp, String)> {
    let v: Value = sqlx::query_scalar("select value from settings where org_id = $1 and key = 'smtp'").bind(org).fetch_optional(&app.sys).await?.ok_or_else(|| anyhow::anyhow!("no email server is configured"))?;
    let enc: Option<String> = sqlx::query_scalar("select value_enc from secrets where org_id = $1 and key = 'smtp'").bind(org).fetch_optional(&app.sys).await?;
    let pw = match enc { Some(e) => crypto::open(&app.cfg, &format!("secret:{org}:smtp"), &e)?, None => String::new() };
    Ok((serde_json::from_value(v)?, pw))
}
pub async fn deliver(app: &App, org: Uuid, event: &str, sealed: &str) -> anyhow::Result<()> {
    let p: Value = serde_json::from_str(&crypto::open(&app.cfg, "mail", sealed)?)?;
    let to = p["to"].as_str().unwrap_or_default();
    let (smtp, pw) = load(app, org).await?;
    let locale: Option<String> = sqlx::query_scalar("select locale from users where email = $1").bind(to).fetch_optional(&app.sys).await?;
    let own: Option<(String, String)> = sqlx::query_as("select subject, body from email_templates where org_id = $1 and event = $2 and archived_at is null order by language = $3 desc, language = 'en' desc limit 1").bind(org).bind(event).bind(locale.as_deref().unwrap_or("en")).fetch_optional(&app.sys).await?;
    let (subject, body) = own.or_else(|| TEMPLATES.iter().find(|t| t.0 == event).map(|t| (t.1.to_string(), t.2.to_string()))).ok_or_else(|| anyhow::anyhow!("unknown email {event}"))?;
    let subject = fill(&subject, &p["vars"]).replace(['\r', '\n'], " ");
    let msg = Message::builder().from(Mailbox::new(Some(smtp.sender_name.clone()), smtp.sender_email.parse()?)).to(to.parse()?).subject(&subject).body(fill(&body, &p["vars"]))?;
    let sent = transport(&smtp, &pw)?.send(msg).await;
    sqlx::query("insert into outgoing_emails (org_id, event, recipient, subject, status, error, sent_at) values ($1,$2,$3,$4,$5,$6, case when $5 = 'sent' then now() end)").bind(org).bind(event).bind(to).bind(if event == "notification" { subject.as_str() } else { event }).bind(if sent.is_ok() { "sent" } else { "failed" }).bind(sent.as_ref().err().map(ToString::to_string)).execute(&app.sys).await?;
    sent?;
    Ok(())
}

async fn read(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("integration.manage")?;
    let mut tx = app.tx(a.org).await?;
    let v = setting(&mut tx, a.org, "smtp").await?;
    let has: bool = sqlx::query_scalar("select exists(select 1 from secrets where key = 'smtp')").fetch_one(&mut *tx).await?;
    Ok(Json(json!({"settings": v, "hasPassword": has})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save { settings: Smtp, #[serde(default)] password: Option<String> }
async fn save(State(app): State<App>, a: Auth, Json(b): Json<Save>) -> Result<axum::http::StatusCode> {
    a.require("integration.manage")?; a.require_step_up()?;
    let s = &b.settings;
    if !["tls", "starttls", "none"].contains(&s.tls.as_str()) { return field("tls", "Choose TLS, STARTTLS or none"); }
    if s.tls == "none" && app.cfg.production { return field("tls", "Unencrypted email is not allowed here"); }
    if s.host.is_empty() || s.host.len() > 253 || !s.host.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)) { return field("host", "Enter a server name such as smtp.example.com"); }
    if app.cfg.production && !crate::net::is_public_host(&s.host).await { return field("host", "This server is on a private network"); }
    if s.sender_email.parse::<lettre::Address>().is_err() { return field("senderEmail", "Enter an email address"); }
    let mut tx = app.tx(a.org).await?;
    put_setting(&mut tx, &a, "smtp", &serde_json::to_value(s)?).await?;
    if let Some(p) = b.password.filter(|p| !p.is_empty()) { put_secret(&app, &mut tx, &a, "smtp", &p).await?; }
    audit(&mut tx, &a, "integration.update", "settings", None, json!({"key": "smtp", "host": s.host})).await?;
    tx.commit().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
async fn remove(State(app): State<App>, a: Auth) -> Result<axum::http::StatusCode> {
    a.require("integration.manage")?; a.require_step_up()?;
    let mut tx = app.tx(a.org).await?;
    sqlx::query("delete from settings where key = 'smtp'").execute(&mut *tx).await?;
    sqlx::query("delete from secrets where key = 'smtp'").execute(&mut *tx).await?;
    audit(&mut tx, &a, "integration.disconnect", "settings", None, json!({"key": "smtp"})).await?;
    tx.commit().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
/// Sends a test message to the signed-in administrator, never to an address from the request.
async fn test(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("integration.manage")?;
    app.limit(&format!("smtp-test:{}", a.org), 10, 600).await?;
    let sealed = crypto::seal(&app.cfg, "mail", &json!({"to": a.email, "vars": {}}).to_string())?;
    match deliver(&app, a.org, "test", &sealed).await {
        Ok(()) => Ok(Json(json!({"ok": true, "message": format!("A test message was sent to {}", a.email)}))),
        Err(e) => { tracing::warn!(error = ?e, "smtp test failed"); Err(Error::Bad("The message could not be sent. Check the server, port, encryption and sign-in details".into())) }
    }
}
pub async fn put_setting(tx: &mut Tx, a: &Auth, key: &str, v: &Value) -> Result<()> {
    sqlx::query("insert into settings (org_id, key, value, updated_by) values ($1,$2,$3,$4) on conflict (org_id, key) do update set value = excluded.value, updated_by = excluded.updated_by, updated_at = now()").bind(a.org).bind(key).bind(v).bind(a.user).execute(&mut **tx).await?;
    Ok(())
}
pub async fn put_secret(app: &App, tx: &mut Tx, a: &Auth, key: &str, plain: &str) -> Result<()> {
    let enc = crypto::seal(&app.cfg, &format!("secret:{}:{key}", a.org), plain)?;
    sqlx::query("insert into secrets (org_id, key, value_enc, updated_by) values ($1,$2,$3,$4) on conflict (org_id, key) do update set value_enc = excluded.value_enc, updated_by = excluded.updated_by, updated_at = now()").bind(a.org).bind(key).bind(enc).bind(a.user).execute(&mut **tx).await?;
    Ok(())
}
