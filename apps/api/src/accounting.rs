//! Double-entry accounting. Every amount that reaches the ledger goes through `new_voucher` and `post`;
//! the database refuses unbalanced vouchers, closed periods and changes to posted entries.
use crate::{ctx::*, documents, error::{Error, Result, bad, conflict, field}, pdf, row, rows};
use axum::{Json, Router, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}, response::Response, routing::{get, patch, post}};
use chrono::{Datelike, Months, NaiveDate, Utc};
use erp_domain::{calendar, money};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/accounting/accounts", get(accounts).post(create_account)).route("/accounting/accounts/{id}", patch(update_account))
        .route("/accounting/fiscal-years", get(years).post(create_year)).route("/accounting/fiscal-years/{id}/close", post(close_year)).route("/accounting/fiscal-years/{id}/reopen", post(reopen_year)).route("/accounting/periods/{id}/lock", post(lock_period))
        .route("/accounting/vouchers", get(list).post(create)).route("/accounting/vouchers/{id}", get(one).put(edit)).route("/accounting/vouchers/{id}/submit", post(submit)).route("/accounting/vouchers/{id}/decision", post(decide)).route("/accounting/vouchers/{id}/post", post(post_one)).route("/accounting/vouchers/{id}/cancel", post(cancel)).route("/accounting/vouchers/{id}/reverse", post(reverse)).route("/accounting/vouchers/{id}/pdf", get(voucher_pdf))
        .route("/accounting/posting-rules", get(rules).post(save_rule))
        .route("/accounting/invoices", get(invoices).post(create_invoice)).route("/accounting/invoices/{id}", get(invoice)).route("/accounting/invoices/{id}/post", post(post_invoice)).route("/accounting/invoices/{id}/cancel", post(cancel_invoice)).route("/accounting/invoices/{id}/pdf", get(invoice_pdf))
        .route("/accounting/settlements", get(settlements).post(create_settlement)).route("/accounting/settlements/{id}", get(settlement)).route("/accounting/settlements/{id}/refund", post(refund)).route("/accounting/settlements/{id}/allocate", post(allocate)).route("/accounting/settlements/{id}/pdf", get(settlement_pdf))
        .route("/accounting/parties/{kind}", get(parties))
        .route("/accounting/bank/statements", get(statements).post(import_statement)).route("/accounting/bank/statements/{id}", get(statement)).route("/accounting/bank/statements/{id}/auto-match", post(auto_match)).route("/accounting/bank/lines/{id}/match", post(match_line).delete(unmatch_line))
}

// ---- ledger core ----
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Line {
    pub account_id: Uuid, #[serde(default)] pub debit: Decimal, #[serde(default)] pub credit: Decimal,
    #[serde(default)] pub party_type: Option<String>, #[serde(default)] pub party_id: Option<Uuid>, #[serde(default)] pub cost_centre_id: Option<Uuid>, #[serde(default)] pub description: Option<String>,
    #[serde(default)] pub currency: Option<String>, #[serde(default)] pub fx_rate: Option<Decimal>, #[serde(default)] pub fx_amount: Option<Decimal>,
}
pub struct Draft<'a> { pub kind: &'a str, pub date: NaiveDate, pub narration: String, pub reference: Option<String>, pub branch: Option<Uuid>, pub source: Option<(&'a str, Uuid)>, pub rule: Option<Uuid>, pub reverses: Option<Uuid> }

pub async fn base_currency(tx: &mut Tx, org: Uuid) -> Result<String> { Ok(sqlx::query_scalar("select currency from organizations where id = $1").bind(org).fetch_one(&mut **tx).await?) }
fn line_error<T>(i: usize, m: impl std::fmt::Display) -> Result<T> { field("lines", format!("Line {}: {m}", i + 1)) }

async fn check_lines(tx: &mut Tx, org: Uuid, kind: &str, lines: &[Line]) -> Result<Decimal> {
    if !(2..=500).contains(&lines.len()) { return field("lines", "A voucher needs at least two lines"); }
    let base = base_currency(tx, org).await?;
    let (mut d, mut c, mut cash_in, mut cash_out, mut other) = (Decimal::ZERO, Decimal::ZERO, false, false, false);
    for (i, l) in lines.iter().enumerate() {
        if l.debit.is_sign_negative() && !l.debit.is_zero() || l.credit.is_sign_negative() && !l.credit.is_zero() { return line_error(i, "amounts cannot be negative"); }
        if l.debit.is_zero() == l.credit.is_zero() { return line_error(i, "enter either a debit or a credit"); }
        if !money::fits(l.debit, &base) || !money::fits(l.credit, &base) { return line_error(i, format!("{base} amounts have at most {} decimals", money::precision(&base))); }
        let acc: Option<(String, bool, bool, Option<String>)> = sqlx::query_as("select name, is_group, is_active, role from accounts where id = $1").bind(l.account_id).fetch_optional(&mut **tx).await?;
        let Some((name, group, active, role)) = acc else { return line_error(i, "choose an account") };
        if group || !active { return line_error(i, format!("{name} does not accept entries")); }
        // Control accounts must say whose balance they change, or the party ledgers would not add up.
        if matches!(role.as_deref(), Some("receivable" | "payable")) && l.party_id.is_none() { return line_error(i, format!("{name} needs a party")); }
        match (l.party_type.as_deref(), l.party_id) {
            (None, None) => {}
            (Some(t), Some(id)) => { party_name(tx, t, id).await.or_else(|_| line_error(i, "the party does not exist"))?; }
            _ => return line_error(i, "choose both the party type and the party"),
        }
        if let Some(cur) = l.currency.as_deref().filter(|c| *c != base) {
            let (Some(rate), Some(fx)) = (l.fx_rate, l.fx_amount) else { return line_error(i, format!("enter the {cur} amount and the rate")) };
            if rate <= Decimal::ZERO || money::round(fx * rate, &base) != l.debit + l.credit { return line_error(i, format!("{cur} {fx} at {rate} is not {} {base}", l.debit + l.credit)); }
        }
        if matches!(role.as_deref(), Some("cash" | "bank")) { if l.debit.is_zero() { cash_out = true } else { cash_in = true } } else { other = true; }
        d += l.debit; c += l.credit;
    }
    if d != c { return field("lines", format!("Debit {d} and credit {c} must be equal")); }
    match kind {
        "contra" if other || !cash_in || !cash_out => field("lines", "A contra voucher only moves money between cash and bank accounts"),
        "payment" if !cash_out => field("lines", "A payment voucher credits a cash or bank account"),
        "receipt" if !cash_in => field("lines", "A receipt voucher debits a cash or bank account"),
        _ => Ok(d),
    }
}
async fn write_lines(tx: &mut Tx, org: Uuid, voucher: Uuid, lines: &[Line]) -> Result<()> {
    for (i, l) in lines.iter().enumerate() {
        sqlx::query("insert into voucher_lines (org_id, voucher_id, line_no, account_id, debit, credit, currency, fx_rate, fx_amount, party_type, party_id, cost_centre_id, description) values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)")
            .bind(org).bind(voucher).bind(i as i32 + 1).bind(l.account_id).bind(l.debit).bind(l.credit).bind(&l.currency).bind(l.fx_rate).bind(l.fx_amount).bind(&l.party_type).bind(l.party_id).bind(l.cost_centre_id).bind(&l.description).execute(&mut **tx).await?;
    }
    Ok(())
}
pub async fn new_voucher(tx: &mut Tx, a: &Auth, v: Draft<'_>, lines: &[Line]) -> Result<Uuid> {
    let total = check_lines(tx, a.org, v.kind, lines).await?;
    if v.narration.trim().is_empty() || v.narration.chars().count() > 1000 { return field("narration", "Enter a narration of at most 1000 characters"); }
    let id: Uuid = sqlx::query_scalar("insert into vouchers (org_id, branch_id, type, date, narration, reference, total, source_type, source_id, posting_rule_id, reverses_id, created_by) values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) returning id")
        .bind(a.org).bind(v.branch).bind(v.kind).bind(v.date).bind(v.narration.trim()).bind(&v.reference).bind(total).bind(v.source.map(|s| s.0)).bind(v.source.map(|s| s.1)).bind(v.rule).bind(v.reverses).bind(a.user).fetch_one(&mut **tx).await?;
    write_lines(tx, a.org, id, lines).await?;
    Ok(id)
}
fn prefix(kind: &str) -> &'static str { match kind { "payment" => "PV", "receipt" => "RV", "contra" => "CV", "sales" => "SV", "purchase" => "PUR", "credit_note" => "CN", "debit_note" => "DN", "adjustment" => "AV", "opening" => "OB", "closing" => "CL", _ => "JV" } }
/// Gives the voucher its number and makes it part of the ledger.
pub async fn ledger_post(tx: &mut Tx, a: &Auth, id: Uuid) -> Result<String> {
    let (kind, date): (String, NaiveDate) = sqlx::query_as("select type, date from vouchers where id = $1 for update").bind(id).fetch_one(&mut **tx).await?;
    let year: Option<(Uuid, String)> = sqlx::query_as("select id, name from fiscal_years where $1 between starts_on and ends_on").bind(date).fetch_optional(&mut **tx).await?;
    let Some((year, name)) = year else { return conflict(format!("There is no fiscal year for {date}. Create it first")) };
    let p = prefix(&kind);
    let n: i64 = sqlx::query_scalar("insert into number_sequences (org_id, key, next) values ($1, $2, 2) on conflict (org_id, key) do update set next = number_sequences.next + 1 returning next - 1").bind(a.org).bind(format!("voucher:{kind}:{year}")).fetch_one(&mut **tx).await?;
    let number = format!("{p}-{}-{n:05}", name.replace([' ', '/'], "-"));
    sqlx::query("update vouchers set status = 'posted', number = $2, fiscal_year_id = $3, posted_by = $4, updated_at = now(), version = version + 1 where id = $1").bind(id).bind(&number).bind(year).bind(a.user).execute(&mut **tx).await?;
    audit(tx, a, "accounting.voucher.post", "vouchers", Some(id), json!({"number": number})).await?;
    after_post(tx, a, id).await?;
    Ok(number)
}

pub struct Event<'a> { pub name: &'a str, pub source_type: &'a str, pub source_id: Uuid, pub date: NaiveDate, pub amount: Decimal, pub branch: Option<Uuid>, pub party: Option<(&'a str, Uuid)>, pub reference: Option<String>, pub debit: Option<Uuid>, pub credit: Option<Uuid> }
pub struct Rule { pub id: Uuid, pub debit: Uuid, pub credit: Uuid, pub narration: String }
pub async fn rule(tx: &mut Tx, event: &str) -> Result<Rule> {
    let r: Option<(Uuid, Option<Uuid>, Option<Uuid>, String)> = sqlx::query_as("select r.id, d.id, c.id, r.narration from posting_rules r left join accounts d on d.org_id = r.org_id and d.code = r.debit_account and not d.is_group and d.is_active left join accounts c on c.org_id = r.org_id and c.code = r.credit_account and not c.is_group and c.is_active where r.event = $1 and r.is_current").bind(event).fetch_optional(&mut **tx).await?;
    match r { Some((id, Some(debit), Some(credit), narration)) => Ok(Rule { id, debit, credit, narration }), Some(_) => conflict(format!("The posting rule “{}” uses an account that does not exist or is inactive", event.replace('_', " "))), None => conflict(format!("There is no posting rule for “{}”", event.replace('_', " "))) }
}
/// Posts a two-line voucher for a business event, following the current version of its posting rule.
pub async fn post_event(tx: &mut Tx, a: &Auth, e: Event<'_>) -> Result<Uuid> {
    let r = rule(tx, e.name).await?;
    let party = e.party.map(|(t, i)| (t.to_string(), i));
    let side = async |tx: &mut Tx, id: Uuid| -> Result<Line> {
        let role: Option<String> = sqlx::query_scalar("select role from accounts where id = $1").bind(id).fetch_one(&mut **tx).await?;
        let p = party.clone().filter(|_| matches!(role.as_deref(), Some("receivable" | "payable")));
        Ok(Line { account_id: id, party_type: p.as_ref().map(|p| p.0.clone()), party_id: p.map(|p| p.1), ..Line::default() })
    };
    let d = Line { debit: e.amount, ..side(tx, e.debit.unwrap_or(r.debit)).await? };
    let c = Line { credit: e.amount, ..side(tx, e.credit.unwrap_or(r.credit)).await? };
    let id = new_voucher(tx, a, Draft { kind: "journal", date: e.date, narration: match &e.reference { Some(x) => format!("{} ({x})", r.narration), None => r.narration }, reference: e.reference, branch: e.branch, source: Some((e.source_type, e.source_id)), rule: Some(r.id), reverses: None }, &[d, c]).await?;
    ledger_post(tx, a, id).await?;
    Ok(id)
}

/// Brings the record behind a voucher in line once the voucher is in the ledger.
async fn after_post(tx: &mut Tx, a: &Auth, id: Uuid) -> Result<()> {
    let src: (Option<String>, Option<Uuid>, Option<Uuid>) = sqlx::query_as("select source_type, source_id, reverses_id from vouchers where id = $1").bind(id).fetch_one(&mut **tx).await?;
    match src {
        (Some(t), Some(s), None) if t == "settlements" => finish_settlement(tx, a, s, id).await,
        (Some(t), Some(s), None) if t == "invoices" => { sqlx::query("update invoices set status = 'posted', voucher_id = $2, updated_at = now() where id = $1").bind(s).bind(id).execute(&mut **tx).await?; Ok(()) }
        (Some(t), Some(s), None) if t == "expense_claims" => { sqlx::query("update expense_claims set voucher_id = $2 where id = $1").bind(s).bind(id).execute(&mut **tx).await?; Ok(()) }
        _ => Ok(()),
    }
}

// ---- accounts ----
async fn accounts(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("accounting.view")?;
    let mut tx = app.tx(a.org).await?;
    let scope = a.scope_sql("accounting.view", "v");
    Ok(Json(json!({"items": rows!(&mut tx, format!("select c.id, c.code, c.name, c.name_ne, c.class, c.parent_id, c.is_group, c.role, c.currency, c.cash_flow, c.is_active, (select trim_scale(coalesce(sum(l.debit - l.credit), 0))::text from voucher_lines l join vouchers v on v.id = l.voucher_id where l.account_id = c.id and v.status = 'posted' and {scope}) as balance from accounts c order by c.code"))?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct AccountBody { #[serde(default)] code: String, name: String, #[serde(default)] name_ne: Option<String>, #[serde(default)] class: String, #[serde(default)] parent_id: Option<Uuid>, #[serde(default)] is_group: bool, #[serde(default)] role: Option<String>, #[serde(default)] currency: Option<String>, #[serde(default)] cash_flow: Option<String>, #[serde(default = "yes")] is_active: bool }
fn yes() -> bool { true }
async fn create_account(State(app): State<App>, a: Auth, Json(b): Json<AccountBody>) -> Result<(StatusCode, Json<Value>)> {
    a.require("accounting.account.manage")?;
    if b.code.is_empty() || b.code.len() > 20 || !b.code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { return field("code", "Use letters, digits and hyphens"); }
    if b.name.trim().is_empty() { return field("name", "Enter a name"); }
    if !["asset", "liability", "equity", "income", "expense"].contains(&b.class.as_str()) { return field("class", "Choose a type"); }
    let role = b.role.filter(|r| !r.is_empty());
    let fits = match role.as_deref() { Some("cash" | "bank" | "receivable") => b.class == "asset", Some("payable") => b.class == "liability", Some("retained_earnings") => b.class == "equity", Some(_) => false, None => true };
    if !fits || (role.is_some() && b.is_group) { return field("role", "This special use does not fit the account type"); }
    let mut tx = app.tx(a.org).await?;
    if let Some(p) = b.parent_id {
        let (group, class): (bool, String) = sqlx::query_as("select is_group, class from accounts where id = $1").bind(p).fetch_one(&mut *tx).await?;
        if !group || class != b.class { return field("parentId", "Choose a group of the same type"); }
    }
    let id: Uuid = sqlx::query_scalar("insert into accounts (org_id, code, name, name_ne, class, parent_id, is_group, role, currency, cash_flow, created_by) values ($1,$2,$3,$4,$5,$6,$7,$8,$9,coalesce($10,'operating'),$11) returning id").bind(a.org).bind(&b.code).bind(b.name.trim()).bind(&b.name_ne).bind(&b.class).bind(b.parent_id).bind(b.is_group).bind(role).bind(b.currency.filter(|c| !c.is_empty())).bind(b.cash_flow).bind(a.user).fetch_one(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.account.create", "accounts", Some(id), json!({"code": b.code})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
/// Type, code and special use are fixed: changing them would rewrite past statements.
async fn update_account(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<AccountBody>) -> Result<StatusCode> {
    a.require("accounting.account.manage")?;
    if b.name.trim().is_empty() { return field("name", "Enter a name"); }
    let mut tx = app.tx(a.org).await?;
    let (balance, role, was): (Decimal, Option<String>, bool) = sqlx::query_as("select (select coalesce(sum(l.debit - l.credit), 0) from voucher_lines l join vouchers v on v.id = l.voucher_id where l.account_id = c.id and v.status = 'posted'), role, is_active from accounts c where id = $1").bind(id).fetch_one(&mut *tx).await?;
    if was && !b.is_active && (!balance.is_zero() || role.as_deref() == Some("retained_earnings")) { return conflict("An account that still has a balance cannot be deactivated"); }
    sqlx::query("update accounts set name = $2, name_ne = $3, is_active = $4, cash_flow = coalesce($5, cash_flow), updated_at = now() where id = $1").bind(id).bind(b.name.trim()).bind(&b.name_ne).bind(b.is_active).bind(b.cash_flow).execute(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.account.update", "accounts", Some(id), json!({"name": b.name, "active": b.is_active})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- fiscal years ----
async fn years(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("accounting.view")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select y.*, (select number from vouchers where id = y.closing_voucher_id) as closing_number, (select jsonb_agg(to_jsonb(p) order by p.starts_on) from (select id, name, starts_on, ends_on, locked_at from periods where fiscal_year_id = y.id) p) as periods, (select count(*) from vouchers v where v.date between y.starts_on and y.ends_on and v.status in ('draft','submitted','approved')) as open_vouchers from fiscal_years y order by y.starts_on desc")?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NewYear { starts_on: NaiveDate, calendar: String, #[serde(default)] name: String }
/// Twelve months of the chosen calendar, starting on the first day of a month.
pub fn year_span(start: NaiveDate, bs: bool) -> Option<(NaiveDate, String)> {
    if bs {
        let b = calendar::to_bs(start).filter(|b| b.day == 1)?;
        let end = calendar::to_ad(calendar::BsDate { year: b.year + 1, month: b.month, day: 1 })?.pred_opt()?;
        Some((end, if b.month == 1 { b.year.to_string() } else { format!("{}-{:02}", b.year, (b.year + 1) % 100) }))
    } else {
        if start.day() != 1 { return None; }
        let end = start.checked_add_months(Months::new(12))?.pred_opt()?;
        Some((end, if start.month() == 1 { start.year().to_string() } else { format!("{}-{:02}", start.year(), (start.year() + 1) % 100) }))
    }
}
pub async fn insert_year(tx: &mut Tx, org: Uuid, user: Option<Uuid>, start: NaiveDate, bs: bool, name: &str) -> Result<Uuid> {
    let Some((end, auto)) = year_span(start, bs) else { return field("startsOn", if bs { "Start on the first day of a Bikram Sambat month" } else { "Start on the first day of a month" }) };
    let list = calendar::periods(start, end, bs).ok_or_else(|| Error::Bad("The calendar does not cover this year".into()))?;
    let id: Uuid = sqlx::query_scalar("insert into fiscal_years (org_id, name, starts_on, ends_on, calendar, created_by) values ($1,$2,$3,$4,$5,$6) returning id").bind(org).bind(if name.trim().is_empty() { &auto } else { name.trim() }).bind(start).bind(end).bind(if bs { "bs" } else { "ad" }).bind(user).fetch_one(&mut **tx).await?;
    for p in list { sqlx::query("insert into periods (org_id, fiscal_year_id, name, starts_on, ends_on) values ($1,$2,$3,$4,$5)").bind(org).bind(id).bind(p.name).bind(p.starts_on).bind(p.ends_on).execute(&mut **tx).await?; }
    Ok(id)
}
async fn create_year(State(app): State<App>, a: Auth, Json(b): Json<NewYear>) -> Result<(StatusCode, Json<Value>)> {
    a.require("accounting.period.close")?;
    if !["bs", "ad"].contains(&b.calendar.as_str()) { return field("calendar", "Choose a calendar"); }
    let mut tx = app.tx(a.org).await?;
    let id = insert_year(&mut tx, a.org, Some(a.user), b.starts_on, b.calendar == "bs", &b.name).await?;
    audit(&mut tx, &a, "accounting.year.create", "fiscal_years", Some(id), json!({"startsOn": b.starts_on, "calendar": b.calendar})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lock { locked: bool, #[serde(default)] reason: Option<String> }
fn given(r: &Option<String>) -> Result<String> { match r.as_deref().map(str::trim).filter(|r| !r.is_empty()) { Some(r) => Ok(r.chars().take(500).collect()), None => field("reason", "Give a reason") } }
async fn lock_period(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Lock>) -> Result<StatusCode> {
    a.require("accounting.period.close")?;
    if !b.locked { a.require_step_up()?; given(&b.reason)?; }
    let mut tx = app.tx(a.org).await?;
    let (from, to, status): (NaiveDate, NaiveDate, String) = sqlx::query_as("select p.starts_on, p.ends_on, y.status from periods p join fiscal_years y on y.id = p.fiscal_year_id where p.id = $1 for update of p").bind(id).fetch_one(&mut *tx).await?;
    if status == "closed" { return conflict("The fiscal year is closed"); }
    if b.locked {
        let n: i64 = sqlx::query_scalar("select count(*) from vouchers where date between $1 and $2 and status in ('draft','submitted','approved')").bind(from).bind(to).fetch_one(&mut *tx).await?;
        if n > 0 { return conflict(format!("{n} vouchers in this period are not posted yet")); }
    }
    sqlx::query("update periods set locked_at = case when $2 then now() end, locked_by = case when $2 then $3::uuid end where id = $1").bind(id).bind(b.locked).bind(a.user).execute(&mut *tx).await?;
    audit(&mut tx, &a, if b.locked { "accounting.period.lock" } else { "accounting.period.unlock" }, "periods", Some(id), json!({"reason": b.reason})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Moves the result of the year into retained earnings and closes every period.
async fn close_year(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("accounting.period.close")?; a.require_step_up()?;
    let mut tx = app.tx(a.org).await?;
    let (name, from, to, status): (String, NaiveDate, NaiveDate, String) = sqlx::query_as("select name, starts_on, ends_on, status from fiscal_years where id = $1 for update").bind(id).fetch_one(&mut *tx).await?;
    if status == "closed" { return conflict("This fiscal year is already closed"); }
    if to >= Utc::now().date_naive() { return conflict("This fiscal year has not ended yet"); }
    let n: i64 = sqlx::query_scalar("select count(*) from vouchers where date between $1 and $2 and status in ('draft','submitted','approved')").bind(from).bind(to).fetch_one(&mut *tx).await?;
    if n > 0 { return conflict(format!("{n} vouchers of this year are not posted yet")); }
    let earlier: bool = sqlx::query_scalar("select exists(select 1 from fiscal_years where ends_on < $1 and status = 'open')").bind(from).fetch_one(&mut *tx).await?;
    if earlier { return conflict("Close the earlier fiscal year first"); }
    let balances: Vec<(Uuid, Decimal)> = sqlx::query_as("select l.account_id, sum(l.debit - l.credit) from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where v.status = 'posted' and v.date between $1 and $2 and c.class in ('income','expense') group by 1 having sum(l.debit - l.credit) <> 0").bind(from).bind(to).fetch_all(&mut *tx).await?;
    let mut voucher = None;
    if !balances.is_empty() {
        let keep: Uuid = sqlx::query_scalar("select id from accounts where role = 'retained_earnings' and is_active order by code limit 1").fetch_optional(&mut *tx).await?.ok_or_else(|| Error::Conflict("There is no account for retained earnings".into()))?;
        let side = |acc: Uuid, n: Decimal| Line { account_id: acc, debit: n.max(Decimal::ZERO), credit: (-n).max(Decimal::ZERO), ..Line::default() };
        let net: Decimal = balances.iter().map(|b| b.1).sum();
        let mut lines: Vec<Line> = balances.iter().map(|(acc, n)| side(*acc, -*n)).collect();
        if !net.is_zero() { lines.push(side(keep, net)); }
        let v = new_voucher(&mut tx, &a, Draft { kind: "closing", date: to, narration: format!("Closing of fiscal year {name}"), reference: None, branch: None, source: None, rule: None, reverses: None }, &lines).await?;
        ledger_post(&mut tx, &a, v).await?;
        voucher = Some(v);
    }
    sqlx::query("update periods set locked_at = coalesce(locked_at, now()), locked_by = coalesce(locked_by, $2) where fiscal_year_id = $1").bind(id).bind(a.user).execute(&mut *tx).await?;
    sqlx::query("update fiscal_years set status = 'closed', closed_at = now(), closing_voucher_id = $2 where id = $1").bind(id).bind(voucher).execute(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.year.close", "fiscal_years", Some(id), json!({"voucher": voucher})).await?;
    tx.commit().await?;
    Ok(Json(json!({"closingVoucherId": voucher})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Why { #[serde(default)] reason: Option<String>, #[serde(default)] date: Option<NaiveDate> }
async fn reopen_year(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Why>) -> Result<StatusCode> {
    a.require("accounting.period.close")?; a.require_step_up()?;
    let reason = given(&b.reason)?;
    let mut tx = app.tx(a.org).await?;
    let (to, voucher): (NaiveDate, Option<Uuid>) = sqlx::query_as("select ends_on, closing_voucher_id from fiscal_years where id = $1 and status = 'closed' for update").bind(id).fetch_one(&mut *tx).await?;
    let later: bool = sqlx::query_scalar("select exists(select 1 from fiscal_years where starts_on > $1 and status = 'closed')").bind(to).fetch_one(&mut *tx).await?;
    if later { return conflict("A later fiscal year is closed. Reopen that one first"); }
    sqlx::query("update fiscal_years set status = 'open', closed_at = null, closing_voucher_id = null where id = $1").bind(id).execute(&mut *tx).await?;
    if let Some(v) = voucher { reverse_voucher(&mut tx, &a, v, to, &reason).await?; }
    audit(&mut tx, &a, "accounting.year.reopen", "fiscal_years", Some(id), json!({"reason": reason})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- vouchers ----
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQ { #[serde(default)] q: String, #[serde(default)] page: i64, status: Option<String>, #[serde(rename = "type")] kind: Option<String>, from: Option<NaiveDate>, to: Option<NaiveDate>, branch_id: Option<Uuid> }
async fn list(State(app): State<App>, a: Auth, Query(q): Query<ListQ>) -> Result<Json<Value>> {
    a.require("accounting.view")?;
    let mut tx = app.tx(a.org).await?;
    let page = q.page.clamp(1, 100_000);
    let wh = format!("where {} and ($1 = '' or t.number ilike '%' || $1 || '%' or t.narration ilike '%' || $1 || '%' or t.reference ilike '%' || $1 || '%') and ($2::text is null or t.status = $2) and ($3::text is null or t.type = $3) and ($4::date is null or t.date >= $4) and ($5::date is null or t.date <= $5) and ($6::uuid is null or t.branch_id = $6)", a.scope_sql("accounting.view", "t"));
    let items = rows!(&mut tx, format!("select t.id, t.number, t.type, t.date, t.narration, t.reference, t.status, trim_scale(t.total)::text as total, t.source_type, t.reversed_by_id, t.reverses_id, t.created_by, u.name as created_by_name, b.name as branch_name from vouchers t left join users u on u.id = t.created_by left join branches b on b.id = t.branch_id {wh} order by t.date desc, t.created_at desc limit 50 offset {}", (page - 1) * 50), q.q.trim(), &q.status, &q.kind, q.from, q.to, q.branch_id)?;
    let total = row!(&mut tx, format!("select count(*) as n from vouchers t {wh}"), q.q.trim(), &q.status, &q.kind, q.from, q.to, q.branch_id)?;
    Ok(Json(json!({"items": items, "total": total["n"], "page": page, "pageSize": 50})))
}
const LINES: &str = "select l.line_no, l.account_id, c.code, c.name as account, trim_scale(l.debit)::text as debit, trim_scale(l.credit)::text as credit, l.currency, trim_scale(l.fx_rate)::text as fx_rate, trim_scale(l.fx_amount)::text as fx_amount, l.party_type, l.party_id, case l.party_type when 'candidates' then (select full_name from candidates where id = l.party_id) when 'employers' then (select name from employers where id = l.party_id) when 'vendors' then (select name from vendors where id = l.party_id) when 'staff' then (select full_name from staff where id = l.party_id) end as party, l.cost_centre_id, l.description from voucher_lines l join accounts c on c.id = l.account_id where l.voucher_id = $1 order by l.line_no";
async fn one(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "accounting.view", "vouchers", id).await?;
    let mut v = row!(&mut tx, "select v.id, v.number, v.type, v.date, v.narration, v.reference, v.status, trim_scale(v.total)::text as total, v.branch_id, b.name as branch_name, v.source_type, v.source_id, v.reverses_id, (select number from vouchers where id = v.reverses_id) as reverses_number, v.reversed_by_id, (select number from vouchers where id = v.reversed_by_id) as reversed_by_number, v.reverse_reason, v.created_by, u.name as created_by_name, v.created_at, v.posted_at, p.name as posted_by_name, v.version, r.event as rule, r.version as rule_version from vouchers v left join branches b on b.id = v.branch_id left join users u on u.id = v.created_by left join users p on p.id = v.posted_by left join posting_rules r on r.id = v.posting_rule_id where v.id = $1", id)?;
    v["lines"] = rows!(&mut tx, LINES, id)?.into();
    v["approvals"] = rows!(&mut tx, "select p.decision, p.reason, p.at, u.name from approvals p join users u on u.id = p.user_id where p.subject_type = 'vouchers' and p.subject_id = $1 order by p.at", id)?.into();
    let st = v["status"].as_str().unwrap_or_default().to_string();
    let mine = v["created_by"].as_str() == Some(&a.user.to_string());
    let manual = v["source_type"].is_null() && v["type"] != "closing";
    v["_actions"] = json!({"edit": st == "draft" && manual && a.can("accounting.voucher.create"), "submit": st == "draft" && manual && a.can("accounting.voucher.create"), "decide": st == "submitted" && !mine && a.can("accounting.voucher.approve"), "post": st == "approved" && a.can("accounting.voucher.post"), "cancel": (["draft", "submitted", "approved"].contains(&st.as_str()) && a.can("accounting.voucher.create")), "reverse": st == "posted" && v["reversed_by_id"].is_null() && v["reverses_id"].is_null() && v["type"] != "closing" && a.can("accounting.voucher.reverse")});
    Ok(Json(v))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Body { #[serde(rename = "type")] kind: String, date: NaiveDate, narration: String, #[serde(default)] reference: Option<String>, #[serde(default)] branch_id: Option<Uuid>, lines: Vec<Line>, #[serde(default)] version: Option<i32> }
fn parse<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T> { serde_json::from_value(v.clone()).map_err(|e| Error::Bad(format!("The form is not complete: {e}"))) }
const MANUAL: &[&str] = &["journal", "payment", "receipt", "contra", "sales", "purchase", "credit_note", "debit_note", "adjustment", "opening"];
async fn create(State(app): State<App>, a: Auth, headers: HeaderMap, Json(raw): Json<Value>) -> Result<(StatusCode, Json<Value>)> {
    let b: Body = parse(&raw)?;
    let branch = b.branch_id.or(a.branch);
    a.require_in("accounting.voucher.create", branch)?;
    if !MANUAL.contains(&b.kind.as_str()) { return field("type", "Choose a voucher type"); }
    if b.kind == "opening" { a.require("accounting.period.close")?; }
    let mut tx = app.tx(a.org).await?;
    if let Some(r) = replay(&mut tx, &a, &headers, &raw).await? { return Ok((StatusCode::OK, Json(r))); }
    let id = new_voucher(&mut tx, &a, Draft { kind: &b.kind, date: b.date, narration: b.narration, reference: b.reference, branch, source: None, rule: None, reverses: None }, &b.lines).await?;
    audit(&mut tx, &a, "accounting.voucher.create", "vouchers", Some(id), json!({"type": b.kind})).await?;
    let out = json!({"id": id});
    remember(&mut tx, &a, &headers, &raw, &out).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}
#[derive(sqlx::FromRow)]
struct Head { status: String, created_by: Uuid, source_type: Option<String>, source_id: Option<Uuid>, total: Decimal, version: i32, r#type: String, branch_id: Option<Uuid>, reversed_by_id: Option<Uuid>, reverses_id: Option<Uuid>, number: Option<String>, date: NaiveDate }
async fn head(tx: &mut Tx, a: &Auth, p: &str, id: Uuid) -> Result<Head> {
    visible(tx, a, p, "vouchers", id).await?;
    Ok(sqlx::query_as("select status, created_by, source_type, source_id, total, version, type, branch_id, reversed_by_id, reverses_id, number, date from vouchers where id = $1 for update").bind(id).fetch_one(&mut **tx).await?)
}
async fn edit(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(raw): Json<Value>) -> Result<StatusCode> {
    let b: Body = parse(&raw)?;
    let mut tx = app.tx(a.org).await?;
    let h = head(&mut tx, &a, "accounting.voucher.create", id).await?;
    if h.status != "draft" || h.source_type.is_some() { return conflict("Only a draft that was entered by hand can be changed"); }
    if b.version != Some(h.version) { return conflict("Someone else changed this voucher while you were editing. Reload it and try again"); }
    if !MANUAL.contains(&b.kind.as_str()) || (b.kind == "opening" && !a.can("accounting.period.close")) { return field("type", "Choose a voucher type"); }
    let branch = b.branch_id.or(h.branch_id);
    a.require_in("accounting.voucher.create", branch)?;
    let total = check_lines(&mut tx, a.org, &b.kind, &b.lines).await?;
    if b.narration.trim().is_empty() { return field("narration", "Enter a narration"); }
    sqlx::query("delete from voucher_lines where voucher_id = $1").bind(id).execute(&mut *tx).await?;
    write_lines(&mut tx, a.org, id, &b.lines).await?;
    sqlx::query("update vouchers set type = $2, date = $3, narration = $4, reference = $5, branch_id = $6, total = $7, version = version + 1, updated_at = now() where id = $1").bind(id).bind(&b.kind).bind(b.date).bind(b.narration.trim()).bind(&b.reference).bind(branch).bind(total).execute(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.voucher.update", "vouchers", Some(id), json!({"total": total.to_string()})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
fn limit(s: &Option<Value>, key: &str, default: i64) -> Decimal { s.as_ref().and_then(|s| s[key].as_str().map(str::to_string).or_else(|| s[key].as_i64().map(|n| n.to_string()))).and_then(|s| s.parse().ok()).unwrap_or_else(|| default.into()) }
async fn ask_approval(tx: &mut Tx, a: &Auth, id: Uuid, total: Decimal, branch: Option<Uuid>, version: i32) -> Result<()> {
    notify(tx, a.org, Notice { event: "approval_needed", category: "finance", title: format!("A voucher of {} needs approval", money::format_npr(total)), link: format!("/app/accounting/vouchers/{id}"), permission: Some("accounting.voucher.approve"), users: vec![], branch, key: format!("voucher:{id}:{version}") }).await
}
async fn submit(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let h = head(&mut tx, &a, "accounting.voucher.create", id).await?;
    if h.status != "draft" { return conflict("This voucher is already submitted"); }
    let s = setting(&mut tx, a.org, "accounting").await?;
    // Off by default. An organization can let small vouchers through without a second person.
    let small = h.total <= limit(&s, "autoApproveUpTo", 0);
    sqlx::query("update vouchers set status = $2, submitted_at = now(), approved_at = case when $2 = 'approved' then now() end, version = version + 1, updated_at = now() where id = $1").bind(id).bind(if small { "approved" } else { "submitted" }).execute(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.voucher.submit", "vouchers", Some(id), json!({"withinLimit": small})).await?;
    if !small { ask_approval(&mut tx, &a, id, h.total, h.branch_id, h.version).await?; }
    tx.commit().await?;
    Ok(Json(json!({"status": if small { "approved" } else { "submitted" }})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decide { approve: bool, #[serde(default)] reason: Option<String> }
async fn decide(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Decide>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let h = head(&mut tx, &a, "accounting.voucher.approve", id).await?;
    if h.status != "submitted" { return conflict("This voucher is not waiting for approval"); }
    if h.created_by == a.user { return bad("You cannot approve a voucher that you created"); }
    let reason = if b.approve { b.reason.clone() } else { Some(given(&b.reason)?) };
    sqlx::query("insert into approvals (org_id, subject_type, subject_id, action, decision, reason, user_id) values ($1,'vouchers',$2,$3,$4,$5,$6)").bind(a.org).bind(id).bind(format!("approve:{}", h.version)).bind(if b.approve { "approved" } else { "rejected" }).bind(&reason).bind(a.user).execute(&mut *tx).await.map_err(|_| Error::Conflict("You have already decided about this voucher".into()))?;
    let mut status = "submitted";
    if b.approve {
        let s = setting(&mut tx, a.org, "accounting").await?;
        let needed = if h.total > limit(&s, "secondApprovalAbove", 1_000_000) { 2 } else { 1 };
        let n: i64 = sqlx::query_scalar("select count(*) from approvals where subject_type = 'vouchers' and subject_id = $1 and action = $2 and decision = 'approved'").bind(id).bind(format!("approve:{}", h.version)).fetch_one(&mut *tx).await?;
        if n >= needed { status = "approved"; sqlx::query("update vouchers set status = 'approved', approved_at = now(), updated_at = now() where id = $1").bind(id).execute(&mut *tx).await?; }
        // Payments were complete when they were entered, so the approval is the last step.
        if status == "approved" && h.source_type.as_deref() == Some("settlements") { ledger_post(&mut tx, &a, id).await?; status = "posted"; }
    } else if h.source_type.is_some() {
        status = "cancelled";
        drop_source(&mut tx, &h, id).await?;
        sqlx::query("update vouchers set status = 'cancelled', updated_at = now() where id = $1").bind(id).execute(&mut *tx).await?;
    } else {
        status = "draft";
        sqlx::query("update vouchers set status = 'draft', version = version + 1, updated_at = now() where id = $1").bind(id).execute(&mut *tx).await?;
    }
    audit(&mut tx, &a, "accounting.voucher.decide", "vouchers", Some(id), json!({"approved": b.approve, "reason": reason, "status": status})).await?;
    tx.commit().await?;
    Ok(Json(json!({"status": status})))
}
async fn drop_source(tx: &mut Tx, h: &Head, voucher: Uuid) -> Result<()> {
    if h.source_type.as_deref() == Some("settlements") {
        sqlx::query("update settlements set status = 'cancelled', updated_at = now() where id = $1").bind(h.source_id).execute(&mut **tx).await?;
        sqlx::query("delete from settlement_allocations where settlement_id = $1 and voucher_id = $2").bind(h.source_id).bind(voucher).execute(&mut **tx).await?;
    }
    Ok(())
}
async fn post_one(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let h = head(&mut tx, &a, "accounting.voucher.post", id).await?;
    if h.status == "posted" { return conflict("This voucher is already posted"); }
    if h.status != "approved" { return conflict("This voucher must be approved first"); }
    let number = ledger_post(&mut tx, &a, id).await?;
    tx.commit().await?;
    Ok(Json(json!({"number": number})))
}
async fn cancel(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Why>) -> Result<StatusCode> {
    let reason = given(&b.reason)?;
    let mut tx = app.tx(a.org).await?;
    let h = head(&mut tx, &a, "accounting.voucher.create", id).await?;
    if h.status == "posted" { return conflict("A posted voucher is reversed, not cancelled"); }
    drop_source(&mut tx, &h, id).await?;
    sqlx::query("update vouchers set status = 'cancelled', reverse_reason = $2, updated_at = now() where id = $1").bind(id).bind(&reason).execute(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.voucher.cancel", "vouchers", Some(id), json!({"reason": reason})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Posts the mirror image. The original stays as it is and points to its reversal.
async fn reverse_voucher(tx: &mut Tx, a: &Auth, id: Uuid, date: NaiveDate, reason: &str) -> Result<Uuid> {
    let h: Head = sqlx::query_as("select status, created_by, source_type, source_id, total, version, type, branch_id, reversed_by_id, reverses_id, number, date from vouchers where id = $1 for update").bind(id).fetch_one(&mut **tx).await?;
    if h.status != "posted" { return conflict("Only a posted voucher can be reversed"); }
    if h.reversed_by_id.is_some() || h.reverses_id.is_some() { return conflict("This voucher is already reversed or is itself a reversal"); }
    if date < h.date { return field("date", "A reversal cannot be dated before the voucher"); }
    let matched: bool = sqlx::query_scalar("select exists(select 1 from bank_statement_lines b join voucher_lines l on l.id = b.voucher_line_id where l.voucher_id = $1)").bind(id).fetch_one(&mut **tx).await?;
    if matched { return conflict("This voucher is matched with a bank statement. Remove the match first"); }
    let lines: Vec<(Uuid, Decimal, Decimal, Option<String>, Option<Decimal>, Option<Decimal>, Option<String>, Option<Uuid>, Option<Uuid>)> = sqlx::query_as("select account_id, debit, credit, currency, fx_rate, fx_amount, party_type, party_id, cost_centre_id from voucher_lines where voucher_id = $1 order by line_no").bind(id).fetch_all(&mut **tx).await?;
    let mirror: Vec<Line> = lines.into_iter().map(|l| Line { account_id: l.0, debit: l.2, credit: l.1, currency: l.3, fx_rate: l.4, fx_amount: l.5, party_type: l.6, party_id: l.7, cost_centre_id: l.8, description: None }).collect();
    let kind = if h.r#type == "closing" { "closing" } else { "adjustment" };
    let n = new_voucher(tx, a, Draft { kind, date, narration: format!("Reversal of {}: {reason}", h.number.clone().unwrap_or_default()), reference: h.number.clone(), branch: h.branch_id, source: None, rule: None, reverses: Some(id) }, &mirror).await?;
    ledger_post(tx, a, n).await?;
    sqlx::query("update vouchers set reversed_by_id = $2, reverse_reason = $3, updated_at = now() where id = $1").bind(id).bind(n).bind(reason).execute(&mut **tx).await?;
    undo_source(tx, &h, id).await?;
    audit(tx, a, "accounting.voucher.reverse", "vouchers", Some(id), json!({"by": n, "reason": reason})).await?;
    Ok(n)
}
async fn undo_source(tx: &mut Tx, h: &Head, voucher: Uuid) -> Result<()> {
    let Some(src) = h.source_id else { return Ok(()) };
    match h.source_type.as_deref() {
        Some("settlements") => {
            let busy: bool = sqlx::query_scalar("select exists(select 1 from settlement_allocations where settlement_id = $1 and voucher_id <> $2) or (select refunded > 0 from settlements where id = $1)").bind(src).bind(voucher).fetch_one(&mut **tx).await?;
            if busy { return conflict("This receipt was later allocated or refunded. Reverse those entries first"); }
            free_allocations(tx, voucher).await?;
            sqlx::query("update settlements o set refunded = o.refunded - s.amount from settlements s where s.id = $1 and o.id = s.refund_of_id").bind(src).execute(&mut **tx).await?;
            sqlx::query("update expense_claims c set status = 'approved' from settlements s where s.id = $1 and c.id = s.expense_claim_id and c.status = 'paid'").bind(src).execute(&mut **tx).await?;
            sqlx::query("update settlements set status = 'reversed', updated_at = now() where id = $1").bind(src).execute(&mut **tx).await?;
        }
        Some("advance_allocations") => free_allocations(tx, voucher).await?,
        Some("invoices") => {
            let (kind, settled, corrects, notes): (String, Decimal, Option<Uuid>, i64) = sqlx::query_as("select kind, settled, corrects_id, (select count(*) from invoices n where n.corrects_id = i.id and n.status = 'posted') from invoices i where id = $1 for update").bind(src).fetch_one(&mut **tx).await?;
            if notes > 0 { return conflict("A credit or debit note corrects this invoice. Reverse the note first"); }
            if let Some(c) = corrects { sqlx::query("update invoices set settled = settled - $2 where id = $1").bind(c).bind(settled).execute(&mut **tx).await?; sqlx::query("update invoices set settled = 0 where id = $1").bind(src).execute(&mut **tx).await?; }
            else if !settled.is_zero() && ["sales", "purchase"].contains(&kind.as_str()) { return conflict("This invoice has payments. Reverse them first"); }
            sqlx::query("update invoices set status = 'reversed', updated_at = now() where id = $1").bind(src).execute(&mut **tx).await?;
        }
        Some("expense_claims") => {
            let paid: bool = sqlx::query_scalar("select status = 'paid' from expense_claims where id = $1").bind(src).fetch_one(&mut **tx).await?;
            if paid { return conflict("This claim is already paid. Reverse the payment first"); }
            sqlx::query("update expense_claims set status = 'rejected', updated_at = now() where id = $1").bind(src).execute(&mut **tx).await?;
        }
        _ => {}
    }
    Ok(())
}
async fn free_allocations(tx: &mut Tx, voucher: Uuid) -> Result<()> {
    sqlx::query("update invoices i set settled = i.settled - s.amount, updated_at = now() from settlement_allocations s where s.voucher_id = $1 and i.id = s.invoice_id").bind(voucher).execute(&mut **tx).await?;
    sqlx::query("delete from settlement_allocations where voucher_id = $1").bind(voucher).execute(&mut **tx).await?;
    Ok(())
}
async fn reverse(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Why>) -> Result<Json<Value>> {
    a.require_step_up()?;
    let reason = given(&b.reason)?;
    let mut tx = app.tx(a.org).await?;
    let h = head(&mut tx, &a, "accounting.voucher.reverse", id).await?;
    if h.r#type == "closing" { return conflict("Reopen the fiscal year to undo its closing voucher"); }
    let n = reverse_voucher(&mut tx, &a, id, b.date.unwrap_or_else(|| Utc::now().date_naive()), &reason).await?;
    tx.commit().await?;
    Ok(Json(json!({"id": n})))
}

// ---- posting rules ----
async fn rules(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("accounting.view")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select r.id, r.event, r.version, r.debit_account, r.credit_account, r.narration, r.is_current, r.created_at, (select name from accounts where code = r.debit_account) as debit_name, (select name from accounts where code = r.credit_account) as credit_name from posting_rules r order by r.event, r.version desc")?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RuleBody { event: String, debit_account: String, credit_account: String, narration: String }
async fn save_rule(State(app): State<App>, a: Auth, Json(b): Json<RuleBody>) -> Result<(StatusCode, Json<Value>)> {
    a.require("accounting.rule.manage")?;
    if !crate::setup::POSTING_RULES.iter().any(|r| r.0 == b.event) { return field("event", "This event does not exist"); }
    if b.narration.trim().is_empty() { return field("narration", "Enter a narration"); }
    let mut tx = app.tx(a.org).await?;
    for (f, code) in [("debitAccount", &b.debit_account), ("creditAccount", &b.credit_account)] {
        let ok: bool = sqlx::query_scalar("select exists(select 1 from accounts where code = $1 and not is_group and is_active)").bind(code).fetch_one(&mut *tx).await?;
        if !ok { return field(f, "There is no active account with this code"); }
    }
    let v: i32 = sqlx::query_scalar("select coalesce(max(version), 0) + 1 from posting_rules where event = $1").bind(&b.event).fetch_one(&mut *tx).await?;
    sqlx::query("update posting_rules set is_current = false where event = $1 and is_current").bind(&b.event).execute(&mut *tx).await?;
    sqlx::query("insert into posting_rules (org_id, event, version, debit_account, credit_account, narration, created_by) values ($1,$2,$3,$4,$5,$6,$7)").bind(a.org).bind(&b.event).bind(v).bind(&b.debit_account).bind(&b.credit_account).bind(b.narration.trim()).bind(a.user).execute(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.rule.update", "posting_rules", None, json!({"event": b.event, "version": v, "debit": b.debit_account, "credit": b.credit_account})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"version": v}))))
}

// ---- parties and rates ----
pub async fn party_name(tx: &mut Tx, kind: &str, id: Uuid) -> Result<String> {
    let sql = match kind { "candidates" => "select full_name from candidates where id = $1", "employers" => "select name from employers where id = $1", "vendors" => "select name from vendors where id = $1", "staff" => "select full_name from staff where id = $1", _ => return field("partyType", "Choose a party type") };
    sqlx::query_scalar(sql).bind(id).fetch_optional(&mut **tx).await?.ok_or(Error::NotFound)
}
#[derive(Deserialize)]
struct PartyQ { #[serde(default)] q: String }
/// Names for the party picker. Finance staff need the name, not the record behind it.
async fn parties(State(app): State<App>, a: Auth, Path(kind): Path<String>, Query(q): Query<PartyQ>) -> Result<Json<Value>> {
    a.require("accounting.view")?;
    let (table, col) = match kind.as_str() { "candidates" => ("candidates", "full_name"), "employers" => ("employers", "name"), "vendors" => ("vendors", "name"), "staff" => ("staff", "full_name"), _ => return Err(Error::NotFound) };
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, format!("select id, coalesce(number || ' · ', '') || {col} as label from {table} where archived_at is null and ({col} ilike '%' || $1 || '%' or number ilike '%' || $1 || '%') order by {col} limit 20"), q.q.trim())?})))
}
async fn rate(tx: &mut Tx, org: Uuid, currency: &str, date: NaiveDate, given: Option<Decimal>) -> Result<Decimal> {
    let base = base_currency(tx, org).await?;
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) { return field("currency", "Choose a currency"); }
    if currency == base { return Ok(Decimal::ONE); }
    if let Some(r) = given { return if r > Decimal::ZERO { Ok(r) } else { field("fxRate", "The rate must be above zero") }; }
    let r: Option<Decimal> = sqlx::query_scalar("select rate from exchange_rates where currency = $1 and day <= $2 and day > $2 - 31 and archived_at is null order by day desc limit 1").bind(currency).bind(date).fetch_optional(&mut **tx).await?;
    match r { Some(r) => Ok(r), None => field("fxRate", format!("Enter the rate for {currency}. No rate of the last 30 days is recorded")) }
}

// ---- invoices ----
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ItemBody { description: String, account_id: Uuid, quantity: Decimal, unit_price: Decimal, #[serde(default)] tax_rate_id: Option<Uuid>, #[serde(default)] cost_centre_id: Option<Uuid> }
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct InvoiceBody { kind: String, party_type: String, party_id: Uuid, date: NaiveDate, #[serde(default)] due_on: Option<NaiveDate>, currency: String, #[serde(default)] fx_rate: Option<Decimal>, #[serde(default)] reference: Option<String>, #[serde(default)] notes: Option<String>, #[serde(default)] corrects_id: Option<Uuid>, #[serde(default)] branch_id: Option<Uuid>, lines: Vec<ItemBody> }
fn selling(kind: &str) -> bool { kind == "sales" || kind == "credit_note" }
async fn create_invoice(State(app): State<App>, a: Auth, headers: HeaderMap, Json(raw): Json<Value>) -> Result<(StatusCode, Json<Value>)> {
    let b: InvoiceBody = parse(&raw)?;
    let branch = b.branch_id.or(a.branch);
    a.require_in("accounting.invoice.create", branch)?;
    let note = match b.kind.as_str() { "sales" | "purchase" => false, "credit_note" | "debit_note" => true, _ => return field("kind", "Choose a type") };
    if !(if selling(&b.kind) { ["candidates", "employers"] } else { ["vendors", "employers"] }).contains(&b.party_type.as_str()) { return field("partyType", "This party does not fit the document type"); }
    if b.lines.is_empty() || b.lines.len() > 200 { return field("lines", "Add at least one line"); }
    if b.due_on.is_some_and(|d| d < b.date) { return field("dueOn", "The due date is before the invoice date"); }
    let mut tx = app.tx(a.org).await?;
    if let Some(r) = replay(&mut tx, &a, &headers, &raw).await? { return Ok((StatusCode::OK, Json(r))); }
    party_name(&mut tx, &b.party_type, b.party_id).await?;
    let fx = rate(&mut tx, a.org, &b.currency, b.date, b.fx_rate).await?;
    if note {
        let o: Option<(String, Uuid, String)> = sqlx::query_as("select kind, party_id, currency from invoices where id = $1 and status = 'posted'").bind(b.corrects_id).fetch_optional(&mut *tx).await?;
        let want = if b.kind == "credit_note" { "sales" } else { "purchase" };
        match o { Some((k, p, c)) if k == want && p == b.party_id && c == b.currency => {} _ => return field("correctsId", format!("Choose the posted {want} invoice of this party that the note corrects")) }
    } else if b.corrects_id.is_some() { return field("correctsId", "Only a credit or debit note corrects an invoice"); }
    let number = next_number(&mut tx, a.org, &format!("invoice_{}", b.kind), match b.kind.as_str() { "sales" => "INV", "purchase" => "BIL", "credit_note" => "CRN", _ => "DBN" }).await?;
    let id: Uuid = sqlx::query_scalar("insert into invoices (org_id, branch_id, number, status, created_by, kind, party_type, party_id, date, due_on, currency, fx_rate, reference, notes, corrects_id) values ($1,$2,$3,'draft',$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) returning id")
        .bind(a.org).bind(branch).bind(&number).bind(a.user).bind(&b.kind).bind(&b.party_type).bind(b.party_id).bind(b.date).bind(b.due_on).bind(&b.currency).bind(fx).bind(&b.reference).bind(&b.notes).bind(b.corrects_id).fetch_one(&mut *tx).await?;
    let (mut sub, mut tax) = (Decimal::ZERO, Decimal::ZERO);
    for (i, l) in b.lines.iter().enumerate() {
        if l.description.trim().is_empty() { return line_error(i, "enter a description"); }
        if l.quantity <= Decimal::ZERO || l.unit_price < Decimal::ZERO { return line_error(i, "enter a quantity above zero and a price"); }
        let (class, ok): (String, bool) = sqlx::query_as("select class, is_active and not is_group and role is null from accounts where id = $1").bind(l.account_id).fetch_one(&mut *tx).await?;
        if !ok || !(if selling(&b.kind) { class == "income" } else { class == "expense" || class == "asset" }) { return line_error(i, if selling(&b.kind) { "choose an income account" } else { "choose an expense or asset account" }); }
        let percent: Decimal = match l.tax_rate_id { Some(t) => sqlx::query_scalar("select rate from tax_rates where id = $1 and is_active and archived_at is null").bind(t).fetch_one(&mut *tx).await?, None => Decimal::ZERO };
        let net = money::round(l.quantity * l.unit_price, &b.currency);
        let t = money::round(net * percent / Decimal::ONE_HUNDRED, &b.currency);
        sqlx::query("insert into invoice_lines (org_id, invoice_id, line_no, description, account_id, quantity, unit_price, tax_rate_id, tax_percent, net, tax, cost_centre_id) values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)").bind(a.org).bind(id).bind(i as i32 + 1).bind(l.description.trim()).bind(l.account_id).bind(l.quantity).bind(l.unit_price).bind(l.tax_rate_id).bind(percent).bind(net).bind(t).bind(l.cost_centre_id).execute(&mut *tx).await?;
        sub += net; tax += t;
    }
    if (sub + tax).is_zero() { return field("lines", "The total cannot be zero"); }
    sqlx::query("update invoices set subtotal = $2, tax = $3, total = $4 where id = $1").bind(id).bind(sub).bind(tax).bind(sub + tax).execute(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.invoice.create", "invoices", Some(id), json!({"number": number, "total": (sub + tax).to_string()})).await?;
    let out = json!({"id": id, "number": number});
    remember(&mut tx, &a, &headers, &raw, &out).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}
const INVOICE: &str = "t.id, t.number, t.status, t.kind, t.party_type, t.party_id, case t.party_type when 'candidates' then (select full_name from candidates where id = t.party_id) when 'employers' then (select name from employers where id = t.party_id) else (select name from vendors where id = t.party_id) end as party, t.date, t.due_on, t.currency, trim_scale(t.fx_rate)::text as fx_rate, t.reference, t.notes, trim_scale(t.subtotal)::text as subtotal, trim_scale(t.tax)::text as tax, trim_scale(t.total)::text as total, trim_scale(t.settled)::text as settled, trim_scale(t.total - t.settled)::text as outstanding, t.status = 'posted' and t.due_on < current_date and t.settled < t.total as overdue, t.corrects_id, t.voucher_id, t.created_by, t.created_at, t.branch_id";
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InvoiceQ { #[serde(default)] q: String, #[serde(default)] page: i64, kind: Option<String>, status: Option<String>, party_id: Option<Uuid>, open: Option<bool>, currency: Option<String> }
async fn invoices(State(app): State<App>, a: Auth, Query(q): Query<InvoiceQ>) -> Result<Json<Value>> {
    a.require("accounting.view")?;
    let mut tx = app.tx(a.org).await?;
    let page = q.page.clamp(1, 100_000);
    let inner = format!("select {INVOICE} from invoices t where {} and ($2::text is null or t.kind = $2) and ($3::text is null or t.status = $3) and ($4::uuid is null or t.party_id = $4) and (not $5 or (t.status = 'posted' and t.settled < t.total)) and ($6::text is null or t.currency = $6)", a.scope_sql("accounting.view", "t"));
    let wh = "where $1 = '' or z.number ilike '%' || $1 || '%' or z.party ilike '%' || $1 || '%' or z.reference ilike '%' || $1 || '%'";
    let items = rows!(&mut tx, format!("select * from ({inner}) z {wh} order by z.date desc, z.created_at desc limit 50 offset {}", (page - 1) * 50), q.q.trim(), &q.kind, &q.status, q.party_id, q.open.unwrap_or(false), &q.currency)?;
    let total = row!(&mut tx, format!("select count(*) as n from ({inner}) z {wh}"), q.q.trim(), &q.kind, &q.status, q.party_id, q.open.unwrap_or(false), &q.currency)?;
    Ok(Json(json!({"items": items, "total": total["n"], "page": page, "pageSize": 50})))
}
async fn read_invoice(tx: &mut Tx, a: &Auth, id: Uuid) -> Result<Value> {
    visible(tx, a, "accounting.view", "invoices", id).await?;
    let mut v = row!(tx, format!("select {INVOICE}, (select number from vouchers where id = t.voucher_id) as voucher_number, (select number from invoices where id = t.corrects_id) as corrects_number from invoices t where t.id = $1"), id)?;
    v["lines"] = rows!(tx, "select l.line_no, l.description, l.account_id, c.code || ' · ' || c.name as account, trim_scale(l.quantity)::text as quantity, trim_scale(l.unit_price)::text as unit_price, trim_scale(l.tax_percent)::text as tax_percent, trim_scale(l.net)::text as net, trim_scale(l.tax)::text as tax from invoice_lines l join accounts c on c.id = l.account_id where l.invoice_id = $1 order by l.line_no", id)?.into();
    v["payments"] = rows!(tx, "select s.id, s.number, s.date, s.kind, trim_scale(x.amount)::text as amount from settlement_allocations x join settlements s on s.id = x.settlement_id where x.invoice_id = $1 and s.status = 'posted' order by s.date", id)?.into();
    Ok(v)
}
async fn invoice(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> { let mut tx = app.tx(a.org).await?; Ok(Json(read_invoice(&mut tx, &a, id).await?)) }
async fn post_invoice(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "accounting.invoice.post", "invoices", id).await?;
    let (status, kind, ptype, party, date, currency, fx, number, branch, corrects, total): (String, String, String, Uuid, NaiveDate, String, Decimal, String, Option<Uuid>, Option<Uuid>, Decimal) = sqlx::query_as("select status, kind, party_type, party_id, date, currency, fx_rate, number, branch_id, corrects_id, total from invoices where id = $1 for update").bind(id).fetch_one(&mut *tx).await?;
    if status != "draft" { return conflict("This invoice is already posted or cancelled"); }
    let base = base_currency(&mut tx, a.org).await?;
    let sell = selling(&kind);
    let r = rule(&mut tx, if sell { "sales_invoice" } else { "purchase_invoice" }).await?;
    // A note is the original entry with both sides exchanged.
    let on_credit = (kind == "sales") || (kind == "debit_note");
    let side = |acc: Uuid, n: Decimal, credit: bool| Line { account_id: acc, debit: if credit { Decimal::ZERO } else { n }, credit: if credit { n } else { Decimal::ZERO }, ..Line::default() };
    let items: Vec<(Uuid, Decimal, Decimal, Option<String>, Option<String>, Option<Uuid>, String)> = sqlx::query_as("select l.account_id, l.net, l.tax, t.output_account, t.input_account, l.cost_centre_id, l.description from invoice_lines l left join tax_rates t on t.id = l.tax_rate_id where l.invoice_id = $1 order by l.line_no").bind(id).fetch_all(&mut *tx).await?;
    let (mut lines, mut sum, mut taxes) = (Vec::new(), Decimal::ZERO, std::collections::BTreeMap::<String, Decimal>::new());
    for (acc, net, tax, out_acc, in_acc, cc, text) in items {
        let n = money::round(net * fx, &base);
        if !n.is_zero() { lines.push(Line { cost_centre_id: cc, description: Some(text), ..side(acc, n, on_credit) }); sum += n; }
        if !tax.is_zero() { let code = if sell { out_acc } else { in_acc }.ok_or_else(|| Error::Conflict("The tax rate has no account".into()))?; *taxes.entry(code).or_default() += tax; }
    }
    for (code, t) in taxes {
        let acc: Uuid = sqlx::query_scalar("select id from accounts where code = $1 and is_active and not is_group").bind(&code).fetch_optional(&mut *tx).await?.ok_or_else(|| Error::Conflict(format!("The tax account {code} does not exist or is inactive")))?;
        let n = money::round(t * fx, &base);
        lines.push(side(acc, n, on_credit)); sum += n;
    }
    let foreign = currency != base;
    // The party line is stated in the invoice currency only when the rounded lines add up to it exactly.
    let exact = foreign && money::round(total * fx, &base) == sum;
    lines.insert(0, Line { party_type: Some(ptype), party_id: Some(party), currency: exact.then(|| currency.clone()), fx_rate: exact.then_some(fx), fx_amount: exact.then_some(total), ..side(if sell { r.debit } else { r.credit }, sum, !on_credit) });
    let v = new_voucher(&mut tx, &a, Draft { kind: &kind, date, narration: format!("{} {number}", r.narration), reference: Some(number.clone()), branch, source: Some(("invoices", id)), rule: Some(r.id), reverses: None }, &lines).await?;
    let vn = ledger_post(&mut tx, &a, v).await?;
    if let Some(o) = corrects {
        let (o_total, o_settled): (Decimal, Decimal) = sqlx::query_as("select total, settled from invoices where id = $1 and status = 'posted' for update").bind(o).fetch_optional(&mut *tx).await?.ok_or_else(|| Error::Conflict("The corrected invoice is no longer posted".into()))?;
        let noted: Decimal = sqlx::query_scalar("select coalesce(sum(total), 0) from invoices where corrects_id = $1 and status = 'posted'").bind(o).fetch_one(&mut *tx).await?;
        if noted > o_total { return conflict("The notes would exceed the invoice they correct"); }
        let apply = total.min(o_total - o_settled);
        sqlx::query("update invoices set settled = settled + $2 where id = $1").bind(o).bind(apply).execute(&mut *tx).await?;
        sqlx::query("update invoices set settled = $2 where id = $1").bind(id).bind(apply).execute(&mut *tx).await?;
    }
    audit(&mut tx, &a, "accounting.invoice.post", "invoices", Some(id), json!({"voucher": vn})).await?;
    tx.commit().await?;
    Ok(Json(json!({"voucherId": v, "voucherNumber": vn})))
}
async fn cancel_invoice(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Why>) -> Result<StatusCode> {
    let reason = given(&b.reason)?;
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "accounting.invoice.create", "invoices", id).await?;
    let n = sqlx::query("update invoices set status = 'cancelled', updated_at = now() where id = $1 and status = 'draft'").bind(id).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return conflict("Only a draft can be cancelled. Reverse the voucher of a posted invoice"); }
    audit(&mut tx, &a, "accounting.invoice.cancel", "invoices", Some(id), json!({"reason": reason})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- receipts, payments, refunds ----
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Part { invoice_id: Uuid, amount: Decimal }
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SettlementBody { kind: String, party_type: String, party_id: Uuid, date: NaiveDate, account_id: Uuid, currency: String, #[serde(default)] fx_rate: Option<Decimal>, amount: Decimal, method: String, #[serde(default)] reference: Option<String>, purpose: String, #[serde(default)] branch_id: Option<Uuid>, #[serde(default)] allocations: Vec<Part>, #[serde(default)] expense_claim_id: Option<Uuid> }
async fn create_settlement(State(app): State<App>, a: Auth, headers: HeaderMap, Json(raw): Json<Value>) -> Result<(StatusCode, Json<Value>)> {
    let b: SettlementBody = parse(&raw)?;
    if !["receipt", "payment"].contains(&b.kind.as_str()) { return field("kind", "Choose receipt or payment"); }
    let mut tx = app.tx(a.org).await?;
    if let Some(r) = replay(&mut tx, &a, &headers, &raw).await? { return Ok((StatusCode::OK, Json(r))); }
    let out = settle(&mut tx, &a, b, None).await?;
    remember(&mut tx, &a, &headers, &raw, &out).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}
async fn settle(tx: &mut Tx, a: &Auth, b: SettlementBody, refund_of: Option<(Uuid, String)>) -> Result<Value> {
    let branch = b.branch_id.or(a.branch);
    a.require_in(if b.kind == "refund" { "accounting.refund" } else { "accounting.settlement.create" }, branch)?;
    if b.amount <= Decimal::ZERO || !money::fits(b.amount, &b.currency) { return field("amount", format!("Enter an amount above zero with at most {} decimals", money::precision(&b.currency))); }
    if !["cash", "bank_transfer", "cheque", "wallet", "card"].contains(&b.method.as_str()) { return field("method", "Choose a payment method"); }
    if b.method != "cash" && b.reference.as_deref().is_none_or(|r| r.trim().is_empty()) { return field("reference", "Enter the transaction or cheque number"); }
    if b.date > Utc::now().date_naive() + chrono::Duration::days(1) { return field("date", "The date is in the future"); }
    party_name(tx, &b.party_type, b.party_id).await?;
    let (role, acc_cur): (Option<String>, Option<String>) = sqlx::query_as("select role, currency from accounts where id = $1 and is_active and not is_group").bind(b.account_id).fetch_one(&mut **tx).await?;
    let want = if b.method == "cash" { "cash" } else { "bank" };
    if role.as_deref() != Some(want) { return field("accountId", format!("Choose a {want} account")); }
    if acc_cur.as_ref().is_some_and(|c| *c != b.currency) { return field("currency", "This account uses another currency"); }
    let (base, fx) = (base_currency(tx, a.org).await?, rate(tx, a.org, &b.currency, b.date, b.fx_rate).await?);
    let event = match (b.kind.as_str(), b.purpose.as_str()) {
        ("receipt", "invoice") if ["candidates", "employers"].contains(&b.party_type.as_str()) => "receipt_invoice", ("receipt", "advance") if ["candidates", "employers"].contains(&b.party_type.as_str()) => "receipt_advance",
        ("payment", "invoice") if ["vendors", "employers"].contains(&b.party_type.as_str()) => "payment_invoice", ("payment", "advance") if ["vendors", "staff"].contains(&b.party_type.as_str()) => "payment_advance", ("payment", "expense_claim") if b.party_type == "staff" => "expense_claim_paid",
        ("refund", "invoice") => "receipt_invoice", ("refund", "advance") => "receipt_advance",
        _ => return field("purpose", "This purpose does not fit the party"),
    };
    let r = rule(tx, event).await?;
    let base_amount = money::round(b.amount * fx, &base);
    let id = Uuid::new_v4();
    let number = next_number(tx, a.org, &format!("settlement_{}", b.kind), match b.kind.as_str() { "receipt" => "REC", "payment" => "PAY", _ => "REF" }).await?;
    sqlx::query("insert into settlements (id, org_id, branch_id, number, status, created_by, kind, party_type, party_id, date, account_id, currency, fx_rate, amount, method, reference, purpose, event, refund_of_id, expense_claim_id) values ($1,$2,$3,$4,'awaiting_approval',$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19)")
        .bind(id).bind(a.org).bind(branch).bind(&number).bind(a.user).bind(&b.kind).bind(&b.party_type).bind(b.party_id).bind(b.date).bind(b.account_id).bind(&b.currency).bind(fx).bind(b.amount).bind(&b.method).bind(&b.reference).bind(&b.purpose).bind(event).bind(refund_of.as_ref().map(|r| r.0)).bind(b.expense_claim_id).execute(&mut **tx).await?;
    let incoming = b.kind == "receipt";
    // The side that is not cash: for receipts the rule's credit account, for payments its debit account.
    let other = if incoming || b.kind == "refund" { r.credit } else { r.debit };
    let fc = (b.currency != base).then(|| (b.currency.clone(), fx));
    let line = |acc: Uuid, n: Decimal, debit: bool, party: bool, foreign: Option<Decimal>| Line { account_id: acc, debit: if debit { n } else { Decimal::ZERO }, credit: if debit { Decimal::ZERO } else { n }, party_type: party.then(|| b.party_type.clone()), party_id: party.then_some(b.party_id), currency: foreign.and(fc.as_ref().map(|f| f.0.clone())), fx_rate: foreign.and(fc.as_ref().map(|f| f.1)), fx_amount: foreign.filter(|_| fc.is_some()), ..Line::default() };
    let mut lines = vec![line(b.account_id, base_amount, incoming, false, Some(b.amount))];
    if b.purpose == "invoice" && b.kind != "refund" {
        if b.allocations.iter().map(|p| p.amount).sum::<Decimal>() != b.amount { return field("allocations", "Divide the whole amount between open invoices, or record it as an advance"); }
        let mut cleared = Decimal::ZERO;
        for p in &b.allocations { cleared += take_invoice(tx, &b, p, if incoming { "sales" } else { "purchase" }, &base).await?; }
        lines.push(line(other, cleared, !incoming, true, None));
        // Paid at another rate than invoiced: the difference is a realised gain or loss.
        let diff = if incoming { base_amount - cleared } else { cleared - base_amount };
        if !diff.is_zero() { let x = rule(tx, "fx_difference").await?; lines.push(if diff > Decimal::ZERO { line(x.credit, diff, false, false, None) } else { line(x.debit, -diff, true, false, None) }); }
    } else {
        if !b.allocations.is_empty() { return field("allocations", "Only a payment of invoices is divided between invoices"); }
        lines.push(line(other, base_amount, !incoming, true, Some(b.amount)));
    }
    if event == "expense_claim_paid" {
        let c: Option<(Uuid, Decimal)> = sqlx::query_as("select staff_id, amount from expense_claims where id = $1 and status = 'approved' for update").bind(b.expense_claim_id).fetch_optional(&mut **tx).await?;
        if c != Some((b.party_id, b.amount)) { return field("expenseClaimId", "Choose an approved claim of this person. The amount must match the claim"); }
        let twice: i64 = sqlx::query_scalar("select count(*) from settlements where expense_claim_id = $1 and status in ('awaiting_approval','posted')").bind(b.expense_claim_id).fetch_one(&mut **tx).await?;
        if twice > 1 { return conflict("A payment for this claim already exists"); }
    }
    let kind = if incoming { "receipt" } else { "payment" };
    let v = new_voucher(tx, a, Draft { kind, date: b.date, narration: format!("{} {number}", if b.kind == "refund" { "Refund".into() } else { r.narration.clone() }), reference: b.reference.clone().or(Some(number.clone())), branch, source: Some(("settlements", id)), rule: Some(r.id), reverses: None }, &lines).await?;
    sqlx::query("update settlements set voucher_id = $2 where id = $1").bind(id).bind(v).execute(&mut **tx).await?;
    for p in &b.allocations { sqlx::query("insert into settlement_allocations (settlement_id, invoice_id, org_id, amount, voucher_id) values ($1,$2,$3,$4,$5)").bind(id).bind(p.invoice_id).bind(a.org).bind(p.amount).bind(v).execute(&mut **tx).await?; }
    audit(tx, a, &format!("accounting.{}.create", b.kind), "settlements", Some(id), json!({"number": number, "amount": b.amount.to_string(), "currency": b.currency})).await?;
    let s = setting(tx, a.org, "accounting").await?;
    // Money that leaves the company above the limit waits for a second person.
    let waits = !incoming && base_amount > limit(&s, "paymentApprovalAbove", 50_000);
    let status = if waits {
        sqlx::query("update vouchers set status = 'submitted', submitted_at = now(), version = version + 1 where id = $1").bind(v).execute(&mut **tx).await?;
        ask_approval(tx, a, v, base_amount, branch, 1).await?;
        "awaiting_approval"
    } else { ledger_post(tx, a, v).await?; "posted" };
    Ok(json!({"id": id, "number": number, "status": status, "voucherId": v}))
}
/// Checks an invoice for a payment and returns what the payment clears in base currency.
async fn take_invoice(tx: &mut Tx, b: &SettlementBody, p: &Part, kind: &str, base: &str) -> Result<Decimal> {
    let i: Option<(String, Uuid, String, Decimal, Decimal, Decimal, String)> = sqlx::query_as("select kind, party_id, currency, total, settled, fx_rate, number from invoices where id = $1 and status = 'posted' for update").bind(p.invoice_id).fetch_optional(&mut **tx).await?;
    let Some((k, party, cur, total, settled, fx, number)) = i.filter(|i| i.0 == kind) else { return field("allocations", "Choose posted invoices of this party") };
    let _ = k;
    if party != b.party_id || cur != b.currency { return field("allocations", format!("{number} belongs to another party or uses another currency")); }
    if p.amount <= Decimal::ZERO || p.amount > total - settled { return field("allocations", format!("{number} has only {} {cur} open", (total - settled).normalize())); }
    Ok(money::round(p.amount * fx, base))
}
/// Runs when the voucher of a settlement is posted, which may be later than its creation.
async fn finish_settlement(tx: &mut Tx, a: &Auth, id: Uuid, voucher: Uuid) -> Result<()> {
    let parts: Vec<(Uuid, Decimal)> = sqlx::query_as("select invoice_id, amount from settlement_allocations where settlement_id = $1 and voucher_id = $2").bind(id).bind(voucher).fetch_all(&mut **tx).await?;
    for (inv, n) in parts {
        let done = sqlx::query("update invoices set settled = settled + $2, updated_at = now() where id = $1 and status = 'posted' and settled + $2 <= total").bind(inv).bind(n).execute(&mut **tx).await?.rows_affected();
        if done == 0 { return conflict("One of the invoices was paid in the meantime. Cancel this entry and record it again"); }
    }
    let (of, amount, claim): (Option<Uuid>, Decimal, Option<Uuid>) = sqlx::query_as("update settlements set status = 'posted', updated_at = now() where id = $1 returning refund_of_id, amount, expense_claim_id").bind(id).fetch_one(&mut **tx).await?;
    if let Some(o) = of {
        let done = sqlx::query("update settlements s set refunded = refunded + $2, updated_at = now() where id = $1 and status = 'posted' and refunded + $2 <= amount - case when purpose = 'advance' then (select coalesce(sum(x.amount), 0) from settlement_allocations x where x.settlement_id = s.id) else 0 end").bind(o).bind(amount).execute(&mut **tx).await?.rows_affected();
        if done == 0 { return conflict("The receipt does not have this much left to refund"); }
    }
    if let Some(c) = claim { sqlx::query("update expense_claims set status = 'paid', updated_at = now() where id = $1").bind(c).execute(&mut **tx).await?; }
    let _ = a;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Refund { amount: Decimal, date: NaiveDate, account_id: Uuid, method: String, #[serde(default)] reference: Option<String>, reason: String }
async fn refund(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, headers: HeaderMap, Json(raw): Json<Value>) -> Result<(StatusCode, Json<Value>)> {
    let b: Refund = parse(&raw)?;
    if b.reason.trim().is_empty() { return field("reason", "Give a reason"); }
    let mut tx = app.tx(a.org).await?;
    if let Some(r) = replay(&mut tx, &a, &headers, &raw).await? { return Ok((StatusCode::OK, Json(r))); }
    visible(&mut tx, &a, "accounting.refund", "settlements", id).await?;
    let (kind, status, ptype, party, currency, fx, amount, refunded, purpose, branch, number, used): (String, String, String, Uuid, String, Decimal, Decimal, Decimal, String, Option<Uuid>, String, Decimal) = sqlx::query_as("select kind, status, party_type, party_id, currency, fx_rate, amount, refunded, purpose, branch_id, number, case when purpose = 'advance' then (select coalesce(sum(amount), 0) from settlement_allocations x where x.settlement_id = s.id) else 0 end from settlements s where id = $1 for update").bind(id).fetch_one(&mut *tx).await?;
    if kind != "receipt" || status != "posted" { return conflict("Only a posted receipt can be refunded"); }
    let left = amount - refunded - used;
    if b.amount > left { return field("amount", format!("At most {} {currency} can be refunded", left.normalize())); }
    let out = settle(&mut tx, &a, SettlementBody { kind: "refund".into(), party_type: ptype, party_id: party, date: b.date, account_id: b.account_id, currency, fx_rate: Some(fx), amount: b.amount, method: b.method, reference: b.reference, purpose, branch_id: branch, allocations: vec![], expense_claim_id: None }, Some((id, number))).await?;
    audit(&mut tx, &a, "accounting.refund", "settlements", Some(id), json!({"refund": out["number"], "reason": b.reason.trim()})).await?;
    remember(&mut tx, &a, &headers, &raw, &out).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Allocate { allocations: Vec<Part>, date: NaiveDate }
/// Uses an advance to pay invoices that were issued later.
async fn allocate(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Allocate>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "accounting.settlement.create", "settlements", id).await?;
    let (kind, status, purpose, ptype, party, currency, fx, amount, refunded, branch, number, used): (String, String, String, String, Uuid, String, Decimal, Decimal, Decimal, Option<Uuid>, String, Decimal) = sqlx::query_as("select kind, status, purpose, party_type, party_id, currency, fx_rate, amount, refunded, branch_id, number, (select coalesce(sum(amount), 0) from settlement_allocations x where x.settlement_id = s.id) from settlements s where id = $1 for update").bind(id).fetch_one(&mut *tx).await?;
    if kind == "refund" || status != "posted" || purpose != "advance" { return conflict("Only a posted advance can be allocated"); }
    let sum: Decimal = b.allocations.iter().map(|p| p.amount).sum();
    if b.allocations.is_empty() || sum > amount - refunded - used { return field("allocations", format!("At most {} {currency} of this advance is left", (amount - refunded - used).normalize())); }
    let base = base_currency(&mut tx, a.org).await?;
    let incoming = kind == "receipt";
    let (adv, inv) = (rule(&mut tx, if incoming { "receipt_advance" } else { "payment_advance" }).await?, rule(&mut tx, if incoming { "receipt_invoice" } else { "payment_invoice" }).await?);
    let like = SettlementBody { kind: kind.clone(), party_type: ptype.clone(), party_id: party, date: b.date, account_id: id, currency, fx_rate: None, amount: sum, method: String::new(), reference: None, purpose, branch_id: branch, allocations: vec![], expense_claim_id: None };
    let mut cleared = Decimal::ZERO;
    for p in &b.allocations { cleared += take_invoice(&mut tx, &like, p, if incoming { "sales" } else { "purchase" }, &base).await?; }
    let advance = money::round(sum * fx, &base);
    let line = |acc: Uuid, n: Decimal, debit: bool, party_line: bool| Line { account_id: acc, debit: if debit { n } else { Decimal::ZERO }, credit: if debit { Decimal::ZERO } else { n }, party_type: party_line.then(|| ptype.clone()), party_id: party_line.then_some(party), ..Line::default() };
    let mut lines = if incoming { vec![line(adv.credit, advance, true, true), line(inv.credit, cleared, false, true)] } else { vec![line(inv.debit, cleared, true, true), line(adv.debit, advance, false, true)] };
    let diff = if incoming { advance - cleared } else { cleared - advance };
    if !diff.is_zero() { let x = rule(&mut tx, "fx_difference").await?; lines.push(if diff > Decimal::ZERO { line(x.credit, diff, false, false) } else { line(x.debit, -diff, true, false) }); }
    let v = new_voucher(&mut tx, &a, Draft { kind: "journal", date: b.date, narration: format!("Advance {number} used for invoices"), reference: Some(number), branch, source: Some(("advance_allocations", Uuid::new_v4())), rule: Some(adv.id), reverses: None }, &lines).await?;
    for p in &b.allocations {
        sqlx::query("insert into settlement_allocations (settlement_id, invoice_id, org_id, amount, voucher_id) values ($1,$2,$3,$4,$5)").bind(id).bind(p.invoice_id).bind(a.org).bind(p.amount).bind(v).execute(&mut *tx).await?;
        sqlx::query("update invoices set settled = settled + $2, updated_at = now() where id = $1").bind(p.invoice_id).bind(p.amount).execute(&mut *tx).await?;
    }
    let n = ledger_post(&mut tx, &a, v).await?;
    audit(&mut tx, &a, "accounting.advance.allocate", "settlements", Some(id), json!({"voucher": n})).await?;
    tx.commit().await?;
    Ok(Json(json!({"voucherId": v, "voucherNumber": n})))
}
const SETTLEMENT: &str = "t.id, t.number, t.status, t.kind, t.party_type, t.party_id, case t.party_type when 'candidates' then (select full_name from candidates where id = t.party_id) when 'employers' then (select name from employers where id = t.party_id) when 'staff' then (select full_name from staff where id = t.party_id) else (select name from vendors where id = t.party_id) end as party, t.date, t.currency, trim_scale(t.fx_rate)::text as fx_rate, trim_scale(t.amount)::text as amount, trim_scale(t.refunded)::text as refunded, trim_scale((select coalesce(sum(amount), 0) from settlement_allocations x where x.settlement_id = t.id))::text as allocated, t.method, t.reference, t.purpose, t.refund_of_id, t.voucher_id, (select number from vouchers where id = t.voucher_id) as voucher_number, (select name from accounts where id = t.account_id) as account, t.created_at, t.created_by";
async fn settlements(State(app): State<App>, a: Auth, Query(q): Query<InvoiceQ>) -> Result<Json<Value>> {
    a.require("accounting.view")?;
    let mut tx = app.tx(a.org).await?;
    let page = q.page.clamp(1, 100_000);
    let inner = format!("select {SETTLEMENT} from settlements t where {} and ($2::text is null or t.kind = $2) and ($3::text is null or t.status = $3) and ($4::uuid is null or t.party_id = $4)", a.scope_sql("accounting.view", "t"));
    let wh = "where $1 = '' or z.number ilike '%' || $1 || '%' or z.party ilike '%' || $1 || '%' or z.reference ilike '%' || $1 || '%'";
    let items = rows!(&mut tx, format!("select * from ({inner}) z {wh} order by z.date desc, z.created_at desc limit 50 offset {}", (page - 1) * 50), q.q.trim(), &q.kind, &q.status, q.party_id)?;
    let total = row!(&mut tx, format!("select count(*) as n from ({inner}) z {wh}"), q.q.trim(), &q.kind, &q.status, q.party_id)?;
    Ok(Json(json!({"items": items, "total": total["n"], "page": page, "pageSize": 50})))
}
async fn read_settlement(tx: &mut Tx, a: &Auth, id: Uuid) -> Result<Value> {
    visible(tx, a, "accounting.view", "settlements", id).await?;
    let mut v = row!(tx, format!("select {SETTLEMENT} from settlements t where t.id = $1"), id)?;
    v["allocations"] = rows!(tx, "select x.invoice_id, i.number, trim_scale(x.amount)::text as amount from settlement_allocations x join invoices i on i.id = x.invoice_id where x.settlement_id = $1 order by i.date", id)?.into();
    v["refunds"] = rows!(tx, "select id, number, date, status, trim_scale(amount)::text as amount from settlements where refund_of_id = $1 order by date", id)?.into();
    Ok(v)
}
async fn settlement(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> { let mut tx = app.tx(a.org).await?; Ok(Json(read_settlement(&mut tx, &a, id).await?)) }

// ---- printed forms ----
fn txt(v: &Value) -> String { v.as_str().map(String::from).unwrap_or_default() }
fn amount(v: &Value) -> Decimal { v.as_str().and_then(|s| s.parse().ok()).unwrap_or_default() }
fn show(v: &Value) -> String { let n = amount(v); if n.is_zero() { String::new() } else { money::format_npr(n) } }
async fn org(tx: &mut Tx, id: Uuid) -> Result<Value> { row!(tx, "select name, name_ne, currency from organizations where id = $1", id) }
fn heading(s: &str) -> String { let s = s.replace('_', " "); let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }
async fn voucher_pdf(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Response> {
    let mut tx = app.tx(a.org).await?;
    visible(&mut tx, &a, "accounting.view", "vouchers", id).await?;
    let v = row!(&mut tx, "select type, number, date, narration, reference, status, total::text as total from vouchers where id = $1", id)?;
    let lines = rows!(&mut tx, LINES, id)?;
    let o = org(&mut tx, a.org).await?;
    let out: Vec<Vec<String>> = lines.iter().map(|l| vec![format!("{} {}{}", txt(&l["code"]), txt(&l["account"]), l["party"].as_str().map(|p| format!(" – {p}")).unwrap_or_default()), show(&l["debit"]), show(&l["credit"])]).chain([vec!["Total".into(), money::format_npr(amount(&v["total"])), money::format_npr(amount(&v["total"]))]]).collect();
    let b = pdf::render("voucher", json!({"org": o, "title": format!("{} voucher", heading(&txt(&v["type"]))), "number": v["number"].as_str().unwrap_or("not posted"), "date": pdf::both_dates(v["date"].as_str()), "rows": [["Narration", v["narration"]], ["Reference", txt(&v["reference"])], ["Status", v["status"]]], "columns": ["Account", "Debit", "Credit"], "lines": out, "words": money::in_words(amount(&v["total"]), &txt(&o["currency"])), "signatures": ["Prepared by", "Checked by", "Approved by"]}), vec![]).await?;
    Ok(documents::serve(b, "application/pdf", &format!("voucher-{}.pdf", v["number"].as_str().unwrap_or("draft")), false))
}
async fn invoice_pdf(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Response> {
    let mut tx = app.tx(a.org).await?;
    let v = read_invoice(&mut tx, &a, id).await?;
    let o = org(&mut tx, a.org).await?;
    let mut lines: Vec<Vec<String>> = v["lines"].as_array().into_iter().flatten().map(|l| vec![txt(&l["description"]), txt(&l["quantity"]), money::format_npr(amount(&l["unit_price"])), format!("{}%", txt(&l["tax_percent"])), money::format_npr(amount(&l["net"]))]).collect();
    for (k, l) in [("subtotal", "Subtotal"), ("tax", "Tax"), ("total", "Total")] { lines.push(vec![l.into(), String::new(), String::new(), String::new(), money::format_npr(amount(&v[k]))]); }
    let b = pdf::render("voucher", json!({"org": o, "title": heading(&format!("{}{}", txt(&v["kind"]), if txt(&v["kind"]).ends_with("note") { "" } else { " invoice" })), "number": v["number"], "date": pdf::both_dates(v["date"].as_str()), "rows": [["Party", v["party"]], ["Due", pdf::both_dates(v["due_on"].as_str()).unwrap_or_default()], ["Currency", v["currency"]], ["Status", v["status"]]], "columns": ["Description", "Quantity", "Price", "Tax", "Amount"], "lines": lines, "words": money::in_words(amount(&v["total"]), &txt(&v["currency"])), "signatures": ["Prepared by", "Authorized signature"]}), vec![]).await?;
    Ok(documents::serve(b, "application/pdf", &format!("{}.pdf", txt(&v["number"])), false))
}
async fn settlement_pdf(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Response> {
    let mut tx = app.tx(a.org).await?;
    let v = read_settlement(&mut tx, &a, id).await?;
    let o = org(&mut tx, a.org).await?;
    let mut lines: Vec<Vec<String>> = v["allocations"].as_array().into_iter().flatten().map(|l| vec![format!("Invoice {}", txt(&l["number"])), money::format_npr(amount(&l["amount"]))]).collect();
    if lines.is_empty() { lines.push(vec![heading(&txt(&v["purpose"])), money::format_npr(amount(&v["amount"]))]); }
    lines.push(vec!["Total".into(), money::format_npr(amount(&v["amount"]))]);
    let b = pdf::render("voucher", json!({"org": o, "title": heading(&txt(&v["kind"])), "number": v["number"], "date": pdf::both_dates(v["date"].as_str()), "rows": [["Party", v["party"]], ["Method", heading(&txt(&v["method"]))], ["Reference", txt(&v["reference"])], ["Currency", v["currency"]], ["Status", heading(&txt(&v["status"]))]], "columns": ["For", "Amount"], "lines": lines, "words": money::in_words(amount(&v["amount"]), &txt(&v["currency"])), "signatures": ["Received by", "Paid by"]}), vec![]).await?;
    Ok(documents::serve(b, "application/pdf", &format!("{}.pdf", txt(&v["number"])), false))
}

// ---- bank reconciliation ----
/// Movement of a ledger line in the currency of the bank account.
const MOVED: &str = "case when c.currency is not null and l.fx_amount is not null and l.currency = c.currency then sign(l.debit - l.credit) * l.fx_amount else l.debit - l.credit end";
async fn statements(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("accounting.reconcile")?;
    let mut tx = app.tx(a.org).await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select s.id, s.name, s.created_at, c.name as account, trim_scale(s.closing_balance)::text as closing_balance, (select count(*) from bank_statement_lines l where l.statement_id = s.id) as lines, (select count(*) from bank_statement_lines l where l.statement_id = s.id and l.voucher_line_id is not null) as matched, (select min(date) from bank_statement_lines l where l.statement_id = s.id) as starts_on, (select max(date) from bank_statement_lines l where l.statement_id = s.id) as ends_on from bank_statements s join accounts c on c.id = s.account_id order by s.created_at desc limit 200")?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct StatementBody { account_id: Uuid, name: String, #[serde(default)] closing_balance: Option<Decimal>, csv: String }
/// Columns: date, description, reference and either amount (money in is positive) or debit and credit.
pub fn parse_statement(text: &str) -> std::result::Result<Vec<(NaiveDate, String, String, Decimal)>, String> {
    let mut r = csv::ReaderBuilder::new().flexible(true).trim(csv::Trim::All).from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    let head: Vec<String> = r.headers().map_err(|_| "The file is not valid CSV")?.iter().map(str::to_lowercase).collect();
    let at = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let date = at(&["date", "transaction date", "value date"]).ok_or("There is no column called date")?;
    let (text_col, refer, amount) = (at(&["description", "particulars", "details", "remarks"]), at(&["reference", "ref", "cheque no", "transaction id"]), at(&["amount"]));
    let (out, inn) = (at(&["debit", "withdrawal", "withdraw"]), at(&["credit", "deposit"]));
    if amount.is_none() && (out.is_none() || inn.is_none()) { return Err("There is no column amount, or debit and credit".into()); }
    let mut rows = Vec::new();
    for (i, rec) in r.records().enumerate() {
        let rec = rec.map_err(|_| format!("Row {} is not valid CSV", i + 2))?;
        if rec.iter().all(str::is_empty) { continue; }
        if rows.len() >= 5000 { return Err("Import at most 5000 rows at a time".into()); }
        let num = |c: Option<usize>| -> std::result::Result<Decimal, String> { let s = c.and_then(|c| rec.get(c)).unwrap_or("").replace(',', ""); if s.is_empty() || s == "-" { Ok(Decimal::ZERO) } else { s.parse().map_err(|_| format!("Row {}: “{s}” is not an amount", i + 2)) } };
        let d = rec.get(date).unwrap_or_default();
        let day = ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y", "%Y/%m/%d"].iter().find_map(|f| NaiveDate::parse_from_str(d, f).ok()).ok_or_else(|| format!("Row {}: “{d}” is not a date", i + 2))?;
        let n = if amount.is_some() { num(amount)? } else { num(inn)? - num(out)? };
        if n.is_zero() { return Err(format!("Row {} has no amount", i + 2)); }
        let get = |c: Option<usize>| c.and_then(|c| rec.get(c)).unwrap_or_default().chars().take(300).collect::<String>();
        rows.push((day, get(text_col), get(refer), n));
    }
    if rows.is_empty() { Err("The file has no rows".into()) } else { Ok(rows) }
}
async fn import_statement(State(app): State<App>, a: Auth, Json(b): Json<StatementBody>) -> Result<(StatusCode, Json<Value>)> {
    a.require("accounting.reconcile")?;
    if b.name.trim().is_empty() { return field("name", "Enter a name"); }
    let list = match parse_statement(&b.csv) { Ok(l) => l, Err(m) => return field("csv", m) };
    let mut tx = app.tx(a.org).await?;
    let bank: bool = sqlx::query_scalar("select role = 'bank' from accounts where id = $1").bind(b.account_id).fetch_one(&mut *tx).await?;
    if !bank { return field("accountId", "Choose a bank account"); }
    let id: Uuid = sqlx::query_scalar("insert into bank_statements (org_id, account_id, name, closing_balance, file_hash, created_by) values ($1,$2,$3,$4,$5,$6) returning id").bind(a.org).bind(b.account_id).bind(b.name.trim()).bind(b.closing_balance).bind(crate::crypto::sha256(b.csv.as_bytes())).bind(a.user).fetch_one(&mut *tx).await.map_err(|e| match Error::from(e) { Error::Conflict(_) => Error::Conflict("This statement was already imported".into()), e => e })?;
    for (i, (d, t, r, n)) in list.iter().enumerate() { sqlx::query("insert into bank_statement_lines (org_id, statement_id, line_no, date, description, reference, amount) values ($1,$2,$3,$4,$5,$6,$7)").bind(a.org).bind(id).bind(i as i32 + 1).bind(d).bind(t).bind(r).bind(n).execute(&mut *tx).await?; }
    let n = suggest(&mut tx, &a, id).await?;
    audit(&mut tx, &a, "accounting.bank.import", "bank_statements", Some(id), json!({"lines": list.len(), "matched": n})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id, "lines": list.len(), "matched": n}))))
}
/// Matches a line only when exactly one ledger entry fits in amount and within five days. Anything
/// ambiguous is left for a person.
async fn suggest(tx: &mut Tx, a: &Auth, id: Uuid) -> Result<u64> {
    let lines: Vec<(Uuid, Uuid, NaiveDate, Decimal, Option<String>)> = sqlx::query_as("select l.id, s.account_id, l.date, l.amount, l.reference from bank_statement_lines l join bank_statements s on s.id = l.statement_id where s.id = $1 and l.voucher_line_id is null order by l.line_no").bind(id).fetch_all(&mut **tx).await?;
    let mut n = 0;
    for (line, acc, date, amount, reference) in lines {
        let fits: Vec<(Uuid, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!("select l.id, coalesce($4 <> '' and v.reference = $4, false) from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where l.account_id = $1 and v.status = 'posted' and v.reversed_by_id is null and v.reverses_id is null and {MOVED} = $2 and v.date between $3 - 5 and $3 + 5 and not exists (select 1 from bank_statement_lines b where b.voucher_line_id = l.id)"))).bind(acc).bind(amount).bind(date).bind(reference.unwrap_or_default()).fetch_all(&mut **tx).await?;
        let named: Vec<Uuid> = fits.iter().filter(|f| f.1).map(|f| f.0).collect();
        let pick = match (named.as_slice(), fits.as_slice()) { ([x], _) => Some(*x), ([], [x]) => Some(x.0), _ => None };
        if let Some(p) = pick { n += sqlx::query("update bank_statement_lines set voucher_line_id = $2, matched_by = $3, matched_at = now() where id = $1").bind(line).bind(p).bind(a.user).execute(&mut **tx).await?.rows_affected(); }
    }
    Ok(n)
}
async fn auto_match(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("accounting.reconcile")?;
    let mut tx = app.tx(a.org).await?;
    let n = suggest(&mut tx, &a, id).await?;
    tx.commit().await?;
    Ok(Json(json!({"matched": n})))
}
async fn statement(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<Json<Value>> {
    a.require("accounting.reconcile")?;
    let mut tx = app.tx(a.org).await?;
    let mut s = row!(&mut tx, format!("select s.id, s.name, s.account_id, c.name as account, trim_scale(s.closing_balance)::text as closing_balance, (select max(date) from bank_statement_lines where statement_id = s.id) as ends_on, (select trim_scale(coalesce(sum({MOVED}), 0))::text from voucher_lines l join vouchers v on v.id = l.voucher_id where l.account_id = c.id and v.status = 'posted' and v.date <= (select max(date) from bank_statement_lines where statement_id = s.id)) as ledger_balance from bank_statements s join accounts c on c.id = s.account_id where s.id = $1"), id)?;
    s["lines"] = rows!(&mut tx, "select b.id, b.date, b.description, b.reference, trim_scale(b.amount)::text as amount, b.voucher_line_id, v.id as voucher_id, v.number as voucher_number from bank_statement_lines b left join voucher_lines l on l.id = b.voucher_line_id left join vouchers v on v.id = l.voucher_id where b.statement_id = $1 order by b.line_no", id)?.into();
    s["unmatched"] = rows!(&mut tx, format!("select l.id, v.id as voucher_id, v.number, v.date, v.narration, v.reference, trim_scale({MOVED})::text as amount from voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where l.account_id = (select account_id from bank_statements where id = $1) and v.status = 'posted' and v.reversed_by_id is null and v.reverses_id is null and v.date <= (select max(date) + 5 from bank_statement_lines where statement_id = $1) and not exists (select 1 from bank_statement_lines b where b.voucher_line_id = l.id) order by v.date limit 500"), id)?.into();
    Ok(Json(s))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Match { voucher_line_id: Uuid }
async fn match_line(State(app): State<App>, a: Auth, Path(id): Path<Uuid>, Json(b): Json<Match>) -> Result<StatusCode> {
    a.require("accounting.reconcile")?;
    let mut tx = app.tx(a.org).await?;
    let same: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("select exists(select 1 from bank_statement_lines b join bank_statements s on s.id = b.statement_id, voucher_lines l join vouchers v on v.id = l.voucher_id join accounts c on c.id = l.account_id where b.id = $1 and l.id = $2 and l.account_id = s.account_id and v.status = 'posted' and {MOVED} = b.amount)"))).bind(id).bind(b.voucher_line_id).fetch_one(&mut *tx).await?;
    if !same { return bad("The amount or the account does not fit"); }
    let n = sqlx::query("update bank_statement_lines set voucher_line_id = $2, matched_by = $3, matched_at = now() where id = $1 and voucher_line_id is null").bind(id).bind(b.voucher_line_id).bind(a.user).execute(&mut *tx).await?.rows_affected();
    if n == 0 { return conflict("This line is already matched"); }
    audit(&mut tx, &a, "accounting.bank.match", "bank_statement_lines", Some(id), json!({"line": b.voucher_line_id})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn unmatch_line(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("accounting.reconcile")?;
    let mut tx = app.tx(a.org).await?;
    sqlx::query("update bank_statement_lines set voucher_line_id = null, matched_by = null, matched_at = null where id = $1").bind(id).execute(&mut *tx).await?;
    audit(&mut tx, &a, "accounting.bank.unmatch", "bank_statement_lines", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nepali_fiscal_year_runs_from_shrawan_to_ashad() {
        let (end, name) = year_span("2024-07-16".parse().unwrap(), true).unwrap();
        assert_eq!((end.to_string().as_str(), name.as_str()), ("2025-07-16", "2081-82"));
        assert!(year_span("2024-07-17".parse().unwrap(), true).is_none());
        assert_eq!(year_span("2025-01-01".parse().unwrap(), false).unwrap().1, "2025");
    }
    #[test]
    fn statements_accept_common_bank_layouts() {
        let a = parse_statement("Date,Description,Reference,Amount\n2025-01-02,Deposit,R1,\"1,500.50\"\n03/01/2025,Fee,,-20\n").unwrap();
        assert_eq!(a[0].3.to_string(), "1500.50"); assert_eq!(a[1].0.to_string(), "2025-01-03"); assert!(a[1].3.is_sign_negative());
        let b = parse_statement("date,particulars,debit,credit\n2025-01-02,x,100,\n2025-01-02,y,,70\n").unwrap();
        assert_eq!((b[0].3.to_string(), b[1].3.to_string()), ("-100".into(), "70".into()));
        assert!(parse_statement("a,b\n1,2").is_err() && parse_statement("date,amount\nx,1").is_err() && parse_statement("date,amount\n").is_err());
    }
}
