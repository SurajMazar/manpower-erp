//! Reports: one shape for the screen, CSV, Excel and PDF. Every figure comes from the records the
//! caller may see; the same scope rules apply to an export as to the screen.
use crate::{ctx::*, documents, engine, error::{Error, Result, bad, conflict, field}, pdf, row, rows, storage};
use axum::{Json, Router, extract::{Path, Query, State}, http::StatusCode, response::Response, routing::{get, post}};
use chrono::{NaiveDate, Utc};
use erp_domain::{calendar, money};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new().route("/reports", get(catalogue)).route("/reports/{name}", get(run)).route("/exports", get(exports).post(create_export)).route("/exports/{id}/access", post(access)).route("/exports/file/{token}", get(download)).route("/dashboard", get(dashboard))
}

#[derive(Clone, Serialize)]
pub struct Col { pub key: String, pub label: String, pub kind: &'static str }
#[derive(Clone, Serialize, Default)]
pub struct Report { pub title: String, pub subtitle: String, pub columns: Vec<Col>, pub rows: Vec<Value>, pub notes: Vec<String>, pub truncated: bool }
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Params { pub from: Option<NaiveDate>, pub to: Option<NaiveDate>, pub branch_id: Option<Uuid>, pub country: Option<String>, pub account_id: Option<Uuid>, pub party_type: Option<String>, pub party_id: Option<Uuid>, pub cost_centre_id: Option<Uuid>, #[serde(rename = "type")] pub kind: Option<String>, pub calendar: Option<String>, pub lang: Option<String>, pub compare: Option<String>, pub filters: Option<HashMap<String, String>> }

/// key, English title, Nepali title, parameters it uses
pub const FINANCIAL: &[(&str, &str, &str, &str)] = &[
    ("daybook", "Daybook", "दैनिक खाता", "from,to,branchId,type,accountId"), ("general-ledger", "General ledger", "साधारण खाता", "from,to,accountId,branchId"), ("party-ledger", "Party ledger", "पार्टी खाता", "from,to,partyType,partyId"),
    ("cash-book", "Cash book", "नगद खाता", "from,to,accountId,branchId"), ("bank-book", "Bank book", "बैंक खाता", "from,to,accountId,branchId"), ("trial-balance", "Trial balance", "सन्तुलन परीक्षण", "from,to,branchId"),
    ("profit-loss", "Profit and loss", "नाफा नोक्सान हिसाब", "from,to,branchId,costCentreId,compare"), ("balance-sheet", "Balance sheet", "वासलात", "to,branchId"), ("cash-flow", "Cash flow statement", "नगद प्रवाह विवरण", "from,to,branchId"),
    ("party-balances", "Party balances", "पार्टीको मौज्दात", "from,to,partyType"), ("receivables-ageing", "Receivables by age", "असुल हुन बाँकी", "branchId"), ("payables-ageing", "Payables by age", "भुक्तानी गर्न बाँकी", "branchId"),
    ("tax-summary", "Tax summary", "कर सारांश", "from,to"), ("budget", "Budget against actual", "बजेट र वास्तविक", "from,to"), ("cost-centres", "Result by cost centre", "लागत केन्द्र अनुसार", "from,to"), ("receipts-payments", "Receipts and payments", "प्राप्ति र भुक्तानी", "from,to,branchId"),
];

struct Op { key: &'static str, title: &'static str, ne: &'static str, permission: &'static str, params: &'static str, cols: &'static str, sql: &'static str }
/// `{s}` is replaced with the caller's scope on alias `t`. Parameters: $1 from, $2 to, $3 branch, $4 country.
const OPS: &[Op] = &[
    Op { key: "pipeline", title: "Applications by stage", ne: "चरण अनुसार आवेदन", permission: "application.view", params: "from,to,branchId,country", cols: "stage:Stage|applications:Applications:int|overdue:Overdue:int|days:Average days in stage:num", sql: "select coalesce((select s->>'name' from jsonb_array_elements(w.graph->'stages') s where s->>'key' = t.stage), t.stage) as stage, count(*) as applications, count(*) filter (where t.stage_due_at < now() and t.stage_kind in ('start','normal','selected')) as overdue, round(avg(extract(epoch from now() - t.stage_since) / 86400)::numeric, 1)::text as days from applications t join workflow_versions w on w.id = t.workflow_version_id join demands d on d.id = t.demand_id where {s} and t.created_at::date between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and ($4::text is null or d.country = $4) group by 1 order by 2 desc" },
    Op { key: "demand-fulfilment", title: "Demand fulfilment", ne: "माग पूर्ति", permission: "demand.view", params: "branchId,country", cols: "number:Demand|employer:Employer|job_title:Job|country:Country|status:Status|workers:Required:int|approved:Approved:int|applied:Applied:int|selected:Selected:int|deployed:Deployed:int", sql: "select t.number, e.name as employer, t.job_title, t.country, t.status, t.workers, coalesce(t.approved_workers, 0) as approved, (select count(*) from applications a where a.demand_id = t.id) as applied, (select count(*) from applications a where a.demand_id = t.id and a.stage_kind = 'selected') as selected, (select count(*) from applications a where a.demand_id = t.id and a.stage_kind = 'deployed') as deployed from demands t join employers e on e.id = t.employer_id where {s} and t.archived_at is null and $1::date <= $2::date and ($3::uuid is null or t.branch_id = $3) and ($4::text is null or t.country = $4) order by t.created_at desc limit 2000" },
    Op { key: "approval-expiry", title: "Government approvals by expiry", ne: "श्रम स्वीकृतिको म्याद", permission: "demand.view", params: "branchId,country", cols: "lt_number:LT number|demand:Demand|employer:Employer|country:Country|approved_on:Approved:date|valid_until:Valid until:date|days_left:Days left:int|approved_workers:Approved workers:int", sql: "select g.lt_number, t.number as demand, e.name as employer, t.country, g.approved_on, g.valid_until, g.valid_until - current_date as days_left, g.approved_workers from demand_approvals g join demands t on t.id = g.demand_id join employers e on e.id = t.employer_id where {s} and g.status = 'approved' and $1::date <= $2::date and ($3::uuid is null or t.branch_id = $3) and ($4::text is null or t.country = $4) order by g.valid_until limit 2000" },
    Op { key: "recruiters", title: "Recruiter performance", ne: "भर्ना अधिकृतको कार्यसम्पादन", permission: "application.view", params: "from,to,branchId", cols: "recruiter:Recruiter|applications:Applications:int|selected:Selected:int|deployed:Deployed:int|rejected:Rejected:int|rate:Selection rate %:num", sql: "select coalesce(u.name, 'Not assigned') as recruiter, count(*) as applications, count(*) filter (where t.stage_kind in ('selected','deployed')) as selected, count(*) filter (where t.stage_kind = 'deployed') as deployed, count(*) filter (where t.stage_kind = 'rejected') as rejected, round(100.0 * count(*) filter (where t.stage_kind in ('selected','deployed')) / count(*), 1)::text as rate from applications t left join users u on u.id = t.assigned_to where {s} and t.created_at::date between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and $4::text is null group by 1 order by 2 desc" },
    Op { key: "candidates-source", title: "Candidates by source", ne: "स्रोत अनुसार उम्मेदवार", permission: "candidate.view", params: "from,to,branchId", cols: "source:Source|candidates:Candidates:int|applied:Applied:int|placed:Placed:int", sql: "select coalesce(t.source, 'unknown') as source, count(*) as candidates, count(*) filter (where exists (select 1 from applications a where a.candidate_id = t.id)) as applied, count(*) filter (where t.status = 'placed') as placed from candidates t where {s} and t.archived_at is null and t.created_at::date between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and $4::text is null group by 1 order by 2 desc" },
    Op { key: "deployments", title: "Deployments", ne: "वैदेशिक प्रस्थान", permission: "travel.view", params: "from,to,branchId,country", cols: "departs_at:Departure:datetime|candidate:Candidate|employer:Employer|country:Country|flight_no:Flight|to_airport:Destination|status:Status", sql: "select t.departs_at, c.full_name as candidate, e.name as employer, d.country, t.flight_no, t.to_airport, t.status from travels t join applications a on a.id = t.application_id join candidates c on c.id = a.candidate_id join demands d on d.id = a.demand_id join employers e on e.id = d.employer_id where {s} and t.archived_at is null and t.departs_at::date between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and ($4::text is null or d.country = $4) order by t.departs_at limit 5000" },
    Op { key: "visa-status", title: "Visas by country and status", ne: "देश र स्थिति अनुसार भिसा", permission: "visa.view", params: "from,to,branchId,country", cols: "country:Country|status:Status|visas:Visas:int|days:Average days to decision:num", sql: "select t.country, t.status, count(*) as visas, round(avg(t.issued_on - t.submitted_on), 1)::text as days from visas t where {s} and t.archived_at is null and t.created_at::date between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and ($4::text is null or t.country = $4) group by 1, 2 order by 1, 3 desc" },
    Op { key: "medical-results", title: "Medical results", ne: "स्वास्थ्य परीक्षण नतिजा", permission: "medical.view", params: "from,to,branchId", cols: "provider:Provider|checks:Checks:int|fit:Fit:int|unfit:Unfit:int|waiting:Waiting:int|expiring:Expiring in 30 days:int", sql: "select t.provider, count(*) as checks, count(*) filter (where t.status = 'fit') as fit, count(*) filter (where t.status = 'unfit') as unfit, count(*) filter (where t.status in ('scheduled','pending')) as waiting, count(*) filter (where t.status = 'fit' and t.expires_on between current_date and current_date + 30) as expiring from medicals t where {s} and t.archived_at is null and t.created_at::date between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and $4::text is null group by 1 order by 2 desc" },
    Op { key: "complaints", title: "Complaints", ne: "गुनासो", permission: "complaint.view", params: "from,to,branchId", cols: "category:Category|complaints:Complaints:int|open:Open:int|urgent:High or urgent:int|days:Average days open:num", sql: "select t.category, count(*) as complaints, count(*) filter (where t.status in ('open','investigating')) as open, count(*) filter (where t.severity in ('high','urgent')) as urgent, round(avg(extract(epoch from case when t.status in ('open','investigating') then now() else t.updated_at end - t.created_at) / 86400)::numeric, 1)::text as days from complaints t where {s} and t.archived_at is null and t.created_at::date between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and $4::text is null group by 1 order by 2 desc" },
    Op { key: "passports-held", title: "Passports held", ne: "कार्यालयमा रहेका राहदानी", permission: "passport.view", params: "branchId", cols: "number:Record|holder:Holder|masked:Passport|state:Custody|location:Location|branch:Branch|since:Since:datetime|expires_on:Expires:date", sql: "select t.number, t.holder_name as holder, '•••••' || t.number_last as masked, t.custody_state as state, l.path as location, b.name as branch, t.custody_at as since, t.expires_on from passports t left join storage_locations l on l.id = t.location_id left join branches b on b.id = coalesce(t.custody_branch_id, t.branch_id) where {s} and t.custody_state in ('in_office','checked_out') and $1::date <= $2::date and ($3::uuid is null or coalesce(t.custody_branch_id, t.branch_id) = $3) and $4::text is null order by l.path nulls last, t.number limit 20000" },
    Op { key: "passport-movements", title: "Passport movements", ne: "राहदानी आवतजावत", permission: "passport.view", params: "from,to,branchId", cols: "occurred_at:Time:datetime|number:Record|holder:Holder|kind:Event|from_state:From|to_state:To|location:Location|recipient:Recipient|actor:Recorded by", sql: "select e.occurred_at, t.number, t.holder_name as holder, e.kind, e.from_state, e.to_state, l.path as location, e.recipient, u.name as actor from custody_events e join passports t on t.id = e.passport_id left join storage_locations l on l.id = e.location_id join users u on u.id = e.actor_id where {s} and e.occurred_at::date between $1 and $2 and ($3::uuid is null or e.branch_id = $3) and $4::text is null order by e.occurred_at desc limit 20000" },
    Op { key: "passports-out", title: "Passports dispatched", ne: "पठाइएका राहदानी", permission: "passport.view", params: "branchId", cols: "dispatch:Dispatch|number:Record|holder:Holder|recipient:Recipient|recipient_org:Organization|method:Method|dispatched_on:Dispatched:date|expected_return_on:Expected back:date|days_late:Days late:int", sql: "select d.number as dispatch, t.number, t.holder_name as holder, d.recipient, d.recipient_org, d.method, d.dispatched_on, d.expected_return_on, greatest(current_date - d.expected_return_on, 0) as days_late from passport_dispatches d join passports t on t.id = d.passport_id where {s} and d.status = 'sent' and $1::date <= $2::date and ($3::uuid is null or d.branch_id = $3) and $4::text is null order by d.expected_return_on nulls last limit 20000" },
    Op { key: "passports-expiring", title: "Passports expiring", ne: "म्याद सकिन लागेका राहदानी", permission: "passport.view", params: "from,to,branchId", cols: "number:Record|holder:Holder|masked:Passport|expires_on:Expires:date|days_left:Days left:int|state:Custody", sql: "select t.number, t.holder_name as holder, '•••••' || t.number_last as masked, t.expires_on, t.expires_on - current_date as days_left, t.custody_state as state from passports t where {s} and t.archived_at is null and t.expires_on between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and $4::text is null order by t.expires_on limit 20000" },
    Op { key: "documents-expiring", title: "Documents expiring", ne: "म्याद सकिन लागेका कागजात", permission: "candidate.view", params: "from,to,branchId", cols: "candidate:Candidate|document:Document|expires_on:Expires:date|status:Status", sql: "select t.full_name as candidate, y.name as document, o.expires_on, o.status from documents o join document_types y on y.id = o.type_id join candidates t on t.id = o.owner_id and o.owner_type = 'candidates' where {s} and o.archived_at is null and o.classification <> 'highly_confidential' and o.expires_on between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and $4::text is null order by o.expires_on limit 20000" },
    Op { key: "attendance", title: "Attendance summary", ne: "हाजिरी सारांश", permission: "attendance.view", params: "from,to,branchId", cols: "staff:Staff member|present:Present:int|half_day:Half days:int|remote:Remote:int|absent:Absent:int", sql: "select s.full_name as staff, count(*) filter (where t.kind = 'present') as present, count(*) filter (where t.kind = 'half_day') as half_day, count(*) filter (where t.kind = 'remote') as remote, count(*) filter (where t.kind = 'absent') as absent from attendance t join staff s on s.id = t.staff_id where {s} and t.day between $1 and $2 and ($3::uuid is null or t.branch_id = $3) and $4::text is null group by 1 order by 1" },
];

fn c(key: &str, label: &str, kind: &'static str) -> Col { Col { key: key.into(), label: label.into(), kind } }
fn kind_of(s: &str) -> &'static str { match s { "int" => "int", "num" => "number", "money" => "money", "date" => "date", "datetime" => "datetime", _ => "text" } }
/// Column labels in Nepali. A label without an entry stays in English.
fn nepali(s: &str) -> &str {
    match s { "Date" => "मिति", "Voucher" => "भौचर", "Account" => "खाता", "Code" => "सङ्केत", "Narration" => "विवरण", "Debit" => "डेबिट", "Credit" => "क्रेडिट", "Balance" => "मौज्दात", "Opening debit" => "सुरु डेबिट", "Opening credit" => "सुरु क्रेडिट", "Closing debit" => "अन्तिम डेबिट", "Closing credit" => "अन्तिम क्रेडिट", "Amount" => "रकम", "Previous" => "अघिल्लो", "Party" => "पार्टी", "Opening" => "सुरु मौज्दात", "Closing" => "अन्तिम मौज्दात", "Status" => "स्थिति", "Country" => "देश", "Employer" => "रोजगारदाता", "Candidate" => "उम्मेदवार", "Candidates" => "उम्मेदवार", "Applications" => "आवेदन", "Stage" => "चरण", "Selected" => "छनोट", "Deployed" => "प्रस्थान", "Location" => "स्थान", "Holder" => "धारक", "Passport" => "राहदानी", "Branch" => "शाखा", "Recipient" => "प्रापक", "Expires" => "म्याद सकिने", "Total" => "जम्मा", "Type" => "प्रकार", "Reference" => "सन्दर्भ", "Budget" => "बजेट", "Actual" => "वास्तविक", "Difference" => "फरक", "Not due" => "म्याद बाँकी", "Income" => "आम्दानी", "Expense" => "खर्च", "Result" => "नतिजा", _ => s }
}

async fn catalogue(_: State<App>, a: Auth) -> Result<Json<Value>> {
    let mut items = Vec::new();
    if a.can("accounting.view") { for (k, t, ne, p) in FINANCIAL { items.push(json!({"key": k, "title": t, "titleNe": ne, "group": "Finance", "params": p.split(',').collect::<Vec<_>>(), "canExport": a.can("accounting.export")})); } }
    if a.can("report.view") { for o in OPS.iter().filter(|o| a.can(o.permission)) { items.push(json!({"key": o.key, "title": o.title, "titleNe": o.ne, "group": if o.key.contains("passport") { "Passports" } else { "Operations" }, "params": o.params.split(',').collect::<Vec<_>>(), "canExport": a.can("report.export")})); } }
    Ok(Json(json!({"items": items})))
}
async fn run(State(app): State<App>, a: Auth, Path(name): Path<String>, Query(mut p): Query<Params>) -> Result<Json<Value>> {
    p.filters = None;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(serde_json::to_value(build(&app, &mut tx, &a, &name, &p).await?)?))
}

pub async fn build(app: &App, tx: &mut Tx, a: &Auth, name: &str, p: &Params) -> Result<Report> {
    let today = Utc::now().with_timezone(&chrono_tz::Asia::Kathmandu).date_naive();
    let to = p.to.unwrap_or(today);
    // Without a start, a report covers the fiscal year so far, or the last year when none is set up.
    let from = match p.from {
        Some(d) => d,
        None => sqlx::query_scalar("select starts_on from fiscal_years where $1 between starts_on and ends_on").bind(to).fetch_optional(&mut **tx).await?.unwrap_or(to - chrono::Duration::days(365)),
    };
    if from > to { return field("from", "The start is after the end"); }
    if (to - from).num_days() > 3700 { return field("from", "Choose at most ten years"); }
    let ne = p.lang.as_deref() == Some("ne");
    let mut r = if let Some(resource) = name.strip_prefix("list:") { list_report(app, tx, a, resource, p).await? }
        else if let Some(f) = FINANCIAL.iter().find(|f| f.0 == name) { a.require("accounting.view")?; let mut r = financial(tx, a, name, p, from, to).await?; r.title = if ne { f.2 } else { f.1 }.into(); r }
        else if let Some(o) = OPS.iter().find(|o| o.key == name) {
            a.require("report.view")?; a.require(o.permission)?;
            let sql = o.sql.replace("{s}", &a.scope_sql(o.permission, "t"));
            let rows = rows!(tx, sql, from, to, p.branch_id, &p.country)?;
            Report { title: if ne { o.ne } else { o.title }.into(), columns: o.cols.split('|').map(|x| { let mut i = x.split(':'); c(i.next().unwrap_or_default(), i.next().unwrap_or_default(), kind_of(i.next().unwrap_or_default())) }).collect(), truncated: rows.len() >= 20_000, rows, ..Report::default() }
        } else { return Err(Error::NotFound) };
    if r.subtitle.is_empty() { r.subtitle = if name == "balance-sheet" { format!("{to}") } else if name.contains("ageing") || name.starts_with("list:") { format!("{today}") } else { format!("{from} – {to}") }; }
    if ne {
        for c in &mut r.columns { c.label = nepali(&c.label).into(); }
        for n in &mut r.notes { *n = nepali_line(n); }
        // Headings and totals are written by the report itself. Names of accounts and people stay as they were entered.
        for v in r.rows.iter_mut().filter(|v| v["_bold"] == true).filter_map(Value::as_object_mut) {
            for x in v.values_mut() { if let Value::String(t) = x { *t = nepali_line(t); } }
        }
    }
    Ok(r)
}
fn nepali_line(s: &str) -> String {
    match s {
        "Total" => "जम्मा", "Income" => "आम्दानी", "Expense" => "खर्च", "Assets" => "सम्पत्ति", "Liabilities" => "दायित्व", "Equity" => "पुँजी", "Liabilities and equity" => "दायित्व र पुँजी",
        "Total income" => "जम्मा आम्दानी", "Total expense" => "जम्मा खर्च", "Total assets" => "जम्मा सम्पत्ति", "Total liabilities" => "जम्मा दायित्व", "Total equity" => "जम्मा पुँजी",
        "Net profit" => "खुद नाफा", "Net loss" => "खुद नोक्सान", "Net change" => "खुद परिवर्तन", "Result of years that are not closed" => "बन्द नभएका वर्षको नतिजा",
        "Operating activities" => "सञ्चालन गतिविधि", "Investing activities" => "लगानी गतिविधि", "Financing activities" => "वित्तीय गतिविधि",
        "Net cash from operating activities" => "सञ्चालन गतिविधिबाट खुद नगद", "Net cash from investing activities" => "लगानी गतिविधिबाट खुद नगद", "Net cash from financing activities" => "वित्तीय गतिविधिबाट खुद नगद",
        "Cash and bank at the start" => "सुरुको नगद र बैंक", "Cash and bank at the end" => "अन्त्यको नगद र बैंक",
        "Debit and credit are equal." => "डेबिट र क्रेडिट बराबर छन्।", "Assets equal liabilities and equity." => "सम्पत्ति, दायित्व र पुँजीको योगसँग बराबर छ।",
        "Positive amounts are owed to us, negative amounts are owed by us." => "धनात्मक रकम हामीले पाउनुपर्ने र ऋणात्मक रकम हामीले तिर्नुपर्ने हो।",
        other => other,
    }.into()
}
/// The list of any record type, with the filters that are set on screen.
async fn list_report(app: &App, tx: &mut Tx, a: &Auth, name: &str, p: &Params) -> Result<Report> {
    let def = app.resource(name)?;
    a.require(&format!("{}.export", def.permission))?;
    let (rows, total) = engine::list_rows(app, tx, a, def, p.filters.as_ref().unwrap_or(&HashMap::new()), 20_000, 0).await?;
    let mut columns = vec![];
    if def.number.is_some() { columns.push(c("number", "Number", "text")); }
    for f in def.fields.iter().filter(|f| f.list) {
        use erp_domain::fields::Kind::*;
        columns.push(c(&if f.reference.is_some() { format!("{}_label", f.name) } else { f.name.to_string() }, f.label, match f.kind { Money => "money", Decimal => "number", Int => "int", Date => "date", DateTime => "datetime", _ => "text" }));
    }
    if !def.states.is_empty() { columns.push(c("status", "Status", "text")); }
    Ok(Report { title: def.plural.into(), columns, truncated: total as usize > rows.len(), rows, ..Report::default() })
}

fn dec(v: &Value) -> Decimal { v.as_str().and_then(|s| s.parse().ok()).unwrap_or_default() }
fn s(d: Decimal) -> Value { d.normalize().to_string().into() }
/// Splits a signed balance over a debit and a credit column.
fn split(n: Decimal) -> (Value, Value) { if n.is_zero() { (Value::Null, Value::Null) } else if n > Decimal::ZERO { (s(n), Value::Null) } else { (Value::Null, s(-n)) } }

async fn financial(tx: &mut Tx, a: &Auth, name: &str, p: &Params, from: NaiveDate, to: NaiveDate) -> Result<Report> {
    let name_col = if p.lang.as_deref() == Some("ne") { "coalesce(c.name_ne, c.name)" } else { "c.name" };
    let scope = format!("v.status = 'posted' and {} and ($3::uuid is null or v.branch_id = $3)", a.scope_sql("accounting.view", "v"));
    let party = "case l.party_type when 'candidates' then (select full_name from candidates where id = l.party_id) when 'employers' then (select name from employers where id = l.party_id) when 'vendors' then (select name from vendors where id = l.party_id) when 'staff' then (select full_name from staff where id = l.party_id) end";
    let b = p.branch_id;
    let mut r = Report::default();
    match name {
        "daybook" => {
            r.columns = vec![c("date", "Date", "date"), c("number", "Voucher", "text"), c("type", "Type", "text"), c("account", "Account", "text"), c("party", "Party", "text"), c("narration", "Narration", "text"), c("debit", "Debit", "money"), c("credit", "Credit", "money")];
            r.rows = rows!(tx, format!("select v.date, v.number, v.type, c.code || ' ' || {name_col} as account, {party} as party, coalesce(l.description, v.narration) as narration, trim_scale(nullif(l.debit, 0))::text as debit, trim_scale(nullif(l.credit, 0))::text as credit, '/app/accounting/vouchers/' || v.id as _link from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date between $1 and $2 and ($4::text is null or v.type = $4) and ($5::uuid is null or v.id in (select voucher_id from voucher_lines where account_id = $5)) order by v.date, v.posted_at, v.number, l.line_no limit 20000"), from, to, b, &p.kind, p.account_id)?;
            let sum = |k: &str| r.rows.iter().map(|x| dec(&x[k])).sum::<Decimal>();
            let t = json!({"narration": "Total", "debit": s(sum("debit")), "credit": s(sum("credit")), "_bold": true});
            r.truncated = r.rows.len() >= 20_000;
            if !r.rows.is_empty() { r.rows.push(t); }
        }
        "general-ledger" | "cash-book" | "bank-book" | "party-ledger" => {
            let by_party = name == "party-ledger";
            let role = match name { "cash-book" => Some("cash"), "bank-book" => Some("bank"), _ => None };
            if by_party && (p.party_id.is_none() || p.party_type.is_none()) { return field("partyId", "Choose a party"); }
            if name == "general-ledger" && p.account_id.is_none() { return field("accountId", "Choose an account"); }
            let pick = if by_party { "l.party_type = $4 and l.party_id = $5 and $6::text is null".to_string() } else { "$4::text is null and ($5::uuid is null or l.account_id = $5) and ($6::text is null or c.role = $6)".into() };
            let id = if by_party { p.party_id } else { p.account_id };
            let ptype = if by_party { p.party_type.clone() } else { None };
            let open = row!(tx, format!("select trim_scale(coalesce(sum(l.debit - l.credit), 0))::text as n from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date < $1 and $2::date is not null and {pick}"), from, to, b, &ptype, id, role)?;
            let mut bal = dec(&open["n"]);
            r.columns = vec![c("date", "Date", "date"), c("number", "Voucher", "text"), c("account", "Account", "text"), c("narration", "Narration", "text"), c("debit", "Debit", "money"), c("credit", "Credit", "money"), c("balance", "Balance", "money")];
            let list = rows!(tx, format!("select v.date, v.number, {} as account, coalesce(l.description, v.narration) as narration, trim_scale(l.debit)::text as debit, trim_scale(l.credit)::text as credit, '/app/accounting/vouchers/' || v.id as _link from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date between $1 and $2 and {pick} order by v.date, v.posted_at, v.number, l.line_no limit 20000", if by_party { format!("c.code || ' ' || {name_col}") } else { "(select string_agg(distinct x.name, ', ') from voucher_lines o join accounts x on x.id = o.account_id where o.voucher_id = v.id and o.account_id <> l.account_id)".to_string() }), from, to, b, &ptype, id, role)?;
            r.truncated = list.len() >= 20_000;
            r.rows.push(json!({"narration": "Opening balance", "balance": s(bal), "_bold": true}));
            let (mut d, mut cr) = (Decimal::ZERO, Decimal::ZERO);
            for mut x in list { let (i, o) = (dec(&x["debit"]), dec(&x["credit"])); d += i; cr += o; bal += i - o; x["debit"] = split(i).0; x["credit"] = split(o).0; x["balance"] = s(bal); r.rows.push(x); }
            r.rows.push(json!({"narration": "Closing balance", "debit": s(d), "credit": s(cr), "balance": s(bal), "_bold": true}));
            if !by_party && let Some(id) = id { let n: String = sqlx::query_scalar("select code || ' ' || name from accounts where id = $1").bind(id).fetch_one(&mut **tx).await?; r.subtitle = format!("{n} · {from} – {to}"); }
            if by_party { let n = crate::accounting::party_name(tx, p.party_type.as_deref().unwrap_or_default(), p.party_id.unwrap_or_default()).await?; r.subtitle = format!("{n} · {from} – {to}"); }
        }
        "trial-balance" => {
            r.columns = vec![c("code", "Code", "text"), c("account", "Account", "text"), c("od", "Opening debit", "money"), c("oc", "Opening credit", "money"), c("debit", "Debit", "money"), c("credit", "Credit", "money"), c("cd", "Closing debit", "money"), c("cc", "Closing credit", "money")];
            let list = rows!(tx, format!("select * from (select c.id, c.code, {name_col} as account, coalesce(sum(l.debit - l.credit) filter (where v.date < $1), 0)::text as opening, coalesce(sum(l.debit) filter (where v.date >= $1), 0)::text as debit, coalesce(sum(l.credit) filter (where v.date >= $1), 0)::text as credit from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date <= $2 and (v.type <> 'closing' or v.date < $1) group by c.id) z where opening::numeric <> 0 or debit::numeric <> 0 or credit::numeric <> 0 order by code"), from, to, b)?;
            let mut t = [Decimal::ZERO; 6];
            for x in &list {
                let (o, d, k) = (dec(&x["opening"]), dec(&x["debit"]), dec(&x["credit"]));
                let e = o + d - k;
                for (i, n) in [o.max(Decimal::ZERO), (-o).max(Decimal::ZERO), d, k, e.max(Decimal::ZERO), (-e).max(Decimal::ZERO)].into_iter().enumerate() { t[i] += n; }
                let (o, e) = (split(o), split(e));
                r.rows.push(json!({"code": x["code"], "account": x["account"], "od": o.0, "oc": o.1, "debit": split(d).0, "credit": split(k).0, "cd": e.0, "cc": e.1, "_link": format!("/app/reports/general-ledger?accountId={}&from={from}&to={to}", x["id"].as_str().unwrap_or_default())}));
            }
            r.rows.push(json!({"account": "Total", "od": s(t[0]), "oc": s(t[1]), "debit": s(t[2]), "credit": s(t[3]), "cd": s(t[4]), "cc": s(t[5]), "_bold": true}));
            r.notes.push(if t[0] == t[1] && t[2] == t[3] && t[4] == t[5] { "Debit and credit are equal.".into() } else { "Debit and credit differ. Contact support.".to_string() });
        }
        "profit-loss" => {
            let compare = p.compare.as_deref() == Some("previous");
            let (pf, pt) = (from - (to - from) - chrono::Duration::days(1), from - chrono::Duration::days(1));
            let list = rows!(tx, format!("select * from (select c.id, c.code, c.class, {name_col} as account, coalesce(sum(l.credit - l.debit) filter (where v.date between $1 and $2), 0)::text as amount, coalesce(sum(l.credit - l.debit) filter (where v.date between $4 and $5), 0)::text as previous from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.type <> 'closing' and c.class in ('income','expense') and ($6::uuid is null or l.cost_centre_id = $6) group by c.id) z where amount::numeric <> 0 or previous::numeric <> 0 order by class desc, code"), from, to, b, pf, pt, p.cost_centre_id)?;
            r.columns = vec![c("code", "Code", "text"), c("account", "Account", "text"), c("amount", "Amount", "money")];
            if compare { r.columns.push(c("previous", "Previous", "money")); r.notes.push(format!("Previous: {pf} – {pt}")); }
            let (mut net, mut net_prev) = (Decimal::ZERO, Decimal::ZERO);
            for (class, label, sign) in [("income", "Income", Decimal::ONE), ("expense", "Expense", Decimal::NEGATIVE_ONE)] {
                r.rows.push(json!({"account": label, "_bold": true}));
                let (mut x, mut y) = (Decimal::ZERO, Decimal::ZERO);
                for i in list.iter().filter(|i| i["class"] == class) {
                    let (n, q) = (dec(&i["amount"]) * sign, dec(&i["previous"]) * sign);
                    x += n; y += q;
                    if compare || !n.is_zero() { r.rows.push(json!({"code": i["code"], "account": i["account"], "amount": s(n), "previous": s(q), "_level": 1, "_link": format!("/app/reports/general-ledger?accountId={}&from={from}&to={to}", i["id"].as_str().unwrap_or_default())})); }
                }
                r.rows.push(json!({"account": format!("Total {}", label.to_lowercase()), "amount": s(x), "previous": s(y), "_bold": true}));
                net += x * sign; net_prev += y * sign;
            }
            r.rows.push(json!({"account": if net.is_sign_negative() { "Net loss" } else { "Net profit" }, "amount": s(net), "previous": s(net_prev), "_bold": true}));
        }
        "balance-sheet" => {
            let list = rows!(tx, format!("select * from (select c.id, c.code, c.class, {name_col} as account, sum(l.debit - l.credit)::text as n from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date <= $2 and $1::date is not null group by c.id) z where n::numeric <> 0 order by code"), from, to, b)?;
            r.columns = vec![c("code", "Code", "text"), c("account", "Account", "text"), c("amount", "Amount", "money")];
            let mut totals = HashMap::new();
            for (class, label, sign) in [("asset", "Assets", Decimal::ONE), ("liability", "Liabilities", Decimal::NEGATIVE_ONE), ("equity", "Equity", Decimal::NEGATIVE_ONE)] {
                r.rows.push(json!({"account": label, "_bold": true}));
                let mut t = Decimal::ZERO;
                for i in list.iter().filter(|i| i["class"] == class) { let n = dec(&i["n"]) * sign; t += n; r.rows.push(json!({"code": i["code"], "account": i["account"], "amount": s(n), "_level": 1, "_link": format!("/app/reports/general-ledger?accountId={}&from={from}&to={to}", i["id"].as_str().unwrap_or_default())})); }
                if class == "equity" {
                    let open = -list.iter().filter(|i| i["class"] == "income" || i["class"] == "expense").map(|i| dec(&i["n"])).sum::<Decimal>();
                    if !open.is_zero() { t += open; r.rows.push(json!({"account": "Result of years that are not closed", "amount": s(open), "_level": 1})); }
                }
                r.rows.push(json!({"account": format!("Total {}", label.to_lowercase()), "amount": s(t), "_bold": true}));
                totals.insert(class, t);
            }
            let other = totals["liability"] + totals["equity"];
            r.rows.push(json!({"account": "Liabilities and equity", "amount": s(other), "_bold": true}));
            r.notes.push(if totals["asset"] == other { "Assets equal liabilities and equity.".into() } else { "Assets differ from liabilities and equity. Contact support.".to_string() });
        }
        "cash-flow" => {
            // Every voucher balances, so the other side of its cash lines explains the movement exactly.
            let cash = "c.role in ('cash','bank')";
            let open = row!(tx, format!("select coalesce(sum(l.debit - l.credit) filter (where v.date < $1), 0)::text as opening, coalesce(sum(l.debit - l.credit), 0)::text as closing from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date <= $2 and {cash}"), from, to, b)?;
            let list = rows!(tx, format!("select c.cash_flow, c.code, {name_col} as account, sum(l.credit - l.debit)::text as n from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date between $1 and $2 and not coalesce({cash}, false) and exists (select 1 from voucher_lines o join accounts x on x.id = o.account_id where o.voucher_id = v.id and x.role in ('cash','bank')) group by 1, 2, 3 having sum(l.credit - l.debit) <> 0 order by 2"), from, to, b)?;
            r.columns = vec![c("code", "Code", "text"), c("account", "Account", "text"), c("amount", "Amount", "money")];
            r.rows.push(json!({"account": "Cash and bank at the start", "amount": s(dec(&open["opening"])), "_bold": true}));
            let mut net = Decimal::ZERO;
            for (k, label) in [("operating", "Operating activities"), ("investing", "Investing activities"), ("financing", "Financing activities")] {
                let part: Vec<&Value> = list.iter().filter(|i| i["cash_flow"] == k).collect();
                let t: Decimal = part.iter().map(|i| dec(&i["n"])).sum();
                net += t;
                r.rows.push(json!({"account": label, "_bold": true}));
                for i in part { r.rows.push(json!({"code": i["code"], "account": i["account"], "amount": s(dec(&i["n"])), "_level": 1})); }
                r.rows.push(json!({"account": format!("Net cash from {}", label.to_lowercase()), "amount": s(t), "_bold": true}));
            }
            r.rows.push(json!({"account": "Net change", "amount": s(net), "_bold": true}));
            r.rows.push(json!({"account": "Cash and bank at the end", "amount": s(dec(&open["closing"])), "_bold": true}));
            if dec(&open["opening"]) + net != dec(&open["closing"]) { r.notes.push("The movements do not explain the closing balance. Contact support.".into()); }
        }
        "party-balances" => {
            r.columns = vec![c("party", "Party", "text"), c("type", "Type", "text"), c("opening", "Opening", "money"), c("debit", "Debit", "money"), c("credit", "Credit", "money"), c("closing", "Closing", "money")];
            r.rows = rows!(tx, format!("select * from (select {party} as party, l.party_type as type, trim_scale(coalesce(sum(l.debit - l.credit) filter (where v.date < $1), 0))::text as opening, trim_scale(coalesce(sum(l.debit) filter (where v.date >= $1), 0))::text as debit, trim_scale(coalesce(sum(l.credit) filter (where v.date >= $1), 0))::text as credit, trim_scale(sum(l.debit - l.credit))::text as closing, '/app/reports/party-ledger?partyType=' || l.party_type || '&partyId=' || l.party_id as _link from voucher_lines l join vouchers v on v.id = l.voucher_id where {scope} and v.date <= $2 and l.party_id is not null and ($4::text is null or l.party_type = $4) group by l.party_type, l.party_id) z order by party limit 20000"), from, to, b, &p.party_type)?;
            let t = |k: &str| s(r.rows.iter().map(|x| dec(&x[k])).sum());
            let total = json!({"party": "Total", "opening": t("opening"), "debit": t("debit"), "credit": t("credit"), "closing": t("closing"), "_bold": true});
            r.rows.push(total);
            r.notes.push("Positive amounts are owed to us, negative amounts are owed by us.".into());
        }
        "receivables-ageing" | "payables-ageing" => {
            let kinds = if name.starts_with('r') { "('sales','credit_note')" } else { "('purchase','debit_note')" };
            r.columns = vec![c("party", "Party", "text"), c("current", "Not due", "money"), c("d30", "1–30 days", "money"), c("d60", "31–60 days", "money"), c("d90", "61–90 days", "money"), c("older", "Over 90 days", "money"), c("total", "Total", "money")];
            let scope = a.scope_sql("accounting.view", "i");
            r.rows = rows!(tx, format!("select party, trim_scale(coalesce(sum(n) filter (where late <= 0), 0))::text as current, trim_scale(coalesce(sum(n) filter (where late between 1 and 30), 0))::text as d30, trim_scale(coalesce(sum(n) filter (where late between 31 and 60), 0))::text as d60, trim_scale(coalesce(sum(n) filter (where late between 61 and 90), 0))::text as d90, trim_scale(coalesce(sum(n) filter (where late > 90), 0))::text as older, trim_scale(sum(n))::text as total from (select case i.party_type when 'candidates' then (select full_name from candidates where id = i.party_id) when 'employers' then (select name from employers where id = i.party_id) else (select name from vendors where id = i.party_id) end as party, current_date - coalesce(i.due_on, i.date) as late, case when i.kind in ('credit_note','debit_note') then -1 else 1 end * round((i.total - i.settled) * i.fx_rate, 2) as n from invoices i where i.status = 'posted' and i.settled < i.total and i.kind in {kinds} and {scope} and ($1::uuid is null or i.branch_id = $1)) z group by party order by party limit 20000"), b)?;
            let t = |k: &str| s(r.rows.iter().map(|x| dec(&x[k])).sum());
            let total = json!({"party": "Total", "current": t("current"), "d30": t("d30"), "d60": t("d60"), "d90": t("d90"), "older": t("older"), "total": t("total"), "_bold": true});
            r.rows.push(total);
            r.notes.push("Open invoices today, in base currency at the invoice rate. Advances are not deducted.".into());
        }
        "tax-summary" => {
            r.columns = vec![c("code", "Code", "text"), c("account", "Account", "text"), c("credit", "Tax on sales", "money"), c("debit", "Tax on purchases", "money"), c("net", "Payable", "money")];
            r.rows = rows!(tx, format!("select c.code, {name_col} as account, trim_scale(sum(l.credit))::text as credit, trim_scale(sum(l.debit))::text as debit, trim_scale(sum(l.credit - l.debit))::text as net from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date between $1 and $2 and c.code in (select output_account from tax_rates union select input_account from tax_rates) group by c.id order by c.code"), from, to, b)?;
            r.notes.push("A summary of the ledger, not a tax return. Have a qualified accountant check it before filing.".into());
        }
        "budget" => {
            r.columns = vec![c("account", "Account", "text"), c("centre", "Cost centre", "text"), c("period", "Period", "text"), c("budget", "Budget", "money"), c("actual", "Actual", "money"), c("difference", "Difference", "money"), c("used", "Used %", "number")];
            r.rows = rows!(tx, format!("select account, centre, period, trim_scale(budget)::text as budget, trim_scale(actual)::text as actual, trim_scale(budget - actual)::text as difference, case when budget > 0 then round(100 * actual / budget, 1)::text end as used from (select c.code || ' ' || {name_col} as account, k.name as centre, g.starts_on || ' – ' || g.ends_on as period, g.amount as budget, coalesce((select sum(case when c.class = 'income' then l.credit - l.debit else l.debit - l.credit end) from voucher_lines l join vouchers v on v.id = l.voucher_id where {scope} and v.type <> 'closing' and l.account_id = c.id and v.date between g.starts_on and g.ends_on and (g.cost_centre_id is null or l.cost_centre_id = g.cost_centre_id)), 0) as actual from budgets g join accounts c on c.code = g.account_code left join cost_centres k on k.id = g.cost_centre_id where g.archived_at is null and g.starts_on <= $2 and g.ends_on >= $1) z order by account"), from, to, b)?;
        }
        "cost-centres" => {
            r.columns = vec![c("centre", "Cost centre", "text"), c("income", "Income", "money"), c("expense", "Expense", "money"), c("result", "Result", "money")];
            r.rows = rows!(tx, format!("select coalesce(k.code || ' ' || k.name, 'Not assigned') as centre, trim_scale(coalesce(sum(l.credit - l.debit) filter (where c.class = 'income'), 0))::text as income, trim_scale(coalesce(sum(l.debit - l.credit) filter (where c.class = 'expense'), 0))::text as expense, trim_scale(sum(l.credit - l.debit))::text as result from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id left join cost_centres k on k.id = l.cost_centre_id where {scope} and v.type <> 'closing' and v.date between $1 and $2 and c.class in ('income','expense') group by 1 order by 1"), from, to, b)?;
        }
        "receipts-payments" => {
            r.columns = vec![c("account", "Account", "text"), c("receipts", "Receipts", "money"), c("payments", "Payments", "money"), c("net", "Difference", "money")];
            r.rows = rows!(tx, format!("select c.code || ' ' || {name_col} as account, trim_scale(sum(l.debit))::text as receipts, trim_scale(sum(l.credit))::text as payments, trim_scale(sum(l.debit - l.credit))::text as net from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where {scope} and v.date between $1 and $2 and c.role in ('cash','bank') group by c.id order by c.code"), from, to, b)?;
            let t = |k: &str| s(r.rows.iter().map(|x| dec(&x[k])).sum());
            let total = json!({"account": "Total", "receipts": t("receipts"), "payments": t("payments"), "net": t("net"), "_bold": true});
            r.rows.push(total);
        }
        _ => return Err(Error::NotFound),
    }
    Ok(r)
}

// ---- exports ----
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewExport { report: String, format: String, #[serde(default)] params: Params }
fn export_permission(app: &App, a: &Auth, report: &str) -> Result<()> {
    if let Some(r) = report.strip_prefix("list:") { return a.require(&format!("{}.export", app.resource(r)?.permission)); }
    if FINANCIAL.iter().any(|f| f.0 == report) { return a.require("accounting.export"); }
    if OPS.iter().any(|o| o.key == report) { a.require("report.export")?; return if report.contains("passport") { a.require("passport.export").or_else(|_| a.require("report.export")) } else { Ok(()) }; }
    Err(Error::NotFound)
}
async fn create_export(State(app): State<App>, a: Auth, Json(b): Json<NewExport>) -> Result<(StatusCode, Json<Value>)> {
    export_permission(&app, &a, &b.report)?;
    if !["csv", "xlsx", "pdf"].contains(&b.format.as_str()) { return field("format", "Choose CSV, Excel or PDF"); }
    app.limit(&format!("export:{}", a.user), 60, 3600).await?;
    let mut tx = app.tx(a.org).await?;
    let id: Uuid = sqlx::query_scalar("insert into exports (org_id, user_id, report, format, params) values ($1,$2,$3,$4,$5) returning id").bind(a.org).bind(a.user).bind(&b.report).bind(&b.format).bind(serde_json::to_value(&b.params)?).fetch_one(&mut *tx).await?;
    enqueue(&mut tx, a.org, "export", json!({"id": id}), Some(format!("export:{id}"))).await?;
    audit(&mut tx, &a, "export.create", "exports", Some(id), json!({"report": b.report, "format": b.format, "params": b.params})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
async fn exports(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select id, report, format, status, file_name, rows, error, created_at, expires_at from exports where user_id = $1 order by created_at desc limit 50", a.user)?})))
}
async fn access(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let (status, report): (String, String) = sqlx::query_as("select status, report from exports where id = $1 and user_id = $2 and (expires_at is null or expires_at > now())").bind(id).bind(a.user).fetch_one(&mut *tx).await?;
    // Access may have been taken away since the file was made.
    export_permission(&app, &a, &report)?;
    if status != "done" { return conflict("This export is not ready"); }
    audit(&mut tx, &a, "export.download", "exports", Some(id), json!({"report": report})).await?;
    tx.commit().await?;
    let (t, until) = crate::crypto::sign_link(&app.cfg, "export", &format!("{id}|{}", a.session), 60)?;
    Ok(Json(json!({"url": format!("/api/v1/exports/file/{t}"), "expiresAt": until})))
}
async fn download(State(app): State<App>, a: Auth, Path(t): Path<String>) -> Result<Response> {
    let p = crate::crypto::check_link(&app.cfg, "export", &t).ok_or(Error::NotFound)?;
    let (id, session) = p.split_once('|').ok_or(Error::NotFound)?;
    if session != a.session.to_string() { return Err(Error::NotFound); }
    let mut tx = app.tx(a.org).await?;
    let (key, name, format, place): (String, String, String, Uuid) = sqlx::query_as("select storage_key, file_name, format, provider_id from exports where id = $1::uuid and user_id = $2 and status = 'done' and expires_at > now()").bind(id).bind(a.user).fetch_one(&mut *tx).await?;
    let st = storage::provider(&app, a.org, place).await?;
    let mime = match format.as_str() { "csv" => "text/csv; charset=utf-8", "pdf" => "application/pdf", _ => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" };
    Ok(documents::serve(st.download(&key).await?, mime, &name, true))
}
/// Runs in the worker with the rights the person has at that moment.
pub async fn run_export(app: &App, org: Uuid, id: Uuid) -> anyhow::Result<()> {
    let e = |e: Error| anyhow::anyhow!("{e:?}");
    let (user, report, format, params): (Uuid, String, String, Value) = sqlx::query_as("update exports set status = 'running' where id = $1 and org_id = $2 returning user_id, report, format, params").bind(id).bind(org).fetch_one(&app.sys).await?;
    let a = crate::jobs::auth_for(app, user).await.map_err(e)?;
    let work = async {
        export_permission(app, &a, &report)?;
        let p: Params = serde_json::from_value(params)?;
        let mut tx = app.tx(org).await?;
        let r = build(app, &mut tx, &a, &report, &p).await?;
        let o = row!(&mut tx, "select name, name_ne from organizations where id = $1", org)?;
        drop(tx);
        let bytes = write(&r, &o, &format, p.calendar.as_deref().unwrap_or("both"), &a.name).await?;
        let key = format!("exports/{}", Uuid::new_v4());
        let (place, st) = storage::active(app, org).await?;
        st.upload(&key, bytes).await?;
        let name = format!("{}-{}.{format}", engine::slug(&report.replace("list:", "")), Utc::now().format("%Y-%m-%d"));
        Ok::<_, Error>((key, place, name, r.rows.len()))
    };
    match work.await {
        Ok((key, place, name, n)) => {
            sqlx::query("update exports set status = 'done', storage_key = $2, file_name = $3, rows = $4, provider_id = $5, expires_at = now() + interval '24 hours' where id = $1").bind(id).bind(key).bind(&name).bind(n as i32).bind(place).execute(&app.sys).await?;
            let mut tx = app.tx(org).await.map_err(e)?;
            notify(&mut tx, org, Notice { event: "export_ready", category: "system", title: format!("Your export {name} is ready"), link: "/app/exports".into(), permission: None, users: vec![user], branch: None, key: format!("export:{id}") }).await.map_err(e)?;
            tx.commit().await?;
        }
        Err(err) => {
            let text = match &err { Error::Denied(_) => "You no longer have access to this report".into(), Error::Fields(f) => f.values().cloned().collect::<Vec<_>>().join(". "), Error::Bad(m) | Error::Conflict(m) => m.clone(), other => { tracing::error!(error = ?other, "export failed"); "The export could not be created".into() } };
            sqlx::query("update exports set status = 'failed', error = $2 where id = $1").bind(id).bind(text).execute(&app.sys).await?;
        }
    }
    Ok(())
}
fn day(v: &str, cal: &str) -> String {
    let Some(d) = chrono::DateTime::parse_from_rfc3339(v).map(|t| t.with_timezone(&chrono_tz::Asia::Kathmandu).date_naive()).ok().or_else(|| v.get(..10).and_then(|x| x.parse().ok())) else { return v.into() };
    match (cal, calendar::to_bs(d)) { ("ad", _) | (_, None) => d.to_string(), ("bs", Some(b)) => b.to_string(), (_, Some(b)) => format!("{d} ({b})") }
}
fn words(v: &Value, kind: &str, cal: &str) -> String {
    match (kind, v) {
        (_, Value::Null) => String::new(),
        ("date" | "datetime", Value::String(x)) => day(x, cal),
        ("money", Value::String(x)) => x.parse().map(money::format_npr).unwrap_or_else(|_| x.clone()),
        (_, Value::String(x)) => if x.contains('_') && !x.contains(' ') && x.chars().all(|c| c.is_ascii_lowercase() || c == '_') { x.replace('_', " ") } else { x.clone() },
        (_, Value::Bool(b)) => if *b { "yes".into() } else { "no".into() },
        (_, Value::Array(x)) => x.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        (_, x) => x.to_string(),
    }
}
/// A cell that starts like a formula is run by spreadsheet programs, so it gets a leading apostrophe.
pub fn safe_cell(s: &str) -> String { if s.starts_with(['=', '+', '-', '@', '\t', '\r']) && s.parse::<Decimal>().is_err() { format!("'{s}") } else { s.into() } }
async fn write(r: &Report, org: &Value, format: &str, cal: &str, user: &str) -> Result<Vec<u8>> {
    let numeric = |k: &str| ["money", "number", "int"].contains(&k);
    match format {
        "csv" => {
            let mut w = csv::Writer::from_writer(b"\xef\xbb\xbf".to_vec());
            w.write_record(r.columns.iter().map(|c| c.label.clone())).map_err(anyhow::Error::from)?;
            for x in &r.rows { w.write_record(r.columns.iter().map(|c| if c.kind == "money" { x[&c.key].as_str().unwrap_or_default().to_string() } else { safe_cell(&words(&x[&c.key], c.kind, cal)) })).map_err(anyhow::Error::from)?; }
            w.into_inner().map_err(|e| anyhow::anyhow!("{e}").into())
        }
        "xlsx" => {
            use rust_xlsxwriter::{Format, Workbook};
            let mut b = Workbook::new();
            let (bold, cash, both) = (Format::new().set_bold(), Format::new().set_num_format("#,##0.00"), Format::new().set_bold().set_num_format("#,##0.00"));
            let x = |e: rust_xlsxwriter::XlsxError| Error::Internal(e.into());
            let sh = b.add_worksheet();
            sh.write_with_format(0, 0, org["name"].as_str().unwrap_or_default(), &bold).map_err(x)?;
            sh.write_with_format(1, 0, &r.title, &bold).map_err(x)?;
            sh.write(2, 0, &r.subtitle).map_err(x)?;
            for (i, c) in r.columns.iter().enumerate() { sh.write_with_format(4, i as u16, &c.label, &bold).map_err(x)?; sh.set_column_width(i as u16, if numeric(c.kind) { 16 } else { 24 }).map_err(x)?; }
            sh.set_freeze_panes(5, 0).map_err(x)?;
            for (j, v) in r.rows.iter().enumerate() {
                let strong = v["_bold"] == json!(true);
                for (i, c) in r.columns.iter().enumerate() {
                    let (y, z, cell) = (j as u32 + 5, i as u16, &v[&c.key]);
                    if cell.is_null() { continue; }
                    let n = numeric(c.kind).then(|| cell.as_i64().map(Decimal::from).or_else(|| cell.as_str().and_then(|t| t.parse().ok())).and_then(|d: Decimal| d.to_f64())).flatten();
                    match n { Some(n) if c.kind == "money" => { sh.write_with_format(y, z, n, if strong { &both } else { &cash }).map_err(x)?; } Some(n) => { sh.write(y, z, n).map_err(x)?; } None => { let t = words(cell, c.kind, cal); if strong { sh.write_string_with_format(y, z, t, &bold).map_err(x)?; } else { sh.write_string(y, z, t).map_err(x)?; } } }
                }
            }
            b.save_to_buffer().map_err(x)
        }
        _ => {
            if r.rows.len() > 5000 { return bad("This report is too long for PDF. Choose Excel or CSV, or a shorter period"); }
            let rows: Vec<Value> = r.rows.iter().map(|x| json!({"bold": x["_bold"] == json!(true), "cells": r.columns.iter().map(|c| words(&x[&c.key], c.kind, cal)).collect::<Vec<_>>()})).collect();
            let sub = match r.subtitle.split_once(" – ") { Some((a, b)) if a.len() == 10 => format!("{} – {}", day(a, cal), day(b, cal)), _ => r.subtitle.clone() };
            Ok(pdf::render("report", json!({"org": org, "title": r.title, "subtitle": sub, "columns": r.columns.iter().map(|c| json!({"label": c.label, "numeric": numeric(c.kind)})).collect::<Vec<_>>(), "rows": rows, "footer": format!("{} · {user}", Utc::now().with_timezone(&chrono_tz::Asia::Kathmandu).format("%Y-%m-%d %H:%M"))}), vec![]).await?)
        }
    }
}

// ---- dashboard ----
async fn dashboard(State(app): State<App>, a: Auth, Query(p): Query<Params>) -> Result<Json<Value>> {
    a.require("dashboard.view")?;
    let mut tx = app.tx(a.org).await?;
    let (mut tiles, mut charts, b) = (Vec::new(), Map::new(), p.branch_id);
    let mut tile = |key: &str, label: &str, v: &Value, link: &str, tone: &str| tiles.push(json!({"key": key, "label": label, "value": v, "link": link, "tone": tone}));
    let sc = |p: &str, t: &str| format!("{} and ($1::uuid is null or {t}.branch_id = $1)", a.scope_sql(p, t));
    if a.can("application.view") {
        let w = sc("application.view", "t");
        let r = row!(&mut tx, format!("select count(*) filter (where stage_kind in ('start','normal','selected')) as active, count(*) filter (where stage_kind in ('start','normal','selected') and stage_due_at < now()) as overdue from applications t where {w}"), b)?;
        tile("applications", "Active applications", &r["active"], "/app/pipeline", "info"); tile("overdue", "Applications past their deadline", &r["overdue"], "/app/pipeline?overdue=1", "warn");
        charts.insert("stages".into(), rows!(&mut tx, format!("select coalesce((select s->>'name' from jsonb_array_elements(w.graph->'stages') s where s->>'key' = t.stage), t.stage) as label, count(*) as value from applications t join workflow_versions w on w.id = t.workflow_version_id where {w} and t.stage_kind not in ('rejected','withdrawn') group by 1 order by 2 desc limit 12"), b)?.into());
    }
    if a.can("candidate.view") {
        let r = row!(&mut tx, format!("select count(*) as n, count(*) filter (where created_at > now() - interval '30 days') as fresh from candidates t where {} and archived_at is null", sc("candidate.view", "t")), b)?;
        tile("candidates", "Candidates", &r["n"], "/app/r/candidates", "info"); tile("new_candidates", "New in 30 days", &r["fresh"], "/app/r/candidates", "info");
    }
    if a.can("demand.view") {
        let w = sc("demand.view", "t");
        let r = row!(&mut tx, format!("select count(*) filter (where t.status in ('approved','published','recruiting')) as open, (select count(*) from demand_approvals g join demands t on t.id = g.demand_id where {w} and g.status = 'approved' and g.valid_until between current_date and current_date + 30) as expiring from demands t where {w} and t.archived_at is null"), b)?;
        tile("demands", "Open demands", &r["open"], "/app/r/demands", "info"); tile("lt_expiring", "Approvals ending in 30 days", &r["expiring"], "/app/reports/approval-expiry", "warn");
    }
    if a.can("passport.view") {
        let w = sc("passport.view", "t");
        let r = row!(&mut tx, format!("select count(*) filter (where custody_state = 'in_office') as held, count(*) filter (where expires_on < current_date + interval '6 months') as expiring, (select count(*) from passport_dispatches d join passports t on t.id = d.passport_id where {w} and d.status = 'sent' and d.expected_return_on < current_date) as late from passports t where {w} and archived_at is null"), b)?;
        tile("passports", "Passports in the office", &r["held"], "/app/passports?state=in_office", "info"); tile("passports_late", "Passports overdue for return", &r["late"], "/app/passports/dispatches?overdue=1", "danger"); tile("passports_expiring", "Passports expiring in 6 months", &r["expiring"], "/app/passports?expiring=true", "warn");
    }
    if a.can("visa.view") { charts.insert("visas".into(), rows!(&mut tx, format!("select t.status as label, count(*) as value from visas t where {} and archived_at is null group by 1 order by 2 desc", sc("visa.view", "t")), b)?.into()); }
    if a.can("travel.view") { charts.insert("deployments".into(), rows!(&mut tx, format!("select to_char(m, 'YYYY-MM') as label, (select count(*) from travels t where {} and t.status in ('departed','arrived') and date_trunc('month', t.departs_at at time zone 'Asia/Kathmandu') = m) as value from generate_series(date_trunc('month', now() at time zone 'Asia/Kathmandu') - interval '11 months', date_trunc('month', now() at time zone 'Asia/Kathmandu'), interval '1 month') m order by m", sc("travel.view", "t")), b)?.into()); }
    if a.can("accounting.view") {
        let w = sc("accounting.view", "v");
        let r = row!(&mut tx, format!("select trim_scale(coalesce(sum(l.debit - l.credit) filter (where c.role in ('cash','bank')), 0))::text as cash, trim_scale(coalesce(sum(l.debit - l.credit) filter (where c.role = 'receivable'), 0))::text as receivable, trim_scale(coalesce(sum(l.credit - l.debit) filter (where c.role = 'payable'), 0))::text as payable from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where v.status = 'posted' and {w}"), b)?;
        tile("cash", "Cash and bank", &json!({"money": r["cash"]}), "/app/reports/receipts-payments", "info"); tile("receivable", "Receivable", &json!({"money": r["receivable"]}), "/app/reports/receivables-ageing", "info"); tile("payable", "Payable", &json!({"money": r["payable"]}), "/app/reports/payables-ageing", "info");
        let n = row!(&mut tx, format!("select count(*) as n from vouchers v where v.status = 'submitted' and {w}"), b)?;
        tile("vouchers", "Vouchers waiting for approval", &n["n"], "/app/accounting/vouchers?status=submitted", "warn");
        charts.insert("result".into(), rows!(&mut tx, format!("select to_char(m, 'YYYY-MM') as label, trim_scale(coalesce(x.income, 0))::text as income, trim_scale(coalesce(x.expense, 0))::text as expense from generate_series(date_trunc('month', now() at time zone 'Asia/Kathmandu') - interval '11 months', date_trunc('month', now() at time zone 'Asia/Kathmandu'), interval '1 month') m left join (select date_trunc('month', v.date::timestamp) as month, sum(l.credit - l.debit) filter (where c.class = 'income') as income, sum(l.debit - l.credit) filter (where c.class = 'expense') as expense from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where v.status = 'posted' and v.type <> 'closing' and {w} group by 1) x on x.month = m order by m"), b)?.into());
    }
    let tasks = if a.can("task.view") { rows!(&mut tx, "select id, title, due_on, priority, due_on < current_date as overdue from tasks where assigned_to = $1 and status in ('open','in_progress') and archived_at is null order by due_on nulls last limit 8", a.user)? } else { vec![] };
    Ok(Json(json!({"tiles": tiles, "charts": charts, "tasks": tasks})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formulas_are_neutralised_and_numbers_kept() {
        assert_eq!(safe_cell("=HYPERLINK(\"x\")"), "'=HYPERLINK(\"x\")");
        assert_eq!(safe_cell("@cmd"), "'@cmd"); assert_eq!(safe_cell("-12.50"), "-12.50"); assert_eq!(safe_cell("Sita"), "Sita");
    }
    fn sample() -> Report { Report { title: "परीक्षण".into(), subtitle: "2024-07-16 – 2025-07-16".into(), columns: vec![c("d", "Date", "date"), c("t", "Account", "text"), c("m", "Debit", "money")], rows: vec![json!({"d": "2024-07-16", "t": "नगद #[x] $", "m": "1234567.5"}), json!({"t": "Total", "m": "1", "_bold": true})], ..Report::default() } }
    #[tokio::test]
    async fn all_formats_are_written() {
        let org = json!({"name": "Example & Co", "name_ne": "उदाहरण"});
        let csv = String::from_utf8(write(&sample(), &org, "csv", "both", "u").await.unwrap()).unwrap();
        assert!(csv.contains("2024-07-16 (2081-04-01)") && csv.contains("1234567.5"));
        assert!(write(&sample(), &org, "xlsx", "bs", "u").await.unwrap().starts_with(b"PK"));
        let pdf = write(&sample(), &org, "pdf", "ad", "u").await.unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        assert_eq!(lopdf::Document::load_mem(&pdf).unwrap().get_pages().len(), 1);
    }
}
