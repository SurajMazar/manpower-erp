use erp_api::{config, ctx, engine, http, jobs, setup};
use anyhow::Result;
use std::net::SocketAddr;

const USAGE: &str = "usage: erp-api <command>\n  serve [--with-worker]   the API, optionally with background jobs in the same process\n  worker                  background jobs and the scheduler\n  migrate                 create or update the database schema\n  org-create <slug> <name> <email> <administrator>\n  demo-seed               fictional records, development only\n  check-ledger            verify every posted voucher\n  check-files             verify a sample of stored files\n  contracts               print field and permission definitions for the web app as JSON";

#[tokio::main]
async fn main() -> Result<()> {
    config::load_file();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map_or("", String::as_str);
    if command == "contracts" { println!("{}", serde_json::to_string_pretty(&engine::meta_json(&erp_domain::resources::all()))?); return Ok(()); }
    if !["serve", "worker", "migrate", "org-create", "demo-seed", "check-ledger", "check-files"].contains(&command) { eprintln!("{USAGE}"); std::process::exit(2); }
    let cfg = config::Config::from_env()?;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into());
    if cfg.production { tracing_subscriber::fmt().json().with_env_filter(filter).init(); } else { tracing_subscriber::fmt().with_env_filter(filter).init(); }
    if command == "migrate" { setup::migrate(&cfg).await?; println!("The database is up to date."); return Ok(()); }
    let app = ctx::App::connect(cfg).await?;
    let (stop, stopped) = tokio::sync::watch::channel(false);
    tokio::spawn(async move { shutdown().await; let _ = stop.send(true); });
    match command {
        "worker" => jobs::run_worker(app, stopped).await,
        "serve" => {
            let worker = args.iter().any(|a| a == "--with-worker").then(|| tokio::spawn(jobs::run_worker(app.clone(), stopped.clone())));
            tokio::spawn(jobs::relay(app.clone()));
            let listener = tokio::net::TcpListener::bind(&app.cfg.bind).await?;
            tracing::info!(address = app.cfg.bind, "the API is ready");
            let mut s = stopped.clone();
            axum::serve(listener, http::router(app).into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(async move { let _ = s.changed().await; }).await?;
            if let Some(w) = worker { w.await?; }
        }
        "org-create" => setup::org_create(&app, &args[1..]).await?,
        "demo-seed" => setup::demo_seed(&app).await?,
        "check-ledger" => { jobs::ledger_check(&app).await?; println!("Every posted voucher balances."); }
        _ => { jobs::storage_check(&app).await?; println!("The checked files are intact."); }
    }
    Ok(())
}
async fn shutdown() {
    let term = async { match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) { Ok(mut s) => { s.recv().await; } Err(_) => std::future::pending().await } };
    tokio::select! { _ = tokio::signal::ctrl_c() => {}, () = term => {} }
}
