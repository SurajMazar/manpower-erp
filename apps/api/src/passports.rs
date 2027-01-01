//! Passports and their physical custody. The current place of a passport is always the result of its
//! last custody event; the database checks every event against the state before it.
use crate::{crypto, ctx::*, documents, error::{Error, Result, bad, conflict, field}, pdf, row, rows};
use axum::{Json, Router, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}, response::Response, routing::{get, post}};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/passports", get(list).post(create)).route("/passports/mrz", post(mrz)).route("/passports/scan/{code}", get(scan)).route("/passports/labels", post(labels)).route("/passports/summary", get(summary))
        .route("/passports/inventory", get(inventories).post(start_inventory)).route("/passports/inventory/{id}", get(inventory)).route("/passports/inventory/{id}/scans", post(add_scan)).route("/passports/inventory/{id}/finish", post(finish_inventory))
        .route("/passports/dispatches", get(dispatches)).route("/passports/dispatches/{id}/approve", post(approve_dispatch)).route("/passports/dispatches/{id}/acknowledge", post(acknowledge)).route("/passports/dispatches/{id}/return", post(receive_return)).route("/passports/dispatches/{id}/receipt", get(dispatch_receipt))
        .route("/passports/{id}", get(one).patch(update)).route("/passports/{id}/number", post(reveal)).route("/passports/{id}/verify", post(verify)).route("/passports/{id}/events", get(events).post(event)).route("/passports/{id}/dispatches", post(dispatch)).route("/passports/{id}/receipt", get(intake_receipt))
}

const COLS: &str = "t.id, t.number, '•••••' || t.number_last as passport_number, t.holder_name, t.candidate_id, c.full_name as candidate_name, c.number as candidate_number, t.issuing_country, t.issued_on, t.expires_on, t.passport_type, t.status, t.custody_state, t.custody_at, t.custody_recipient, t.location_id, l.path as location, t.branch_id, t.custody_branch_id, b.name as branch_name, t.created_at, t.expires_on < current_date + interval '6 months' as expiring";
const JOIN: &str = "passports t join candidates c on c.id = t.candidate_id left join storage_locations l on l.id = t.location_id left join branches b on b.id = coalesce(t.custody_branch_id, t.branch_id)";

/// A passport sent to another branch belongs to that branch while it is there.
fn scope(a: &Auth, p: &str) -> String { let s = a.scope_sql(p, "t"); format!("({s} or {})", s.replace("t.branch_id", "t.custody_branch_id")) }
async fn seen(tx: &mut Tx, a: &Auth, p: &str, id: Uuid) -> Result<()> { a.require(p)?; row!(tx, format!("select 1 as ok from passports t where t.id = $1 and t.archived_at is null and {}", scope(a, p)), id)?; Ok(()) }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQ { #[serde(default)] q: String, #[serde(default)] page: i64, state: Option<String>, status: Option<String>, branch_id: Option<Uuid>, location_id: Option<Uuid>, candidate_id: Option<Uuid>, expiring: Option<bool>, unplaced: Option<bool> }
async fn list(State(app): State<App>, a: Auth, Query(q): Query<ListQ>) -> Result<Json<Value>> {
    a.require("passport.view")?;
    let mut tx = app.tx(a.org).await?;
    let (page, s) = (q.page.clamp(1, 100_000), q.q.trim());
    // A complete passport number is found through its keyed hash; parts of a number cannot be searched.
    let hash = if s.len() >= 6 { crypto::passport_index(&app.cfg, s)? } else { vec![] };
    let wh = format!("where t.archived_at is null and {} and ($1 = '' or t.number ilike $1 || '%' or t.holder_name ilike '%' || $1 || '%' or c.full_name ilike '%' || $1 || '%' or t.number_hash = $2) and ($3::text is null or t.custody_state = $3) and ($4::text is null or t.status = $4) and ($5::uuid is null or coalesce(t.custody_branch_id, t.branch_id) = $5) and ($6::uuid is null or t.location_id = $6) and ($7::uuid is null or t.candidate_id = $7) and (not $8 or t.expires_on < current_date + interval '6 months')", scope(&a, "passport.view"));
    let items = rows!(&mut tx, format!("select {COLS} from {JOIN} {wh} order by t.created_at desc limit 50 offset {}", (page - 1) * 50), s, &hash, &q.state, &q.status, q.branch_id, q.location_id, q.candidate_id, q.expiring.unwrap_or(false), q.unplaced.unwrap_or(false))?;
    let total = row!(&mut tx, format!("select count(*) as n from {JOIN} {wh}"), s, &hash, &q.state, &q.status, q.branch_id, q.location_id, q.candidate_id, q.expiring.unwrap_or(false), q.unplaced.unwrap_or(false))?;
    Ok(Json(json!({"items": items, "total": total["n"], "page": page, "pageSize": 50})))
}
async fn summary(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("passport.view")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(row!(&mut tx, format!("select count(*) filter (where custody_state = 'in_office') as in_office, count(*) filter (where custody_state = 'in_office' and location_id is null) as without_location, count(*) filter (where custody_state = 'checked_out') as checked_out, count(*) filter (where custody_state = 'dispatched') as dispatched, count(*) filter (where custody_state = 'virtual') as virtual_only, count(*) filter (where custody_state = 'lost') as lost, count(*) filter (where expires_on < current_date + interval '6 months') as expiring, (select count(*) from passport_dispatches d join passports t on t.id = d.passport_id where d.status = 'sent' and d.expected_return_on < current_date and {0}) as overdue from passports t where t.archived_at is null and {0}", scope(&a, "passport.view")))?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct New {
    candidate_id: Uuid, number: String, holder_name: String, issuing_country: String, issued_on: NaiveDate, expires_on: NaiveDate, #[serde(default)] passport_type: Option<String>, #[serde(default)] place_of_issue: Option<String>, #[serde(default)] notes: Option<String>,
    /// "physical" means the office holds the booklet; "virtual" means only a scan was received.
    receipt: String, source: String, #[serde(default)] received_at: Option<DateTime<Utc>>, #[serde(default)] branch_id: Option<Uuid>, #[serde(default)] location_id: Option<Uuid>, #[serde(default)] condition: Option<String>, #[serde(default)] sender: Option<String>,
}
fn check_details(number: &str, name: &str, country: &str, issued: NaiveDate, expires: NaiveDate) -> Result<String> {
    let n = crypto::normal_passport(number);
    if !(6..=12).contains(&n.len()) || number.chars().any(|c| !c.is_ascii_alphanumeric() && !" -".contains(c)) { return field("number", "Enter 6 to 12 letters and digits and (not $9 or (t.custody_state = 'in_office' and t.location_id is null))"); }
    if name.trim().is_empty() || name.chars().count() > 200 { return field("holderName", "Enter the name printed in the passport"); }
    if country.len() != 2 || !country.chars().all(|c| c.is_ascii_uppercase()) { return field("issuingCountry", "Choose the issuing country"); }
    if issued > Utc::now().date_naive() { return field("issuedOn", "The issue date is in the future"); }
    if expires <= issued { return field("expiresOn", "The expiry date must be after the issue date"); }
    Ok(n)
}
async fn create(State(app): State<App>, a: Auth, headers: HeaderMap, Json(raw): Json<Value>) -> Result<(StatusCode, Json<Value>)> {
    let b: New = serde_json::from_value(raw.clone()).map_err(|e| Error::Bad(format!("The form is not complete: {e}")))?;
    // The stored answer is matched against a digest, so the number itself is not kept in plain text.
    let mut tx = app.tx(a.org).await?;
    if let Some(r) = replay(&mut tx, &a, &headers, &raw).await? { return Ok((StatusCode::OK, Json(r))); }
    visible(&mut tx, &a, "candidate.view", "candidates", b.candidate_id).await?;
    let n = check_details(&b.number, &b.holder_name, &b.issuing_country, b.issued_on, b.expires_on)?;
    let branch = match b.branch_id.or(a.branch) { Some(x) => x, None => return field("branchId", "Choose the branch that receives the passport") };
    a.require_in("passport.create", Some(branch))?;
    let physical = match b.receipt.as_str() { "physical" => true, "virtual" => false, _ => return field("receipt", "Choose whether the passport or only a scan was received") };
    if !physical && b.location_id.is_some() { return field("locationId", "A scan has no physical location"); }
    if b.source.trim().is_empty() { return field("source", "Enter where it came from"); }
    if b.received_at.is_some_and(|t| t > Utc::now() + chrono::Duration::minutes(5)) { return field("receivedAt", "The time is in the future"); }
    let id = Uuid::new_v4();
    let number = next_number(&mut tx, a.org, "passports", "PP").await?;
    sqlx::query("insert into passports (id, org_id, branch_id, number, status, created_by, candidate_id, number_enc, number_hash, number_last, holder_name, issuing_country, issued_on, expires_on, passport_type, place_of_issue, notes) values ($1,$2,$3,$4,'unverified',$5,$6,$7,$8,$9,$10,$11,$12,$13,coalesce($14,'ordinary'),$15,$16)")
        .bind(id).bind(a.org).bind(branch).bind(&number).bind(a.user).bind(b.candidate_id).bind(crypto::seal(&app.cfg, &format!("passport:{id}"), &n)?).bind(crypto::passport_index(&app.cfg, &n)?).bind(&n[n.len() - 4..]).bind(b.holder_name.trim()).bind(&b.issuing_country).bind(b.issued_on).bind(b.expires_on).bind(&b.passport_type).bind(&b.place_of_issue).bind(&b.notes).execute(&mut *tx).await?;
    let ev = add_event(&mut tx, &a, id, Event { kind: if physical { "received" } else { "received_virtual" }, branch: Some(branch), location: b.location_id, source: Some(b.source.trim()), recipient: b.sender.as_deref(), condition: b.condition.as_deref(), at: b.received_at, ..Event::default() }).await?;
    audit(&mut tx, &a, "passport.intake", "passports", Some(id), json!({"number": number, "physical": physical})).await?;
    notify(&mut tx, a.org, Notice { event: "passport_received", category: "passport", title: format!("Passport {number} {}", if physical { "received" } else { "scan received" }), link: format!("/app/passports/{id}"), permission: Some("passport.verify"), users: vec![], branch: Some(branch), key: format!("passport:{id}:received") }).await?;
    let out = json!({"id": id, "number": number, "eventId": ev});
    remember(&mut tx, &a, &headers, &raw, &out).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}
#[derive(Default)]
struct Event<'a> { kind: &'a str, to_state: Option<&'a str>, branch: Option<Uuid>, location: Option<Uuid>, recipient: Option<&'a str>, recipient_org: Option<&'a str>, source: Option<&'a str>, condition: Option<&'a str>, reason: Option<&'a str>, notes: Option<&'a str>, reference: Option<&'a str>, evidence: Vec<Uuid>, corrects: Option<Uuid>, at: Option<DateTime<Utc>> }
async fn add_event(tx: &mut Tx, a: &Auth, id: Uuid, e: Event<'_>) -> Result<Uuid> {
    let ev: Uuid = sqlx::query_scalar("insert into custody_events (org_id, passport_id, seq, kind, to_state, branch_id, location_id, recipient, recipient_org, source, condition, reason, notes, reference, evidence, corrects_id, actor_id, occurred_at) values ($1,$2,0,$3,coalesce($4,''),$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,coalesce($17, now())) returning id")
        .bind(a.org).bind(id).bind(e.kind).bind(e.to_state).bind(e.branch).bind(e.location).bind(e.recipient).bind(e.recipient_org).bind(e.source).bind(e.condition).bind(e.reason).bind(e.notes).bind(e.reference).bind(e.evidence).bind(e.corrects).bind(a.user).bind(e.at).fetch_one(&mut **tx).await?;
    audit(tx, a, &format!("passport.custody.{}", e.kind), "passports", Some(id), json!({"event": ev, "location": e.location, "recipient": e.recipient, "reason": e.reason})).await?;
    Ok(ev)
}

async fn one(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    seen(&mut tx, &a, "passport.view", id).await?;
    let mut r = row!(&mut tx, format!("select {COLS}, t.place_of_issue, t.notes, t.status_reason, t.version, t.verified_at, (select name from users where id = t.verified_by) as verified_by_name from {JOIN} where t.id = $1"), id)?;
    r["openDispatch"] = rows!(&mut tx, "select id, number, status, recipient, recipient_org, recipient_kind, destination, method, tracking_no, dispatched_on, expected_return_on, acknowledged_at, created_by, to_branch_id from passport_dispatches where passport_id = $1 and status in ('awaiting_approval','sent')", id)?.into_iter().next().unwrap_or(Value::Null);
    Ok(Json(r))
}
async fn reveal(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    seen(&mut tx, &a, "passport.view_sensitive_fields", id).await?;
    app.limit(&format!("reveal:{}", a.user), 60, 3600).await?;
    let enc: String = sqlx::query_scalar("select number_enc from passports where id = $1").bind(id).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "passport.view_number", "passports", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({"number": crypto::open(&app.cfg, &format!("passport:{id}"), &enc)?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Update { version: i32, holder_name: String, issuing_country: String, issued_on: NaiveDate, expires_on: NaiveDate, #[serde(default)] number: Option<String>, #[serde(default)] place_of_issue: Option<String>, #[serde(default)] notes: Option<String> }
async fn update(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Update>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    seen(&mut tx, &a, "passport.update", id).await?;
    let number = b.number.as_deref().filter(|n| !n.trim().is_empty());
    if number.is_some() { a.require("passport.view_sensitive_fields")?; }
    let n = check_details(number.unwrap_or("000000"), &b.holder_name, &b.issuing_country, b.issued_on, b.expires_on)?;
    // A changed identity must be verified again.
    let done = sqlx::query("update passports set holder_name = $3, issuing_country = $4, issued_on = $5, expires_on = $6, place_of_issue = $7, notes = $8, status = 'unverified', verified_by = null, verified_at = null, number_enc = coalesce($9, number_enc), number_hash = coalesce($10, number_hash), number_last = coalesce($11, number_last), version = version + 1, updated_at = now() where id = $1 and version = $2")
        .bind(id).bind(b.version).bind(b.holder_name.trim()).bind(&b.issuing_country).bind(b.issued_on).bind(b.expires_on).bind(&b.place_of_issue).bind(&b.notes)
        .bind(number.map(|_| crypto::seal(&app.cfg, &format!("passport:{id}"), &n)).transpose()?).bind(number.map(|_| crypto::passport_index(&app.cfg, &n)).transpose()?).bind(number.map(|_| n[n.len() - 4..].to_string())).execute(&mut *tx).await?.rows_affected();
    if done == 0 { return conflict("Someone else changed this passport while you were editing. Reload it and try again"); }
    audit(&mut tx, &a, "passport.update", "passports", Some(id), json!({"numberChanged": number.is_some()})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Verify { approve: bool, #[serde(default)] reason: Option<String> }
async fn verify(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Verify>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    seen(&mut tx, &a, "passport.verify", id).await?;
    let reason = b.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
    if !b.approve && reason.is_none() { return field("reason", "Give a reason"); }
    sqlx::query("update passports set status = $2, status_reason = $3, verified_by = $4, verified_at = now(), version = version + 1, updated_at = now() where id = $1").bind(id).bind(if b.approve { "verified" } else { "rejected" }).bind(reason).bind(a.user).execute(&mut *tx).await?;
    audit(&mut tx, &a, if b.approve { "passport.verify" } else { "passport.reject" }, "passports", Some(id), json!({"reason": reason})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- custody ----
async fn events(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    seen(&mut tx, &a, "passport.view", id).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select e.id, e.seq, e.kind, e.from_state, e.to_state, f.path as from_location, l.path as location, b.name as branch_name, e.recipient, e.recipient_org, e.source, e.condition, e.reason, e.notes, e.reference, e.evidence, e.corrects_id, e.occurred_at, u.name as actor_name from custody_events e left join storage_locations f on f.id = e.from_location_id left join storage_locations l on l.id = e.location_id left join branches b on b.id = e.branch_id join users u on u.id = e.actor_id where e.passport_id = $1 order by e.seq desc", id)?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct EventBody { kind: String, #[serde(default)] location_id: Option<Uuid>, #[serde(default)] recipient: Option<String>, #[serde(default)] source: Option<String>, #[serde(default)] condition: Option<String>, #[serde(default)] reason: Option<String>, #[serde(default)] notes: Option<String>, #[serde(default)] evidence: Vec<Uuid>, #[serde(default)] corrects_id: Option<Uuid>, #[serde(default)] to_state: Option<String> }
async fn event(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<EventBody>) -> Result<(StatusCode, Json<Value>)> {
    // Dispatch and return have their own endpoints because they need more evidence.
    let p = match b.kind.as_str() { "received" => "passport.create", "location_changed" => "passport.move", "checked_out" | "checked_in" => "passport.checkout", "handed_to_candidate" => "passport.dispatch", "reported_lost" | "reported_damaged" | "recovered" | "incident_opened" | "incident_resolved" => "passport.incident", "correction" => "passport.correct", _ => return field("kind", "This is not a custody event you can record here") };
    let mut tx = app.tx(a.org).await?;
    seen(&mut tx, &a, p, id).await?;
    let t = |o: &Option<String>| o.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let (reason, recipient, source) = (t(&b.reason), t(&b.recipient), t(&b.source));
    match b.kind.as_str() {
        "location_changed" if b.location_id.is_none() => return field("locationId", "Choose a storage location"),
        "checked_out" if recipient.is_none() => return field("recipient", "Enter who takes the passport"),
        "received" if source.is_none() => return field("source", "Enter where the passport came from"),
        "handed_to_candidate" => documents::require_evidence(&mut tx, "passports", id, &b.evidence).await?,
        _ => {}
    }
    if ["checked_out", "reported_lost", "reported_damaged", "incident_opened", "incident_resolved", "recovered", "correction"].contains(&b.kind.as_str()) && reason.is_none() { return field("reason", "Give a reason"); }
    if b.kind == "correction" {
        a.require_step_up()?;
        if !["in_office", "checked_out", "dispatched", "with_candidate", "lost", "virtual"].contains(&b.to_state.as_deref().unwrap_or_default()) { return field("toState", "Choose the correct state"); }
        let c: i32 = sqlx::query_scalar("select seq from custody_events where id = $1 and passport_id = $2").bind(b.corrects_id).bind(id).fetch_one(&mut *tx).await?;
        let last: i32 = sqlx::query_scalar("select custody_seq from passports where id = $1 for update").bind(id).fetch_one(&mut *tx).await?;
        if c != last { return conflict("Only the latest event can be corrected"); }
    }
    if !b.evidence.is_empty() { documents::require_evidence(&mut tx, "passports", id, &b.evidence).await?; }
    let open: bool = sqlx::query_scalar("select exists(select 1 from passport_dispatches where passport_id = $1 and status in ('awaiting_approval','sent'))").bind(id).fetch_one(&mut *tx).await?;
    if open && !["reported_lost", "incident_opened", "incident_resolved", "handed_to_candidate"].contains(&b.kind.as_str()) { return conflict("This passport has an open dispatch. Record its return or cancel it first"); }
    let (condition, notes) = (t(&b.condition), t(&b.notes));
    let ev = add_event(&mut tx, &a, id, Event { kind: &b.kind, to_state: b.to_state.as_deref(), location: b.location_id, recipient: recipient.as_deref(), source: source.as_deref(), condition: condition.as_deref(), reason: reason.as_deref(), notes: notes.as_deref(), evidence: b.evidence, corrects: b.corrects_id, ..Event::default() }).await?;
    if ["reported_lost", "handed_to_candidate"].contains(&b.kind.as_str()) { sqlx::query("update passport_dispatches set status = 'closed', return_event_id = $2, updated_at = now() where passport_id = $1 and status in ('sent','awaiting_approval')").bind(id).bind(ev).execute(&mut *tx).await?; }
    if ["reported_lost", "reported_damaged", "incident_opened"].contains(&b.kind.as_str()) {
        let (n, branch): (String, Option<Uuid>) = sqlx::query_as("select number, branch_id from passports where id = $1").bind(id).fetch_one(&mut *tx).await?;
        notify(&mut tx, a.org, Notice { event: "passport_incident", category: "passport", title: format!("Passport {n}: {}", b.kind.replace('_', " ")), link: format!("/app/passports/{id}"), permission: Some("passport.incident"), users: vec![], branch, key: format!("custody:{ev}") }).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": ev}))))
}

// ---- dispatch and return ----
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Dispatch { recipient_kind: String, recipient: String, #[serde(default)] recipient_org: Option<String>, #[serde(default)] to_branch_id: Option<Uuid>, method: String, destination: String, #[serde(default)] tracking_no: Option<String>, dispatched_on: NaiveDate, #[serde(default)] expected_return_on: Option<NaiveDate>, reason: String, #[serde(default)] notes: Option<String>, proof: Vec<Uuid> }
async fn dispatch(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, headers: HeaderMap, Json(raw): Json<Value>) -> Result<(StatusCode, Json<Value>)> {
    let b: Dispatch = serde_json::from_value(raw.clone()).map_err(|e| Error::Bad(format!("The form is not complete: {e}")))?;
    let mut tx = app.tx(a.org).await?;
    if let Some(r) = replay(&mut tx, &a, &headers, &raw).await? { return Ok((StatusCode::OK, Json(r))); }
    seen(&mut tx, &a, "passport.dispatch", id).await?;
    if b.recipient.trim().is_empty() { return field("recipient", "Enter who receives the passport"); }
    if b.destination.trim().is_empty() { return field("destination", "Enter the destination"); }
    if b.reason.trim().is_empty() { return field("reason", "Give a reason"); }
    if b.recipient_kind != "candidate" && b.recipient_org.as_deref().is_none_or(|o| o.trim().is_empty()) { return field("recipientOrg", "Enter the recipient's organization"); }
    if (b.recipient_kind == "branch") != b.to_branch_id.is_some() { return field("toBranchId", "Choose the receiving branch"); }
    if b.method == "courier" && b.tracking_no.as_deref().is_none_or(|t| t.trim().is_empty()) { return field("trackingNo", "Enter the courier's tracking number"); }
    if b.dispatched_on > Utc::now().date_naive() + chrono::Duration::days(1) { return field("dispatchedOn", "The dispatch date is in the future"); }
    if b.expected_return_on.is_some_and(|d| d < b.dispatched_on) { return field("expectedReturnOn", "The return date is before the dispatch date"); }
    documents::require_evidence(&mut tx, "passports", id, &b.proof).await.map_err(|e| match e { Error::Fields(_) => Error::Fields([("proof".to_string(), "Attach proof of dispatch, such as a courier receipt or a signed form".to_string())].into()), e => e })?;
    let (state, branch, pp): (Option<String>, Option<Uuid>, String) = sqlx::query_as("select custody_state, coalesce(custody_branch_id, branch_id), number from passports where id = $1 for update").bind(id).fetch_one(&mut *tx).await?;
    if state.as_deref() != Some("in_office") { return conflict("Only a passport that is in the office can be dispatched"); }
    let custody = setting(&mut tx, a.org, "custody").await?;
    let needs = custody.as_ref().and_then(|c| c["dispatchApproval"].as_bool()).unwrap_or(false);
    let number = next_number(&mut tx, a.org, "passport_dispatches", "DSP").await?;
    let did: Uuid = sqlx::query_scalar("insert into passport_dispatches (org_id, branch_id, number, status, created_by, passport_id, recipient_kind, recipient, recipient_org, to_branch_id, method, destination, tracking_no, dispatched_on, expected_return_on, notes, proof, reason) values ($1,$2,$3,'awaiting_approval',$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17) returning id")
        .bind(a.org).bind(branch).bind(&number).bind(a.user).bind(id).bind(&b.recipient_kind).bind(b.recipient.trim()).bind(&b.recipient_org).bind(b.to_branch_id).bind(&b.method).bind(b.destination.trim()).bind(&b.tracking_no).bind(b.dispatched_on).bind(b.expected_return_on).bind(&b.notes).bind(&b.proof).bind(b.reason.trim()).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "passport.dispatch.request", "passports", Some(id), json!({"dispatch": number, "recipient": b.recipient})).await?;
    if needs {
        notify(&mut tx, a.org, Notice { event: "approval_needed", category: "passport", title: format!("Dispatch of passport {pp} needs approval"), link: format!("/app/passports/{id}"), permission: Some("passport.approve_dispatch"), users: vec![], branch, key: format!("dispatch:{did}:approval") }).await?;
    } else { send(&mut tx, &a, did).await?; }
    let out = json!({"id": did, "number": number, "status": if needs { "awaiting_approval" } else { "sent" }});
    remember(&mut tx, &a, &headers, &raw, &out).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}
#[derive(sqlx::FromRow)]
struct Out { passport_id: Uuid, number: String, recipient: String, recipient_org: Option<String>, reason: String, notes: Option<String>, tracking_no: Option<String>, proof: Vec<Uuid>, expected_return_on: Option<NaiveDate>, created_by: Uuid, branch_id: Option<Uuid>, recipient_kind: String, to_branch_id: Option<Uuid> }
const OUT: &str = "select passport_id, number, recipient, recipient_org, reason, notes, tracking_no, proof, expected_return_on, created_by, branch_id, recipient_kind, to_branch_id from passport_dispatches where id = $1 and status = ";
/// Records the custody event, opens the follow-up task and tells the custodians.
async fn send(tx: &mut Tx, a: &Auth, did: Uuid) -> Result<()> {
    let d: Out = sqlx::query_as(sqlx::AssertSqlSafe(format!("{OUT} 'awaiting_approval' for update"))).bind(did).fetch_one(&mut **tx).await?;
    let ev = add_event(tx, a, d.passport_id, Event { kind: "dispatched", recipient: Some(&d.recipient), recipient_org: d.recipient_org.as_deref(), reason: Some(&d.reason), notes: d.notes.as_deref(), reference: d.tracking_no.as_deref().or(Some(&d.number)), evidence: d.proof, ..Event::default() }).await?;
    sqlx::query("update passport_dispatches set status = 'sent', sent_event_id = $2, updated_at = now() where id = $1").bind(did).bind(ev).execute(&mut **tx).await?;
    sqlx::query("insert into tasks (org_id, branch_id, status, title, due_on, priority, subject_type, subject_id, assigned_to, created_by) values ($1,$2,'open',$3,coalesce($4, current_date + 7),'high','passports',$5,$6,$6)").bind(a.org).bind(d.branch_id).bind(format!("{} for {}: {}", if d.expected_return_on.is_some() { "Confirm return" } else { "Confirm receipt" }, d.number, d.recipient)).bind(d.expected_return_on).bind(d.passport_id).bind(d.created_by).execute(&mut **tx).await?;
    notify(tx, a.org, Notice { event: "passport_dispatched", category: "passport", title: format!("Passport dispatched: {}", d.number), link: format!("/app/passports/{}", d.passport_id), permission: Some("passport.dispatch"), users: vec![], branch: d.branch_id, key: format!("dispatch:{did}:sent") }).await
}
async fn approve_dispatch(State(app): State<App>, a: Auth, Path(did): Path<Uuid>, Json(b): Json<Verify>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    let (pid, by): (Uuid, Uuid) = sqlx::query_as("select passport_id, created_by from passport_dispatches where id = $1 and status = 'awaiting_approval' for update").bind(did).fetch_one(&mut *tx).await?;
    seen(&mut tx, &a, "passport.approve_dispatch", pid).await?;
    // The person who asked may withdraw the request, but never approve it.
    if b.approve && by == a.user { return bad("Someone else must approve a dispatch that you requested"); }
    sqlx::query("insert into approvals (org_id, subject_type, subject_id, action, decision, reason, user_id) values ($1,'passport_dispatches',$2,'dispatch',$3,$4,$5)").bind(a.org).bind(did).bind(if b.approve { "approved" } else { "rejected" }).bind(&b.reason).bind(a.user).execute(&mut *tx).await?;
    if b.approve { send(&mut tx, &a, did).await?; } else { sqlx::query("update passport_dispatches set status = 'rejected', updated_at = now() where id = $1").bind(did).execute(&mut *tx).await?; }
    audit(&mut tx, &a, "passport.dispatch.decide", "passports", Some(pid), json!({"dispatch": did, "approved": b.approve, "reason": b.reason})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Acknowledge { by: String }
async fn acknowledge(State(app): State<App>, a: Auth, Path(did): Path<Uuid>, Json(b): Json<Acknowledge>) -> Result<StatusCode> {
    if b.by.trim().is_empty() { return field("by", "Enter who confirmed the receipt"); }
    let mut tx = app.tx(a.org).await?;
    let pid: Uuid = sqlx::query_scalar("select passport_id from passport_dispatches where id = $1 and status = 'sent'").bind(did).fetch_one(&mut *tx).await?;
    seen(&mut tx, &a, "passport.dispatch", pid).await?;
    let n = sqlx::query("update passport_dispatches set acknowledged_at = now(), acknowledged_by = $2, updated_at = now() where id = $1 and acknowledged_at is null").bind(did).bind(b.by.trim()).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return conflict("This dispatch is already acknowledged"); }
    audit(&mut tx, &a, "passport.dispatch.acknowledge", "passports", Some(pid), json!({"dispatch": did, "by": b.by})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Return { number: String, condition: String, location_id: Uuid, #[serde(default)] returned_by: Option<String>, #[serde(default)] notes: Option<String>, #[serde(default)] evidence: Vec<Uuid> }
async fn receive_return(State(app): State<App>, a: Auth, Path(did): Path<Uuid>, Json(b): Json<Return>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    a.require("passport.return")?;
    let d: Out = sqlx::query_as(sqlx::AssertSqlSafe(format!("{OUT} 'sent' for update"))).bind(did).fetch_optional(&mut *tx).await?.ok_or_else(|| Error::Conflict("This dispatch is not open any more".into()))?;
    let branch: Uuid = sqlx::query_scalar("select branch_id from storage_locations where id = $1 and archived_at is null").bind(b.location_id).fetch_one(&mut *tx).await?;
    // The receiving branch of a transfer may take the passport in; everyone else must be able to see it already.
    if d.recipient_kind == "branch" && d.to_branch_id == Some(branch) { a.require_in("passport.return", Some(branch))?; } else { seen(&mut tx, &a, "passport.return", d.passport_id).await?; a.require_in("passport.return", Some(branch))?; }
    let hash: Vec<u8> = sqlx::query_scalar("select number_hash from passports where id = $1").bind(d.passport_id).fetch_one(&mut *tx).await?;
    if !crypto::same(&hash, &crypto::passport_index(&app.cfg, &b.number)?) {
        drop(tx);
        audit_system(&app, Some(a.org), Some((a.user, a.name)), "passport.return.mismatch", "failed", json!({"dispatch": did})).await;
        return field("number", "This is not the number of the dispatched passport. Check the booklet");
    }
    if b.condition.trim().is_empty() { return field("condition", "Describe the condition"); }
    if !b.evidence.is_empty() { documents::require_evidence(&mut tx, "passports", d.passport_id, &b.evidence).await?; }
    let ev = add_event(&mut tx, &a, d.passport_id, Event { kind: "returned", branch: Some(branch), location: Some(b.location_id), recipient: b.returned_by.as_deref(), source: Some(&d.recipient), condition: Some(b.condition.trim()), notes: b.notes.as_deref(), reference: Some(&d.number), evidence: b.evidence, ..Event::default() }).await?;
    sqlx::query("update passport_dispatches set status = 'returned', return_event_id = $2, updated_at = now() where id = $1").bind(did).bind(ev).execute(&mut *tx).await?;
    sqlx::query("update tasks set status = 'done', updated_at = now() where subject_type = 'passports' and subject_id = $1 and status in ('open','in_progress') and title like '%' || $2 || '%'").bind(d.passport_id).bind(&d.number).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct DispatchQ { status: Option<String>, overdue: Option<bool> }
async fn dispatches(State(app): State<App>, a: Auth, Query(q): Query<DispatchQ>) -> Result<Json<Value>> {
    a.require("passport.view")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, format!("select d.id, d.number, d.status, d.passport_id, t.number as passport, t.holder_name, d.recipient, d.recipient_org, d.recipient_kind, d.method, d.destination, d.tracking_no, d.dispatched_on, d.expected_return_on, d.acknowledged_at, d.status = 'sent' and d.expected_return_on < current_date as overdue from passport_dispatches d join passports t on t.id = d.passport_id where ({} or d.to_branch_id = $3) and ($1::text is null or d.status = $1) and (not $2 or (d.status = 'sent' and d.expected_return_on < current_date)) order by d.created_at desc limit 200", scope(&a, "passport.view")), &q.status, q.overdue.unwrap_or(false), a.branch)?})))
}

// ---- scanning and inventory ----
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MrzBody { text: String }
/// Reads the two printed lines at the bottom of the photo page. Nothing is stored.
async fn mrz(a: Auth, Json(b): Json<MrzBody>) -> Result<Json<Value>> {
    a.require("passport.create")?;
    if b.text.len() > 2000 { return field("text", "Paste only the two machine-readable lines"); }
    erp_domain::mrz::parse(&b.text, Utc::now().date_naive()).map(|m| Json(json!(m))).map_err(|e| Error::Fields([("text".to_string(), e)].into()))
}
async fn scan(State(app): State<App>, a: Auth, Path(code): Path<String>) -> Result<Json<Value>> {
    a.require("passport.view")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(row!(&mut tx, format!("select t.id, t.number, t.holder_name, t.custody_state from passports t where t.number = upper($1) and {}", scope(&a, "passport.view")), code.trim())?))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct StartCheck { branch_id: Uuid, #[serde(default)] location_id: Option<Uuid> }
async fn start_inventory(State(app): State<App>, a: Auth, Json(b): Json<StartCheck>) -> Result<(StatusCode, Json<Value>)> {
    a.require_in("passport.inventory", Some(b.branch_id))?;
    let mut tx = app.tx(a.org).await?;
    let number = next_number(&mut tx, a.org, "inventory_checks", "CNT").await?;
    let id: Uuid = sqlx::query_scalar("insert into inventory_checks (org_id, branch_id, number, status, location_id, created_by) values ($1,$2,$3,'open',$4,$5) returning id").bind(a.org).bind(b.branch_id).bind(&number).bind(b.location_id).bind(a.user).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "passport.inventory.start", "inventory_checks", Some(id), json!({"number": number})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id, "number": number}))))
}
async fn inventories(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("passport.inventory")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, format!("select t.id, t.number, t.status, b.name as branch_name, l.path as location, t.created_at, t.finished_at, t.result, (select count(*) from inventory_scans s where s.check_id = t.id) as scans from inventory_checks t join branches b on b.id = t.branch_id left join storage_locations l on l.id = t.location_id where {} order by t.created_at desc limit 100", a.scope_sql("passport.inventory", "t")))?})))
}
/// Locations below the chosen one are included through their path.
const EXPECTED: &str = "select p.id, p.number, p.holder_name, l.path as location from passports p left join storage_locations l on l.id = p.location_id where p.custody_state = 'in_office' and p.archived_at is null and coalesce(p.custody_branch_id, p.branch_id) = k.branch_id and (k.location_id is null or l.id = k.location_id or l.path like (select path from storage_locations where id = k.location_id) || ' → %')";
async fn inventory(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "passport.inventory", "inventory_checks", id).await?;
    Ok(Json(row!(&mut tx, format!("select k.id, k.number, k.status, k.result, k.finished_at, b.name as branch_name, (select path from storage_locations where id = k.location_id) as location, (select count(*) from ({EXPECTED}) e) as expected, (select coalesce(jsonb_agg(jsonb_build_object('code', s.code, 'found', s.passport_id is not null, 'holder', p.holder_name) order by s.at desc), '[]') from inventory_scans s left join passports p on p.id = s.passport_id where s.check_id = k.id) as scans from inventory_checks k join branches b on b.id = k.branch_id where k.id = $1"), id)?))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanBody { code: String }
async fn add_scan(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<ScanBody>) -> Result<Json<Value>> {
    let code = b.code.trim().to_uppercase();
    if code.is_empty() || code.len() > 40 { return field("code", "Scan or enter a label code"); }
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "passport.inventory", "inventory_checks", id).await?;
    row!(&mut tx, "select 1 as ok from inventory_checks where id = $1 and status = 'open' for update", id).map_err(|_| Error::Conflict("This count is finished".into()))?;
    let p: Option<(Uuid, String)> = sqlx::query_as("select id, holder_name from passports where number = $1").bind(&code).fetch_optional(&mut *tx).await?;
    let new = sqlx::query("insert into inventory_scans (check_id, org_id, passport_id, code, scanned_by) values ($1,$2,$3,$4,$5) on conflict do nothing").bind(id).bind(a.org).bind(p.as_ref().map(|p| p.0)).bind(&code).bind(a.user).execute(&mut *tx).await?.rows_affected() == 1;
    tx.commit().await?;
    Ok(Json(json!({"found": p.is_some(), "holder": p.map(|p| p.1), "repeated": !new})))
}
async fn finish_inventory(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "passport.inventory", "inventory_checks", id).await?;
    let r = row!(&mut tx, format!("select (select coalesce(jsonb_agg(to_jsonb(e)), '[]') from ({EXPECTED} and not exists (select 1 from inventory_scans s where s.check_id = k.id and s.passport_id = p.id)) e) as missing, (select coalesce(jsonb_agg(jsonb_build_object('code', s.code, 'id', p.id, 'holder_name', p.holder_name, 'recorded', coalesce(l.path, replace(p.custody_state, '_', ' '), 'unknown label'))), '[]') from inventory_scans s left join passports p on p.id = s.passport_id left join storage_locations l on l.id = p.location_id where s.check_id = k.id and (p.id is null or not exists (select 1 from ({EXPECTED}) e where e.id = p.id))) as unexpected, (select count(*) from ({EXPECTED}) e) as expected, (select count(*) from inventory_scans s where s.check_id = k.id) as scanned from inventory_checks k where k.id = $1 and k.status = 'open' for update of k"), id).map_err(|_| Error::Conflict("This count is finished".into()))?;
    sqlx::query("update inventory_checks set status = 'finished', finished_at = now(), result = $2 where id = $1").bind(id).bind(&r).execute(&mut *tx).await?;
    let (miss, extra) = (r["missing"].as_array().map_or(0, Vec::len), r["unexpected"].as_array().map_or(0, Vec::len));
    audit(&mut tx, &a, "passport.inventory.finish", "inventory_checks", Some(id), json!({"missing": miss, "unexpected": extra})).await?;
    if miss + extra > 0 { notify(&mut tx, a.org, Notice { event: "custody_discrepancy", category: "passport", title: format!("Passport count found {miss} missing and {extra} unexpected"), link: "/app/passports/inventory".into(), permission: Some("passport.incident"), users: vec![], branch: None, key: format!("inventory:{id}") }).await?; }
    tx.commit().await?;
    Ok(Json(r))
}

// ---- printed forms ----
async fn org_name(tx: &mut Tx, a: &Auth) -> Result<Value> { row!(tx, "select name, name_ne from organizations where id = $1", a.org) }
async fn intake_receipt(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Response> {
    let mut tx = app.tx(a.org).await?;
    seen(&mut tx, &a, "passport.view", id).await?;
    let r = row!(&mut tx, format!("select {COLS}, e.kind, e.source, e.condition, e.occurred_at, u.name as staff from {JOIN} join custody_events e on e.passport_id = t.id and e.seq = (select max(seq) from custody_events where passport_id = t.id and kind in ('received','received_virtual','returned')) join users u on u.id = e.actor_id where t.id = $1"), id)?;
    let org = org_name(&mut tx, &a).await?;
    let code = pdf::qr(r["number"].as_str().unwrap_or_default())?;
    let title = if r["kind"] == "received_virtual" { "Passport scan receipt" } else { "Passport receipt" };
    let out = pdf::render("receipt", json!({"org": org, "title": title, "number": r["number"], "rows": [["Passport", r["passport_number"]], ["Holder", r["holder_name"]], ["Candidate", r["candidate_number"]], ["Received from", r["source"]], ["Received", pdf::both_dates(r["occurred_at"].as_str())], ["Received by", r["staff"]], ["Branch", r["branch_name"]], ["Condition", r["condition"]]], "note": if r["kind"] == "received_virtual" { "Only a scan was received. The office does not hold the passport." } else { "The office holds the passport named above. Bring this receipt to collect it." }, "signatures": ["Received by", "Handed over by"]}), vec![("qr.svg".into(), code)]).await?;
    Ok(documents::serve(out, "application/pdf", &format!("receipt-{}.pdf", r["number"].as_str().unwrap_or_default()), false))
}
async fn dispatch_receipt(State(app): State<App>, a: Auth, Path(did): Path<Uuid>) -> Result<Response> {
    let mut tx = app.tx(a.org).await?;
    let d = row!(&mut tx, "select d.*, t.number as pp, '•••••' || t.number_last as masked, t.holder_name, u.name as staff, b.name as branch_name from passport_dispatches d join passports t on t.id = d.passport_id join users u on u.id = d.created_by left join branches b on b.id = d.branch_id where d.id = $1 and d.status in ('sent','returned','closed')", did)?;
    seen(&mut tx, &a, "passport.view", d["passport_id"].as_str().and_then(|s| s.parse().ok()).ok_or(Error::NotFound)?).await?;
    let org = org_name(&mut tx, &a).await?;
    let code = pdf::qr(d["number"].as_str().unwrap_or_default())?;
    let out = pdf::render("receipt", json!({"org": org, "title": "Passport dispatch receipt", "number": d["number"], "rows": [["Passport", format!("{} ({})", d["pp"].as_str().unwrap_or_default(), d["masked"].as_str().unwrap_or_default())], ["Holder", d["holder_name"]], ["Recipient", d["recipient"]], ["Organization", d["recipient_org"]], ["Destination", d["destination"]], ["Method", d["method"]], ["Tracking number", d["tracking_no"]], ["Dispatched", pdf::both_dates(d["dispatched_on"].as_str())], ["Expected return", pdf::both_dates(d["expected_return_on"].as_str())], ["Dispatched by", d["staff"]], ["Branch", d["branch_name"]]], "note": "Please confirm receipt by signing below and returning a copy.", "signatures": ["Dispatched by", "Received by"]}), vec![("qr.svg".into(), code)]).await?;
    Ok(documents::serve(out, "application/pdf", &format!("dispatch-{}.pdf", d["number"].as_str().unwrap_or_default()), false))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Labels { ids: Vec<Uuid> }
/// Labels carry our own record number, never the passport number.
async fn labels(State(app): State<App>, a: Auth, Json(b): Json<Labels>) -> Result<Response> {
    a.require("passport.view")?;
    if b.ids.is_empty() || b.ids.len() > 200 { return field("ids", "Choose 1 to 200 passports"); }
    let mut tx = app.tx(a.org).await?;
    let items = rows!(&mut tx, format!("select t.number, t.holder_name, b.code as branch from passports t left join branches b on b.id = coalesce(t.custody_branch_id, t.branch_id) where t.id = any($1) and {} order by t.number", scope(&a, "passport.view")), &b.ids)?;
    if items.is_empty() { return Err(Error::NotFound); }
    let mut files = Vec::new();
    for i in &items { let n = i["number"].as_str().unwrap_or_default(); files.push((format!("{n}.svg"), pdf::qr(n)?)); files.push((format!("{n}-bar.svg"), pdf::barcode(n)?)); }
    audit(&mut tx, &a, "passport.labels", "passports", None, json!({"count": items.len()})).await?;
    tx.commit().await?;
    Ok(documents::serve(pdf::render("labels", json!({"items": items}), files).await?, "application/pdf", "labels.pdf", false))
}
