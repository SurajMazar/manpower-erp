//! Background work: a queue in PostgreSQL (so a job exists exactly when its transaction committed),
//! retries with growing pauses, a scheduler, notifications and the live event stream.
use crate::{ctx::*, error::{Error, Result, bad, conflict, field}, mail, reports, rows, setup, storage};
use axum::{Json, Router, extract::{Path, Query, State}, http::StatusCode, response::sse::{Event, KeepAlive, Sse}, routing::{get, post, put}};
use chrono::{DateTime, Utc};
use futures::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, str::FromStr, sync::Arc, time::Duration};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new().route("/jobs", get(list)).route("/jobs/{id}/retry", post(retry)).route("/schedules", get(schedules)).route("/schedules/{name}", put(change)).route("/schedules/{name}/run", post(run_now))
        .route("/notifications", get(notifications)).route("/notifications/read", post(read)).route("/notifications/preferences", get(prefs).put(save_prefs)).route("/notifications/digest", get(digest)).route("/events", get(events))
}

pub fn next_run(cron: &str) -> anyhow::Result<DateTime<Utc>> {
    let c = croner::Cron::from_str(cron).map_err(|e| anyhow::anyhow!("{e}"))?;
    let now = Utc::now().with_timezone(&chrono_tz::Asia::Kathmandu);
    Ok(c.find_next_occurrence(&now, false).map_err(|e| anyhow::anyhow!("{e}"))?.with_timezone(&Utc))
}
/// The rights a person has now, for work that runs later on their behalf.
pub async fn auth_for(app: &App, user: Uuid) -> Result<Auth> {
    let (org, kind, email, name, is_super, branch, department, locale): (Uuid, String, String, String, bool, Option<Uuid>, Option<Uuid>, String) = sqlx::query_as("select org_id, kind, email, name, is_super, branch_id, department_id, locale from users where id = $1 and status = 'active'").bind(user).fetch_one(&app.sys).await?;
    let grants = if kind == "candidate" || is_super { HashMap::new() } else { load_grants(app, user).await? };
    Ok(Auth { user, org, session: Uuid::nil(), name, email, candidate: kind == "candidate", is_super, branch, department, locale, step_up: false, grants: Arc::new(grants) })
}

// ---- worker ----
#[derive(sqlx::FromRow)]
struct Job { id: Uuid, org_id: Option<Uuid>, kind: String, payload: Value, attempts: i32, max_attempts: i32 }

pub async fn run_worker(app: App, stop: tokio::sync::watch::Receiver<bool>) {
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let (app, mut stop) = (app.clone(), stop.clone());
        set.spawn(async move {
            while !*stop.borrow() {
                match step(&app).await {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(e) => tracing::error!(error = ?e, "the worker could not read the queue"),
                }
                tokio::select! { () = tokio::time::sleep(Duration::from_secs(1)) => {}, _ = stop.changed() => {} }
            }
        });
    }
    let mut stop = stop;
    set.spawn(async move {
        while !*stop.borrow() {
            if let Err(e) = tick(&app).await { tracing::error!(error = ?e, "the scheduler failed"); }
            tokio::select! { () = tokio::time::sleep(Duration::from_secs(20)) => {}, _ = stop.changed() => {} }
        }
    });
    while set.join_next().await.is_some() {}
}
/// Runs one job if there is one.
pub async fn step(app: &App) -> anyhow::Result<bool> {
    let job: Option<Job> = sqlx::query_as("update jobs set status = 'running', attempts = attempts + 1, started_at = now(), heartbeat_at = now() where id = (select id from jobs where status in ('queued','failed') and run_at <= now() order by run_at limit 1 for update skip locked) returning id, org_id, kind, payload, attempts, max_attempts").fetch_optional(&app.sys).await?;
    let Some(j) = job else { return Ok(false) };
    let begin = std::time::Instant::now();
    let work = tokio::spawn({ let (app, org, kind, payload) = (app.clone(), j.org_id, j.kind.clone(), j.payload.clone()); async move { handle(&app, org, &kind, &payload).await } });
    tokio::pin!(work);
    let mut beat = tokio::time::interval(Duration::from_secs(30));
    let result = loop {
        tokio::select! {
            r = &mut work => break r.unwrap_or_else(|e| Err(anyhow::anyhow!("the job crashed: {e}"))),
            _ = beat.tick() => { sqlx::query("update jobs set heartbeat_at = now() where id = $1").bind(j.id).execute(&app.sys).await?; }
        }
    };
    let ms = i32::try_from(begin.elapsed().as_millis()).unwrap_or(i32::MAX);
    match result {
        // Sealed message variables are not needed any more once the message is out.
        Ok(()) => { sqlx::query("update jobs set status = 'done', finished_at = now(), duration_ms = $2, error = null, payload = case when kind = 'email' then payload - 'sealed' else payload end where id = $1").bind(j.id).bind(ms).execute(&app.sys).await?; }
        Err(e) => {
            let dead = j.attempts >= j.max_attempts;
            tracing::error!(job = %j.id, kind = j.kind, attempt = j.attempts, error = ?e, "job failed");
            let text: String = e.to_string().chars().take(500).collect();
            sqlx::query("update jobs set status = $2, finished_at = now(), duration_ms = $3, error = $4, run_at = now() + make_interval(secs => 30 * power(attempts, 2)) where id = $1").bind(j.id).bind(if dead { "dead" } else { "failed" }).bind(ms).bind(text).execute(&app.sys).await?;
            if dead && let Some(org) = j.org_id && j.kind != "notify" {
                let mut tx = app.tx(org).await.map_err(plain)?;
                notify(&mut tx, org, Notice { event: "job_failed", category: "system", title: format!("A background job failed: {}", j.kind.replace('_', " ")), link: "/app/jobs?status=dead".into(), permission: Some("job.view"), users: vec![], branch: None, key: format!("job:{}", j.id) }).await.map_err(plain)?;
                tx.commit().await?;
            }
        }
    }
    Ok(true)
}
fn plain(e: Error) -> anyhow::Error { anyhow::anyhow!("{e:?}") }
async fn tick(app: &App) -> anyhow::Result<()> {
    // A worker that died leaves its job behind without a heartbeat.
    sqlx::query("update jobs set status = case when attempts >= max_attempts then 'dead' else 'failed' end, error = 'The worker stopped while the job was running', run_at = now() where status = 'running' and heartbeat_at < now() - interval '3 minutes'").execute(&app.sys).await?;
    let mut tx = app.sys.begin().await?;
    let due: Vec<(String, String, DateTime<Utc>)> = sqlx::query_as("select name, cron, next_run_at from schedules where enabled and next_run_at <= now() for update skip locked").fetch_all(&mut *tx).await?;
    for (name, cron, at) in due {
        sqlx::query("insert into jobs (kind, dedupe_key, max_attempts) values ($1,$2,3) on conflict (dedupe_key) do nothing").bind(format!("scheduled:{name}")).bind(format!("scheduled:{name}:{}", at.timestamp())).execute(&mut *tx).await?;
        sqlx::query("update schedules set last_run_at = now(), next_run_at = $2 where name = $1").bind(&name).bind(next_run(&cron)?).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
async fn handle(app: &App, org: Option<Uuid>, kind: &str, p: &Value) -> anyhow::Result<()> {
    let id = || p["id"].as_str().and_then(|i| i.parse::<Uuid>().ok()).ok_or_else(|| anyhow::anyhow!("the job has no record"));
    let org_id = || org.ok_or_else(|| anyhow::anyhow!("the job has no organization"));
    match kind {
        "notify" => deliver(app, org_id()?, p).await,
        "email" => mail::deliver(app, org_id()?, p["event"].as_str().unwrap_or_default(), p["sealed"].as_str().unwrap_or_default()).await,
        "export" => reports::run_export(app, org_id()?, id()?).await,
        "storage_migration" => storage::run_migration(app, org_id()?, id()?).await,
        "mailbox_sync" => crate::gmail::sync(app, id()?).await,
        k => match k.strip_prefix("scheduled:") { Some(name) => scheduled(app, name).await, None => anyhow::bail!("unknown job {k}") },
    }
}

/// Finds who should hear about it, respects their choices and never delivers the same event twice.
async fn deliver(app: &App, org: Uuid, p: &Value) -> anyhow::Result<()> {
    let s = |k: &str| p[k].as_str().unwrap_or_default();
    let users: Vec<Uuid> = serde_json::from_value(p["users"].clone()).unwrap_or_default();
    let branch: Option<Uuid> = s("branch").parse().ok();
    let to: Vec<(Uuid, String, String, Value)> = sqlx::query_as("select distinct u.id, u.email, u.name, u.prefs from users u where u.org_id = $1 and u.status = 'active' and (u.id = any($2) or ($3::text is not null and (u.is_super or exists (select 1 from user_grants g where g.user_id = u.id and g.permission = $3 and ((g.scope = 'org' and (g.branch_id is null or g.branch_id = $4)) or (g.scope = 'branch' and $4 is not null and coalesce(g.branch_id, u.branch_id) = $4))))))").bind(org).bind(&users).bind(p["permission"].as_str()).bind(branch).fetch_all(&app.sys).await?;
    let mut redis = app.redis.clone();
    for (user, email, name, prefs) in to {
        let want = &prefs["notifications"][s("category")];
        if want["app"] == json!(false) && s("category") != "security" { continue; }
        let new: Option<Uuid> = sqlx::query_scalar("insert into notifications (org_id, user_id, category, title, link, event_key, priority) values ($1,$2,$3,$4,$5,$6,$7) on conflict (user_id, event_key) do nothing returning id").bind(org).bind(user).bind(s("category")).bind(s("title")).bind(s("link")).bind(s("key")).bind(if s("category") == "security" || s("key").contains("overdue") || s("key").contains("late") { "high" } else { "normal" }).fetch_optional(&app.sys).await?;
        let Some(id) = new else { continue };
        let message = json!({"user": user, "type": "notification", "id": id, "category": s("category"), "title": s("title"), "link": s("link")}).to_string();
        // The list on the page stays correct without this message; it only makes it appear at once.
        if let Err(e) = redis::cmd("PUBLISH").arg("erp:live").arg(message).query_async::<i64>(&mut redis).await { tracing::warn!(error = ?e, "live message not sent"); }
        if want["email"] == json!(true) { mail::queue_secret(app, org, &email, "notification", json!({"name": name, "reference": s("title"), "link": format!("{}{}", app.cfg.public_url, s("link"))})).await.map_err(plain)?; }
    }
    Ok(())
}
/// Brings messages from every worker to the browsers connected to this server.
pub async fn relay(app: App) {
    loop {
        let run = async {
            let mut ps = redis::Client::open(app.cfg.redis_url.as_str())?.get_async_pubsub().await?;
            ps.subscribe("erp:live").await?;
            let mut stream = ps.on_message();
            while let Some(m) = stream.next().await {
                let text: String = m.get_payload()?;
                if let Some(u) = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["user"].as_str().and_then(|u| u.parse().ok())) { let _ = app.live.send((u, text)); }
            }
            anyhow::Ok(())
        };
        if let Err(e) = run.await { tracing::warn!(error = ?e, "live messages interrupted"); }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

// ---- scheduled work ----
struct Alert { org: Uuid, branch: Option<Uuid>, title: String, link: String, key: String }
/// Every query returns org, branch, title, link and a key that is the same until the situation changes.
async fn alerts(app: &App, event: &str, category: &str, permission: Option<&str>, sql: &'static str) -> anyhow::Result<()> {
    let found: Vec<(Uuid, Option<Uuid>, String, String, String, Option<Uuid>)> = sqlx::query_as(sql).fetch_all(&app.sys).await?;
    for (org, branch, title, link, key, user) in found {
        let a = Alert { org, branch, title, link, key };
        let mut tx = app.tx(a.org).await.map_err(plain)?;
        notify(&mut tx, a.org, Notice { event, category, title: a.title, link: a.link, permission: if user.is_some() { None } else { permission }, users: user.into_iter().collect(), branch: a.branch, key: a.key }).await.map_err(plain)?;
        tx.commit().await?;
    }
    Ok(())
}
pub async fn scheduled(app: &App, name: &str) -> anyhow::Result<()> {
    match name {
        "expiry_alerts" => {
            // One message per threshold: 180, 90, 30, 7 days before, and once after.
            alerts(app, "passport_expiry", "passports", Some("passport.view"), "select org_id, branch_id, 'Passport ' || number || case when expires_on < current_date then ' has expired' else ' expires on ' || expires_on end, '/app/passports/' || id, 'passport-expiry:' || id || ':' || expires_on || ':' || b, null::uuid from (select *, case when expires_on < current_date then 0 when expires_on <= current_date + 7 then 7 when expires_on <= current_date + 30 then 30 when expires_on <= current_date + 90 then 90 else 180 end as b from passports where archived_at is null and expires_on between current_date - 30 and current_date + 180) p").await?;
            alerts(app, "approval_expiry", "compliance", Some("demand.view"), "select d.org_id, d.branch_id, 'Approval ' || g.lt_number || ' for ' || d.number || case when g.valid_until < current_date then ' has expired' else ' ends on ' || g.valid_until end, '/app/r/demands/' || d.id, 'approval-expiry:' || g.id || ':' || case when g.valid_until < current_date then 0 when g.valid_until <= current_date + 7 then 7 else 30 end, null::uuid from demand_approvals g join demands d on d.id = g.demand_id where g.status = 'approved' and d.status not in ('closed','completed','cancelled') and g.valid_until between current_date - 30 and current_date + 30").await?;
            alerts(app, "medical_expiry", "recruitment", Some("medical.view"), "select m.org_id, m.branch_id, 'Medical result ' || coalesce(m.number, '') || ' ends on ' || m.expires_on, '/app/r/medicals/' || m.id, 'medical-expiry:' || m.id || ':' || case when m.expires_on <= current_date + 7 then 7 else 30 end, null::uuid from medicals m join applications a on a.id = m.application_id where m.status = 'fit' and a.stage_kind in ('start','normal','selected') and m.expires_on between current_date and current_date + 30").await?;
            alerts(app, "visa_expiry", "recruitment", Some("visa.view"), "select v.org_id, v.branch_id, 'Visa ' || coalesce(v.number, '') || ' ends on ' || v.expires_on, '/app/r/visas/' || v.id, 'visa-expiry:' || v.id || ':' || case when v.expires_on <= current_date + 7 then 7 else 30 end, null::uuid from visas v join applications a on a.id = v.application_id where v.status = 'approved' and a.stage_kind in ('start','normal','selected') and v.expires_on between current_date and current_date + 30").await?;
            alerts(app, "document_expiry", "documents", Some("document.view"), "select d.org_id, d.branch_id, d.title || ' ends on ' || d.expires_on, '/app/documents?id=' || d.id, 'document-expiry:' || d.id || ':' || case when d.expires_on <= current_date + 7 then 7 else 30 end, null::uuid from documents d where d.archived_at is null and d.classification <> 'highly_confidential' and d.expires_on between current_date and current_date + 30").await
        }
        "overdue_alerts" => {
            alerts(app, "passport_overdue", "passports", Some("passport.dispatch"), "select d.org_id, d.branch_id, 'Passport ' || p.number || ' should have been back on ' || d.expected_return_on, '/app/passports/' || p.id, 'dispatch-overdue:' || d.id || ':' || (current_date - d.expected_return_on) / 7, null::uuid from passport_dispatches d join passports p on p.id = d.passport_id where d.status = 'sent' and d.expected_return_on < current_date").await?;
            alerts(app, "task_overdue", "tasks", None, "select t.org_id, t.branch_id, 'Overdue: ' || t.title, '/app/r/tasks/' || t.id, 'task-overdue:' || t.id || ':' || t.due_on, t.assigned_to from tasks t where t.status in ('open','in_progress') and t.archived_at is null and t.assigned_to is not null and t.due_on < current_date").await?;
            alerts(app, "invoice_overdue", "finance", Some("accounting.invoice.create"), "select i.org_id, i.branch_id, 'Invoice ' || i.number || ' was due on ' || i.due_on, '/app/accounting/invoices/' || i.id, 'invoice-overdue:' || i.id || ':' || case when i.due_on < current_date - 30 then 30 else 1 end, null::uuid from invoices i where i.status = 'posted' and i.kind = 'sales' and i.settled < i.total and i.due_on < current_date").await
        }
        "stage_deadlines" => alerts(app, "stage_overdue", "recruitment", Some("application.move"), "select a.org_id, a.branch_id, a.number || ' has been in the stage ' || replace(a.stage, '_', ' ') || ' too long', '/app/pipeline/' || a.id, 'stage-overdue:' || a.id || ':' || extract(epoch from a.stage_since)::bigint, a.assigned_to from applications a where a.stage_kind in ('start','normal','selected') and a.stage_due_at < now()").await,
        "appointment_reminders" => {
            alerts(app, "interview_soon", "recruitment", Some("interview.view"), "select i.org_id, i.branch_id, 'Interview at ' || to_char(i.starts_at at time zone 'Asia/Kathmandu', 'YYYY-MM-DD HH24:MI'), '/app/r/interviews/' || i.id, 'interview:' || i.id || ':' || extract(epoch from i.starts_at)::bigint, i.assigned_to from interviews i where i.status = 'scheduled' and i.archived_at is null and i.starts_at between now() and now() + interval '24 hours'").await?;
            alerts(app, "interview_soon", "recruitment", None, "select i.org_id, i.branch_id, 'Your interview is at ' || to_char(i.starts_at at time zone 'Asia/Kathmandu', 'YYYY-MM-DD HH24:MI'), '/portal/appointments', 'interview-candidate:' || i.id || ':' || extract(epoch from i.starts_at)::bigint, c.user_id from interviews i join applications a on a.id = i.application_id join candidates c on c.id = a.candidate_id where i.status = 'scheduled' and i.archived_at is null and c.user_id is not null and i.starts_at between now() and now() + interval '24 hours'").await?;
            alerts(app, "appointment_soon", "recruitment", None, "select t.org_id, t.branch_id, t.title || ' at ' || to_char(t.starts_at at time zone 'Asia/Kathmandu', 'YYYY-MM-DD HH24:MI'), '/portal/appointments', 'appointment:' || t.id || ':' || extract(epoch from t.starts_at)::bigint, c.user_id from appointments t join candidates c on c.id = t.candidate_id where t.visible_to_candidate and t.archived_at is null and coalesce(t.status, '') not in ('cancelled','done') and c.user_id is not null and t.starts_at between now() and now() + interval '24 hours'").await?;
            alerts(app, "departure_soon", "recruitment", Some("travel.view"), "select t.org_id, t.branch_id, 'Departure at ' || to_char(t.departs_at at time zone 'Asia/Kathmandu', 'YYYY-MM-DD HH24:MI'), '/app/r/travels/' || t.id, 'departure:' || t.id || ':' || extract(epoch from t.departs_at)::bigint, null::uuid from travels t where t.archived_at is null and t.status not in ('departed','arrived','cancelled') and t.departs_at between now() and now() + interval '24 hours'").await
        }
        "mailbox_sync" => {
            sqlx::query("insert into jobs (org_id, kind, payload, dedupe_key, max_attempts) select org_id, 'mailbox_sync', jsonb_build_object('id', id), 'mailbox:' || id || ':' || to_char(now(), 'YYYYMMDDHH24MI'), 2 from mailboxes where status = 'connected' on conflict (dedupe_key) do nothing").execute(&app.sys).await?;
            Ok(())
        }
        "ledger_check" => ledger_check(app).await,
        "storage_check" => storage_check(app).await,
        "cleanup" => cleanup(app).await,
        n => anyhow::bail!("unknown schedule {n}"),
    }
}
/// The database already refuses these situations. This finds damage from outside, such as a manual change.
pub async fn ledger_check(app: &App) -> anyhow::Result<()> {
    let bad: Vec<(Uuid, String)> = sqlx::query_as("select v.org_id, coalesce(v.number, v.id::text) from vouchers v join voucher_lines l on l.voucher_id = v.id where v.status = 'posted' group by v.id having sum(l.debit) <> sum(l.credit) or sum(l.debit) <> v.total
      union all select i.org_id, i.number from invoices i left join settlement_allocations x on x.invoice_id = i.id left join settlements s on s.id = x.settlement_id and s.status = 'posted' where i.status = 'posted' and i.kind in ('sales','purchase') group by i.id having i.settled <> coalesce(sum(x.amount) filter (where s.id is not null), 0) + (select coalesce(sum(n.settled), 0) from invoices n where n.corrects_id = i.id and n.status = 'posted')").fetch_all(&app.sys).await?;
    for (org, n) in &bad {
        let mut tx = app.tx(*org).await.map_err(plain)?;
        notify(&mut tx, *org, Notice { event: "ledger_mismatch", category: "security", title: format!("The ledger check found a problem with {n}"), link: "/app/accounting/vouchers".into(), permission: Some("accounting.period.close"), users: vec![], branch: None, key: format!("ledger:{n}:{}", Utc::now().date_naive()) }).await.map_err(plain)?;
        tx.commit().await?;
    }
    if bad.is_empty() { Ok(()) } else { anyhow::bail!("{} ledger entries do not agree", bad.len()) }
}
pub async fn storage_check(app: &App) -> anyhow::Result<()> {
    let files: Vec<(Uuid, Uuid, Uuid, String, Vec<u8>)> = sqlx::query_as("select id, org_id, provider_id, storage_key, sha256 from document_versions where erased_at is null order by random() limit 200").fetch_all(&app.sys).await?;
    let mut wrong = 0;
    for (id, org, provider, key, sum) in files {
        let data = match storage::provider(app, org, provider).await { Ok(s) => s.download(&key).await, Err(e) => Err(plain(e)) };
        if !data.as_ref().is_ok_and(|d| crate::crypto::sha256(d) == sum) { wrong += 1; tracing::error!(version = %id, "a stored file is missing or damaged"); }
    }
    if wrong == 0 { Ok(()) } else { anyhow::bail!("{wrong} stored files are missing or damaged") }
}
async fn cleanup(app: &App) -> anyhow::Result<()> {
    for sql in ["delete from drafts where updated_at < now() - interval '14 days'", "delete from sessions where expires_at < now() - interval '30 days' or revoked_at < now() - interval '30 days'", "delete from auth_challenges where expires_at < now() - interval '1 day'", "delete from auth_tokens where expires_at < now() - interval '30 days'", "delete from idempotency_keys where created_at < now() - interval '7 days'", "delete from jobs where status = 'done' and finished_at < now() - interval '30 days'", "delete from notifications where read_at < now() - interval '180 days'", "delete from login_events where at < now() - interval '400 days'"] { sqlx::query(sql).execute(&app.sys).await?; }
    let old: Vec<(Uuid, Uuid, Option<String>, Option<Uuid>)> = sqlx::query_as("select id, org_id, storage_key, provider_id from exports where expires_at < now()").fetch_all(&app.sys).await?;
    for (id, org, key, place) in old {
        if let (Some(k), Some(p)) = (key, place) { storage::provider(app, org, p).await.map_err(plain)?.delete(&k).await?; }
        sqlx::query("delete from exports where id = $1").bind(id).execute(&app.sys).await?;
    }
    Ok(())
}

// ---- administration ----
#[derive(Deserialize)]
struct ListQ { status: Option<String>, kind: Option<String>, #[serde(default)] page: i64 }
async fn list(State(app): State<App>, a: Auth, Query(q): Query<ListQ>) -> Result<Json<Value>> {
    a.require("job.view")?;
    let page = q.page.clamp(1, 10_000);
    let mut tx = app.sys.begin().await?;
    // Payloads can carry titles of records the administrator may not see, so they are left out.
    let items = rows!(&mut tx, "select id, kind, status, attempts, max_attempts, run_at, started_at, finished_at, duration_ms, error, created_at from jobs where (org_id = $1 or org_id is null) and ($2::text is null or status = $2) and ($3::text is null or kind = $3) order by created_at desc limit 50 offset $4", a.org, &q.status, &q.kind, (page - 1) * 50)?;
    let counts = rows!(&mut tx, "select status, count(*) as count from jobs where org_id = $1 or org_id is null group by 1", a.org)?;
    let total = sqlx::query_scalar::<_, i64>("select count(*) from jobs where (org_id = $1 or org_id is null) and ($2::text is null or status = $2) and ($3::text is null or kind = $3)").bind(a.org).bind(&q.status).bind(&q.kind).fetch_one(&mut *tx).await?;
    Ok(Json(json!({"items": items, "counts": counts, "total": total, "page": page, "pageSize": 50})))
}
async fn retry(State(app): State<App>, a: Auth, Path(id): Path<Uuid>) -> Result<StatusCode> {
    a.require("job.manage")?;
    let n = sqlx::query("update jobs set status = 'queued', attempts = 0, run_at = now(), error = null where id = $1 and (org_id = $2 or org_id is null) and status in ('failed','dead')").bind(id).bind(a.org).execute(&app.sys).await?.rows_affected();
    if n == 0 { return conflict("Only a failed job can be repeated"); }
    let mut tx = app.tx(a.org).await?;
    audit(&mut tx, &a, "job.retry", "jobs", Some(id), json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn schedules(State(app): State<App>, a: Auth) -> Result<Json<Value>> {
    a.require("job.view")?;
    let mut tx = app.sys.begin().await?;
    Ok(Json(json!({"items": rows!(&mut tx, "select s.*, (select status from jobs j where j.kind = 'scheduled:' || s.name order by created_at desc limit 1) as last_status, (select error from jobs j where j.kind = 'scheduled:' || s.name order by created_at desc limit 1) as last_error from schedules s order by s.name")?, "canManage": a.is_super})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change { cron: String, enabled: bool }
/// Schedules serve every organization on this server, so only a super administrator changes them.
async fn change(State(app): State<App>, a: Auth, Path(name): Path<String>, Json(b): Json<Change>) -> Result<StatusCode> {
    if !a.is_super { return Err(Error::Denied("super-administrator".into())); }
    if b.cron.split_whitespace().count() != 5 { return field("cron", "Enter five fields: minute, hour, day, month, weekday"); }
    let Ok(next) = next_run(&b.cron) else { return field("cron", "This is not a valid schedule") };
    let n = sqlx::query("update schedules set cron = $2, enabled = $3, next_run_at = $4 where name = $1").bind(&name).bind(b.cron.trim()).bind(b.enabled).bind(next).execute(&app.sys).await?.rows_affected();
    if n == 0 { return Err(Error::NotFound); }
    let mut tx = app.tx(a.org).await?;
    audit(&mut tx, &a, "schedule.update", "schedules", None, json!({"name": name, "cron": b.cron, "enabled": b.enabled})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn run_now(State(app): State<App>, a: Auth, Path(name): Path<String>) -> Result<StatusCode> {
    a.require("job.manage")?;
    if !setup::SCHEDULES.iter().any(|s| s.0 == name) { return Err(Error::NotFound); }
    app.limit(&format!("run-now:{name}"), 5, 300).await?;
    sqlx::query("insert into jobs (kind, max_attempts) values ($1, 1)").bind(format!("scheduled:{name}")).execute(&app.sys).await?;
    let mut tx = app.tx(a.org).await?;
    audit(&mut tx, &a, "schedule.run", "schedules", None, json!({"name": name})).await?;
    tx.commit().await?;
    Ok(StatusCode::ACCEPTED)
}

// ---- notification centre ----
pub const CATEGORIES: &[&str] = &["passports", "recruitment", "compliance", "documents", "finance", "tasks", "system", "security"];
#[derive(Deserialize)]
struct NoteQ { #[serde(default)] unread: bool, #[serde(default)] archived: bool, category: Option<String>, before: Option<DateTime<Utc>> }
async fn notifications(State(app): State<App>, Anyone(a): Anyone, Query(q): Query<NoteQ>) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let items = rows!(&mut tx, "select id, category, priority, title, body, link, read_at, archived_at, created_at from notifications where user_id = $1 and (archived_at is not null) = $5 and (not $2 or read_at is null) and ($3::text is null or category = $3) and ($4::timestamptz is null or created_at < $4) order by created_at desc limit 40", a.user, q.unread, &q.category, q.before, q.archived)?;
    let unread: i64 = sqlx::query_scalar("select count(*) from notifications where user_id = $1 and read_at is null and archived_at is null").bind(a.user).fetch_one(&mut *tx).await?;
    Ok(Json(json!({"items": items, "unread": unread})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read { #[serde(default)] ids: Vec<Uuid>, #[serde(default)] all: bool, #[serde(default = "yes")] read: bool, /// Puts away, or takes back, instead of marking as read.
    #[serde(default)] archive: Option<bool> }
fn yes() -> bool { true }
async fn read(State(app): State<App>, Anyone(a): Anyone, Json(b): Json<Read>) -> Result<StatusCode> {
    if b.ids.len() > 200 { return bad("Choose at most 200 notifications"); }
    let mut tx = app.tx(a.org).await?;
    sqlx::query("update notifications set read_at = case when $4 then coalesce(read_at, now()) end where user_id = $1 and ($2 or id = any($3))").bind(a.user).bind(b.all).bind(&b.ids).bind(b.read).execute(&mut *tx).await?;
    if let Some(put_away) = b.archive { sqlx::query("update notifications set archived_at = case when $4 then coalesce(archived_at, now()) end where user_id = $1 and ($2 and read_at is not null or id = any($3))").bind(a.user).bind(b.all && put_away).bind(&b.ids).bind(put_away).execute(&mut *tx).await?; }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn prefs(State(app): State<App>, Anyone(a): Anyone) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let p: Value = sqlx::query_scalar("select coalesce(prefs->'notifications', '{}') from users where id = $1").bind(a.user).fetch_one(&mut *tx).await?;
    Ok(Json(json!({"categories": CATEGORIES, "preferences": p, "emailAvailable": mail::configured(&app, a.org).await?})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Want { app: bool, email: bool }
async fn save_prefs(State(app): State<App>, Anyone(a): Anyone, Json(b): Json<HashMap<String, Want>>) -> Result<StatusCode> {
    if b.keys().any(|k| !CATEGORIES.contains(&k.as_str())) { return bad("This category does not exist"); }
    let v: Value = b.iter().map(|(k, w)| (k.clone(), json!({"app": w.app || k == "security", "email": w.email}))).collect::<serde_json::Map<_, _>>().into();
    let mut tx = app.tx(a.org).await?;
    sqlx::query("update users set prefs = jsonb_set(prefs, '{notifications}', $2), updated_at = now() where id = $1").bind(a.user).bind(v).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Text for reading aloud. Counts only: no names, numbers of documents, codes or amounts.
async fn digest(State(app): State<App>, Anyone(a): Anyone) -> Result<Json<Value>> {
    let mut tx = app.tx(a.org).await?;
    let counts: Vec<(String, i64)> = sqlx::query_as("select category, count(*) from notifications where user_id = $1 and read_at is null and archived_at is null group by 1 order by 2 desc").bind(a.user).fetch_all(&mut *tx).await?;
    let (due, late): (i64, i64) = sqlx::query_as("select count(*) filter (where due_on = current_date), count(*) filter (where due_on < current_date) from tasks where assigned_to = $1 and status in ('open','in_progress') and archived_at is null").bind(a.user).fetch_one(&mut *tx).await?;
    let many = |n: i64, one: &str, more: &str| if n == 1 { format!("one {one}") } else { format!("{n} {more}") };
    let total: i64 = counts.iter().map(|c| c.1).sum();
    let mut text = if total == 0 { "You have no unread notifications.".to_string() } else { format!("You have {}: {}.", many(total, "unread notification", "unread notifications"), counts.iter().map(|(c, n)| format!("{n} about {c}")).collect::<Vec<_>>().join(", ")) };
    if due > 0 { text += &format!(" You have {} due today.", many(due, "task", "tasks")); }
    if late > 0 { text += &format!(" {} overdue.", if late == 1 { "One task is".into() } else { format!("{late} tasks are") }); }
    Ok(Json(json!({"text": text})))
}
/// The stream ends after ten minutes. The browser connects again, which checks the session again.
async fn events(State(app): State<App>, Anyone(a): Anyone) -> Sse<impl futures::Stream<Item = std::result::Result<Event, std::convert::Infallible>>> {
    let me = a.user;
    let live = tokio_stream::wrappers::BroadcastStream::new(app.live.subscribe()).filter_map(move |m| async move { m.ok().filter(|(u, _)| *u == me).map(|(_, t)| Ok(Event::default().event("notification").data(t))) });
    let hello = futures::stream::once(async { Ok(Event::default().event("ready").data("{}")) });
    Sse::new(hello.chain(live).take_until(tokio::time::sleep(Duration::from_secs(600)))).keep_alive(KeepAlive::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedules_run_in_nepal_time() {
        let n = next_run("0 7 * * *").unwrap();
        assert_eq!(n.format("%H:%M").to_string(), "01:15");
        assert!(n > Utc::now() && next_run("nonsense").is_err());
    }
}
