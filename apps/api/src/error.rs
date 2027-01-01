//! One error type for every handler. Internal causes are logged with the request id, never returned.
use axum::{Json, http::StatusCode, response::{IntoResponse, Response}};
use erp_domain::fields::Errors;
use serde_json::json;

#[derive(Debug)]
pub enum Error {
    Bad(String),
    Fields(Errors),
    Unauthorized(&'static str),
    Denied(String),
    NotFound,
    Conflict(String),
    /// A specific code the web app reacts to, such as asking for a second factor.
    Code(StatusCode, &'static str, String),
    Rate(u64),
    Internal(anyhow::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

/// Marks a response as an authorization failure so that the audit layer records it.
#[derive(Clone)]
pub struct DeniedMark(pub String);

pub fn bad<T>(m: impl Into<String>) -> Result<T> { Err(Error::Bad(m.into())) }
pub fn conflict<T>(m: impl Into<String>) -> Result<T> { Err(Error::Conflict(m.into())) }
pub fn field<T>(name: &str, m: impl Into<String>) -> Result<T> { Err(Error::Fields(Errors::from([(name.to_string(), m.into())]))) }

impl From<anyhow::Error> for Error { fn from(e: anyhow::Error) -> Self { Self::Internal(e) } }
impl From<redis::RedisError> for Error { fn from(e: redis::RedisError) -> Self { Self::Internal(e.into()) } }
impl From<serde_json::Error> for Error { fn from(e: serde_json::Error) -> Self { Self::Internal(e.into()) } }
impl From<std::io::Error> for Error { fn from(e: std::io::Error) -> Self { Self::Internal(e.into()) } }

fn unique_message(constraint: &str) -> &'static str {
    match constraint {
        "passport_number_unique" => "This passport number is already registered",
        "lt_number_unique" => "This LT number is already recorded for the same authority",
        "one_live_application" => "This candidate already has an active application for the vacancy",
        "one_open_approval" => "This demand already has an open or approved submission",
        "one_open_dispatch" => "This passport already has an open dispatch",
        "one_pending_move" => "A move is already waiting for approval",
        "one_live_travel" => "This application already has an active travel record",
        "one_posting_per_source" => "This transaction is already posted",
        "one_reversal" => "This voucher is already reversed",
        "users_email_key" => "An account with this email address already exists",
        "one_draft_version" => "This workflow already has a draft",
        _ => "A record with the same details already exists",
    }
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        let Some(db) = e.as_database_error() else {
            return if matches!(e, sqlx::Error::RowNotFound) { Self::NotFound } else { Self::Internal(e.into()) };
        };
        // Messages raised by our own triggers look like "area: sentence" and are safe to show.
        let own = ["custody: ", "ledger: ", "workflow: ", "document: "].iter().find_map(|p| db.message().strip_prefix(p)).map(|m| {
            let mut c = m.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        });
        match (db.code().as_deref(), own) {
            (_, Some(m)) => Self::Conflict(m),
            (Some("23505"), _) => Self::Conflict(unique_message(db.constraint().unwrap_or_default()).into()),
            (Some("23503"), _) => Self::Bad("A linked record does not exist or is still in use".into()),
            (Some("23P01"), _) => Self::Conflict("The dates overlap an existing entry".into()),
            (Some("23514"), _) => Self::Bad("The values do not fit together. Check dates, amounts and status".into()),
            (Some("42501"), _) if db.message().starts_with("cross_org") => Self::NotFound,
            (Some("40001" | "40P01"), _) => Self::Conflict("Someone else changed this at the same time. Try again".into()),
            _ => Self::Internal(e.into()),
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code, message, fields) = match self {
            Self::Bad(m) => (StatusCode::BAD_REQUEST, "bad_request", m, None),
            Self::Fields(f) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid_fields", "Check the highlighted fields".into(), Some(f)),
            Self::Unauthorized(m) => (StatusCode::UNAUTHORIZED, "unauthorized", m.into(), None),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found", "This record does not exist or you cannot see it".into(), None),
            Self::Conflict(m) => (StatusCode::CONFLICT, "conflict", m, None),
            Self::Code(s, c, m) => (s, c, m, None),
            Self::Rate(s) => {
                let mut r = (StatusCode::TOO_MANY_REQUESTS, Json(json!({"code": "too_many_requests", "message": format!("Too many attempts. Try again in {s} seconds"), "requestId": crate::ctx::request_id()}))).into_response();
                if let Ok(v) = s.to_string().parse() { r.headers_mut().insert("retry-after", v); }
                return r;
            }
            Self::Denied(p) => {
                let mut r = (StatusCode::FORBIDDEN, Json(json!({"code": "forbidden", "message": "You do not have permission to do this", "permission": p, "requestId": crate::ctx::request_id()}))).into_response();
                r.extensions_mut().insert(DeniedMark(p));
                return r;
            }
            Self::Internal(e) => {
                tracing::error!(request_id = crate::ctx::request_id(), error = ?e, "request failed");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong on our side. Quote the request number to support".into(), None)
            }
        };
        (status, Json(json!({"code": code, "message": message, "fields": fields, "requestId": crate::ctx::request_id()}))).into_response()
    }
}
