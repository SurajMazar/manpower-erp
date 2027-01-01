//! Generic endpoints for the record types declared in `erp_domain::resources`. Validation, scope,
//! masking, transitions, optimistic locking and audit all happen here, once.
use crate::{accounting, applications, crypto, ctx::*, demands, documents, error::{Error, Result, bad, conflict, field}, row, rows};
use axum::{Json, Router, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}, routing::{get, post}};
use erp_domain::{fields::{self, Field, Kind}, resources::Resource};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sqlx::{AssertSqlSafe, Postgres, QueryBuilder};
use std::{collections::HashMap, str::FromStr};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/{resource}", get(list).post(create)).route("/{resource}/{id}", get(one).patch(update)).route("/{resource}/{id}/transition", post(transition)).route("/{resource}/{id}/archive", post(archive)).route("/{resource}/{id}/assign", post(assign))
        .route("/{resource}/{id}/history", get(history)).route("/lookup/{resource}", get(lookup)).route("/import/{resource}", post(import)).route("/meta", get(meta)).route("/candidates/duplicates", get(duplicates))
        .route("/saved-views/{resource}", get(views).post(save_view)).route("/saved-views/{resource}/{id}", axum::routing::delete(drop_view))
}
pub const MASK: &str = "••••";
pub type Params = HashMap<String, String>;

fn allowed(a: &Auth, f: &Field) -> bool { f.sensitive.is_none_or(|p| a.can(p)) }
fn perm(def: &Resource, verb: &str) -> String { format!("{}.{verb}", def.permission) }

/// Label of a linked record. Applications and passports are not generic resources but can be linked to.
fn label_sql(app: &App, reference: &str, col: &str) -> Option<String> {
    Some(match reference {
        "applications" => format!("(select x.number || ' · ' || c.full_name from applications x join candidates c on c.id = x.candidate_id where x.id = {col})"),
        r => { let d = app.resources.iter().find(|d| d.name == r)?; format!("(select x.{} from {} x where x.id = {col})", d.title, d.name) }
    })
}
fn columns(app: &App, a: &Auth, def: &Resource, detail: bool) -> String {
    let mut out = vec!["t.id", "t.number", "t.status", "t.branch_id", "t.assigned_to", "t.created_by", "t.created_at", "t.updated_at", "t.archived_at", "t.version", "(select name from branches where id = t.branch_id) as branch_id_label", "(select name from users where id = t.assigned_to) as assigned_to_label"].into_iter().map(String::from).collect::<Vec<_>>();
    for f in def.fields.iter().filter(|f| detail || f.list || f.name == def.title) {
        let n = f.name;
        out.push(if !allowed(a, f) || (f.encrypted && !detail) { format!("case when t.{n} is not null then '{MASK}' end as {n}") }
            else if matches!(f.kind, Kind::Money | Kind::Decimal) { format!("trim_scale(t.{n})::text as {n}") }
            else { format!("t.{n}") });
        if let Some(l) = f.reference.and_then(|r| label_sql(app, r, &format!("t.{n}"))) { out.push(format!("{l} as {n}_label")); }
    }
    if detail && def.name == "candidates" { out.push("t.legal_hold, t.erased_at, t.user_id is not null as has_portal_account".into()); }
    out.join(", ")
}

/// Adds search, filters and scope. Returns an error for names that are not declared as filterable.
fn conditions(a: &Auth, def: &Resource, p: &Params, q: &mut QueryBuilder<Postgres>) -> Result<()> {
    q.push(" where ").push(a.scope_sql(&perm(def, "view"), "t"));
    q.push(if p.get("archived").is_some_and(|v| v == "true") { " and t.archived_at is not null" } else { " and t.archived_at is null" });
    if let Some(s) = p.get("q").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if s.chars().count() > 100 { return bad("The search text is too long"); }
        let like = format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        q.push(" and (t.number ilike ").push_bind(like.clone());
        // A field the caller may not see must not be searchable either, or search would reveal it.
        for f in def.fields.iter().filter(|f| f.search && allowed(a, f)) { q.push(" or t.").push(f.name).push(" ilike ").push_bind(like.clone()); }
        q.push(")");
    }
    for (k, v) in p {
        let Some(name) = k.strip_prefix("filter[").and_then(|k| k.strip_suffix(']')) else { continue };
        let uuid = || Uuid::from_str(v).map_err(|_| Error::Bad(format!("The filter {name} needs a record id")));
        match name {
            "status" => { q.push(" and t.status = any(").push_bind(v.split(',').map(String::from).collect::<Vec<_>>()).push(")"); }
            "assigned_to" => { q.push(" and t.assigned_to = ").push_bind(if v == "me" { a.user } else { uuid()? }); }
            "branch_id" => { q.push(" and t.branch_id = ").push_bind(uuid()?); }
            "created_from" | "created_to" => {
                let d: chrono::NaiveDate = v.parse().map_err(|_| Error::Bad("Enter the date as YYYY-MM-DD".into()))?;
                q.push(if name == "created_from" { " and t.created_at >= " } else { " and t.created_at < 1 + " }).push_bind(d).push("::date");
            }
            _ if name.ends_with("_from") || name.ends_with("_to") => {
                let (n, first) = name.strip_suffix("_from").map_or_else(|| (name.trim_end_matches("_to"), false), |n| (n, true));
                let f = def.field(n).filter(|f| f.list && matches!(f.kind, Kind::Date | Kind::DateTime) && allowed(a, f)).ok_or_else(|| Error::Bad(format!("{n} cannot be used as a filter")))?;
                let d: chrono::NaiveDate = v.parse().map_err(|_| Error::Bad("Enter the date as YYYY-MM-DD".into()))?;
                q.push(" and (t.").push(f.name).push(if f.kind == Kind::DateTime { " at time zone 'Asia/Kathmandu')::date " } else { ")::date " }).push(if first { ">= " } else { "<= " }).push_bind(d).push("::date");
            }
            _ => {
                let f = def.field(name).filter(|f| (f.filter || f.kind == Kind::Ref) && allowed(a, f)).ok_or_else(|| Error::Bad(format!("{name} cannot be used as a filter")))?;
                q.push(" and t.").push(f.name).push(" = ").push_bind(v.clone()).push("::").push(f.sql_type());
            }
        }
    }
    Ok(())
}
fn order(a: &Auth, def: &Resource, p: &Params) -> Result<String> {
    let Some(s) = p.get("sort") else { return Ok("t.created_at desc, t.id".into()) };
    let (name, dir) = s.strip_prefix('-').map_or((s.as_str(), "asc"), |n| (n, "desc"));
    let known = ["created_at", "updated_at", "number", "status"].iter().find(|x| **x == name).copied().or_else(|| def.field(name).filter(|f| f.list && allowed(a, f) && !f.encrypted).map(|f| f.name));
    known.map(|n| format!("t.{n} {dir} nulls last, t.id")).ok_or_else(|| Error::Bad(format!("{name} cannot be used for sorting")))
}

pub async fn list_rows(app: &App, tx: &mut Tx, a: &Auth, def: &Resource, p: &Params, limit: i64, offset: i64) -> Result<(Vec<Value>, i64)> {
    a.require(&perm(def, "view"))?;
    let mut q = QueryBuilder::<Postgres>::new(format!("select to_jsonb(q) from (select {} from {} t", columns(app, a, def, false), def.name));
    conditions(a, def, p, &mut q)?;
    q.push(" order by ").push(order(a, def, p)?).push(" limit ").push_bind(limit).push(" offset ").push_bind(offset).push(") q");
    let items: Vec<Value> = q.build_query_scalar().fetch_all(&mut **tx).await?;
    let mut c = QueryBuilder::<Postgres>::new(format!("select count(*) from {} t", def.name));
    conditions(a, def, p, &mut c)?;
    Ok((items, c.build_query_scalar().fetch_one(&mut **tx).await?))
}
fn paging(p: &Params) -> (i64, i64) {
    let n = |k: &str, d: i64| p.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    (n("page", 1).clamp(1, 100_000), n("pageSize", 25).clamp(1, 100))
}
async fn list(State(app): State<App>, a: Auth, Path(name): Path<String>, Query(p): Query<Params>) -> Result<Json<Value>> {
    let def = app.resource(&name)?;
    let (page, size) = paging(&p);
    let mut tx = app.tx(a.org).await?;
    let (items, total) = list_rows(&app, &mut tx, &a, def, &p, size, (page - 1) * size).await?;
    Ok(Json(json!({"items": items, "total": total, "page": page, "pageSize": size})))
}

pub async fn read(app: &App, tx: &mut Tx, a: &Auth, def: &Resource, id: Uuid) -> Result<Value> {
    a.require(&perm(def, "view"))?;
    let mut r = row!(tx, format!("select {} from {} t where t.id = $1 and {}", columns(app, a, def, true), def.name, a.scope_sql(&perm(def, "view"), "t")), id)?;
    for f in def.fields.iter().filter(|f| f.encrypted && allowed(a, f)) {
        if let Some(v) = r[f.name].as_str() { r[f.name] = crypto::open(&app.cfg, &format!("{}:{id}:{}", def.name, f.name), v)?.into(); }
    }
    Ok(r)
}
async fn one(State(app): State<App>, a: Auth, Path((name, id)): Path<(String, Uuid)>) -> Result<Json<Value>> {
    let def = app.resource(&name)?;
    let mut tx = app.tx(a.org).await?;
    let mut r = read(&app, &mut tx, &a, def, id).await?;
    let status = r["status"].as_str().unwrap_or_default().to_string();
    let branch = r["branch_id"].as_str().and_then(|b| b.parse().ok());
    let can = |p: &str| a.can(p);
    r["_actions"] = json!({
        "update": !def.managed && can(&perm(def, "update")) && r["archived_at"].is_null(), "archive": !def.managed && can(&perm(def, "archive")) && r["archived_at"].is_null(),
        "transitions": def.transitions.iter().filter(|m| m.from == status && can(m.permission.unwrap_or(&perm(def, "update")))).map(|m| json!({"to": m.to, "label": m.label, "reason": m.reason})).collect::<Vec<_>>()
    });
    if def.fields.iter().any(|f| f.sensitive.is_some() && allowed(&a, f) && !r[f.name].is_null()) && ["candidates", "medicals", "complaints", "staff"].contains(&def.name) {
        audit(&mut tx, &a, &format!("{}.view_sensitive", def.permission), def.name, Some(id), json!({"branch": branch.map(|b: Uuid| b)})).await?;
        tx.commit().await?;
    }
    Ok(Json(r))
}

/// Takes the routing fields out of the body before validation.
fn meta_fields(body: &mut Map<String, Value>) -> Result<(Option<Option<Uuid>>, Option<Option<Uuid>>, Option<i32>)> {
    let mut id = |k: &str| -> Result<Option<Option<Uuid>>> {
        match body.remove(k) { None => Ok(None), Some(Value::Null) => Ok(Some(None)), Some(v) => v.as_str().filter(|s| !s.is_empty()).map(|s| s.parse().map_err(|_| Error::Bad(format!("{k} needs a record id")))).transpose().map(Some) }
    };
    let (b, s) = (id("branch_id")?, id("assigned_to")?);
    let v = body.remove("version").and_then(|v| v.as_i64()).and_then(|v| i32::try_from(v).ok());
    Ok((b, s, v))
}
pub fn bind_value(q: &mut QueryBuilder<Postgres>, f: &Field, v: &Value) {
    match v {
        Value::Null => { q.push("null::").push(f.sql_type()); }
        Value::Array(x) => { q.push_bind(x.iter().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>()); }
        Value::Object(_) => { q.push_bind(v.clone()); }
        Value::String(s) => { q.push_bind(s.clone()).push("::").push(f.sql_type()); }
        other => { q.push_bind(other.to_string()).push("::").push(f.sql_type()); }
    };
}
/// Linked records must be visible to the caller. Returns the branch of the first one that has a branch.
async fn check_links(app: &App, tx: &mut Tx, a: &Auth, def: &Resource, v: &Map<String, Value>) -> Result<Option<Uuid>> {
    let mut branch = None;
    let mut links: Vec<(&str, String, String)> = def.fields.iter().filter_map(|f| Some((f.name, f.reference?.to_string(), v.get(f.name)?.as_str()?.to_string()))).collect();
    match (v.get("subject_type").and_then(Value::as_str), v.get("subject_id").and_then(Value::as_str)) {
        (Some(t), Some(i)) => links.push(("subject_id", t.into(), i.into())),
        (None, None) => {}
        _ => return field("subject_id", "Choose both the type and the record"),
    }
    for (name, to, id) in links {
        let (table, permission) = match to.as_str() { "applications" => ("applications", "application.view".to_string()), "passports" => ("passports", "passport.view".into()), t => { let d = app.resource(t)?; (d.name, perm(d, "view")) } };
        // Master data without its own branch is readable through the record that uses it.
        let scope = if a.can(&permission) { a.scope_sql(&permission, "t") } else if ["departments", "cost_centres", "branches"].contains(&table) { "true".into() } else { "false".into() };
        let found: Option<Option<Uuid>> = sqlx::query_scalar(AssertSqlSafe(format!("select t.branch_id from {table} t where t.id = $1 and t.archived_at is null and {scope}"))).bind(id.parse::<Uuid>().map_err(|_| Error::NotFound)?).fetch_optional(&mut **tx).await?;
        match found { None => return field(name, "This record does not exist or you cannot use it"), Some(b) => branch = branch.or(b) }
    }
    Ok(branch)
}
fn protect_sensitive(a: &Auth, def: &Resource, body: &Map<String, Value>, creating: bool) -> Result<()> {
    for f in def.fields.iter().filter(|f| body.contains_key(f.name) && !allowed(a, f)) {
        // Someone who registers a candidate must be able to enter the phone number they were given.
        if !creating { return field(f.name, "You do not have permission to change this"); }
    }
    Ok(())
}
fn describe(def: &Resource, v: &Map<String, Value>) -> Value {
    Value::Object(v.iter().map(|(k, x)| (k.clone(), if def.field(k).is_some_and(|f| f.sensitive.is_some() || f.kind == Kind::LongText) { "changed".into() } else { x.clone() })).collect())
}

pub async fn insert(app: &App, tx: &mut Tx, a: &Auth, def: &Resource, mut body: Map<String, Value>) -> Result<Uuid> {
    if def.managed { return Err(Error::NotFound); }
    // Before looking at the form, so that someone without the right learns nothing about it.
    a.require(&perm(def, "create"))?;
    let (branch, assigned, _) = meta_fields(&mut body)?;
    protect_sensitive(a, def, &body, true)?;
    let mut v = fields::validate(&def.fields, &body, true).map_err(Error::Fields)?;
    for f in def.fields.iter().filter(|f| !f.system) { if let Some(d) = f.default && !v.contains_key(f.name) { v.insert(f.name.into(), d.into()); } }
    let linked = check_links(app, tx, a, def, &v).await?;
    let branch = branch.flatten().or(linked).or(a.branch);
    let shared = ["branches", "departments", "document_types", "checklists", "email_templates", "pages", "cost_centres", "exchange_rates", "tax_rates", "budgets"].contains(&def.name);
    let branch = if shared { None } else { branch };
    a.require_in(&perm(def, "create"), branch)?;
    let id = Uuid::new_v4();
    before_create(app, tx, a, def, id, branch, &mut v).await?;
    let number = match def.number { Some(p) => Some(next_number(tx, a.org, def.name, p).await?), None => None };
    let mut q = QueryBuilder::<Postgres>::new(format!("insert into {} (id, org_id, branch_id, department_id, number, status, assigned_to, created_by", def.name));
    for k in v.keys() { let f = def.field(k).ok_or(Error::NotFound)?; q.push(", ").push(f.name); }
    q.push(") values (").push_bind(id).push(", ").push_bind(a.org).push(", ").push_bind(branch).push(", ").push_bind(a.department).push(", ").push_bind(number.clone()).push(", ").push_bind(def.states.first().map(|s| s.key)).push(", ").push_bind(assigned.flatten()).push(", ").push_bind(a.user);
    for (k, x) in &v {
        let f = def.field(k).ok_or(Error::NotFound)?;
        q.push(", ");
        match x.as_str() { Some(s) if f.encrypted => { q.push_bind(crypto::seal(&app.cfg, &format!("{}:{id}:{}", def.name, f.name), s)?); } _ => bind_value(&mut q, f, x) }
    }
    q.push(")").build().execute(&mut **tx).await?;
    audit(tx, a, &format!("{}.create", def.permission), def.name, Some(id), json!({"number": number})).await?;
    if let Some(Some(u)) = assigned && u != a.user { notify(tx, a.org, Notice { event: "assigned", category: "recruitment", title: format!("{} assigned to you", def.label), link: format!("/app/r/{}/{id}", def.name), permission: None, users: vec![u], branch: None, key: format!("assign:{id}:{u}:1") }).await?; }
    Ok(id)
}
async fn create(State(app): State<App>, a: Auth, Path(name): Path<String>, headers: HeaderMap, Json(body): Json<Value>) -> Result<(StatusCode, Json<Value>)> {
    let def = app.resource(&name)?;
    let mut tx = app.tx(a.org).await?;
    if let Some(r) = replay(&mut tx, &a, &headers, &body).await? { return Ok((StatusCode::OK, Json(r))); }
    let map = body.as_object().cloned().ok_or_else(|| Error::Bad("Send an object".into()))?;
    if def.name == "candidates" && headers.get("x-confirm-duplicate").is_none() {
        let d = similar(&mut tx, &a, map.get("full_name").and_then(Value::as_str).unwrap_or_default(), map.get("date_of_birth").and_then(Value::as_str).unwrap_or_default(), map.get("phone").and_then(Value::as_str).unwrap_or_default()).await?;
        if !d.is_empty() { return Err(Error::Code(StatusCode::CONFLICT, "possible_duplicate", format!("Similar candidates already exist: {}", d.iter().map(|x| format!("{} ({})", x["full_name"].as_str().unwrap_or_default(), x["number"].as_str().unwrap_or_default())).collect::<Vec<_>>().join(", ")))); }
    }
    let id = insert(&app, &mut tx, &a, def, map).await?;
    let out = json!({"id": id});
    remember(&mut tx, &a, &headers, &body, &out).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}

async fn update(State(app): State<App>, a: Auth, Path((name, id)): Path<(String, Uuid)>, Json(body): Json<Value>) -> Result<Json<Value>> {
    let def = app.resource(&name)?;
    if def.managed { return Err(Error::NotFound); }
    let mut body = body.as_object().cloned().ok_or_else(|| Error::Bad("Send an object".into()))?;
    let (branch, _, version) = meta_fields(&mut body)?;
    let Some(version) = version else { return bad("Send the version of the record you are changing") };
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, &perm(def, "update"), def.name, id).await?;
    protect_sensitive(&a, def, &body, false)?;
    let v = fields::validate(&def.fields, &body, false).map_err(Error::Fields)?;
    check_links(&app, &mut tx, &a, def, &v).await?;
    let (status, archived): (Option<String>, bool) = sqlx::query_as(AssertSqlSafe(format!("select status, archived_at is not null from {} where id = $1 for update", def.name))).bind(id).fetch_one(&mut *tx).await?;
    if archived { return conflict("This record is archived"); }
    locked_fields(def, status.as_deref().unwrap_or_default(), &v)?;
    let mut q = QueryBuilder::<Postgres>::new(format!("update {} set updated_at = now(), version = version + 1", def.name));
    if let Some(b) = branch { a.require_in(&perm(def, "update"), b)?; q.push(", branch_id = ").push_bind(b); }
    for (k, x) in &v {
        let f = def.field(k).ok_or(Error::NotFound)?;
        q.push(", ").push(f.name).push(" = ");
        match x.as_str() { Some(s) if f.encrypted => { q.push_bind(crypto::seal(&app.cfg, &format!("{}:{id}:{}", def.name, f.name), s)?); } _ => bind_value(&mut q, f, x) }
    }
    q.push(" where id = ").push_bind(id).push(" and version = ").push_bind(version);
    if q.build().execute(&mut *tx).await?.rows_affected() == 0 { return conflict("Someone else changed this record while you were editing. Reload it and try again"); }
    audit(&mut tx, &a, &format!("{}.update", def.permission), def.name, Some(id), describe(def, &v)).await?;
    tx.commit().await?;
    Ok(Json(json!({"id": id, "version": version + 1})))
}
/// Once a decision was made on the basis of a record, the facts behind the decision stay as they were.
fn locked_fields(def: &Resource, status: &str, v: &Map<String, Value>) -> Result<()> {
    let frozen: &[&str] = match (def.name, status) {
        ("demands", s) if !["draft", "internal_review", "awaiting_documents", "correction_required"].contains(&s) => &["country", "job_title", "workers", "salary", "currency", "hours_per_day", "days_per_week", "contract_months", "accommodation", "food", "transport", "benefits", "gender", "min_age", "max_age"],
        ("contracts", s) if s != "draft" => &["salary", "currency", "hours_per_day", "days_per_week", "contract_months", "accommodation", "food", "transport", "benefits"],
        ("medicals", "fit" | "unfit" | "expired") => &["result_on", "expires_on", "certificate_no", "provider"],
        ("visas", "approved" | "rejected" | "expired") => &["country", "category", "visa_no", "issued_on", "expires_on"],
        ("expense_claims", s) if s != "draft" => &["amount", "spent_on", "title"],
        ("vacancies", s) if s != "draft" => &["openings"],
        ("leaves", s) if s != "requested" => &["kind", "starts_on", "ends_on"],
        _ => &[],
    };
    match v.keys().find(|k| frozen.contains(&k.as_str())) { Some(k) => field(k, format!("This cannot be changed while the record is {}", status.replace('_', " "))), None => Ok(()) }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Move { to: String, #[serde(default)] reason: Option<String> }
async fn transition(State(app): State<App>, a: Auth, Path((name, id)): Path<(String, Uuid)>, Json(b): Json<Move>) -> Result<Json<Value>> {
    let def = app.resource(&name)?;
    if def.managed { return Err(Error::NotFound); }
    let mut tx = app.tx(a.org).await?;
    sqlx::query(AssertSqlSafe(format!("select 1 from {} where id = $1 for update", def.name))).bind(id).fetch_optional(&mut *tx).await?;
    let rec = read(&app, &mut tx, &a, def, id).await?;
    let from = rec["status"].as_str().unwrap_or_default().to_string();
    if !rec["archived_at"].is_null() { return conflict("This record is archived"); }
    let m = def.transitions.iter().find(|m| m.from == from && m.to == b.to).ok_or_else(|| Error::Conflict(format!("A record that is {} cannot become {}", from.replace('_', " "), b.to.replace('_', " "))))?;
    let p = m.permission.map_or_else(|| perm(def, "update"), String::from);
    visible(&mut tx, &a, &p, def.name, id).await?;
    let reason = b.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
    if m.reason && reason.is_none() { return field("reason", "Give a reason"); }
    before_move(&app, &mut tx, &a, def, id, &rec, m.to).await?;
    sqlx::query(AssertSqlSafe(format!("update {} set status = $2, updated_at = now(), version = version + 1 where id = $1", def.name))).bind(id).bind(m.to).execute(&mut *tx).await?;
    audit(&mut tx, &a, &format!("{}.status", def.permission), def.name, Some(id), json!({"from": from, "to": m.to, "reason": reason})).await?;
    after_move(&app, &mut tx, &a, def, id, &rec, m.to).await?;
    tx.commit().await?;
    Ok(Json(json!({"id": id, "status": m.to})))
}
async fn archive(State(app): State<App>, a: Auth, Path((name, id)): Path<(String, Uuid)>) -> Result<StatusCode> {
    let def = app.resource(&name)?;
    if def.managed { return Err(Error::NotFound); }
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, &perm(def, "archive"), def.name, id).await?;
    let busy: Option<&str> = match def.name {
        "demands" => Some("select 1 from demands where id = $1 and status not in ('draft','closed','cancelled','rejected','expired')"),
        "vacancies" => Some("select 1 from vacancies where id = $1 and status = 'published'"),
        "candidates" => Some("select 1 from candidates c where id = $1 and (legal_hold is not null or exists (select 1 from applications a where a.candidate_id = c.id and a.stage_kind in ('start','normal','selected')) or exists (select 1 from passports p where p.candidate_id = c.id and p.custody_state in ('in_office','checked_out','dispatched')))"),
        "employers" => Some("select 1 from demands where employer_id = $1 and status not in ('closed','cancelled','rejected','expired')"),
        "storage_locations" => Some("select 1 from passports where location_id = $1 union all select 1 from storage_locations where parent_id = $1 and archived_at is null"),
        "branches" => Some("select 1 from users where branch_id = $1 and status = 'active'"),
        "document_types" => Some("select 1 from documents where type_id = $1 and archived_at is null"),
        _ => None,
    };
    if let Some(s) = busy && sqlx::query(s).bind(id).fetch_optional(&mut *tx).await?.is_some() { return conflict("This record is still in use, so it cannot be archived"); }
    let n = sqlx::query(AssertSqlSafe(format!("update {} set archived_at = now(), updated_at = now() where id = $1 and archived_at is null", def.name))).bind(id).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return conflict("This record is already archived"); }
    audit(&mut tx, &a, &format!("{}.archive", def.permission), def.name, Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Assign { user_id: Option<Uuid> }
async fn assign(State(app): State<App>, a: Auth, Path((name, id)): Path<(String, Uuid)>, Json(b): Json<Assign>) -> Result<StatusCode> {
    let def = app.resource(&name)?;
    if def.managed { return Err(Error::NotFound); }
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, &perm(def, "update"), def.name, id).await?;
    sqlx::query(AssertSqlSafe(format!("update {} set assigned_to = $2, updated_at = now() where id = $1", def.name))).bind(id).bind(b.user_id).execute(&mut *tx).await?;
    audit(&mut tx, &a, &format!("{}.assign", def.permission), def.name, Some(id), json!({"user": b.user_id})).await?;
    if let Some(u) = b.user_id.filter(|u| *u != a.user) { notify(&mut tx, a.org, Notice { event: "assigned", category: "recruitment", title: format!("{} assigned to you", def.label), link: format!("/app/r/{}/{id}", def.name), permission: None, users: vec![u], branch: None, key: format!("assign:{id}:{u}:{}", chrono::Utc::now().timestamp()) }).await?; }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn history_of(tx: &mut Tx, table: &str, id: Uuid) -> Result<Vec<Value>> {
    rows!(tx, "select id, at, actor_name, action, details from audit_logs where resource = $1 and resource_id = $2 and result = 'ok' and action not like '%.view%' order by seq desc limit 200", table, id)
}
async fn history(State(app): State<App>, a: Auth, Path((name, id)): Path<(String, Uuid)>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let table = match name.as_str() { "passports" => { visible(&mut tx, &a, "passport.view", "passports", id).await?; "passports" } "applications" => { visible(&mut tx, &a, "application.view", "applications", id).await?; "applications" } n => { let d = app.resource(n)?; visible(&mut tx, &a, &perm(d, "view"), d.name, id).await?; d.name } };
    Ok(Json(json!({"items": history_of(&mut tx, table, id).await?})))
}

async fn lookup(State(app): State<App>, a: Auth, Path(name): Path<String>, Query(p): Query<Params>) -> Result<Json<Value>> {
    let q = format!("%{}%", p.get("q").map(|s| s.trim().replace('%', "")).unwrap_or_default());
    let mut tx = app.tx(a.org).await?;
    let items = match name.as_str() {
        "users" => rows!(&mut tx, "select id, name as label from users where kind = 'staff' and status = 'active' and name ilike $1 order by name limit 20", q)?,
        "applications" => { a.require("application.view")?; rows!(&mut tx, format!("select t.id, t.number || ' · ' || c.full_name || ' · ' || v.title as label from applications t join candidates c on c.id = t.candidate_id join vacancies v on v.id = t.vacancy_id where {} and (t.number ilike $1 or c.full_name ilike $1) order by t.created_at desc limit 20", a.scope_sql("application.view", "t")), q)? }
        "passports" => { a.require("passport.view")?; rows!(&mut tx, format!("select t.id, t.number || ' · ' || t.holder_name as label from passports t where {} and (t.number ilike $1 or t.holder_name ilike $1) order by t.created_at desc limit 20", a.scope_sql("passport.view", "t")), q)? }
        "accounts" => { a.require("accounting.view")?; rows!(&mut tx, "select id, code || ' · ' || name as label, role, class from accounts where not is_group and is_active and (code ilike $1 or name ilike $1) order by code limit 50", q)? }
        "document_types" => rows!(&mut tx, "select id, name as label, code, has_expiry from document_types where archived_at is null and name ilike $1 order by name limit 200", q)?,
        n => {
            let d = app.resource(n)?;
            // Names of branches and similar set-up data are needed to fill in forms.
            let open = ["branches", "departments", "cost_centres", "storage_locations"].contains(&d.name);
            if !open { a.require(&perm(d, "view"))?; }
            let scope = if open && !a.can(&perm(d, "view")) { "true".into() } else { a.scope_sql(&perm(d, "view"), "t") };
            rows!(&mut tx, format!("select t.id, coalesce(t.number || ' · ', '') || t.{0} as label, t.branch_id from {1} t where {scope} and t.archived_at is null and (t.{0} ilike $1 or t.number ilike $1) order by t.{0} limit 20", d.title, d.name), q)?
        }
    };
    Ok(Json(json!({"items": items})))
}

async fn similar(tx: &mut Tx, a: &Auth, name: &str, dob: &str, phone: &str) -> Result<Vec<Value>> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    let tail = if digits.len() >= 8 { digits[digits.len() - 8..].to_string() } else { "-".into() };
    rows!(tx, format!("select t.id, t.number, t.full_name from candidates t where {} and t.archived_at is null and ((lower(t.full_name) = lower($1) and t.date_of_birth::text = $2) or right(regexp_replace(t.phone, '\\D', '', 'g'), 8) = $3) limit 5", a.scope_sql("candidate.view", "t")), name.trim(), dob, tail)
}
async fn duplicates(State(app): State<App>, a: Auth, Query(p): Query<Params>) -> Result<Json<Value>> {
    a.require("candidate.view")?;
    let g = |k: &str| p.get(k).map_or("", String::as_str);
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": similar(&mut tx, &a, g("name"), g("dob"), g("phone")).await?})))
}

/// CSV import. Without `commit` it only reports what would happen; with it, all rows are saved or none.
async fn import(State(app): State<App>, a: Auth, Path(name): Path<String>, Query(p): Query<Params>, body: String) -> Result<Json<Value>> {
    a.require("import.run")?;
    let def = app.resource(&name)?;
    a.require(&perm(def, "create"))?;
    let commit = p.get("commit").is_some_and(|v| v == "true");
    let mut r = csv::Reader::from_reader(body.as_bytes());
    let head: Vec<String> = r.headers().map_err(|_| Error::Bad("The file is not valid CSV".into()))?.iter().map(|h| h.trim().trim_start_matches('\u{feff}').to_string()).collect();
    if let Some(h) = head.iter().find(|h| def.field(h).is_none_or(|f| f.system)) { return bad(format!("The column “{h}” is not known. Use the field names from the template")); }
    let mut tx = app.tx(a.org).await?;
    let (mut ok, mut problems) = (0, Vec::new());
    for (i, rec) in r.records().enumerate() {
        if i >= 2000 { return bad("Import at most 2000 rows at a time"); }
        let rec = rec.map_err(|_| Error::Bad(format!("Row {} is not valid CSV", i + 2)))?;
        let map: Map<String, Value> = head.iter().zip(rec.iter()).filter(|(_, v)| !v.trim().is_empty()).map(|(h, v)| (h.clone(), if def.field(h).is_some_and(|f| f.kind == Kind::Tags) { v.split(';').map(|s| Value::from(s.trim())).collect() } else { v.into() })).collect();
        sqlx::query("savepoint r").execute(&mut *tx).await?;
        match insert(&app, &mut tx, &a, def, map).await {
            Ok(_) => { ok += 1; sqlx::query("release savepoint r").execute(&mut *tx).await?; }
            Err(Error::Internal(e)) => return Err(Error::Internal(e)),
            Err(e) => { sqlx::query("rollback to savepoint r").execute(&mut *tx).await?; problems.push(json!({"row": i + 2, "problem": match e { Error::Fields(f) => f.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("; "), Error::Bad(m) | Error::Conflict(m) => m, Error::Denied(p) => format!("Missing permission {p}"), _ => "A linked record was not found".into() }})); }
        }
    }
    let saved = commit && problems.is_empty();
    if saved { audit(&mut tx, &a, "import.run", def.name, None, json!({"rows": ok})).await?; tx.commit().await?; } else { tx.rollback().await?; }
    Ok(Json(json!({"valid": ok, "problems": problems, "saved": saved})))
}

pub fn meta_json(resources: &[Resource]) -> Value {
    json!({ "resources": resources, "countries": erp_domain::resources::COUNTRIES.iter().map(|(c, n)| json!({"value": c, "label": n})).collect::<Vec<_>>(), "currencies": erp_domain::resources::CURRENCIES, "permissions": erp_domain::permissions::catalogue(), "gates": ["demand_approved", "capacity_available", "passport_valid", "passport_in_office", "interview_passed", "medical_fit", "training_completed", "visa_approved", "contract_signed", "ticket_booked"], "conditionFields": erp_domain::workflow::CONDITION_FIELDS })
}
async fn meta(State(app): State<App>, _: Auth) -> Json<Value> { Json(meta_json(&app.resources)) }

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct View { name: String, query: Value, #[serde(default)] shared: bool }
async fn views(State(app): State<App>, a: Auth, Path(r): Path<String>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select id, name, query, is_shared, user_id = $2 as mine from saved_views where resource = $1 and (user_id = $2 or is_shared) order by name", r, a.user)?})))
}
async fn save_view(State(app): State<App>, a: Auth, Path(r): Path<String>, Json(b): Json<View>) -> Result<(StatusCode, Json<Value>)> {
    if b.name.trim().is_empty() || b.name.chars().count() > 60 || b.query.to_string().len() > 4000 { return field("name", "Enter a name of at most 60 characters"); }
    let mut tx = app.tx(a.org).await?;
    let id: Uuid = sqlx::query_scalar("insert into saved_views (org_id, user_id, resource, name, query, is_shared) values ($1,$2,$3,$4,$5,$6) on conflict (user_id, resource, name) do update set query = excluded.query, is_shared = excluded.is_shared returning id").bind(a.org).bind(a.user).bind(r).bind(b.name.trim()).bind(b.query).bind(b.shared).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
async fn drop_view(State(app): State<App>, a: Auth, Path((_, id)): Path<(String, Uuid)>) -> Result<StatusCode> {
    let mut tx = app.tx(a.org).await?;
    sqlx::query("delete from saved_views where id = $1 and user_id = $2").bind(id).bind(a.user).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- rules of single record types ----
fn date(v: &Value) -> Option<chrono::NaiveDate> { v.as_str()?.parse().ok() }
pub fn slug(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    t.split('-').filter(|p| !p.is_empty()).take(8).collect::<Vec<_>>().join("-")
}
async fn before_create(app: &App, tx: &mut Tx, a: &Auth, def: &Resource, _id: Uuid, branch: Option<Uuid>, v: &mut Map<String, Value>) -> Result<()> {
    match def.name {
        "candidates" => {
            let today = chrono::Utc::now().date_naive();
            if date(&v["date_of_birth"]).and_then(|d| today.years_since(d)).is_none_or(|y| !(18..=70).contains(&y)) { return field("date_of_birth", "Candidates must be between 18 and 70 years old"); }
        }
        "storage_locations" => {
            let Some(branch) = branch else { return field("branch_id", "Choose a branch") };
            let parent: Option<(String, Option<Uuid>)> = match v.get("parent_id").and_then(Value::as_str) { Some(p) => Some(sqlx::query_as("select path, branch_id from storage_locations where id = $1::uuid").bind(p).fetch_one(&mut **tx).await?), None => None };
            if parent.as_ref().is_some_and(|p| p.1 != Some(branch)) { return field("parent_id", "Choose a location in the same branch"); }
            let head: String = match parent { Some((p, _)) => p, None => sqlx::query_scalar("select name from branches where id = $1").bind(branch).fetch_one(&mut **tx).await? };
            v.insert("path".into(), format!("{head} → {}", v["name"].as_str().unwrap_or_default()).into());
        }
        "vacancies" => demands::check_vacancy(tx, v).await?,
        "contracts" => {
            let n: i32 = sqlx::query_scalar("select coalesce(max(revision), 0) + 1 from contracts where application_id = $1::uuid and kind = $2").bind(v["application_id"].as_str()).bind(v["kind"].as_str()).fetch_one(&mut **tx).await?;
            v.insert("revision".into(), n.into());
        }
        "pages" => if slug(v["slug"].as_str().unwrap_or_default()) != v["slug"].as_str().unwrap_or_default() { return field("slug", "Use lowercase letters, digits and hyphens"); },
        "budgets" => check_account(tx, v, "account_code").await?,
        "tax_rates" => { check_account(tx, v, "output_account").await?; check_account(tx, v, "input_account").await?; }
        "email_templates" => if !crate::mail::TEMPLATES.iter().any(|t| Some(t.0) == v["event"].as_str()) { return field("event", format!("Choose one of: {}", crate::mail::TEMPLATES.iter().map(|t| t.0).collect::<Vec<_>>().join(", "))); },
        "checklists" => {
            let codes: Vec<String> = serde_json::from_value(v["document_codes"].clone())?;
            let known: Vec<String> = sqlx::query_scalar("select code from document_types where code = any($1)").bind(&codes).fetch_all(&mut **tx).await?;
            if let Some(c) = codes.iter().find(|c| !known.contains(c)) { return field("document_codes", format!("There is no document type with the code {c}")); }
        }
        _ => {}
    }
    let _ = (app, a);
    Ok(())
}
async fn check_account(tx: &mut Tx, v: &Map<String, Value>, name: &str) -> Result<()> {
    let ok: bool = sqlx::query_scalar("select exists(select 1 from accounts where code = $1 and not is_group and is_active)").bind(v[name].as_str()).fetch_one(&mut **tx).await?;
    if ok { Ok(()) } else { field(name, "There is no active account with this code") }
}
async fn before_move(app: &App, tx: &mut Tx, a: &Auth, def: &Resource, id: Uuid, r: &Value, to: &str) -> Result<()> {
    let need = |name: &str, text: &str| if r[name].is_null() { field(name, text) } else { Ok(()) };
    match (def.name, to) {
        ("employers", "verified") => {
            let missing = documents::missing(tx, "employers", id, "employers", r["country"].as_str()).await?;
            if !missing.is_empty() { return conflict(format!("Verified documents are missing: {}", missing.join(", "))); }
            if r["created_by"].as_str() == Some(&a.user.to_string()) && !a.is_super { return bad("Someone else must verify an employer that you registered"); }
        }
        ("demands", "ready") => {
            let missing = documents::missing(tx, "demands", id, "demands", r["country"].as_str()).await?;
            if !missing.is_empty() { return conflict(format!("Verified documents are missing: {}", missing.join(", "))); }
        }
        ("demands", "awaiting_documents") => {
            let ok: bool = sqlx::query_scalar("select status = 'verified' from employers where id = $1::uuid").bind(r["employer_id"].as_str()).fetch_one(&mut **tx).await?;
            if !ok { return conflict("The employer must be verified first"); }
            if r["created_by"].as_str() == Some(&a.user.to_string()) && !a.is_super { return bad("Someone else must approve a demand that you created"); }
        }
        ("demands", "recruiting") => demands::require_valid_approval(tx, id).await?,
        ("vacancies", "published") => demands::before_publish(tx, r, id).await?,
        ("interviews", "completed") => need("result", "Record the result before completing the interview")?,
        ("medicals", "fit") => { need("result_on", "Enter the result date first")?; need("expires_on", "Enter until when the certificate is valid")?; }
        ("medicals", "unfit") => need("result_on", "Enter the result date first")?,
        ("visas", "submitted") => {
            need("submitted_on", "Enter the submission date first")?;
            let app_id: Uuid = r["application_id"].as_str().and_then(|s| s.parse().ok()).ok_or(Error::NotFound)?;
            let missing = documents::missing(tx, "applications", app_id, "visas", r["country"].as_str()).await?;
            if !missing.is_empty() { return conflict(format!("Verified documents are missing on the application: {}", missing.join(", "))); }
        }
        ("visas", "approved") => { need("issued_on", "Enter the issue date first")?; need("expires_on", "Enter the expiry date first")?; need("visa_no", "Enter the visa number first")?; }
        ("contracts", "signed") => {
            need("signed_on", "Enter the signature date first")?;
            let proof: bool = sqlx::query_scalar("select exists(select 1 from documents where owner_type = 'contracts' and owner_id = $1 and archived_at is null)").bind(id).fetch_one(&mut **tx).await?;
            if !proof { return conflict("Attach the signed contract first"); }
            sqlx::query("update contracts set status = 'superseded', updated_at = now() where application_id = $1::uuid and kind = $2 and status = 'signed' and id <> $3").bind(r["application_id"].as_str()).bind(r["kind"].as_str()).bind(id).execute(&mut **tx).await?;
        }
        ("travels", "booked") => need("ticket_no", "Enter the ticket number first")?,
        ("travels", "departed") => {
            let app_id: Uuid = r["application_id"].as_str().and_then(|s| s.parse().ok()).ok_or(Error::NotFound)?;
            let b = applications::deployment_blockers(tx, app_id).await?;
            if !b.is_empty() { return conflict(format!("Departure is not possible yet: {}", b.join("; "))); }
        }
        ("expense_claims", "approved") | ("leaves", "approved") => if r["created_by"].as_str() == Some(&a.user.to_string()) { return bad("You cannot approve your own request"); },
        ("complaints", "resolved") => need("resolution", "Describe the resolution first")?,
        ("staff", "left") => need("left_on", "Enter the leaving date first")?,
        ("privacy_requests", "completed") => need("outcome", "Describe the outcome first")?,
        _ => {}
    }
    let _ = app;
    Ok(())
}
async fn after_move(app: &App, tx: &mut Tx, a: &Auth, def: &Resource, id: Uuid, r: &Value, to: &str) -> Result<()> {
    let branch = r["branch_id"].as_str().and_then(|b| b.parse().ok());
    match (def.name, to) {
        ("vacancies", "published") => demands::after_publish(tx, a, r, id).await?,
        ("expense_claims", "approved") => {
            let staff: Uuid = r["staff_id"].as_str().and_then(|s| s.parse().ok()).ok_or(Error::NotFound)?;
            accounting::post_event(tx, a, accounting::Event { name: "expense_claim_approved", source_type: "expense_claims", source_id: id, date: chrono::Utc::now().date_naive(), amount: r["amount"].as_str().and_then(|s| s.parse().ok()).unwrap_or_default(), branch, party: Some(("staff", staff)), reference: r["number"].as_str().map(String::from), debit: None, credit: None }).await?;
        }
        ("visas", "approved" | "rejected") => notify(tx, a.org, Notice { event: "visa_update", category: "visa", title: format!("Visa {} {to}", r["number"].as_str().unwrap_or_default()), link: format!("/app/r/visas/{id}"), permission: Some("application.move"), users: vec![], branch, key: format!("visa:{id}:{to}") }).await?,
        ("complaints", "investigating") => notify(tx, a.org, Notice { event: "complaint", category: "compliance", title: format!("Complaint {} is under investigation", r["number"].as_str().unwrap_or_default()), link: format!("/app/r/complaints/{id}"), permission: Some("complaint.resolve"), users: vec![], branch, key: format!("complaint:{id}:{}", r["version"]) }).await?,
        _ => {}
    }
    let _ = app;
    Ok(())
}
