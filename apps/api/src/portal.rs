//! The public website and the candidate portal. Every portal query is bound to the caller's own candidate
//! record; an id of someone else's record is answered as if it did not exist.
use crate::{applications, auth, ctx::*, documents::{self, Attach}, error::{Error, Result, bad, conflict, field}, row, rows, settings};
use axum::{Json, Router, extract::{DefaultBodyLimit, Multipart, Path, Query, State}, http::{HeaderMap, StatusCode}, routing::{get, post}};
use erp_domain::fields;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new().route("/public/site", get(site)).route("/public/pages", get(pages)).route("/public/pages/{slug}", get(page)).route("/public/jobs", get(jobs)).route("/public/jobs/{slug}", get(job)).route("/public/contact", post(contact))
        .route("/portal/overview", get(overview)).route("/portal/profile", get(profile).patch(save_profile)).route("/portal/document-types", get(types))
        .route("/portal/documents", get(files).post(upload).layer(DefaultBodyLimit::max(27 * 1024 * 1024))).route("/portal/documents/{id}/access", post(access))
        .route("/portal/applications", get(list).post(apply)).route("/portal/applications/{id}", get(one)).route("/portal/applications/{id}/withdraw", post(withdraw))
        .route("/portal/appointments", get(appointments)).route("/portal/tickets", get(tickets).post(ask)).route("/portal/privacy", get(privacy)).route("/portal/privacy/requests", post(ask_privacy)).route("/portal/consents/{id}/withdraw", post(withdraw_consent))
}

pub async fn public_org(app: &App) -> Result<Uuid> { Ok(sqlx::query_scalar("select id from organizations where slug = $1").bind(&app.cfg.public_org).fetch_one(&app.sys).await?) }
async fn website(tx: &mut Tx, org: Uuid) -> Result<Value> {
    let g = settings::GROUPS.iter().find(|g| g.key == "website").ok_or(Error::NotFound)?;
    Ok(settings::with_defaults(g, setting(tx, org, "website").await?.as_ref()))
}
async fn site(State(app): State<App>) -> Result<Json<Value>> {
    let org = public_org(&app).await?;
    let mut tx = app.tx(org).await?;
    let mut o = row!(&mut tx, "select name, name_ne, country from organizations where id = $1", org)?;
    o["website"] = website(&mut tx, org).await?;
    o["theme"] = settings::published(&mut tx).await?;
    let b = setting(&mut tx, org, "branding").await?.unwrap_or_default();
    o["branding"] = json!({"logo": b["logo"]["version"], "favicon": b["favicon"]["version"]});
    o["pages"] = rows!(&mut tx, "select slug, title, title_ne from pages where kind = 'page' and status = 'published' and archived_at is null order by position, title")?.into();
    o["captchaSiteKey"] = app.cfg.captcha.as_ref().map(|c| c.0.clone()).into();
    Ok(Json(o))
}
#[derive(Deserialize)]
struct PageQ { kind: Option<String> }
async fn pages(State(app): State<App>, Query(q): Query<PageQ>) -> Result<Json<Value>> {
    let mut tx = app.tx(public_org(&app).await?).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select kind, slug, title, title_ne, seo_description, left(body, 400) as excerpt, case when kind in ('faq','service') then body end as body, case when kind in ('faq','service') then body_ne end as body_ne, created_at, updated_at from pages where status = 'published' and archived_at is null and ($1::text is null or kind = $1) order by position, created_at desc limit 100", &q.kind)?})))
}
async fn page(State(app): State<App>, Path(slug): Path<String>) -> Result<Json<Value>> {
    let mut tx = app.tx(public_org(&app).await?).await?;
    Ok(Json(row!(&mut tx, "select kind, slug, title, title_ne, body, body_ne, seo_description, created_at, updated_at from pages where slug = $1 and status = 'published' and archived_at is null", slug)?))
}
const OPEN: &str = "v.status = 'published' and v.archived_at is null and v.apply_by >= current_date and d.status in ('published','recruiting') and exists (select 1 from demand_approvals g where g.demand_id = d.id and g.status = 'approved' and g.valid_until >= current_date)";
#[derive(Deserialize)]
struct JobQ { #[serde(default)] q: String, country: Option<String>, category: Option<String>, #[serde(default)] page: i64 }
async fn jobs(State(app): State<App>, Query(q): Query<JobQ>) -> Result<Json<Value>> {
    let org = public_org(&app).await?;
    let mut tx = app.tx(org).await?;
    let pay = website(&mut tx, org).await?["showSalary"] == json!(true);
    let page = q.page.clamp(1, 1000);
    let wh = format!("from vacancies v join demands d on d.id = v.demand_id where {OPEN} and ($1 = '' or v.title ilike '%' || $1 || '%' or v.title_ne ilike '%' || $1 || '%' or v.description ilike '%' || $1 || '%') and ($2::text is null or d.country = $2) and ($3::text is null or v.category = $3)");
    let (country, category) = (q.country.filter(|c| !c.is_empty()), q.category.filter(|c| !c.is_empty()));
    let items = rows!(&mut tx, format!("select v.id, v.slug, v.title, v.title_ne, v.category, d.country, v.openings, v.apply_by, v.published_at, d.contract_months, {} order by v.published_at desc, v.id limit 12 offset {}", if pay { format!("trim_scale(d.salary)::text as salary, d.currency {wh}") } else { format!("null as salary, null as currency {wh}") }, (page - 1) * 12), q.q.trim(), &country, &category)?;
    let total = row!(&mut tx, format!("select count(*) as n {wh}"), q.q.trim(), &country, &category)?;
    let filters = rows!(&mut tx, format!("select d.country, v.category, count(*) as n from vacancies v join demands d on d.id = v.demand_id where {OPEN} group by 1, 2"))?;
    Ok(Json(json!({"items": items, "total": total["n"], "page": page, "pageSize": 12, "filters": filters})))
}
async fn job(State(app): State<App>, Path(slug): Path<String>) -> Result<Json<Value>> {
    let org = public_org(&app).await?;
    let mut tx = app.tx(org).await?;
    let pay = website(&mut tx, org).await?["showSalary"] == json!(true);
    // The approval number is public on purpose: candidates can check it with the authority.
    let mut j = row!(&mut tx, format!("select v.id, v.slug, v.title, v.title_ne, v.category, v.description, v.requirements, v.openings, v.apply_by, v.published_at, d.country, d.hours_per_day::text as hours_per_day, d.days_per_week, d.contract_months, d.accommodation, d.food, d.transport, d.benefits, d.gender, d.min_age, d.max_age, d.education, d.experience_years, d.skills, trim_scale(d.salary)::text as salary, d.currency, (select lt_number from demand_approvals g where g.demand_id = d.id and g.status = 'approved' limit 1) as approval_number from vacancies v join demands d on d.id = v.demand_id where v.slug = $1 and {OPEN}"), slug)?;
    if !pay { j["salary"] = Value::Null; j["currency"] = Value::Null; }
    Ok(Json(j))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contact { name: String, contact: String, subject: String, message: String, #[serde(default)] captcha: Option<String> }
async fn contact(State(app): State<App>, headers: HeaderMap, Json(b): Json<Contact>) -> Result<StatusCode> {
    check_origin(&app.cfg, &headers)?;
    app.limit(&format!("contact:{}", req().ip), 5, 3600).await?;
    auth::verify_captcha(&app, b.captcha.as_deref()).await?;
    for (f, v, max) in [("name", &b.name, 120), ("contact", &b.contact, 120), ("subject", &b.subject, 160), ("message", &b.message, 4000)] { let n = v.trim().chars().count(); if n == 0 { return field(f, "Fill in this field"); } else if n > max { return field(f, format!("Use at most {max} characters")); } }
    let org = public_org(&app).await?;
    let mut tx = app.tx(org).await?;
    new_ticket(&mut tx, org, None, b.subject.trim(), b.message.trim(), Some((b.name.trim(), b.contact.trim()))).await?;
    tx.commit().await?;
    Ok(StatusCode::ACCEPTED)
}
async fn new_ticket(tx: &mut Tx, org: Uuid, candidate: Option<Uuid>, subject: &str, body: &str, from: Option<(&str, &str)>) -> Result<(Uuid, String)> {
    let number = next_number(tx, org, "tickets", "TKT").await?;
    let branch: Option<Uuid> = match candidate { Some(c) => sqlx::query_scalar("select branch_id from candidates where id = $1").bind(c).fetch_one(&mut **tx).await?, None => sqlx::query_scalar("select id from branches where archived_at is null order by is_head_office desc, created_at limit 1").fetch_optional(&mut **tx).await? };
    let id: Uuid = sqlx::query_scalar("insert into tickets (org_id, branch_id, number, status, subject, body, candidate_id, contact_name, contact) values ($1,$2,$3,'open',$4,$5,$6,$7,$8) returning id").bind(org).bind(branch).bind(&number).bind(subject).bind(body).bind(candidate).bind(from.map(|f| f.0)).bind(from.map(|f| f.1)).fetch_one(&mut **tx).await?;
    notify(tx, org, Notice { event: "ticket_received", category: "recruitment", title: format!("New support request {number}"), link: format!("/app/r/tickets/{id}"), permission: Some("ticket.update"), users: vec![], branch, key: format!("ticket:{id}") }).await?;
    Ok((id, number))
}

// ---- candidate portal ----
async fn overview(State(app): State<App>, c: Candidate) -> Result<Json<Value>> {
    let mut tx = app.tx(c.auth.org).await?;
    let mut o = row!(&mut tx, "select c.number, c.full_name, c.status, c.phone is not null and c.address is not null and c.emergency_phone is not null and c.education is not null as profile_complete, (select count(*) from applications a where a.candidate_id = c.id and a.stage_kind in ('start','normal','selected')) as active_applications, (select count(*) from documents d where d.owner_type = 'candidates' and d.owner_id = c.id and d.archived_at is null and d.status = 'rejected') as rejected_documents, exists(select 1 from passports p where p.candidate_id = c.id and p.archived_at is null) as passport_registered, (select custody_state from passports p where p.candidate_id = c.id and p.archived_at is null order by created_at desc limit 1) as passport_state from candidates c where c.id = $1", c.id)?;
    o["missingDocuments"] = documents::missing(&mut tx, "candidates", c.id, "applications", None).await?.into();
    o["nextAppointment"] = upcoming(&mut tx, c.id).await?.into_iter().next().unwrap_or_default();
    Ok(Json(o))
}
/// Fields a candidate may change. Name, birth date and gender must match the passport, so staff change them.
const OWN: &[&str] = &["name_ne", "phone", "address", "district", "province", "emergency_name", "emergency_phone", "education", "experience_years", "skills", "languages", "preferred_countries"];
async fn profile(State(app): State<App>, c: Candidate) -> Result<Json<Value>> {
    let mut tx = app.tx(c.auth.org).await?;
    let mut p = row!(&mut tx, "select number, full_name, name_ne, date_of_birth, gender, phone, email, address, district, province, emergency_name, emergency_phone, education, experience_years, skills, languages, preferred_countries, version from candidates where id = $1", c.id)?;
    p["fields"] = serde_json::to_value(app.resource("candidates")?.fields.iter().filter(|f| OWN.contains(&f.name)).collect::<Vec<_>>())?;
    Ok(Json(p))
}
async fn save_profile(State(app): State<App>, c: Candidate, Json(b): Json<Map<String, Value>>) -> Result<StatusCode> {
    if let Some(k) = b.keys().find(|k| !OWN.contains(&k.as_str())) { return field(k, "Only the office can change this. Send a support request"); }
    let def = app.resource("candidates")?;
    let v = fields::validate(&def.fields, &b, false).map_err(Error::Fields)?;
    if v.is_empty() { return bad("Nothing to change"); }
    let mut tx = app.tx(c.auth.org).await?;
    let mut q = sqlx::QueryBuilder::<sqlx::Postgres>::new("update candidates set updated_at = now(), version = version + 1");
    for (k, x) in &v { let f = def.field(k).ok_or(Error::NotFound)?; q.push(format!(", {} = ", f.name)); crate::engine::bind_value(&mut q, f, x); }
    q.push(" where id = ").push_bind(c.id);
    q.build().execute(&mut *tx).await?;
    audit(&mut tx, &c.auth, "portal.profile.update", "candidates", Some(c.id), json!({"fields": v.keys().collect::<Vec<_>>()})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn types(State(app): State<App>, c: Candidate) -> Result<Json<Value>> { let mut tx = app.tx(c.auth.org).await?; Ok(Json(json!({"items": rows!(&mut tx, "select id, code, name, has_expiry from document_types where portal_upload and archived_at is null order by name")?}))) }
/// Own uploads, plus finished papers the office prepared for this person.
const MINE: &str = "documents d join document_types t on t.id = d.type_id join document_versions v on v.document_id = d.id and v.version = d.current_version where d.archived_at is null and ((d.owner_type = 'candidates' and d.owner_id = $1 and t.portal_upload) or (d.status = 'verified' and t.code in ('contract_signed','visa_copy','ticket','insurance','orientation_certificate') and ((d.owner_type = 'candidates' and d.owner_id = $1) or (d.owner_type = 'applications' and d.owner_id in (select id from applications where candidate_id = $1)) or (d.owner_type = 'contracts' and d.owner_id in (select x.id from contracts x join applications a on a.id = x.application_id where a.candidate_id = $1)) or (d.owner_type = 'visas' and d.owner_id in (select x.id from visas x join applications a on a.id = x.application_id where a.candidate_id = $1)) or (d.owner_type = 'travels' and d.owner_id in (select x.id from travels x join applications a on a.id = x.application_id where a.candidate_id = $1)))))";
async fn files(State(app): State<App>, c: Candidate) -> Result<Json<Value>> {
    let mut tx = app.tx(c.auth.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, format!("select d.id, d.title, t.name as type_name, d.status, d.status_reason, d.expires_on, d.created_at, v.file_name, v.size, v.mime, v.scan_status, d.created_by = $2 as uploaded_by_me from {MINE} order by d.created_at desc"), c.id, c.auth.user)?})))
}
async fn upload(State(app): State<App>, c: Candidate, m: Multipart) -> Result<(StatusCode, Json<Value>)> {
    let u = documents::read_multipart(m).await?;
    let type_id: Uuid = match u.fields.get("typeId").and_then(|t| t.parse().ok()) { Some(t) => t, None => return field("typeId", "Choose a document type") };
    let mut tx = app.tx(c.auth.org).await?;
    let n: i64 = sqlx::query_scalar("select count(*) from documents where owner_type = 'candidates' and owner_id = $1 and archived_at is null").bind(c.id).fetch_one(&mut *tx).await?;
    if n >= 60 { return conflict("You have reached the limit of 60 documents. Contact the office"); }
    let branch: Option<Uuid> = sqlx::query_scalar("select branch_id from candidates where id = $1").bind(c.id).fetch_one(&mut *tx).await?;
    let out = documents::attach(&app, &mut tx, Attach { org: c.auth.org, user: c.auth.user, branch, owner_type: "candidates", owner_id: c.id, type_id, portal: true }, &u).await?;
    let id: Option<Uuid> = out["id"].as_str().and_then(|s| s.parse().ok());
    notify(&mut tx, c.auth.org, Notice { event: "document_uploaded", category: "documents", title: "A candidate uploaded a document to check".into(), link: format!("/app/documents?id={}", id.unwrap_or_default()), permission: Some("document.verify"), users: vec![], branch, key: format!("document:{}", id.unwrap_or_default()) }).await?;
    audit(&mut tx, &c.auth, "portal.document.upload", "documents", id, json!({})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": out["id"], "scanStatus": out["scanStatus"], "optimized": out["optimized"], "size": out["size"], "originalSize": out["originalSize"]}))))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Access { #[serde(default)] download: bool }
async fn access(State(app): State<App>, c: Candidate, Path(id): Path<Uuid>, Json(b): Json<Access>) -> Result<Json<Value>> {
    let mut tx = app.tx(c.auth.org).await?;
    row!(&mut tx, format!("select d.id from {MINE} and d.id = $2"), c.id, id)?;
    let out = documents::link(&app, &mut tx, c.auth.session, id, None, b.download).await?;
    audit(&mut tx, &c.auth, "portal.document.open", "documents", Some(id), json!({"download": b.download})).await?;
    tx.commit().await?;
    Ok(Json(out))
}
/// Stage names come from the workflow version. Internal reasons are shown only for a final result.
const APPLICATION: &str = "select a.id, a.number, v.title, v.title_ne, v.slug, d.country, a.stage_kind, a.created_at, a.stage_since, coalesce((select s->>'name' from jsonb_array_elements(w.graph->'stages') s where s->>'key' = a.stage), a.stage) as stage, a.stage as stage_key, w.graph, case when a.stage_kind = 'withdrawn' then a.outcome_reason end as outcome_reason from applications a join vacancies v on v.id = a.vacancy_id join demands d on d.id = a.demand_id join workflow_versions w on w.id = a.workflow_version_id where a.candidate_id = $1";
async fn list(State(app): State<App>, c: Candidate) -> Result<Json<Value>> { let mut tx = app.tx(c.auth.org).await?; Ok(Json(json!({"items": rows!(&mut tx, format!("{APPLICATION} order by a.created_at desc"), c.id)?.into_iter().map(placed).collect::<Result<Vec<_>>>()?}))) }
/// Candidates see which of the five legs they are on. The steps and rules of the workflow stay inside the office.
fn placed(mut a: Value) -> Result<Value> {
    let g: erp_domain::workflow::Graph = serde_json::from_value(a["graph"].take())?;
    let leg = a["stage_key"].as_str().and_then(|k| crate::desk::legs(&g).get(k).copied());
    a["leg"] = json!(leg);
    if let Some(o) = a.as_object_mut() { o.remove("graph"); o.remove("stage_key"); }
    Ok(a)
}
async fn one(State(app): State<App>, c: Candidate, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(c.auth.org).await?;
    let mut a = placed(row!(&mut tx, format!("{APPLICATION} and a.id = $2"), c.id, id)?)?;
    a["history"] = rows!(&mut tx, "select e.at, coalesce((select s->>'name' from jsonb_array_elements(w.graph->'stages') s where s->>'key' = e.to_stage), e.to_stage) as stage from application_events e join workflow_versions w on w.id = e.version_id where e.application_id = $1 order by e.at", id)?.into();
    a["interviews"] = rows!(&mut tx, "select round_name, starts_at, mode, location, meeting_url, status from interviews where application_id = $1 and archived_at is null order by starts_at", id)?.into();
    a["medicals"] = rows!(&mut tx, "select provider, appointment_at, status from medicals where application_id = $1 and archived_at is null order by created_at", id)?.into();
    a["travel"] = rows!(&mut tx, "select airline, flight_no, departs_at, from_airport, to_airport, arrives_at, status from travels where application_id = $1 and archived_at is null and status in ('booked','departed','arrived')", id)?.into();
    a["offers"] = rows!(&mut tx, "select kind, trim_scale(salary)::text as salary, currency, hours_per_day::text as hours_per_day, days_per_week, contract_months, accommodation, food, transport, benefits, signed_on, status from contracts where application_id = $1 and archived_at is null and status in ('sent','signed') order by created_at", id)?.into();
    Ok(Json(a))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Apply { vacancy_id: Uuid, #[serde(default)] note: Option<String> }
async fn apply(State(app): State<App>, c: Candidate, Json(b): Json<Apply>) -> Result<(StatusCode, Json<Value>)> {
    if b.note.as_ref().is_some_and(|n| n.chars().count() > 2000) { return field("note", "Use at most 2000 characters"); }
    app.limit(&format!("apply:{}", c.auth.user), 20, 3600).await?;
    let mut tx = app.tx(c.auth.org).await?;
    let (id, number) = applications::apply(&mut tx, c.auth.org, applications::NewApplication { candidate: c.id, vacancy: b.vacancy_id, source: "portal", note: b.note.filter(|n| !n.trim().is_empty()), actor: Some(c.auth.user), assigned: None }).await?;
    audit(&mut tx, &c.auth, "portal.apply", "applications", Some(id), json!({"number": number})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id, "number": number}))))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Why { reason: String }
async fn withdraw(State(app): State<App>, c: Candidate, Path(id): Path<Uuid>, Json(b): Json<Why>) -> Result<StatusCode> {
    let reason = b.reason.trim();
    if reason.is_empty() || reason.chars().count() > 500 { return field("reason", "Give a reason of at most 500 characters"); }
    let mut tx = app.tx(c.auth.org).await?;
    row!(&mut tx, "select id from applications where id = $1 and candidate_id = $2", id, c.id)?;
    applications::withdraw(&mut tx, &c.auth, id, reason).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn upcoming(tx: &mut Tx, id: Uuid) -> Result<Vec<Value>> {
    rows!(tx, "select * from (select 'interview' as kind, i.round_name as title, i.starts_at, i.location, i.meeting_url, i.status from interviews i join applications a on a.id = i.application_id where a.candidate_id = $1 and i.archived_at is null union all select 'medical', 'Medical check at ' || m.provider, m.appointment_at, m.provider, null, m.status from medicals m join applications a on a.id = m.application_id where a.candidate_id = $1 and m.archived_at is null and m.appointment_at is not null union all select 'visa', 'Visa appointment', x.appointment_at, x.centre, null, x.status from visas x join applications a on a.id = x.application_id where a.candidate_id = $1 and x.archived_at is null and x.appointment_at is not null union all select 'appointment', t.title, t.starts_at, t.location, null, t.status from appointments t where t.candidate_id = $1 and t.visible_to_candidate and t.archived_at is null) q where starts_at > now() - interval '1 hour' and coalesce(status, '') <> 'cancelled' order by starts_at limit 50", id)
}
async fn appointments(State(app): State<App>, c: Candidate) -> Result<Json<Value>> { let mut tx = app.tx(c.auth.org).await?; Ok(Json(json!({"items": upcoming(&mut tx, c.id).await?}))) }
async fn tickets(State(app): State<App>, c: Candidate) -> Result<Json<Value>> { let mut tx = app.tx(c.auth.org).await?; Ok(Json(json!({"items": rows!(&mut tx, "select id, number, subject, body, case when status <> 'open' then reply end as reply, status, created_at from tickets where candidate_id = $1 and archived_at is null order by created_at desc limit 100", c.id)?}))) }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask { subject: String, message: String }
async fn ask(State(app): State<App>, c: Candidate, Json(b): Json<Ask>) -> Result<(StatusCode, Json<Value>)> {
    for (f, v, max) in [("subject", &b.subject, 160), ("message", &b.message, 4000)] { let n = v.trim().chars().count(); if n == 0 || n > max { return field(f, format!("Enter 1 to {max} characters")); } }
    app.limit(&format!("ticket:{}", c.auth.user), 10, 3600).await?;
    let mut tx = app.tx(c.auth.org).await?;
    let (id, number) = new_ticket(&mut tx, c.auth.org, Some(c.id), b.subject.trim(), b.message.trim(), None).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id, "number": number}))))
}
async fn privacy(State(app): State<App>, c: Candidate) -> Result<Json<Value>> {
    let mut tx = app.tx(c.auth.org).await?;
    Ok(Json(json!({"consents": rows!(&mut tx, "select id, purpose, notice_version, given_at, withdrawn_at from consents where candidate_id = $1 order by given_at desc", c.id)?, "requests": rows!(&mut tx, "select id, number, kind, status, outcome, created_at from privacy_requests where candidate_id = $1 order by created_at desc", c.id)?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PrivacyAsk { kind: String, #[serde(default)] details: Option<String> }
async fn ask_privacy(State(app): State<App>, c: Candidate, Json(b): Json<PrivacyAsk>) -> Result<(StatusCode, Json<Value>)> {
    if !["access", "correction", "erasure"].contains(&b.kind.as_str()) { return field("kind", "Choose a request"); }
    if b.details.as_ref().is_some_and(|d| d.chars().count() > 2000) { return field("details", "Use at most 2000 characters"); }
    let mut tx = app.tx(c.auth.org).await?;
    let open: bool = sqlx::query_scalar("select exists(select 1 from privacy_requests where candidate_id = $1 and kind = $2 and status in ('open','in_progress'))").bind(c.id).bind(&b.kind).fetch_one(&mut *tx).await?;
    if open { return conflict("You already have an open request of this kind"); }
    let number = next_number(&mut tx, c.auth.org, "privacy_requests", "PRV").await?;
    let id: Uuid = sqlx::query_scalar("insert into privacy_requests (org_id, branch_id, number, status, candidate_id, kind, details, created_by) select $1, branch_id, $2, 'open', id, $4, $5, $6 from candidates where id = $3 returning id").bind(c.auth.org).bind(&number).bind(c.id).bind(&b.kind).bind(&b.details).bind(c.auth.user).fetch_one(&mut *tx).await?;
    notify(&mut tx, c.auth.org, Notice { event: "privacy_request", category: "compliance", title: format!("New privacy request {number}"), link: format!("/app/r/privacy_requests/{id}"), permission: Some("privacy.manage"), users: vec![], branch: None, key: format!("privacy:{id}") }).await?;
    audit(&mut tx, &c.auth, "portal.privacy_request", "privacy_requests", Some(id), json!({"kind": b.kind})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id, "number": number}))))
}
async fn withdraw_consent(State(app): State<App>, c: Candidate, Path(id): Path<Uuid>) -> Result<StatusCode> {
    let mut tx = app.tx(c.auth.org).await?;
    let n = sqlx::query("update consents set withdrawn_at = now(), updated_at = now() where id = $1 and candidate_id = $2 and withdrawn_at is null").bind(id).bind(c.id).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return Err(Error::NotFound); }
    audit(&mut tx, &c.auth, "portal.consent.withdraw", "consents", Some(id), json!({})).await?;
    notify(&mut tx, c.auth.org, Notice { event: "consent_withdrawn", category: "compliance", title: "A candidate withdrew consent".into(), link: format!("/app/r/candidates/{}", c.id), permission: Some("privacy.manage"), users: vec![], branch: None, key: format!("consent:{id}") }).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
