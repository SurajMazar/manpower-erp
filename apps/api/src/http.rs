//! The HTTP surface: all routes, and the layers every request passes through.
use crate::{ctx::*, error::{DeniedMark, Error}, *};
use axum::{Json, Router, body::Body, extract::{ConnectInfo, DefaultBodyLimit, Request, State}, http::{HeaderValue, StatusCode}, middleware::{self, Next}, response::{IntoResponse, Response}, routing::get};
use serde_json::json;
use std::{net::SocketAddr, time::{Duration, Instant}};

pub fn router(app: App) -> Router {
    let big = || DefaultBodyLimit::max(27 * 1024 * 1024);
    let v1 = Router::new().merge(auth::routes()).merge(users::routes()).merge(documents::routes().layer(big())).merge(passports::routes()).merge(demands::routes()).merge(applications::routes()).merge(accounting::routes()).merge(reports::routes()).merge(jobs::routes()).merge(settings::routes()).merge(mail::routes()).merge(storage::routes()).merge(gmail::routes()).merge(portal::routes()).merge(engine::routes().layer(DefaultBodyLimit::max(8 * 1024 * 1024)))
        .fallback(|| async { Error::NotFound });
    Router::new().nest("/api/v1", v1).route("/healthz", get(|| async { "ok" })).route("/readyz", get(ready)).fallback(|| async { Error::NotFound })
        .layer(tower_http::catch_panic::CatchPanicLayer::custom(|_: Box<dyn std::any::Any + Send>| Error::Internal(anyhow::anyhow!("a handler panicked")).into_response()))
        .layer(tower_http::timeout::TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(60)))
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024)).layer(middleware::from_fn_with_state(app.clone(), envelope)).with_state(app)
}
async fn ready(State(app): State<App>) -> Response {
    let db = sqlx::query("select 1").execute(&app.pool).await.is_ok();
    let cache = redis::cmd("PING").query_async::<String>(&mut app.redis.clone()).await.is_ok();
    (if db && cache { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE }, Json(json!({"database": db, "redis": cache}))).into_response()
}
/// Only a proxy on a private address is believed about the client's address, and only its own (last) entry.
fn client_ip(r: &Request) -> String {
    let peer = r.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    let said = r.headers().get_all("x-forwarded-for").iter().next_back().and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit(',').next()).and_then(|v| v.trim().parse::<std::net::IpAddr>().ok());
    match (peer, said) { (Some(p), Some(s)) if !net::is_public(p) => s.to_string(), (Some(p), _) => p.to_string(), _ => "unknown".into() }
}
/// Gives the request an id, logs its outcome without query strings or bodies, records refusals in the
/// audit log and adds the security headers.
async fn envelope(State(app): State<App>, r: Request<Body>, next: Next) -> Response {
    let info = ReqInfo { id: uuid::Uuid::new_v4().to_string(), ip: client_ip(&r), agent: r.headers().get("user-agent").and_then(|v| v.to_str().ok()).unwrap_or_default().chars().take(300).collect(), ..ReqInfo::default() };
    let (method, path, begin) = (r.method().clone(), r.uri().path().to_string(), Instant::now());
    // Links carry a token in the path, which must not end up in the log.
    let shown = ["/api/v1/files/", "/api/v1/exports/file/"].iter().find(|p| path.starts_with(**p)).map_or(path.clone(), |p| format!("{p}…"));
    REQ.scope(info.clone(), async move {
        let mut res = next.run(r).await;
        let actor = info.actor.lock().ok().and_then(|a| a.clone());
        tracing::info!(request_id = info.id, %method, path = shown, status = res.status().as_u16(), ms = begin.elapsed().as_millis() as u64, user = actor.as_ref().map(|a| a.1.to_string()), "request");
        if let Some(d) = res.extensions().get::<DeniedMark>().cloned() { audit_system(&app, actor.as_ref().map(|a| a.0), actor.map(|a| (a.1, a.2)), "access.denied", "denied", json!({"permission": d.0, "method": method.as_str(), "path": shown})).await; }
        let h = res.headers_mut();
        if let Ok(v) = HeaderValue::from_str(&info.id) { h.insert("x-request-id", v); }
        for (k, v) in [("x-content-type-options", "nosniff"), ("x-frame-options", "SAMEORIGIN"), ("referrer-policy", "no-referrer"), ("cross-origin-resource-policy", "same-origin"), ("content-security-policy", "default-src 'none'; frame-ancestors 'self'"), ("cache-control", "no-store")] { if !h.contains_key(k) { h.insert(k, HeaderValue::from_static(v)); } }
        if app.cfg.production { h.insert("strict-transport-security", HeaderValue::from_static("max-age=63072000; includeSubDomains")); }
        res
    }).await
}
