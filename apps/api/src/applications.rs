//! Workflow versions, applications and the rules for moving a candidate from one stage to the next.
use crate::{ctx::*, demands, documents, error::{Error, Result, bad, conflict, field}, row, rows};
use axum::{Json, Router, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}, routing::{get, post, put}};
use chrono::Utc;
use erp_domain::workflow::{self, Gate, Graph, StageKind};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/workflows", get(workflows).post(create_workflow)).route("/workflows/{id}", get(workflow_one)).route("/workflows/{id}/draft", put(save_draft)).route("/workflows/{id}/publish", post(publish)).route("/workflows/{id}/default", post(make_default)).route("/workflows/{id}/migrate", post(migrate))
        .route("/applications", get(list).post(create)).route("/applications/board", get(board)).route("/applications/{id}", get(one)).route("/applications/{id}/move", post(move_stage)).route("/applications/{id}/move-requests/{req}", post(decide_move)).route("/applications/{id}/assign", post(assign)).route("/applications/{id}/readiness", get(readiness)).route("/applications/{id}/comparison", get(comparison))
}

// ---- workflows ----
/// The steps with the part of the journey each belongs to.
fn with_legs(g: &Graph) -> Value { let l = crate::desk::legs(g); g.stages.iter().map(|s| json!({"key": s.key, "name": s.name, "kind": s.kind, "leg": l.get(&s.key)})).collect::<Vec<_>>().into() }
async fn workflows(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("workflow.view")?;
    let mut tx = app.tx(a.org).await?;
    let mut items = rows!(&mut tx, "select w.id, w.name, w.country, w.branch_id, b.name as branch_name, w.is_default, (select version from workflow_versions v where v.workflow_id = w.id and v.status = 'published') as published_version, exists(select 1 from workflow_versions v where v.workflow_id = w.id and v.status = 'draft') as has_draft, (select graph from workflow_versions v where v.workflow_id = w.id order by (v.status = 'published') desc, v.version desc limit 1) as graph, (select count(*) from applications a join workflow_versions v on v.id = a.workflow_version_id where v.workflow_id = w.id and a.stage_kind in ('start','normal','selected')) as active_applications from workflows w left join branches b on b.id = w.branch_id where w.archived_at is null order by w.name")?;
    for w in &mut items { let g: Graph = serde_json::from_value(w["graph"].take())?; w["stages"] = with_legs(&g); w.as_object_mut().map(|o| o.remove("graph")); }
    Ok(Json(json!({"items": items})))
}
async fn workflow_one(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("workflow.view")?;
    let mut tx = app.tx(a.org).await?;
    let mut w = row!(&mut tx, "select id, name, country, branch_id, is_default from workflows where id = $1", id)?;
    w["versions"] = rows!(&mut tx, "select v.id, v.version, v.status, v.graph, v.published_at, (select count(*) from applications a where a.workflow_version_id = v.id and a.stage_kind in ('start','normal','selected')) as active_applications from workflow_versions v where v.workflow_id = $1 order by v.version desc", id)?.into();
    for v in w["versions"].as_array_mut().into_iter().flatten() { let g: Graph = serde_json::from_value(v["graph"].clone())?; v["stages"] = with_legs(&g); }
    Ok(Json(w))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewWorkflow { name: String, #[serde(default)] country: Option<String>, #[serde(default)] branch_id: Option<Uuid>, #[serde(default)] copy_from: Option<Uuid> }
async fn create_workflow(State(app): State<App>, a: Auth, Json(b): Json<NewWorkflow>) -> Result<(StatusCode, Json<Value>)> {
    a.require("workflow.manage")?;
    if b.name.trim().is_empty() || b.name.chars().count() > 80 { return field("name", "Enter a name of at most 80 characters"); }
    let mut tx = app.tx(a.org).await?;
    let graph: Value = match b.copy_from { Some(c) => sqlx::query_scalar("select graph from workflow_versions where workflow_id = $1 and status = 'published'").bind(c).fetch_one(&mut *tx).await?, None => serde_json::to_value(workflow::default_graph())? };
    let id: Uuid = sqlx::query_scalar("insert into workflows (org_id, name, country, branch_id, created_by) values ($1,$2,$3,$4,$5) returning id").bind(a.org).bind(b.name.trim()).bind(b.country.filter(|c| !c.is_empty())).bind(b.branch_id).bind(a.user).fetch_one(&mut *tx).await?;
    sqlx::query("insert into workflow_versions (org_id, workflow_id, version, graph, created_by) values ($1,$2,1,$3,$4)").bind(a.org).bind(id).bind(graph).bind(a.user).execute(&mut *tx).await?;
    audit(&mut tx, &a, "workflow.create", "workflows", Some(id), json!({"name": b.name})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
/// Saving never touches a published version: it changes the draft or starts a new one.
async fn save_draft(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(g): Json<Graph>) -> Result<Json<Value>> {
    a.require("workflow.manage")?;
    if g.stages.len() > 60 || g.transitions.len() > 400 { return bad("This workflow is too large"); }
    let mut tx = app.tx(a.org).await?;
    row!(&mut tx, "select 1 as ok from workflows where id = $1 and archived_at is null for update", id)?;
    let n = sqlx::query("update workflow_versions set graph = $2 where workflow_id = $1 and status = 'draft'").bind(id).bind(serde_json::to_value(&g)?).execute(&mut *tx).await?.rows_affected();
    if n == 0 { sqlx::query("insert into workflow_versions (org_id, workflow_id, version, graph, created_by) select $1, $2, max(version) + 1, $3, $4 from workflow_versions where workflow_id = $2").bind(a.org).bind(id).bind(serde_json::to_value(&g)?).bind(a.user).execute(&mut *tx).await?; }
    audit(&mut tx, &a, "workflow.draft", "workflows", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({"problems": g.problems()})))
}
async fn publish(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("workflow.manage")?;
    let mut tx = app.tx(a.org).await?;
    let (vid, version, graph): (Uuid, i32, Value) = sqlx::query_as("select id, version, graph from workflow_versions where workflow_id = $1 and status = 'draft' for update").bind(id).fetch_one(&mut *tx).await?;
    let g: Graph = serde_json::from_value(graph)?;
    let mut problems = g.problems();
    let codes: Vec<String> = g.stages.iter().flat_map(|s| s.required_documents.clone()).collect();
    let known: Vec<String> = sqlx::query_scalar("select code from document_types where code = any($1) and archived_at is null").bind(&codes).fetch_all(&mut *tx).await?;
    problems.extend(codes.iter().filter(|c| !known.contains(c)).map(|c| format!("There is no document type with the code {c}")));
    let candidate = app.resource("candidates")?;
    problems.extend(g.stages.iter().flat_map(|s| &s.required_fields).filter(|f| candidate.field(f).is_none()).map(|f| format!("Candidates have no field called {f}")));
    if !problems.is_empty() { return bad(problems.join(". ")); }
    sqlx::query("update workflow_versions set status = 'retired' where workflow_id = $1 and status = 'published'").bind(id).execute(&mut *tx).await?;
    sqlx::query("update workflow_versions set status = 'published', published_at = now(), published_by = $2 where id = $1").bind(vid).bind(a.user).execute(&mut *tx).await?;
    audit(&mut tx, &a, "workflow.publish", "workflows", Some(id), json!({"version": version})).await?;
    tx.commit().await?;
    Ok(Json(json!({"version": version})))
}
async fn make_default(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("workflow.manage")?;
    let mut tx = app.tx(a.org).await?;
    row!(&mut tx, "select 1 as ok from workflow_versions where workflow_id = $1 and status = 'published'", id)?;
    sqlx::query("update workflows set is_default = false where is_default").execute(&mut *tx).await?;
    sqlx::query("update workflows set is_default = true where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "workflow.default", "workflows", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Migrate { from_version: Uuid, #[serde(default)] mapping: HashMap<String, String>, #[serde(default)] commit: bool }
/// Moves running applications to the published version. Stages keep their key unless mapped.
async fn migrate(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Migrate>) -> Result<Json<Value>> {
    a.require("workflow.migrate")?;
    let mut tx = app.tx(a.org).await?;
    let (target, graph): (Uuid, Value) = sqlx::query_as("select id, graph from workflow_versions where workflow_id = $1 and status = 'published'").bind(id).fetch_one(&mut *tx).await?;
    row!(&mut tx, "select 1 as ok from workflow_versions where id = $1 and workflow_id = $2", b.from_version, id)?;
    if target == b.from_version { return bad("These applications already use the published version"); }
    let g: Graph = serde_json::from_value(graph)?;
    let groups: Vec<(String, String, i64)> = sqlx::query_as("select stage, stage_kind, count(*) from applications where workflow_version_id = $1 and stage_kind in ('start','normal','selected') group by 1, 2").bind(b.from_version).fetch_all(&mut *tx).await?;
    let mut plan = Vec::new();
    for (stage, kind, n) in &groups {
        let to = b.mapping.get(stage).unwrap_or(stage);
        let s = g.stage(to);
        let problem = match s { None => Some("Choose a stage in the new version"), Some(s) if matches!(s.kind, StageKind::Deployed | StageKind::Rejected | StageKind::Withdrawn) => Some("Running applications cannot be moved to a final stage"), Some(s) if s.kind == StageKind::Selected && kind != "selected" => Some("A migration cannot select candidates"), _ => None };
        plan.push(json!({"from": stage, "to": to, "applications": n, "problem": problem}));
    }
    let ready = plan.iter().all(|p| p["problem"].is_null());
    if b.commit {
        if !ready { return bad("Choose a valid target for every stage first"); }
        for (stage, _, _) in &groups {
            let to = b.mapping.get(stage).unwrap_or(stage);
            let s = g.stage(to).ok_or(Error::NotFound)?;
            sqlx::query("insert into application_events (org_id, application_id, from_stage, to_stage, from_version_id, version_id, reason, actor_id) select org_id, id, stage, $3, workflow_version_id, $2, 'Workflow version changed', $4 from applications where workflow_version_id = $1 and stage = $5 and stage_kind in ('start','normal','selected')").bind(b.from_version).bind(target).bind(to).bind(a.user).bind(stage).execute(&mut *tx).await?;
            sqlx::query("update applications set workflow_version_id = $2, stage = $3, stage_kind = $4, updated_at = now() where workflow_version_id = $1 and stage = $5 and stage_kind in ('start','normal','selected')").bind(b.from_version).bind(target).bind(to).bind(serde_json::to_value(s.kind)?.as_str()).bind(stage).execute(&mut *tx).await?;
        }
        sqlx::query("update move_requests r set status = 'rejected', decided_at = now() from applications p where p.id = r.application_id and p.workflow_version_id = $1 and r.status = 'pending'").bind(target).execute(&mut *tx).await?;
        audit(&mut tx, &a, "workflow.migrate", "workflows", Some(id), json!({"plan": plan})).await?;
        tx.commit().await?;
    }
    Ok(Json(json!({"plan": plan, "ready": ready, "done": b.commit})))
}

/// The most specific published workflow: country and branch, then country, then branch, then the default.
async fn choose_workflow(tx: &mut Tx, country: &str, branch: Option<Uuid>) -> Result<(Uuid, Graph)> {
    let found: Option<(Uuid, Value)> = sqlx::query_as("select v.id, v.graph from workflows w join workflow_versions v on v.workflow_id = w.id and v.status = 'published' where w.archived_at is null and (w.country = $1 or w.country is null) and (w.branch_id = $2 or w.branch_id is null) and (w.is_default or w.country is not null or w.branch_id is not null) order by (w.country is not null)::int * 2 + (w.branch_id is not null)::int desc, w.is_default desc, w.created_at limit 1").bind(country).bind(branch).fetch_optional(&mut **tx).await?;
    let Some((id, g)) = found else { return conflict("No published workflow applies. Publish one and make it the default") };
    Ok((id, serde_json::from_value(g)?))
}

// ---- applications ----
pub struct NewApplication<'a> { pub candidate: Uuid, pub vacancy: Uuid, pub source: &'a str, pub note: Option<String>, pub actor: Option<Uuid>, pub assigned: Option<Uuid> }
pub async fn apply(tx: &mut Tx, org: Uuid, n: NewApplication<'_>) -> Result<(Uuid, String)> {
    let v: Option<(Uuid, String, Option<Uuid>, String, chrono::NaiveDate, String, Option<String>, Option<i32>, Option<i32>)> = sqlx::query_as("select v.demand_id, v.status, v.branch_id, d.country, v.apply_by, d.status, d.gender, d.min_age, d.max_age from vacancies v join demands d on d.id = v.demand_id where v.id = $1 and v.archived_at is null").bind(n.vacancy).fetch_optional(&mut **tx).await?;
    let (demand, status, branch, country, apply_by, demand_status, gender, min, max) = v.ok_or(Error::NotFound)?;
    if status != "published" || !["published", "recruiting"].contains(&demand_status.as_str()) { return conflict("This vacancy is not open for applications"); }
    if apply_by < Utc::now().date_naive() { return conflict("The application deadline has passed"); }
    demands::require_valid_approval(tx, demand).await?;
    let (c_status, c_gender, dob, c_branch): (String, String, chrono::NaiveDate, Option<Uuid>) = sqlx::query_as("select status, gender, date_of_birth, branch_id from candidates where id = $1 and archived_at is null for update").bind(n.candidate).fetch_one(&mut **tx).await?;
    if c_status == "blacklisted" || c_status == "inactive" { return conflict("This candidate cannot apply at the moment"); }
    let age = Utc::now().date_naive().years_since(dob).and_then(|y| i32::try_from(y).ok()).unwrap_or(0);
    if min.is_some_and(|m| age < m) || max.is_some_and(|m| age > m) { return conflict("The candidate's age does not fit the requirements of this vacancy"); }
    if gender.is_some_and(|g| g != "any" && g != c_gender) { return conflict("The candidate does not meet the eligibility requirements of this vacancy"); }
    let rule = setting(tx, org, "recruitment").await?;
    let days = rule.as_ref().and_then(|r| r["reapplyAfterDays"].as_i64()).unwrap_or(30);
    let recent: bool = sqlx::query_scalar("select exists(select 1 from applications where candidate_id = $1 and vacancy_id = $2 and stage_kind in ('rejected','withdrawn') and updated_at > now() - make_interval(days => $3::int))").bind(n.candidate).bind(n.vacancy).bind(days as i32).fetch_one(&mut **tx).await?;
    if recent { return conflict(format!("This candidate applied for the vacancy less than {days} days ago")); }
    let limit = rule.as_ref().and_then(|r| r["maxActiveApplications"].as_i64()).unwrap_or(5);
    let active: i64 = sqlx::query_scalar("select count(*) from applications where candidate_id = $1 and stage_kind in ('start','normal','selected')").bind(n.candidate).fetch_one(&mut **tx).await?;
    if active >= limit { return conflict(format!("A candidate can have at most {limit} active applications")); }
    let (version, g) = choose_workflow(tx, &country, branch).await?;
    let start = g.start().ok_or(Error::NotFound)?;
    let number = next_number(tx, org, "applications", "APP").await?;
    let id: Uuid = sqlx::query_scalar("insert into applications (org_id, branch_id, number, candidate_id, vacancy_id, demand_id, workflow_version_id, stage, stage_kind, stage_due_at, source, cover_note, created_by, assigned_to) values ($1,$2,$3,$4,$5,$6,$7,$8,'start', now() + make_interval(hours => $9), $10,$11,$12,$13) returning id")
        .bind(org).bind(branch.or(c_branch)).bind(&number).bind(n.candidate).bind(n.vacancy).bind(demand).bind(version).bind(&start.key).bind(start.sla_hours.map(|h| h as i32)).bind(n.source).bind(n.note).bind(n.actor).bind(n.assigned).fetch_one(&mut **tx).await?;
    sqlx::query("insert into application_events (org_id, application_id, to_stage, version_id, actor_id) values ($1,$2,$3,$4,$5)").bind(org).bind(id).bind(&start.key).bind(version).bind(n.actor).execute(&mut **tx).await?;
    notify(tx, org, Notice { event: "application_received", category: "recruitment", title: format!("New application {number}"), link: format!("/app/pipeline/{id}"), permission: Some("application.move"), users: vec![], branch: branch.or(c_branch), key: format!("application:{id}") }).await?;
    Ok((id, number))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Create { candidate_id: Uuid, vacancy_id: Uuid, #[serde(default)] note: Option<String> }
async fn create(State(app): State<App>, a: Auth, headers: HeaderMap, Json(raw): Json<Value>) -> Result<(StatusCode, Json<Value>)> {
    let b: Create = serde_json::from_value(raw.clone()).map_err(|_| Error::Bad("Choose a candidate and a vacancy".into()))?;
    let mut tx = app.tx(a.org).await?;
    if let Some(r) = replay(&mut tx, &a, &headers, &raw).await? { return Ok((StatusCode::OK, Json(r))); }
    visible(&mut tx, &a, "candidate.view", "candidates", b.candidate_id).await?;
    visible(&mut tx, &a, "vacancy.view", "vacancies", b.vacancy_id).await?;
    let branch: Option<Uuid> = sqlx::query_scalar("select branch_id from vacancies where id = $1").bind(b.vacancy_id).fetch_one(&mut *tx).await?;
    a.require_in("application.create", branch)?;
    let (id, number) = apply(&mut tx, a.org, NewApplication { candidate: b.candidate_id, vacancy: b.vacancy_id, source: "staff", note: b.note, actor: Some(a.user), assigned: Some(a.user) }).await?;
    audit(&mut tx, &a, "application.create", "applications", Some(id), json!({"number": number})).await?;
    let out = json!({"id": id, "number": number});
    remember(&mut tx, &a, &headers, &raw, &out).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}

const LIST: &str = "t.id, t.number, t.stage, t.stage_kind, t.stage_since, t.stage_due_at, t.stage_due_at < now() and t.stage_kind in ('start','normal','selected') as overdue, t.source, t.created_at, t.branch_id, t.assigned_to, u.name as assigned_name, t.candidate_id, c.full_name as candidate_name, c.number as candidate_number, t.vacancy_id, v.title as vacancy_title, t.demand_id, d.country, e.name as employer_name, t.workflow_version_id, (select s->>'name' from jsonb_array_elements(w.graph->'stages') s where s->>'key' = t.stage) as stage_name";
const JOIN: &str = "applications t join candidates c on c.id = t.candidate_id join vacancies v on v.id = t.vacancy_id join demands d on d.id = t.demand_id join employers e on e.id = d.employer_id join workflow_versions w on w.id = t.workflow_version_id left join users u on u.id = t.assigned_to";
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQ { #[serde(default)] q: String, #[serde(default)] page: i64, stage: Option<String>, kind: Option<String>, vacancy_id: Option<Uuid>, candidate_id: Option<Uuid>, demand_id: Option<Uuid>, mine: Option<bool>, overdue: Option<bool> }
async fn list(State(app): State<App>, a: Auth, Query(q): Query<ListQ>) -> Result<Json<Value>> {
    a.require("application.view")?;
    let mut tx = app.tx(a.org).await?;
    let page = q.page.clamp(1, 100_000);
    let scope = a.scope_sql("application.view", "t");
    let wh = format!("where {scope} and ($1 = '' or t.number ilike '%' || $1 || '%' or c.full_name ilike '%' || $1 || '%') and ($2::text is null or t.stage = $2) and ($3::text is null or t.stage_kind = $3) and ($4::uuid is null or t.vacancy_id = $4) and ($5::uuid is null or t.candidate_id = $5) and ($6::uuid is null or t.demand_id = $6) and ($7::uuid is null or t.assigned_to = $7) and (not $8 or t.stage_due_at < now())");
    let mine = q.mine.unwrap_or(false).then_some(a.user);
    let items = rows!(&mut tx, format!("select {LIST} from {JOIN} {wh} order by t.created_at desc limit 50 offset {}", (page - 1) * 50), q.q.trim(), &q.stage, &q.kind, q.vacancy_id, q.candidate_id, q.demand_id, mine, q.overdue.unwrap_or(false))?;
    let total = row!(&mut tx, format!("select count(*) as n from {JOIN} {wh}"), q.q.trim(), &q.stage, &q.kind, q.vacancy_id, q.candidate_id, q.demand_id, mine, q.overdue.unwrap_or(false))?;
    Ok(Json(json!({"items": items, "total": total["n"], "page": page, "pageSize": 50})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BoardQ { version_id: Option<Uuid>, vacancy_id: Option<Uuid>, mine: Option<bool> }
/// One column per stage of a workflow version, with the newest 50 cards and the full count.
async fn board(State(app): State<App>, a: Auth, Query(q): Query<BoardQ>) -> Result<Json<Value>> {
    a.require("application.view")?;
    let mut tx = app.tx(a.org).await?;
    let scope = a.scope_sql("application.view", "t");
    let versions = rows!(&mut tx, format!("select w.id, f.name || ' v' || w.version as label, w.status, (select count(*) from applications t where t.workflow_version_id = w.id and {scope}) as applications from workflow_versions w join workflows f on f.id = w.workflow_id where w.status <> 'draft' order by (select count(*) from applications t where t.workflow_version_id = w.id) desc, w.published_at desc"))?;
    let Some(version) = q.version_id.or_else(|| versions.first().and_then(|v| v["id"].as_str()).and_then(|s| s.parse().ok())) else { return Ok(Json(json!({"versions": [], "columns": []}))) };
    let g: Graph = serde_json::from_value(sqlx::query_scalar("select graph from workflow_versions where id = $1").bind(version).fetch_one(&mut *tx).await?)?;
    let cards = rows!(&mut tx, format!("select * from (select {LIST}, row_number() over (partition by t.stage order by t.stage_since desc) as rank, count(*) over (partition by t.stage) as in_stage from {JOIN} where {scope} and t.workflow_version_id = $1 and ($2::uuid is null or t.vacancy_id = $2) and ($3::uuid is null or t.assigned_to = $3)) z where rank <= 50"), version, q.vacancy_id, q.mine.unwrap_or(false).then_some(a.user))?;
    let legs = crate::desk::legs(&g);
    let columns: Vec<Value> = g.stages.iter().map(|s| { let c: Vec<&Value> = cards.iter().filter(|c| c["stage"] == s.key).collect(); json!({"key": s.key, "name": s.name, "kind": s.kind, "leg": legs.get(&s.key), "count": c.first().map_or(0, |c| c["in_stage"].as_i64().unwrap_or(0)), "cards": c}) }).collect();
    Ok(Json(json!({"versions": versions, "version": version, "columns": columns, "moves": g.transitions})))
}

struct Loaded { candidate: Uuid, demand: Uuid, branch: Option<Uuid>, number: String, stage: String, version: Uuid, graph: Graph, country: String }
async fn load(tx: &mut Tx, id: Uuid) -> Result<Loaded> {
    let r: (Uuid, Uuid, Option<Uuid>, String, String, Uuid, Value, String) = sqlx::query_as("select t.candidate_id, t.demand_id, t.branch_id, t.number, t.stage, t.workflow_version_id, v.graph, d.country from applications t join workflow_versions v on v.id = t.workflow_version_id join demands d on d.id = t.demand_id where t.id = $1 for update of t").bind(id).fetch_one(&mut **tx).await?;
    Ok(Loaded { candidate: r.0, demand: r.1, branch: r.2, number: r.3, stage: r.4, version: r.5, graph: serde_json::from_value(r.6)?, country: r.7 })
}
async fn exists(tx: &mut Tx, sql: &'static str, id: Uuid) -> Result<bool> { Ok(sqlx::query_scalar(sql).bind(id).fetch_one(&mut **tx).await?) }
/// What still stands in the way of a set of gates, in words the user can act on.
async fn blockers(tx: &mut Tx, id: Uuid, l: &Loaded, gates: &[Gate]) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for g in gates {
        let (ok, text) = match g {
            Gate::DemandApproved => (exists(tx, "select exists(select 1 from demand_approvals where demand_id = $1 and status = 'approved' and valid_until >= current_date)", l.demand).await?, "The demand has no valid government approval".to_string()),
            Gate::CapacityAvailable => {
                sqlx::query("select 1 from demands where id = $1 for update").bind(l.demand).execute(&mut **tx).await?;
                let (approved, taken) = demands::capacity(tx, l.demand).await?;
                // A candidate who already holds a place does not need another one.
                let holds = exists(tx, "select exists(select 1 from application_events e join workflow_versions v on v.id = e.version_id, jsonb_array_elements(v.graph->'stages') s where e.application_id = $1 and s->>'key' = e.to_stage and s->>'kind' = 'selected')", id).await?;
                (holds || taken < approved, format!("All {approved} approved places are taken"))
            }
            Gate::PassportValid => (exists(tx, "select exists(select 1 from passports where candidate_id = $1 and archived_at is null and status = 'verified' and expires_on > current_date + interval '6 months')", l.candidate).await?, "A verified passport valid for more than 6 months is missing".into()),
            Gate::PassportInOffice => (exists(tx, "select exists(select 1 from passports where candidate_id = $1 and archived_at is null and custody_state = 'in_office')", l.candidate).await?, "The passport is not in the office".into()),
            Gate::InterviewPassed => (exists(tx, "select exists(select 1 from interviews where application_id = $1 and status = 'completed' and result = 'pass' and archived_at is null)", id).await?, "No passed interview is recorded".into()),
            Gate::MedicalFit => (exists(tx, "select exists(select 1 from medicals where application_id = $1 and status = 'fit' and expires_on >= current_date and archived_at is null) and not exists(select 1 from medicals m where application_id = $1 and status = 'unfit' and archived_at is null and not exists (select 1 from medicals n where n.application_id = $1 and n.status = 'fit' and n.created_at > m.created_at))", id).await?, "A valid medical result “fit” is missing".into()),
            Gate::TrainingCompleted => (exists(tx, "select exists(select 1 from trainings where application_id = $1 and status = 'completed' and archived_at is null)", id).await?, "Training is not completed".into()),
            Gate::VisaApproved => (exists(tx, "select exists(select 1 from visas where application_id = $1 and status = 'approved' and expires_on >= current_date and archived_at is null)", id).await?, "A valid approved visa is missing".into()),
            Gate::ContractSigned => (exists(tx, "select exists(select 1 from contracts where application_id = $1 and kind = 'employment' and status = 'signed' and archived_at is null)", id).await?, "The employment contract is not signed".into()),
            Gate::TicketBooked => (exists(tx, "select exists(select 1 from travels where application_id = $1 and status in ('booked','departed','arrived') and archived_at is null)", id).await?, "Travel is not booked".into()),
        };
        if !ok { out.push(text); }
    }
    Ok(out)
}
async fn stage_blockers(app: &App, tx: &mut Tx, id: Uuid, l: &Loaded, key: &str) -> Result<Vec<String>> {
    let s = l.graph.stage(key).ok_or(Error::NotFound)?;
    let mut out = blockers(tx, id, l, &s.gates).await?;
    if !s.required_documents.is_empty() {
        let have: Vec<String> = sqlx::query_scalar("select distinct t.code from documents d join document_types t on t.id = d.type_id where d.archived_at is null and d.status = 'verified' and (d.expires_on is null or d.expires_on >= current_date) and ((d.owner_type = 'candidates' and d.owner_id = $1) or (d.owner_type = 'applications' and d.owner_id = $2) or (d.owner_type = 'passports' and d.owner_id in (select id from passports where candidate_id = $1)))").bind(l.candidate).bind(id).fetch_all(&mut **tx).await?;
        for c in s.required_documents.iter().filter(|c| !have.contains(c)) {
            let name: Option<String> = sqlx::query_scalar("select name from document_types where code = $1").bind(c).fetch_optional(&mut **tx).await?;
            out.push(format!("The verified document “{}” is missing", name.unwrap_or_else(|| c.clone())));
        }
    }
    if s.kind == StageKind::Deployed { out.extend(papers_missing(tx, id, l).await?); }
    let def = app.resource("candidates")?;
    for f in &s.required_fields {
        let Some(f) = def.field(f) else { continue };
        let ok: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("select {} is not null from candidates where id = $1", f.name))).bind(l.candidate).fetch_one(&mut **tx).await?;
        if !ok { out.push(format!("The candidate's “{}” is empty", f.label)); }
    }
    Ok(out)
}
/// The papers that the checklist for departures names. Nobody travels without them, whatever the workflow says.
async fn papers_missing(tx: &mut Tx, id: Uuid, l: &Loaded) -> Result<Vec<String>> {
    Ok(documents::missing(tx, "applications", id, "travels", Some(&l.country)).await?.into_iter().map(|n| format!("The verified document “{n}” is missing")).collect())
}
/// Used when a departure is confirmed: the strictest set, whatever the workflow says.
pub async fn deployment_blockers(tx: &mut Tx, id: Uuid) -> Result<Vec<String>> {
    let l = load(tx, id).await?;
    let mut out = blockers(tx, id, &l, &[Gate::DemandApproved, Gate::CapacityAvailable, Gate::PassportValid, Gate::MedicalFit, Gate::VisaApproved, Gate::ContractSigned, Gate::TicketBooked]).await?;
    out.extend(papers_missing(tx, id, &l).await?);
    Ok(out)
}
async fn facts(tx: &mut Tx, l: &Loaded) -> Result<BTreeMap<String, String>> {
    let (gender, dob, exp, source): (String, chrono::NaiveDate, Option<i32>, Option<String>) = sqlx::query_as("select gender, date_of_birth, experience_years, source from candidates where id = $1").bind(l.candidate).fetch_one(&mut **tx).await?;
    let mut f = BTreeMap::from([("country".to_string(), l.country.clone()), ("gender".into(), gender), ("age".into(), Utc::now().date_naive().years_since(dob).unwrap_or(0).to_string())]);
    if let Some(e) = exp { f.insert("experience_years".into(), e.to_string()); }
    if let Some(s) = source { f.insert("source".into(), s); }
    Ok(f)
}

async fn one(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("application.view")?;
    let mut tx = app.tx(a.org).await?;
    let mut r = row!(&mut tx, format!("select {LIST}, t.cover_note, t.outcome_reason from {JOIN} where t.id = $1 and {}", a.scope_sql("application.view", "t")), id)?;
    let l = load(&mut tx, id).await?;
    let f = facts(&mut tx, &l).await?;
    let mut moves = Vec::new();
    for t in l.graph.transitions.iter().filter(|t| t.from == l.stage && t.condition.as_ref().is_none_or(|c| workflow::holds(c, &f))) {
        let s = l.graph.stage(&t.to).ok_or(Error::NotFound)?;
        moves.push(json!({"to": t.to, "name": s.name, "label": t.label, "kind": s.kind, "requiresApproval": t.requires_approval, "blockers": stage_blockers(&app, &mut tx, id, &l, &t.to).await?}));
    }
    r["moves"] = if a.can("application.move") { moves.into() } else { json!([]) };
    let legs = crate::desk::legs(&l.graph);
    r["stages"] = serde_json::to_value(l.graph.stages.iter().map(|s| json!({"key": s.key, "name": s.name, "kind": s.kind, "leg": legs.get(&s.key)})).collect::<Vec<_>>())?;
    r["history"] = rows!(&mut tx, "select e.id, e.from_stage, e.to_stage, e.reason, e.at, u.name as actor_name from application_events e left join users u on u.id = e.actor_id where e.application_id = $1 order by e.at desc, e.id", id)?.into();
    r["pendingMove"] = rows!(&mut tx, "select r.id, r.to_stage, r.reason, r.requested_by, u.name as requested_by_name, r.created_at from move_requests r join users u on u.id = r.requested_by where r.application_id = $1 and r.status = 'pending'", id)?.into_iter().next().unwrap_or(Value::Null);
    Ok(Json(r))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveBody { to: String, #[serde(default)] reason: Option<String> }
async fn move_stage(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<MoveBody>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "application.move", "applications", id).await?;
    let l = load(&mut tx, id).await?;
    let t = l.graph.transition(&l.stage, &b.to).ok_or_else(|| Error::Conflict("The workflow does not allow this move from the current stage".into()))?;
    let s = l.graph.stage(&b.to).ok_or(Error::NotFound)?;
    if let Some(c) = &t.condition && !workflow::holds(c, &facts(&mut tx, &l).await?) { return conflict("This candidate does not meet the condition of this move"); }
    let reason = b.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
    if matches!(s.kind, StageKind::Rejected | StageKind::Withdrawn) && reason.is_none() { return field("reason", "Give a reason"); }
    let stop = stage_blockers(&app, &mut tx, id, &l, &b.to).await?;
    if !stop.is_empty() { return conflict(stop.join("; ")); }
    if t.requires_approval {
        sqlx::query("insert into move_requests (org_id, application_id, from_stage, to_stage, reason, requested_by) values ($1,$2,$3,$4,$5,$6)").bind(a.org).bind(id).bind(&l.stage).bind(&b.to).bind(reason).bind(a.user).execute(&mut *tx).await?;
        audit(&mut tx, &a, "application.move_requested", "applications", Some(id), json!({"from": l.stage, "to": b.to})).await?;
        notify(&mut tx, a.org, Notice { event: "approval_needed", category: "recruitment", title: format!("{} needs approval to move to {}", l.number, s.name), link: format!("/app/pipeline/{id}"), permission: Some("application.approve_move"), users: vec![], branch: l.branch, key: format!("move:{id}:{}", Utc::now().timestamp_micros()) }).await?;
        tx.commit().await?;
        return Ok(Json(json!({"status": "awaiting_approval"})));
    }
    perform(&mut tx, &a, id, &l, &b.to, reason).await?;
    tx.commit().await?;
    Ok(Json(json!({"status": "moved"})))
}
/// The candidate takes the application back. Possible from every stage that has a way to a withdrawn stage.
pub async fn withdraw(tx: &mut Tx, a: &Auth, id: Uuid, reason: &str) -> Result<()> {
    let l = load(tx, id).await?;
    let to = l.graph.transitions.iter().filter(|t| t.from == l.stage).find(|t| l.graph.stage(&t.to).is_some_and(|s| s.kind == StageKind::Withdrawn)).map(|t| t.to.clone());
    let Some(to) = to else { return conflict("This application cannot be withdrawn online any more. Contact the office") };
    perform(tx, a, id, &l, &to, Some(reason)).await
}
async fn perform(tx: &mut Tx, a: &Auth, id: Uuid, l: &Loaded, to: &str, reason: Option<&str>) -> Result<()> {
    let s = l.graph.stage(to).ok_or(Error::NotFound)?;
    let kind = serde_json::to_value(s.kind)?;
    sqlx::query("update applications set stage = $2, stage_kind = $3, stage_since = now(), stage_due_at = now() + make_interval(hours => $4), outcome_reason = case when $3 in ('rejected','withdrawn') then $5 else outcome_reason end, updated_at = now(), version = version + 1 where id = $1").bind(id).bind(to).bind(kind.as_str()).bind(s.sla_hours.map(|h| h as i32)).bind(reason).execute(&mut **tx).await?;
    sqlx::query("insert into application_events (org_id, application_id, from_stage, to_stage, from_version_id, version_id, reason, actor_id) values ($1,$2,$3,$4,$5,$5,$6,$7)").bind(a.org).bind(id).bind(&l.stage).bind(to).bind(l.version).bind(reason).bind(a.user).execute(&mut **tx).await?;
    for t in &s.tasks {
        sqlx::query("insert into tasks (org_id, branch_id, status, title, due_on, priority, subject_type, subject_id, assigned_to, created_by) select $1, $2, 'open', $3, current_date + $4::int, 'normal', 'applications', $5, coalesce(assigned_to, $6), $6 from applications where id = $5").bind(a.org).bind(l.branch).bind(&t.title).bind(t.due_days as i32).bind(id).bind(a.user).execute(&mut **tx).await?;
    }
    match s.kind {
        StageKind::Deployed => { sqlx::query("update candidates set status = 'placed', updated_at = now(), version = version + 1 where id = $1 and status in ('registered','active')").bind(l.candidate).execute(&mut **tx).await?; }
        StageKind::Normal | StageKind::Selected => { sqlx::query("update candidates set status = 'active', updated_at = now(), version = version + 1 where id = $1 and status = 'registered'").bind(l.candidate).execute(&mut **tx).await?; }
        _ => {}
    }
    audit(tx, a, "application.move", "applications", Some(id), json!({"from": l.stage, "to": to, "reason": reason})).await?;
    if s.notify_candidate && let Some(u) = sqlx::query_scalar::<_, Option<Uuid>>("select user_id from candidates where id = $1").bind(l.candidate).fetch_one(&mut **tx).await? {
        notify(tx, a.org, Notice { event: "application_update", category: "recruitment", title: format!("Your application {} is now at: {}", l.number, s.name), link: "/portal/applications".into(), permission: None, users: vec![u], branch: None, key: format!("stage:{id}:{}", Utc::now().timestamp_micros()) }).await?;
    }
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecideMove { approve: bool, #[serde(default)] reason: Option<String> }
async fn decide_move(State(app): State<App>, a: Auth, Path((id, req)): Path<(Uuid, Uuid)>, Json(b): Json<DecideMove>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "application.approve_move", "applications", id).await?;
    let (from, to, by, reason): (String, String, Uuid, Option<String>) = sqlx::query_as("select from_stage, to_stage, requested_by, reason from move_requests where id = $1 and application_id = $2 and status = 'pending' for update").bind(req).bind(id).fetch_one(&mut *tx).await?;
    if by == a.user { return bad("Someone else must approve a move that you requested"); }
    sqlx::query("update move_requests set status = $2, decided_by = $3, decided_at = now() where id = $1").bind(req).bind(if b.approve { "approved" } else { "rejected" }).bind(a.user).execute(&mut *tx).await?;
    if b.approve {
        let l = load(&mut tx, id).await?;
        if l.stage != from { return conflict("The application has moved since this was requested"); }
        let stop = stage_blockers(&app, &mut tx, id, &l, &to).await?;
        if !stop.is_empty() { return conflict(stop.join("; ")); }
        perform(&mut tx, &a, id, &l, &to, reason.as_deref()).await?;
    }
    sqlx::query("insert into approvals (org_id, subject_type, subject_id, action, decision, reason, user_id) values ($1,'move_requests',$2,'move',$3,$4,$5)").bind(a.org).bind(req).bind(if b.approve { "approved" } else { "rejected" }).bind(b.reason).bind(a.user).execute(&mut *tx).await?;
    audit(&mut tx, &a, "application.move_decided", "applications", Some(id), json!({"to": to, "approved": b.approve})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Assign { user_id: Option<Uuid> }
async fn assign(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Assign>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "application.assign", "applications", id).await?;
    sqlx::query("update applications set assigned_to = $2, updated_at = now() where id = $1").bind(id).bind(b.user_id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "application.assign", "applications", Some(id), json!({"user": b.user_id})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn readiness(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "application.view", "applications", id).await?;
    let l = load(&mut tx, id).await?;
    let all = [("demand_approved", "Demand approved", Gate::DemandApproved), ("passport_valid", "Passport verified and valid", Gate::PassportValid), ("medical_fit", "Medical fit", Gate::MedicalFit), ("training_completed", "Training completed", Gate::TrainingCompleted), ("visa_approved", "Visa approved", Gate::VisaApproved), ("contract_signed", "Contract signed", Gate::ContractSigned), ("ticket_booked", "Travel booked", Gate::TicketBooked)];
    let mut items = Vec::new();
    for (k, label, g) in all { let b = blockers(&mut tx, id, &l, &[g]).await?; items.push(json!({"key": k, "label": label, "done": b.is_empty(), "problem": b.first()})); }
    for d in documents::checklist(&mut tx, "applications", id, "travels", Some(&l.country)).await? { items.push(json!({"key": d["code"], "label": d["name"], "done": d["done"], "problem": if d["done"] == json!(true) { Value::Null } else { "The verified document is missing".into() }})); }
    Ok(Json(json!({"items": items})))
}
/// Demand terms next to the offer and the signed contract, so that a mismatch is visible before departure.
async fn comparison(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("contract.view")?;
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "application.view", "applications", id).await?;
    const TERMS: &str = "trim_scale(salary)::text as salary, currency, trim_scale(hours_per_day)::text as hours_per_day, days_per_week, contract_months, accommodation, food, transport";
    let demand = row!(&mut tx, format!("select {TERMS} from demands where id = (select demand_id from applications where id = $1)"), id)?;
    let of = |kind: &'static str| format!("select {TERMS}, status, revision from contracts where application_id = $1 and kind = '{kind}' and status in ('draft','sent','signed') and archived_at is null order by status = 'signed' desc, revision desc limit 1");
    let offer = rows!(&mut tx, of("offer"), id)?.into_iter().next();
    let contract = rows!(&mut tx, of("employment"), id)?.into_iter().next();
    let terms: Vec<Value> = [("salary", "Monthly salary"), ("currency", "Currency"), ("hours_per_day", "Hours per day"), ("days_per_week", "Days per week"), ("contract_months", "Months"), ("accommodation", "Accommodation"), ("food", "Food"), ("transport", "Transport")].iter().map(|(k, label)| {
        let (d, o, c) = (&demand[*k], offer.as_ref().map(|o| &o[*k]), contract.as_ref().map(|c| &c[*k]));
        json!({"term": label, "demand": d, "offer": o, "contract": c, "differs": o.is_some_and(|o| o != d) || c.is_some_and(|c| c != d)})
    }).collect();
    Ok(Json(json!({"terms": terms, "offer": offer.is_some(), "contract": contract.is_some()})))
}
