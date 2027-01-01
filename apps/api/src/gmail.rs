//! Read-only Gmail connection. The list (sender, subject, short preview) is stored for search; message
//! bodies are fetched when someone opens a conversation and are never stored. A mailbox belongs to the
//! person who connected it.
use crate::{crypto, ctx::*, error::{Error, Result, conflict}, rows};
use axum::{Json, Router, extract::{Path, Query, State}, http::{HeaderMap, HeaderValue, StatusCode}, response::{IntoResponse, Redirect, Response}, routing::{delete, get, post}};
use anyhow::Context;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new().route("/mailboxes", get(list)).route("/mailboxes/connect", get(connect)).route("/mailboxes/callback", get(callback)).route("/mailboxes/{id}", delete(disconnect)).route("/mailboxes/{id}/sync", post(sync_now)).route("/mailboxes/{id}/threads", get(threads)).route("/mailboxes/{id}/threads/{thread}", get(thread)).route("/mailboxes/{id}/threads/{thread}/link", post(link))
}
const SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";

async fn own(tx: &mut Tx, a: &Auth, id: Uuid) -> Result<()> {
    a.require("email.view")?;
    let ok: Option<i32> = sqlx::query_scalar("select 1 from mailboxes where id = $1 and user_id = $2").bind(id).bind(a.user).fetch_optional(&mut **tx).await?;
    ok.map(|_| ()).ok_or(Error::NotFound)
}
async fn list(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("email.view")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"available": app.cfg.gmail.is_some(), "items": rows!(&mut tx, "select id, address, status, error, synced_at, (select count(*) from email_messages m where m.mailbox_id = b.id) as messages from mailboxes b where user_id = $1 order by address", a.user)?})))
}
async fn connect(State(app): State<App>, a: Auth) -> Result<Response> {
    a.require("email.connect")?; a.require_step_up()?;
    let (client, _) = app.cfg.gmail.as_ref().ok_or_else(|| Error::Conflict("Gmail is not set up on this server".into()))?;
    let (state, verifier) = (crypto::token(), crypto::token());
    sqlx::query("insert into auth_challenges (user_id, kind, token_hash, data, expires_at) values ($1,'gmail',$2,$3, now() + interval '10 minutes')").bind(a.user).bind(crypto::sha256(state.as_bytes())).bind(json!({"verifier": crypto::seal(&app.cfg, "gmail", &verifier)?})).execute(&app.sys).await?;
    let mut u = url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth").map_err(anyhow::Error::from)?;
    u.query_pairs_mut().append_pair("response_type", "code").append_pair("client_id", client).append_pair("redirect_uri", &format!("{}/api/v1/mailboxes/callback", app.cfg.public_url)).append_pair("scope", SCOPE).append_pair("access_type", "offline").append_pair("prompt", "consent").append_pair("state", &state).append_pair("code_challenge", &URL_SAFE_NO_PAD.encode(crypto::sha256(verifier.as_bytes()))).append_pair("code_challenge_method", "S256");
    let mut r = Redirect::to(u.as_str()).into_response();
    r.headers_mut().insert("set-cookie", HeaderValue::from_str(&format!("erp_gmail={state}; Path=/api/v1/mailboxes; HttpOnly; SameSite=Lax; Max-Age=600{}", if app.cfg.production { "; Secure" } else { "" })).map_err(anyhow::Error::from)?);
    Ok(r)
}
#[derive(Deserialize)]
struct Callback { #[serde(default)] code: String, #[serde(default)] state: String }
async fn callback(State(app): State<App>, a: Auth, headers: HeaderMap, Query(q): Query<Callback>) -> Response {
    let to = match finish(&app, &a, &headers, q).await { Ok(()) => "connected=1", Err(e) => { tracing::warn!(error = ?e, "gmail connection failed"); "error=connection_failed" } };
    Redirect::to(&format!("{}/app/email?{to}", app.cfg.public_url)).into_response()
}
async fn finish(app: &App, a: &Auth, headers: &HeaderMap, q: Callback) -> Result<()> {
    a.require("email.connect")?;
    let (client, secret) = app.cfg.gmail.as_ref().ok_or(Error::NotFound)?;
    if q.state.is_empty() || cookie(headers, "erp_gmail").as_deref() != Some(q.state.as_str()) { return conflict("state mismatch"); }
    let data: Value = sqlx::query_scalar("update auth_challenges set used_at = now() where token_hash = $1 and kind = 'gmail' and user_id = $2 and used_at is null and expires_at > now() returning data").bind(crypto::sha256(q.state.as_bytes())).bind(a.user).fetch_one(&app.sys).await?;
    let verifier = crypto::open(&app.cfg, "gmail", data["verifier"].as_str().unwrap_or_default())?;
    let t: Value = post_form(app, &[("grant_type", "authorization_code"), ("code", &q.code), ("redirect_uri", &format!("{}/api/v1/mailboxes/callback", app.cfg.public_url)), ("client_id", client), ("client_secret", secret), ("code_verifier", &verifier)]).await?;
    let refresh = t["refresh_token"].as_str().context("Google did not return a refresh token")?;
    if !t["scope"].as_str().unwrap_or_default().split(' ').any(|s| s == SCOPE) { return conflict("the permission to read was not given"); }
    let me = call(app, t["access_token"].as_str().unwrap_or_default(), "profile", &[]).await?;
    let address = me["emailAddress"].as_str().context("no address")?;
    let id = Uuid::new_v4();
    let mut tx = app.tx(a.org).await?;
    sqlx::query("delete from mailboxes where user_id = $1 and address = $2").bind(a.user).bind(address).execute(&mut *tx).await?;
    sqlx::query("insert into mailboxes (id, org_id, user_id, address, token_enc) values ($1,$2,$3,$4,$5)").bind(id).bind(a.org).bind(a.user).bind(address).bind(crypto::seal(&app.cfg, &format!("mailbox:{id}"), refresh)?).execute(&mut *tx).await?;
    enqueue(&mut tx, a.org, "mailbox_sync", json!({"id": id}), None).await?;
    audit(&mut tx, a, "integration.connect", "mailboxes", Some(id), json!({"kind": "gmail"})).await?;
    tx.commit().await?;
    Ok(())
}
async fn post_form(app: &App, form: &[(&str, &str)]) -> anyhow::Result<Value> { Ok(app.http.post(&app.cfg.google_token_url).form(form).send().await?.error_for_status()?.json().await?) }
async fn call(app: &App, token: &str, path: &str, query: &[(&str, &str)]) -> anyhow::Result<Value> {
    Ok(app.http.get(format!("{}/gmail/v1/users/me/{path}", app.cfg.gmail_api)).query(query).bearer_auth(token).send().await?.error_for_status()?.json().await?)
}
async fn access_token(app: &App, id: Uuid) -> anyhow::Result<String> {
    let (client, secret) = app.cfg.gmail.as_ref().context("Gmail is not set up")?;
    let enc: String = sqlx::query_scalar("select token_enc from mailboxes where id = $1").bind(id).fetch_one(&app.sys).await?;
    let refresh = crypto::open(&app.cfg, &format!("mailbox:{id}"), &enc)?;
    let t = post_form(app, &[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", client), ("client_secret", secret)]).await?;
    Ok(t["access_token"].as_str().context("no access token")?.to_string())
}
async fn disconnect(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    own(&mut tx, &a, id).await?;
    let enc: String = sqlx::query_scalar("select token_enc from mailboxes where id = $1").bind(id).fetch_one(&mut *tx).await?;
    sqlx::query("delete from mailboxes where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "integration.disconnect", "mailboxes", Some(id), json!({"kind": "gmail"})).await?;
    tx.commit().await?;
    // The copy here is gone already. Revoking at Google is attempted as well, and logged if it fails.
    let token = crypto::open(&app.cfg, &format!("mailbox:{id}"), &enc)?;
    let url = app.cfg.google_token_url.replace("/token", "/revoke");
    if let Err(e) = app.http.post(url).form(&[("token", token.as_str())]).send().await.and_then(reqwest::Response::error_for_status) { tracing::warn!(error = ?e.without_url(), "the Google permission could not be revoked"); }
    Ok(StatusCode::NO_CONTENT)
}
async fn sync_now(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    app.limit(&format!("mail-sync:{id}"), 10, 600).await?;
    let mut tx = app.tx(a.org).await?;
    own(&mut tx, &a, id).await?;
    enqueue(&mut tx, a.org, "mailbox_sync", json!({"id": id}), None).await?;
    tx.commit().await?;
    Ok(StatusCode::ACCEPTED)
}

/// First run: the last 30 days. Later runs: only what changed since the stored position.
pub async fn sync(app: &App, id: Uuid) -> anyhow::Result<()> {
    let r = sync_inner(app, id).await;
    let text = r.as_ref().err().map(|e| if e.to_string().contains("400") || e.to_string().contains("401") { "Google no longer accepts this connection. Connect the mailbox again".to_string() } else { "The last check for new messages failed".into() });
    sqlx::query("update mailboxes set status = case when $2::text like '%again' then 'disconnected' else status end, error = $2, synced_at = case when $2::text is null then now() else synced_at end where id = $1").bind(id).bind(text).execute(&app.sys).await?;
    r
}
async fn sync_inner(app: &App, id: Uuid) -> anyhow::Result<()> {
    let (org, since): (Uuid, Option<String>) = sqlx::query_as("select org_id, history_id from mailboxes where id = $1").bind(id).fetch_one(&app.sys).await?;
    let token = access_token(app, id).await?;
    let position = call(app, &token, "profile", &[]).await?["historyId"].as_str().map(String::from);
    let mut ids: Vec<String> = Vec::new();
    let mut full = since.is_none();
    if let Some(s) = &since {
        let mut page = String::new();
        loop {
            match call(app, &token, "history", &[("startHistoryId", s), ("maxResults", "500"), ("pageToken", &page)]).await {
                Ok(h) => {
                    for x in h["history"].as_array().into_iter().flatten() {
                        for k in ["messagesAdded", "labelsAdded", "labelsRemoved"] { ids.extend(x[k].as_array().into_iter().flatten().filter_map(|m| m["message"]["id"].as_str().map(String::from))); }
                        for m in x["messagesDeleted"].as_array().into_iter().flatten() { sqlx::query("delete from email_messages where mailbox_id = $1 and remote_id = $2").bind(id).bind(m["message"]["id"].as_str()).execute(&app.sys).await?; }
                    }
                    match h["nextPageToken"].as_str() { Some(p) => page = p.into(), None => break }
                }
                // Google forgets old positions. Starting over is the documented answer.
                Err(e) if e.to_string().contains("404") => { full = true; break; }
                Err(e) => return Err(e),
            }
        }
    }
    if full {
        let mut page = String::new();
        while ids.len() < 1000 {
            let l = call(app, &token, "messages", &[("maxResults", "100"), ("q", "newer_than:30d"), ("pageToken", &page)]).await?;
            ids.extend(l["messages"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(String::from)));
            match l["nextPageToken"].as_str() { Some(p) => page = p.into(), None => break }
        }
    }
    ids.sort(); ids.dedup();
    for mid in ids {
        let m = match call(app, &token, &format!("messages/{mid}"), &[("format", "metadata")]).await { Ok(m) => m, Err(e) if e.to_string().contains("404") => continue, Err(e) => return Err(e) };
        let h = |n: &str| m["payload"]["headers"].as_array().into_iter().flatten().find(|x| x["name"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(n))).and_then(|x| x["value"].as_str()).map(|s| s.chars().take(500).collect::<String>());
        let labels: Vec<&str> = m["labelIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let at = m["internalDate"].as_str().and_then(|s| s.parse().ok()).and_then(chrono::DateTime::from_timestamp_millis);
        let mixed = m["payload"]["mimeType"].as_str() == Some("multipart/mixed");
        sqlx::query("insert into email_messages (org_id, mailbox_id, remote_id, thread_id, from_address, to_address, subject, snippet, labels, has_attachments, sent_at) values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) on conflict (mailbox_id, remote_id) do update set labels = excluded.labels").bind(org).bind(id).bind(&mid).bind(m["threadId"].as_str()).bind(h("From")).bind(h("To")).bind(h("Subject")).bind(m["snippet"].as_str()).bind(labels).bind(mixed).bind(at).execute(&app.sys).await?;
    }
    sqlx::query("update mailboxes set history_id = $2 where id = $1").bind(id).bind(position).execute(&app.sys).await?;
    Ok(())
}

#[derive(Deserialize)]
struct ThreadQ { #[serde(default)] q: String, label: Option<String>, #[serde(default)] page: i64 }
async fn threads(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Query(q): Query<ThreadQ>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    own(&mut tx, &a, id).await?;
    let page = q.page.clamp(1, 1000);
    let items = rows!(&mut tx, "select distinct on (m.thread_id) m.thread_id, m.from_address, m.subject, m.snippet, m.labels, m.has_attachments, m.sent_at, m.subject_type, m.subject_id, 'UNREAD' = any(m.labels) as unread, (select count(*) from email_messages n where n.mailbox_id = m.mailbox_id and n.thread_id = m.thread_id) as messages from email_messages m where m.mailbox_id = $1 and ($2 = '' or m.subject ilike '%' || $2 || '%' or m.from_address ilike '%' || $2 || '%' or m.snippet ilike '%' || $2 || '%') and ($3::text is null or $3 = any(m.labels)) order by m.thread_id, m.sent_at desc", id, q.q.trim(), q.label.filter(|l| !l.is_empty()))?;
    let mut items = items;
    items.sort_by(|a, b| b["sent_at"].as_str().cmp(&a["sent_at"].as_str()));
    let total = items.len();
    let items: Vec<Value> = items.into_iter().skip((page as usize - 1) * 40).take(40).collect();
    let labels = rows!(&mut tx, "select l as label, count(*) as count from email_messages, unnest(labels) l where mailbox_id = $1 group by 1 order by 2 desc limit 30", id)?;
    Ok(Json(json!({"items": items, "total": total, "page": page, "pageSize": 40, "labels": labels})))
}
fn part(p: &Value, want: &str, out: &mut Option<String>, files: &mut Vec<Value>) {
    if let Some(n) = p["filename"].as_str().filter(|n| !n.is_empty()) { files.push(json!({"name": n, "size": p["body"]["size"]})); }
    else if out.is_none() && p["mimeType"].as_str() == Some(want) && let Some(d) = p["body"]["data"].as_str() && let Ok(b) = URL_SAFE_NO_PAD.decode(d.trim_end_matches('=')) { *out = Some(String::from_utf8_lossy(&b).into_owned()); }
    for x in p["parts"].as_array().into_iter().flatten() { part(x, want, out, files); }
}
/// HTML mail is shown as text, so nothing in it can load, track or run.
pub fn plain(html: &str) -> String {
    let (mut out, mut rest) = (String::new(), html);
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let low: String = tail.chars().take(10).collect::<String>().to_lowercase();
        let skip = ["script", "style", "head", "title"].iter().find(|t| low[1..].starts_with(**t) && !low[1 + t.len()..].starts_with(|c: char| c.is_ascii_alphanumeric()));
        if let Some(t) = skip { let end = tail.to_ascii_lowercase().find(&format!("</{t}")).unwrap_or(tail.len()); rest = tail[end..].split_once('>').map_or("", |x| x.1); continue; }
        if ["<br", "<p", "</p", "<div", "</tr", "<li", "<h1", "<h2", "<h3"].iter().any(|t| low.starts_with(t)) && !out.ends_with("\n\n") { out.push('\n'); }
        rest = tail.split_once('>').map_or("", |x| x.1);
    }
    out.push_str(rest);
    for (a, b) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] { out = out.replace(a, b); }
    out.lines().map(str::trim).fold(String::new(), |acc, l| if l.is_empty() && acc.ends_with("\n\n") { acc } else { acc + l + "\n" }).trim().to_string()
}
async fn thread(State(app): State<App>, a: Auth, Path((id, thread)): Path<(Uuid, String)>) -> Result<Json<Value>> {
    if thread.len() > 40 || !thread.chars().all(|c| c.is_ascii_alphanumeric()) { return Err(Error::NotFound); }
    let mut tx = app.tx(a.org).await?;
    own(&mut tx, &a, id).await?;
    let known: i64 = sqlx::query_scalar("select count(*) from email_messages where mailbox_id = $1 and thread_id = $2").bind(id).bind(&thread).fetch_one(&mut *tx).await?;
    if known == 0 { return Err(Error::NotFound); }
    audit(&mut tx, &a, "email.open", "mailboxes", Some(id), json!({"thread": thread})).await?;
    tx.commit().await?;
    let load = async { let t = access_token(&app, id).await?; call(&app, &t, &format!("threads/{thread}"), &[("format", "full")]).await };
    let t = load.await.map_err(|e| { tracing::warn!(error = ?e, "gmail thread could not be loaded"); Error::Conflict("Google did not return this conversation. Try again or connect the mailbox again".into()) })?;
    let items: Vec<Value> = t["messages"].as_array().into_iter().flatten().map(|m| {
        let h = |n: &str| m["payload"]["headers"].as_array().into_iter().flatten().find(|x| x["name"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(n))).map_or(Value::Null, |x| x["value"].clone());
        let (mut text, mut html, mut files) = (None, None, Vec::new());
        part(&m["payload"], "text/plain", &mut text, &mut files);
        if text.is_none() { part(&m["payload"], "text/html", &mut html, &mut Vec::new()); }
        json!({"id": m["id"], "from": h("From"), "to": h("To"), "cc": h("Cc"), "subject": h("Subject"), "sentAt": m["internalDate"].as_str().and_then(|s| s.parse().ok()).and_then(chrono::DateTime::from_timestamp_millis), "text": text.or_else(|| html.map(|h| plain(&h))).unwrap_or_default(), "attachments": files})
    }).collect();
    Ok(Json(json!({"messages": items})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Link { subject_type: Option<String>, subject_id: Option<Uuid> }
async fn link(State(app): State<App>, a: Auth, Path((id, thread)): Path<(Uuid, String)>, Json(b): Json<Link>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    own(&mut tx, &a, id).await?;
    if let (Some(t), Some(s)) = (&b.subject_type, b.subject_id) { let table = match t.as_str() { "candidates" => "candidates", "employers" => "employers", "demands" => "demands", "applications" => "applications", _ => return Err(Error::NotFound) }; visible(&mut tx, &a, &format!("{}.view", table.trim_end_matches('s')), table, s).await?; } else if b.subject_type.is_some() != b.subject_id.is_some() { return Err(Error::NotFound); }
    let n = sqlx::query("update email_messages set subject_type = $3, subject_id = $4 where mailbox_id = $1 and thread_id = $2").bind(id).bind(&thread).bind(&b.subject_type).bind(b.subject_id).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return Err(Error::NotFound); }
    audit(&mut tx, &a, "email.link", "mailboxes", Some(id), json!({"thread": thread, "to": b.subject_type, "id": b.subject_id})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn html_mail_becomes_harmless_text() {
        let t = plain("<html><head><title>x</title></head><body><p>Dear team,</p><script>alert(1)</script><style>p{}</style><p>Salary &amp; visa &lt;ok&gt;<br>Regards</p><img src=http://t/x></body>");
        assert_eq!(t, "Dear team,\n\nSalary & visa <ok>\nRegards");
        assert!(!plain("<scr<script>ipt>x</script>").contains("<script"));
        assert_eq!(plain("नमस्ते <b>सीता</b> <é"), "नमस्ते सीता");
    }
}
