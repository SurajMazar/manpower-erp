//! The home desk. Every widget is its own request and checks its own permission, so a layout can never
//! show more than the person may see. Layouts are data: a list of known widgets and sizes.
use crate::{crypto, ctx::*, error::{Result, bad}, mail, row, rows};
use axum::{Json, Router, extract::{Path, Query, State}, http::StatusCode, routing::{get, put}};
use erp_domain::workflow::{Graph, StageKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new().route("/desk", get(desk)).route("/desk/layout", put(save_layout)).route("/desk/widget/{name}", get(widget)).route("/candidates/journeys", get(journeys)).route("/tables", get(tables)).route("/tables/{name}", put(save_table)).route("/drafts/{kind}", get(draft).put(save_draft).delete(drop_draft))
}

/// Where a stage belongs on the way from registration to departure. Stages an office invents keep the leg of the one before.
pub fn legs(g: &Graph) -> HashMap<String, &'static str> {
    let mut last = "register";
    g.stages.iter().map(|s| {
        let k = format!("{} {}", s.key, s.name).to_lowercase();
        let has = |w: &[&str]| w.iter().any(|x| k.contains(x));
        if matches!(s.kind, StageKind::Deployed) || has(&["travel", "ticket", "depart", "deploy", "flight"]) { last = "travel"; }
        else if has(&["visa", "contract", "permit", "embassy"]) { last = "visa"; }
        else if has(&["medical", "training", "orientation"]) { last = "medical"; }
        else if matches!(s.kind, StageKind::Selected) || has(&["interview", "shortlist", "select", "trade test"]) { last = "select"; }
        else if matches!(s.kind, StageKind::Start) { last = "register"; }
        (s.key.clone(), last)
    }).collect()
}

/// name, what it shows, the permissions of which one is needed (empty: everyone with a desk), its usual size
const WIDGETS: &[(&str, &str, &[&str], &str)] = &[
    ("queue", "Needs attention", &[], "l"), ("journey", "The journey", &["application.view"], "x"), ("today", "Coming up", &["interview.view", "appointment.view", "travel.view", "medical.view"], "s"), ("tasks", "My tasks", &["task.view"], "s"),
    ("custody", "Passports in our care", &["passport.view"], "m"), ("approvals", "Government approvals", &["demand.view"], "m"), ("activity", "Latest moves", &["application.view"], "m"), ("visas", "Visas by state", &["visa.view"], "s"),
    ("departures", "Departures, 12 months", &["travel.view"], "m"), ("money", "Cash and dues", &["accounting.view"], "x"), ("result", "Income and expense", &["accounting.view"], "l"), ("branches", "Branches", &["branch.view"], "m"), ("system", "System health", &["job.view"], "s"),
];
const SIZES: &[&str] = &["s", "m", "l", "x"];
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Tile { w: String, s: String }

fn allowed(a: &Auth, w: &str) -> bool { WIDGETS.iter().find(|x| x.0 == w).is_some_and(|x| x.2.is_empty() || x.2.iter().any(|p| a.can(p))) }
fn built_in(a: &Auth) -> Vec<Tile> {
    let names: &[(&str, &str)] = if a.is_super || a.can("settings.manage") { &[("journey", "x"), ("queue", "l"), ("today", "s"), ("custody", "m"), ("approvals", "m"), ("money", "x"), ("branches", "m"), ("activity", "m"), ("system", "s")] }
        else if a.can("accounting.view") && !a.can("application.move") { &[("money", "x"), ("queue", "l"), ("tasks", "s"), ("result", "x")] }
        else if a.can("passport.inventory") && !a.can("application.move") { &[("custody", "x"), ("queue", "l"), ("today", "s"), ("tasks", "s")] }
        else { &[("journey", "x"), ("queue", "l"), ("today", "s"), ("approvals", "m"), ("activity", "m"), ("departures", "m"), ("tasks", "m")] };
    names.iter().filter(|(w, _)| allowed(a, w)).map(|(w, s)| Tile { w: (*w).into(), s: (*s).into() }).collect()
}
fn check(t: &[Tile]) -> Result<()> {
    let names: HashSet<&str> = t.iter().map(|t| t.w.as_str()).collect();
    if t.is_empty() || names.len() != t.len() || t.iter().any(|t| !WIDGETS.iter().any(|w| w.0 == t.w) || !SIZES.contains(&t.s.as_str())) { return bad("This arrangement is not valid"); }
    Ok(())
}
/// Own arrangement, then the one for the person's role, then the office's, then the built-in one.
async fn desk(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("dashboard.view")?;
    let mut tx = app.tx(a.org).await?;
    let own: Value = sqlx::query_scalar("select coalesce(prefs->'desk', 'null') from users where id = $1").bind(a.user).fetch_one(&mut *tx).await?;
    let office = setting(&mut tx, a.org, "desk_layouts").await?.unwrap_or_default();
    let roles: Vec<Uuid> = sqlx::query_scalar("select role_id from user_roles where user_id = $1 and (expires_at is null or expires_at > now()) order by created_at").bind(a.user).fetch_all(&mut *tx).await?;
    let read = |v: &Value| serde_json::from_value::<Vec<Tile>>(v.clone()).ok().filter(|t| check(t).is_ok());
    let (from, mut tiles) = read(&own).map(|t| ("personal", t)).or_else(|| roles.iter().find_map(|r| read(&office["roles"][r.to_string()])).map(|t| ("role", t))).or_else(|| read(&office["default"]).map(|t| ("office", t))).unwrap_or_else(|| ("built_in", built_in(&a)));
    tiles.retain(|t| allowed(&a, &t.w));
    let widgets: Vec<Value> = WIDGETS.iter().filter(|w| allowed(&a, w.0)).map(|w| json!({"name": w.0, "label": w.1, "size": w.3})).collect();
    let mut out = json!({"from": from, "tiles": tiles, "widgets": widgets});
    if a.can("settings.manage") { out["roles"] = rows!(&mut tx, "select id, name from roles where archived_at is null order by name")?.into(); }
    Ok(Json(out))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Save { scope: String, #[serde(default)] role_id: Option<Uuid>, tiles: Option<Vec<Tile>> }
async fn save_layout(State(app): State<App>, a: Auth, Json(b): Json<Save>) -> Result<StatusCode> {
    a.require("dashboard.view")?;
    if let Some(t) = &b.tiles { check(t)?; }
    let v = serde_json::to_value(&b.tiles)?;
    let mut tx = app.tx(a.org).await?;
    match (b.scope.as_str(), b.role_id) {
        ("personal", None) => { sqlx::query("update users set prefs = case when $2::jsonb = 'null' then prefs - 'desk' else jsonb_set(prefs, '{desk}', $2) end, updated_at = now() where id = $1").bind(a.user).bind(&v).execute(&mut *tx).await?; }
        ("office", None) | ("role", Some(_)) => {
            a.require("settings.manage")?;
            let mut all = setting(&mut tx, a.org, "desk_layouts").await?.filter(Value::is_object).unwrap_or_else(|| json!({}));
            if let Some(r) = b.role_id {
                row!(&mut tx, "select id from roles where id = $1 and archived_at is null", r)?;
                if !all["roles"].is_object() { all["roles"] = json!({}); }
                all["roles"][r.to_string()] = v.clone();
            } else { all["default"] = v.clone(); }
            mail::put_setting(&mut tx, &a, "desk_layouts", &all).await?;
            audit(&mut tx, &a, "desk.layout", "settings", b.role_id, json!({"scope": b.scope, "widgets": v})).await?;
        }
        _ => return bad("Choose who this arrangement is for"),
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- tables: the columns an office starts with ----
async fn tables(State(app): State<App>, a: Auth) -> Result<Json<Value>> { let mut tx = app.tx(a.org).await?; Ok(Json(setting(&mut tx, a.org, "table_layouts").await?.unwrap_or_else(|| json!({})))) }
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Columns { order: Vec<String>, hidden: Vec<String> }
async fn save_table(State(app): State<App>, a: Auth, Path(name): Path<String>, Json(b): Json<Option<Columns>>) -> Result<StatusCode> {
    a.require("settings.manage")?;
    let word = |s: &str| !s.is_empty() && s.len() <= 60 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !word(&name) || b.as_ref().is_some_and(|b| b.order.len() > 80 || b.hidden.len() > 80 || !b.order.iter().chain(&b.hidden).all(|s| word(s))) { return bad("These columns are not valid"); }
    let mut tx = app.tx(a.org).await?;
    let mut all = setting(&mut tx, a.org, "table_layouts").await?.filter(Value::is_object).unwrap_or_else(|| json!({}));
    match &b { Some(c) => all[&name] = serde_json::to_value(c)?, None => { all.as_object_mut().map(|m| m.remove(&name)); } }
    mail::put_setting(&mut tx, &a, "table_layouts", &all).await?;
    audit(&mut tx, &a, "table.layout", "settings", None, json!({"table": name})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- drafts: forms that were not finished, encrypted and only for the person who wrote them ----
const DRAFTS: &[(&str, &str)] = &[("candidate", "candidate.create"), ("voucher", "accounting.voucher.create"), ("demand", "demand.create")];
fn draft_kind(a: &Auth, kind: &str) -> Result<()> { let Some(d) = DRAFTS.iter().find(|d| d.0 == kind) else { return Err(crate::error::Error::NotFound) }; a.require(d.1) }
async fn draft(State(app): State<App>, a: Auth, Path(kind): Path<String>) -> Result<Json<Value>> {
    draft_kind(&a, &kind)?;
    let mut tx = app.tx(a.org).await?;
    let d: Option<(String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as("select body_enc, updated_at from drafts where user_id = $1 and kind = $2").bind(a.user).bind(&kind).fetch_optional(&mut *tx).await?;
    Ok(Json(match d { Some((b, at)) => json!({"body": serde_json::from_str::<Value>(&crypto::open(&app.cfg, &format!("draft:{}:{kind}", a.user), &b)?)?, "updatedAt": at}), None => json!({"body": null}) }))
}
async fn save_draft(State(app): State<App>, a: Auth, Path(kind): Path<String>, Json(b): Json<Value>) -> Result<StatusCode> {
    draft_kind(&a, &kind)?;
    let text = serde_json::to_string(&b)?;
    if !b.is_object() || text.len() > 60_000 { return bad("This draft cannot be saved"); }
    let mut tx = app.tx(a.org).await?;
    sqlx::query("insert into drafts (org_id, user_id, kind, body_enc) values ($1,$2,$3,$4) on conflict (user_id, kind) do update set body_enc = excluded.body_enc, updated_at = now()").bind(a.org).bind(a.user).bind(&kind).bind(crypto::seal(&app.cfg, &format!("draft:{}:{kind}", a.user), &text)?).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn drop_draft(State(app): State<App>, a: Auth, Path(kind): Path<String>) -> Result<StatusCode> {
    draft_kind(&a, &kind)?;
    let mut tx = app.tx(a.org).await?;
    sqlx::query("delete from drafts where user_id = $1 and kind = $2").bind(a.user).bind(&kind).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- journeys: the latest placement of some candidates ----
#[derive(Deserialize)]
struct Ids { ids: String }
async fn journeys(State(app): State<App>, a: Auth, Query(q): Query<Ids>) -> Result<Json<Value>> {
    a.require("application.view")?;
    let ids: Vec<Uuid> = q.ids.split(',').filter_map(|s| s.parse().ok()).take(100).collect();
    let mut tx = app.tx(a.org).await?;
    let found = rows!(&mut tx, format!("select distinct on (t.candidate_id) t.candidate_id, t.id, t.stage, t.stage_kind, t.stage_since, t.stage_due_at < now() and t.stage_kind in ('start','normal','selected') as late, t.workflow_version_id as version, v.title as vacancy, d.country from applications t join vacancies v on v.id = t.vacancy_id join demands d on d.id = t.demand_id where t.candidate_id = any($1) and {} order by t.candidate_id, t.stage_kind in ('rejected','withdrawn'), t.created_at desc", a.scope_sql("application.view", "t")), &ids)?;
    let graphs = graphs(&mut tx).await?;
    Ok(Json(json!({"items": found.into_iter().map(|mut r| { place(&mut r, &graphs); r }).collect::<Vec<_>>()})))
}
type Graphs = HashMap<String, (Graph, HashMap<String, &'static str>)>;
async fn graphs(tx: &mut Tx) -> Result<Graphs> {
    let all: Vec<(Uuid, Value)> = sqlx::query_as("select id, graph from workflow_versions where status <> 'draft'").fetch_all(&mut **tx).await?;
    all.into_iter().map(|(id, g)| { let g: Graph = serde_json::from_value(g)?; let l = legs(&g); Ok((id.to_string(), (g, l))) }).collect()
}
fn place(r: &mut Value, all: &Graphs) {
    let Some((g, l)) = r["version"].as_str().and_then(|v| all.get(v)) else { return };
    let key = r["stage"].as_str().unwrap_or_default().to_string();
    let path: Vec<&str> = g.stages.iter().filter(|s| !matches!(s.kind, StageKind::Rejected | StageKind::Withdrawn)).map(|s| s.key.as_str()).collect();
    r["stage_name"] = g.stage(&key).map_or(key.clone().into(), |s| s.name.clone().into());
    r["leg"] = l.get(&key).copied().into(); r["step"] = path.iter().position(|k| *k == key).map(|i| i + 1).into(); r["steps"] = path.len().into();
}

// ---- widgets ----
async fn widget(State(app): State<App>, a: Auth, Path(name): Path<String>) -> Result<Json<Value>> {
    a.require("dashboard.view")?;
    let Some(w) = WIDGETS.iter().find(|w| w.0 == name) else { return Err(crate::error::Error::NotFound) };
    if !allowed(&a, &name) { a.require(w.2[0])?; }
    let mut tx = app.tx(a.org).await?;
    let tx = &mut tx;
    Ok(Json(match name.as_str() {
        "queue" => queue(tx, &a).await?,
        "journey" => journey(tx, &a).await?,
        "today" => today(tx, &a).await?,
        "tasks" => json!({"items": rows!(tx, "select id, title, due_on, priority, due_on < current_date as late from tasks where assigned_to = $1 and status in ('open','in_progress') and archived_at is null order by due_on nulls last limit 8", a.user)?}),
        "custody" => custody(tx, &a).await?,
        "approvals" => json!({"items": rows!(tx, format!("select d.id, g.lt_number, g.approved_on, g.valid_until, g.approved_workers, (select count(*) from applications t where t.demand_id = d.id and t.stage_kind in ('selected','normal','deployed') and exists (select 1 from application_events e join workflow_versions v on v.id = e.version_id, jsonb_array_elements(v.graph->'stages') s where e.application_id = t.id and s->>'key' = e.to_stage and s->>'kind' in ('selected','deployed'))) as filled, d.job_title, d.country, m.name as employer from demand_approvals g join demands d on d.id = g.demand_id join employers m on m.id = d.employer_id where g.status = 'approved' and d.archived_at is null and g.valid_until >= current_date - 30 and {} order by g.valid_until limit 6", a.scope_sql("demand.view", "d")))?}),
        "activity" => {
            let mut items = rows!(tx, format!("select e.id, e.at, e.from_stage, e.to_stage, e.version_id as version, t.id as application_id, c.full_name as name, u.name as actor from application_events e join applications t on t.id = e.application_id join candidates c on c.id = t.candidate_id left join users u on u.id = e.actor_id where {} order by e.at desc limit 9", a.scope_sql("application.view", "t")))?;
            let all = graphs(tx).await?;
            for r in &mut items { r["stage"] = r["to_stage"].clone(); place(r, &all); }
            json!({"items": items})
        }
        "visas" => json!({"items": rows!(tx, format!("select t.status as label, count(*) as value from visas t where {} and archived_at is null group by 1 order by 2 desc", a.scope_sql("visa.view", "t")))?}),
        "departures" => json!({"items": rows!(tx, format!("select to_char(m, 'YYYY-MM') as label, (select count(*) from travels t where {} and t.status in ('departed','arrived') and date_trunc('month', t.departs_at at time zone 'Asia/Kathmandu') = m) as value from generate_series(date_trunc('month', now() at time zone 'Asia/Kathmandu') - interval '11 months', date_trunc('month', now() at time zone 'Asia/Kathmandu'), interval '1 month') m order by m", a.scope_sql("travel.view", "t")))?}),
        "money" => cash(tx, &a).await?,
        "result" => json!({"items": rows!(tx, format!("select to_char(m, 'YYYY-MM') as label, trim_scale(coalesce(x.income, 0))::text as income, trim_scale(coalesce(x.expense, 0))::text as expense from generate_series(date_trunc('month', now() at time zone 'Asia/Kathmandu') - interval '11 months', date_trunc('month', now() at time zone 'Asia/Kathmandu'), interval '1 month') m left join (select date_trunc('month', v.date::timestamp) as month, sum(l.credit - l.debit) filter (where c.class = 'income') as income, sum(l.debit - l.credit) filter (where c.class = 'expense') as expense from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where v.status = 'posted' and v.type <> 'closing' and {} group by 1) x on x.month = m order by m", a.scope_sql("accounting.view", "v")))?}),
        "branches" => {
            let part = |p: &str, t: &str, more: &str| if a.can(p) { format!("(select count(*) from {t} t where t.branch_id = b.id and {} {more})", a.scope_sql(p, "t")) } else { "null::bigint".into() };
            json!({"items": rows!(tx, format!("select b.id, b.name, {} as candidates, {} as active, {} as passports from branches b where {} and b.archived_at is null order by 3 desc nulls last, b.name limit 12", part("candidate.view", "candidates", "and t.archived_at is null"), part("application.view", "applications", "and t.stage_kind in ('start','normal','selected')"), part("passport.view", "passports", "and t.custody_state = 'in_office'"), a.scope_sql("branch.view", "b").replace("b.branch_id", "b.id")))?})
        }
        "system" => {
            let mut r = row!(tx, "select (select count(*) from jobs where status = 'dead') as stuck, (select count(*) from jobs where status = 'queued' and run_at < now() - interval '10 minutes') as waiting, (select max(finished_at) from jobs where status = 'done') as last_job")?;
            if a.can("audit.view") { r["denied"] = row!(tx, "select count(*) as n from audit_logs where at > now() - interval '24 hours' and action like '%denied%'")?["n"].clone(); }
            r
        }
        _ => return Err(crate::error::Error::NotFound),
    }))
}

/// Everything that waits for a person, most urgent first. Each line says what it is and opens the right place.
async fn queue(tx: &mut Tx, a: &Auth) -> Result<Value> {
    let mut groups = Vec::new();
    let mut add = |key: &str, title: &str, link: &str, tone: &str, items: Vec<Value>| { if let Some(n) = items.first().map(|i| i["total"].clone()) { groups.push(json!({"key": key, "title": title, "link": link, "tone": tone, "count": n, "items": items})); } };
    if a.can("passport.view") {
        let s = a.scope_sql("passport.view", "t");
        add("returns", "Passports not returned in time", "/app/passports/dispatches?overdue=1", "danger", rows!(tx, format!("select count(*) over () as total, t.holder_name as label, 'With ' || coalesce(d.recipient_org, d.recipient) as sub, d.expected_return_on as due, '/app/passports/' || t.id as href from passport_dispatches d join passports t on t.id = d.passport_id where {s} and d.status = 'sent' and d.expected_return_on < current_date order by d.expected_return_on limit 3"))?);
        if a.can("passport.verify") { add("verify", "Passports to verify", "/app/passports?status=unverified", "warn", rows!(tx, format!("select count(*) over () as total, t.holder_name as label, t.number as sub, t.created_at as since, '/app/passports/' || t.id as href from passports t where {s} and t.status = 'unverified' and t.archived_at is null order by t.created_at limit 3"))?); }
    }
    if a.can("application.view") {
        let s = a.scope_sql("application.view", "t");
        add("late", "Placements past their deadline", "/app/pipeline?overdue=1", "danger", rows!(tx, format!("select count(*) over () as total, c.full_name as label, coalesce((select s->>'name' from jsonb_array_elements(w.graph->'stages') s where s->>'key' = t.stage), t.stage) || ', ' || v.title as sub, t.stage_due_at as due, '/app/pipeline/' || t.id as href from applications t join candidates c on c.id = t.candidate_id join vacancies v on v.id = t.vacancy_id join workflow_versions w on w.id = t.workflow_version_id where {s} and t.stage_kind in ('start','normal','selected') and t.stage_due_at < now() order by t.stage_due_at limit 4"))?);
        if a.can("application.approve_move") { add("moves", "Steps waiting for approval", "/app/pipeline", "warn", rows!(tx, format!("select count(*) over () as total, c.full_name as label, 'Asked by ' || coalesce(u.name, 'someone') as sub, q.created_at as since, '/app/pipeline/' || t.id as href from move_requests q join applications t on t.id = q.application_id join candidates c on c.id = t.candidate_id left join users u on u.id = q.requested_by where q.status = 'pending' and {s} order by q.created_at limit 3"))?); }
    }
    if a.can("demand.view") { add("approvals", "Approvals ending within 30 days", "/app/lt-register", "warn", rows!(tx, format!("select count(*) over () as total, coalesce(g.lt_number, t.number) as label, t.job_title as sub, g.valid_until as due, '/app/r/demands/' || t.id as href from demand_approvals g join demands t on t.id = g.demand_id where {} and g.status = 'approved' and g.valid_until between current_date and current_date + 30 order by g.valid_until limit 3", a.scope_sql("demand.view", "t")))?); }
    if a.can("accounting.voucher.approve") { add("vouchers", "Vouchers to approve", "/app/accounting/vouchers?status=submitted", "warn", rows!(tx, format!("select count(*) over () as total, coalesce(v.number, 'Draft') as label, v.narration as sub, v.created_at as since, '/app/accounting/vouchers/' || v.id as href from vouchers v where v.status = 'submitted' and {} order by v.created_at limit 3", a.scope_sql("accounting.view", "v")))?); }
    if a.can("expense_claim.approve") { add("claims", "Expense claims to approve", "/app/r/expense_claims?status=submitted", "warn", rows!(tx, format!("select count(*) over () as total, t.title as label, t.number as sub, t.created_at as since, '/app/r/expense_claims/' || t.id as href from expense_claims t where t.status = 'submitted' and {} order by t.created_at limit 3", a.scope_sql("expense_claim.view", "t")))?); }
    if a.can("task.view") { add("tasks", "My tasks due", "/app/r/tasks?assigned_to=me", "info", rows!(tx, "select count(*) over () as total, t.title as label, t.number as sub, t.due_on as due, '/app/r/tasks/' || t.id as href from tasks t where t.assigned_to = $1 and t.status in ('open','in_progress') and t.archived_at is null and t.due_on <= current_date order by t.due_on limit 3", a.user)?); }
    Ok(json!({"groups": groups}))
}
/// How many people stand at each step of the workflow most placements use, and who has been there too long.
async fn journey(tx: &mut Tx, a: &Auth) -> Result<Value> {
    let s = a.scope_sql("application.view", "t");
    let all = graphs(tx).await?;
    let counts = rows!(tx, format!("select workflow_version_id as version, stage, count(*) as n, count(*) filter (where stage_due_at < now() and stage_kind in ('start','normal','selected')) as late, round(avg(extract(epoch from now() - stage_since) / 86400))::int as days from applications t where {s} group by 1, 2"))?;
    let mut per: HashMap<&str, i64> = HashMap::new();
    for c in &counts { *per.entry(c["version"].as_str().unwrap_or_default()).or_default() += c["n"].as_i64().unwrap_or(0); }
    let Some(main) = per.iter().max_by_key(|(k, n)| (**n, **k)).map(|(k, _)| (*k).to_string()).or_else(|| all.keys().next().cloned()) else { return Ok(json!({"stages": []})) };
    let Some((g, l)) = all.get(&main) else { return Ok(json!({"stages": []})) };
    let stages: Vec<Value> = g.stages.iter().filter(|s| !matches!(s.kind, StageKind::Rejected | StageKind::Withdrawn)).map(|s| { let c = counts.iter().find(|c| c["version"] == main && c["stage"] == s.key); json!({"key": s.key, "name": s.name, "leg": l.get(&s.key), "n": c.map_or(json!(0), |c| c["n"].clone()), "late": c.map_or(json!(0), |c| c["late"].clone()), "days": c.map(|c| c["days"].clone())}) }).collect();
    let other: i64 = per.iter().filter(|(k, _)| **k != main).map(|(_, n)| n).sum();
    let moved = row!(tx, format!("select count(*) as n from application_events e join applications t on t.id = e.application_id where e.at > now() - interval '7 days' and e.from_stage is not null and {s}"))?;
    Ok(json!({"stages": stages, "other": other, "moved": moved["n"]}))
}
async fn today(tx: &mut Tx, a: &Auth) -> Result<Value> {
    let who = "join applications p on p.id = t.application_id join candidates c on c.id = p.candidate_id";
    let mut parts = Vec::new();
    if a.can("interview.view") { parts.push(format!("select 'interview' as kind, t.starts_at as at, c.full_name as label, coalesce(t.round_name, 'Interview') as sub, '/app/r/interviews/' || t.id as href from interviews t {who} where {} and t.archived_at is null and t.status = 'scheduled'", a.scope_sql("interview.view", "t"))); }
    if a.can("medical.view") { parts.push(format!("select 'medical' as kind, t.appointment_at as at, c.full_name as label, coalesce(t.provider, 'Medical check') as sub, '/app/r/medicals/' || t.id as href from medicals t {who} where {} and t.archived_at is null and t.status = 'scheduled'", a.scope_sql("medical.view", "t"))); }
    if a.can("travel.view") { parts.push(format!("select 'travel' as kind, t.departs_at as at, c.full_name as label, concat_ws(' ', t.flight_no, t.from_airport, '–', t.to_airport) as sub, '/app/r/travels/' || t.id as href from travels t {who} where {} and t.archived_at is null and t.status not in ('cancelled','departed','arrived')", a.scope_sql("travel.view", "t"))); }
    if a.can("appointment.view") { parts.push(format!("select 'appointment' as kind, t.starts_at as at, coalesce(c.full_name, t.title) as label, t.title as sub, '/app/r/appointments/' || t.id as href from appointments t left join candidates c on c.id = t.candidate_id where {} and t.archived_at is null and t.status = 'scheduled'", a.scope_sql("appointment.view", "t"))); }
    if parts.is_empty() { return Ok(json!({"items": [], "counts": []})); }
    let due = format!("from ({}) z where at >= date_trunc('day', now() at time zone 'Asia/Kathmandu') at time zone 'Asia/Kathmandu' and at < now() + interval '8 days'", parts.join(" union all "));
    Ok(json!({"items": rows!(tx, format!("select * {due} order by at limit 9"))?, "counts": rows!(tx, format!("select kind, count(*) as n {due} group by kind"))?}))
}
async fn custody(tx: &mut Tx, a: &Auth) -> Result<Value> {
    let s = a.scope_sql("passport.view", "t"); let s = format!("({s} or {})", s.replace("t.branch_id", "t.custody_branch_id"));
    let states = row!(tx, format!("select count(*) filter (where custody_state = 'in_office') as in_office, count(*) filter (where custody_state = 'checked_out') as checked_out, count(*) filter (where custody_state = 'dispatched') as dispatched, count(*) filter (where custody_state = 'lost') as lost, count(*) filter (where custody_state = 'in_office' and location_id is null) as unplaced, count(*) filter (where status = 'unverified') as unverified, count(*) filter (where expires_on < current_date + interval '6 months') as expiring, count(*) filter (where custody_at >= date_trunc('day', now() at time zone 'Asia/Kathmandu') at time zone 'Asia/Kathmandu') as moved_today from passports t where {s} and archived_at is null"))?;
    let places = rows!(tx, format!("select l.id, l.path, l.capacity, count(*) as n from passports t join storage_locations l on l.id = t.location_id where {s} and t.custody_state = 'in_office' and t.archived_at is null group by 1, 2, 3 order by 2 limit 60"))?;
    Ok(json!({"states": states, "places": places}))
}
async fn cash(tx: &mut Tx, a: &Auth) -> Result<Value> {
    let w = a.scope_sql("accounting.view", "v");
    let mut r = row!(tx, format!("select trim_scale(coalesce(sum(l.debit - l.credit) filter (where c.role = 'cash'), 0))::text as cash, trim_scale(coalesce(sum(l.debit - l.credit) filter (where c.role = 'bank'), 0))::text as bank, trim_scale(coalesce(sum(l.debit - l.credit) filter (where c.role = 'receivable'), 0))::text as receivable, trim_scale(coalesce(sum(l.credit - l.debit) filter (where c.role = 'payable'), 0))::text as payable, trim_scale(coalesce(sum(l.credit - l.debit) filter (where c.class = 'income' and date_trunc('month', v.date::timestamp) = date_trunc('month', now() at time zone 'Asia/Kathmandu')), 0))::text as income, trim_scale(coalesce(sum(l.debit - l.credit) filter (where c.class = 'expense' and date_trunc('month', v.date::timestamp) = date_trunc('month', now() at time zone 'Asia/Kathmandu')), 0))::text as expense from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where v.status = 'posted' and {w}"))?;
    let n = row!(tx, format!("select count(*) filter (where v.status = 'draft') as drafts, count(*) filter (where v.status = 'submitted') as submitted, count(*) filter (where v.status = 'approved') as unposted from vouchers v where {w}"))?;
    let year = rows!(tx, "select name, starts_on, ends_on, status from fiscal_years where current_date between starts_on and ends_on limit 1")?.into_iter().next();
    for k in ["drafts", "submitted", "unposted"] { r[k] = n[k].clone(); }
    r["year"] = year.into();
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn graph(s: &[(&str, &str)]) -> Graph { serde_json::from_value(json!({"stages": s.iter().map(|(k, kind)| json!({"key": k, "name": k, "kind": kind})).collect::<Vec<_>>(), "transitions": []})).unwrap() }
    #[test]
    fn every_stage_has_a_leg_and_invented_ones_keep_the_last() {
        let l = legs(&graph(&[("registration", "start"), ("interview", "normal"), ("family_talk", "normal"), ("medical", "normal"), ("visa", "normal"), ("travel_ready", "normal"), ("gone", "deployed")]));
        assert_eq!((l["registration"], l["family_talk"], l["medical"], l["visa"], l["gone"]), ("register", "select", "medical", "visa", "travel"));
    }
    #[test]
    fn every_permission_named_here_exists() {
        let all = erp_domain::permissions::catalogue();
        let named = WIDGETS.iter().flat_map(|w| w.2.iter().copied()).chain(DRAFTS.iter().map(|d| d.1)).chain(["accounting.voucher.approve", "expense_claim.approve", "application.approve_move", "passport.verify", "passport.inventory", "settings.manage", "audit.view"]);
        for p in named { assert!(all.contains_key(p), "{p} is not a permission"); }
    }
    #[test]
    fn layouts_accept_only_known_widgets_once() {
        let t = |w: &str, s: &str| Tile { w: w.into(), s: s.into() };
        assert!(check(&[t("queue", "l"), t("today", "s")]).is_ok());
        assert!(check(&[t("queue", "l"), t("queue", "s")]).is_err() && check(&[t("secrets", "l")]).is_err() && check(&[t("queue", "99")]).is_err() && check(&[]).is_err());
    }
}
