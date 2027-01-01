//! Government approval of demands, LT numbers, capacity and publication of vacancies.
use crate::{ctx::*, documents, error::{Error, Result, bad, conflict, field}, rows};
use axum::{Json, Router, extract::{Path, State}, http::StatusCode, routing::{get, post}};
use chrono::{NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new().route("/demands/{id}/approvals", get(list).post(submit)).route("/demands/{id}/approvals/{approval}/decision", post(decide)).route("/demands/{id}/capacity", get(capacity_view)).route("/demands/{id}/checklist", get(checklist)).route("/lt-register", get(register))
}

async fn list(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "demand.view", "demands", id).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select g.*, u.name as submitted_by_name from demand_approvals g left join users u on u.id = g.submitted_by where demand_id = $1 order by created_at desc", id)?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Submit { office: String, issuing_authority: String, submitted_on: NaiveDate, #[serde(default)] acknowledgement_no: Option<String> }
async fn submit(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Submit>) -> Result<(StatusCode, Json<Value>)> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "demand.submit_government", "demands", id).await?;
    let (status, country): (String, String) = sqlx::query_as("select status, country from demands where id = $1 for update").bind(id).fetch_one(&mut *tx).await?;
    if b.office.trim().is_empty() { return field("office", "Enter the office or portal"); }
    if b.issuing_authority.trim().is_empty() { return field("issuingAuthority", "Enter the authority that issues the LT number"); }
    if b.submitted_on > Utc::now().date_naive() + chrono::Duration::days(1) { return field("submittedOn", "The submission date is in the future"); }
    let missing = documents::missing(&mut tx, "demands", id, "demands", Some(&country)).await?;
    if !missing.is_empty() { return conflict(format!("Verified documents are missing: {}", missing.join(", "))); }
    let approval: Uuid = match status.as_str() {
        "ready" => sqlx::query_scalar("insert into demand_approvals (org_id, demand_id, office, issuing_authority, submitted_on, submitted_by, acknowledgement_no) values ($1,$2,$3,$4,$5,$6,$7) returning id").bind(a.org).bind(id).bind(b.office.trim()).bind(b.issuing_authority.trim()).bind(b.submitted_on).bind(a.user).bind(&b.acknowledgement_no).fetch_one(&mut *tx).await?,
        // A corrected package continues the same submission, so its history stays in one place.
        "correction_required" => sqlx::query_scalar("update demand_approvals set status = 'submitted', submitted_on = $2, submitted_by = $3, acknowledgement_no = coalesce($4, acknowledgement_no), updated_at = now() where demand_id = $1 and status = 'correction_required' returning id").bind(id).bind(b.submitted_on).bind(a.user).bind(&b.acknowledgement_no).fetch_one(&mut *tx).await?,
        s => return conflict(format!("A demand that is {} cannot be submitted", s.replace('_', " "))),
    };
    sqlx::query("update demands set status = 'submitted', updated_at = now(), version = version + 1 where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "demand.submit_government", "demands", Some(id), json!({"office": b.office, "submittedOn": b.submitted_on, "acknowledgement": b.acknowledgement_no})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": approval}))))
}
#[derive(Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case", rename_all_fields = "camelCase", deny_unknown_fields)]
enum Decision {
    CorrectionRequired { note: String },
    Rejected { note: String },
    Approved { lt_number: String, approved_on: NaiveDate, valid_until: NaiveDate, approved_workers: i32, evidence: Vec<Uuid> },
}
async fn decide(State(app): State<App>, a: Auth, Path((id, approval)): Path<(Uuid, Uuid)>, Json(b): Json<Decision>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "demand.record_approval", "demands", id).await?;
    let (status, workers, number, branch): (String, i32, Option<String>, Option<Uuid>) = sqlx::query_as("select status, workers, number, branch_id from demands where id = $1 for update").bind(id).fetch_one(&mut *tx).await?;
    if status != "submitted" { return conflict("Only a submitted demand can receive a decision"); }
    let (to, details) = match &b {
        Decision::CorrectionRequired { note } | Decision::Rejected { note } => {
            if note.trim().is_empty() { return field("note", "Describe what the office said"); }
            let to = if matches!(b, Decision::Rejected { .. }) { "rejected" } else { "correction_required" };
            sqlx::query("update demand_approvals set status = $3, correction_note = $4, updated_at = now() where id = $1 and demand_id = $2").bind(approval).bind(id).bind(to).bind(note.trim()).execute(&mut *tx).await?;
            (to, json!({"note": note.trim()}))
        }
        Decision::Approved { lt_number, approved_on, valid_until, approved_workers, evidence } => {
            let lt = lt_number.trim();
            if lt.is_empty() { return field("ltNumber", "Enter the LT number"); }
            if valid_until <= approved_on { return field("validUntil", "The approval must end after it starts"); }
            if *approved_workers < 1 || *approved_workers > workers { return field("approvedWorkers", format!("Enter a number from 1 to {workers}, the number requested")); }
            documents::require_evidence(&mut tx, "demands", id, evidence).await?;
            let n = sqlx::query("update demand_approvals set status = 'approved', lt_number = $3, approved_on = $4, valid_until = $5, approved_workers = $6, evidence = $7, updated_at = now() where id = $1 and demand_id = $2 and status = 'submitted'").bind(approval).bind(id).bind(lt).bind(approved_on).bind(valid_until).bind(approved_workers).bind(evidence).execute(&mut *tx).await?.rows_affected();
            if n == 0 { return Err(Error::NotFound); }
            sqlx::query("update demands set approved_workers = $2 where id = $1").bind(id).bind(approved_workers).execute(&mut *tx).await?;
            notify(&mut tx, a.org, Notice { event: "demand_approved", category: "compliance", title: format!("Demand {} was approved", number.unwrap_or_default()), link: format!("/app/r/demands/{id}"), permission: Some("vacancy.publish"), users: vec![], branch, key: format!("demand-approved:{approval}") }).await?;
            ("approved", json!({"lt": lt, "approvedOn": approved_on, "validUntil": valid_until, "workers": approved_workers}))
        }
    };
    sqlx::query("update demands set status = $2, updated_at = now(), version = version + 1 where id = $1").bind(id).bind(to).execute(&mut *tx).await?;
    audit(&mut tx, &a, "demand.record_approval", "demands", Some(id), json!({"decision": to, "details": details})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Approved places, and how many are taken by selected or deployed candidates.
pub async fn capacity(tx: &mut Tx, demand: Uuid) -> Result<(i64, i64)> {
    Ok(sqlx::query_as("select coalesce(approved_workers, 0)::bigint, (select count(*) from applications a where a.demand_id = d.id and a.stage_kind in ('selected','deployed')) + (select count(*) from applications a where a.demand_id = d.id and a.stage_kind = 'normal' and exists (select 1 from application_events e join workflow_versions v on v.id = e.version_id, jsonb_array_elements(v.graph->'stages') s where e.application_id = a.id and s->>'key' = e.to_stage and s->>'kind' = 'selected')) from demands d where d.id = $1").bind(demand).fetch_one(&mut **tx).await?)
}
async fn capacity_view(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "demand.view", "demands", id).await?;
    let (approved, taken) = capacity(&mut tx, id).await?;
    let advertised: i64 = sqlx::query_scalar("select coalesce(sum(openings), 0)::bigint from vacancies where demand_id = $1 and archived_at is null and status <> 'closed'").bind(id).fetch_one(&mut *tx).await?;
    Ok(Json(json!({"approved": approved, "taken": taken, "advertised": advertised})))
}
async fn checklist(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "demand.view", "demands", id).await?;
    let country: String = sqlx::query_scalar("select country from demands where id = $1").bind(id).fetch_one(&mut *tx).await?;
    Ok(Json(json!({"items": documents::checklist(&mut tx, "demands", id, "demands", Some(&country)).await?})))
}
pub async fn require_valid_approval(tx: &mut Tx, demand: Uuid) -> Result<()> {
    let ok: bool = sqlx::query_scalar("select exists(select 1 from demand_approvals where demand_id = $1 and status = 'approved' and valid_until >= current_date)").bind(demand).fetch_one(&mut **tx).await?;
    if ok { Ok(()) } else { conflict("This demand has no valid government approval") }
}
pub async fn check_vacancy(tx: &mut Tx, v: &mut Map<String, Value>) -> Result<()> {
    let demand: Uuid = v["demand_id"].as_str().and_then(|s| s.parse().ok()).ok_or(Error::NotFound)?;
    let (approved, number): (Option<i32>, Option<String>) = sqlx::query_as("select approved_workers, number from demands where id = $1 for update").bind(demand).fetch_one(&mut **tx).await?;
    require_valid_approval(tx, demand).await?;
    let used: i64 = sqlx::query_scalar("select coalesce(sum(openings), 0)::bigint from vacancies where demand_id = $1 and archived_at is null and status <> 'closed'").bind(demand).fetch_one(&mut **tx).await?;
    let left = i64::from(approved.unwrap_or(0)) - used;
    if v["openings"].as_i64().unwrap_or(0) > left { return field("openings", format!("Only {left} of the approved places are not advertised yet")); }
    let n: i64 = sqlx::query_scalar("select count(*) from vacancies where demand_id = $1").bind(demand).fetch_one(&mut **tx).await?;
    v.insert("slug".into(), format!("{}-{}-{}", crate::engine::slug(v["title"].as_str().unwrap_or("job")), number.unwrap_or_default().to_lowercase(), n + 1).into());
    Ok(())
}
pub async fn before_publish(tx: &mut Tx, r: &Value, id: Uuid) -> Result<()> {
    let demand: Uuid = r["demand_id"].as_str().and_then(|s| s.parse().ok()).ok_or(Error::NotFound)?;
    let (status, approved): (String, Option<i32>) = sqlx::query_as("select status, approved_workers from demands where id = $1 for update").bind(demand).fetch_one(&mut **tx).await?;
    if !["approved", "published", "recruiting"].contains(&status.as_str()) { return conflict("The demand must be approved before its vacancy is published"); }
    require_valid_approval(tx, demand).await?;
    let (until, apply_by, others, mine): (NaiveDate, NaiveDate, i64, i32) = sqlx::query_as("select (select max(valid_until) from demand_approvals where demand_id = $1 and status = 'approved'), v.apply_by, (select coalesce(sum(openings), 0)::bigint from vacancies where demand_id = $1 and id <> v.id and archived_at is null and status <> 'closed'), v.openings from vacancies v where v.id = $2").bind(demand).bind(id).fetch_one(&mut **tx).await?;
    if apply_by < Utc::now().date_naive() { return bad("The application deadline has passed. Change it first"); }
    if apply_by > until { return bad(format!("The application deadline is after the approval ends on {until}")); }
    if others + i64::from(mine) > i64::from(approved.unwrap_or(0)) { return conflict("The openings exceed the approved number of workers"); }
    Ok(())
}
pub async fn after_publish(tx: &mut Tx, a: &Auth, r: &Value, id: Uuid) -> Result<()> {
    sqlx::query("update vacancies set published_at = coalesce(published_at, now()) where id = $1").bind(id).execute(&mut **tx).await?;
    let demand: Option<Uuid> = r["demand_id"].as_str().and_then(|s| s.parse().ok());
    let n = sqlx::query("update demands set status = 'published', updated_at = now(), version = version + 1 where id = $1 and status = 'approved'").bind(demand).execute(&mut **tx).await?.rows_affected();
    if n == 1 { audit(tx, a, "demand.status", "demands", demand, json!({"from": "approved", "to": "published"})).await?; }
    Ok(())
}
async fn register(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("demand.view")?;
    let mut tx = app.tx(a.org).await?;
    let scope = a.scope_sql("demand.view", "d");
    Ok(Json(json!({"items": rows!(&mut tx, format!("select g.id, g.lt_number, g.issuing_authority, g.approved_on, g.valid_until, g.approved_workers, d.id as demand_id, d.number, d.job_title, d.country, e.name as employer, (select count(*) from applications t where t.demand_id = d.id and t.stage_kind in ('selected','normal','deployed') and exists (select 1 from application_events v join workflow_versions w on w.id = v.version_id, jsonb_array_elements(w.graph->'stages') s where v.application_id = t.id and s->>'key' = v.to_stage and s->>'kind' in ('selected','deployed'))) as filled, cardinality(g.evidence) as papers from demand_approvals g join demands d on d.id = g.demand_id join employers e on e.id = d.employer_id where g.status = 'approved' and {scope} order by g.approved_on desc limit 500"))?})))
}
