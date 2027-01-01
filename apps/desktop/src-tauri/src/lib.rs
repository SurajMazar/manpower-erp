//! A window for the office server, with what a browser tab cannot do: a tray icon, system notifications,
//! a number on the icon, links that open the app, and updates. It holds no secrets and no copy of any data.
mod address;

use std::{fs, path::PathBuf, sync::Mutex};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, ipc::CapabilityBuilder, menu::{Menu, MenuItem, PredefinedMenuItem, Submenu}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}, webview::{DownloadEvent, NewWindowResponse}};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;
use url::Url;

type Any<T = ()> = Result<T, Box<dyn std::error::Error>>;
#[derive(Serialize, Deserialize)]
struct Saved { office: Url }
#[derive(Default)]
struct Office(Mutex<Option<Url>>);
impl Office { fn get(&self) -> Option<Url> { self.0.lock().ok().and_then(|o| o.clone()) } }

fn file(app: &AppHandle) -> Any<PathBuf> { let d = app.path().app_config_dir()?; fs::create_dir_all(&d)?; Ok(d.join("office.json")) }
fn stored(app: &AppHandle) -> Option<Url> {
    let s: Saved = serde_json::from_str(&fs::read_to_string(file(app).ok()?).ok()?).ok()?;
    // The file could have been changed by hand, so it goes through the same check.
    address::parse_office(s.office.as_str()).ok()
}

/// What pages from the office may ask of this computer: show a notice, set the number on the icon, print.
/// They cannot read files, start programs or reach any other command.
fn office_capability(app: &AppHandle, office: &Url) -> Any {
    app.add_capability(CapabilityBuilder::new(format!("office-{}", office.origin().ascii_serialization().replace(|c: char| !c.is_ascii_alphanumeric(), "-")))
        .local(false).remote(format!("{}/*", office.origin().ascii_serialization())).window("main")
        .permission("allow-notify").permission("allow-unread").permission("core:webview:allow-print"))?;
    Ok(())
}

#[tauri::command]
fn office(state: State<'_, Office>) -> Option<String> { state.get().map(|u| u.origin().ascii_serialization()) }

#[tauri::command]
fn connect(app: AppHandle, window: WebviewWindow, state: State<'_, Office>, address: String) -> Result<(), String> {
    let u = address::parse_office(&address)?;
    let fail = |e: Box<dyn std::error::Error>| { eprintln!("connect: {e}"); "The address could not be saved".to_string() };
    fs::write(file(&app).map_err(fail)?, serde_json::to_string(&Saved { office: u.clone() }).map_err(|e| fail(e.into()))?).map_err(|e| fail(e.into()))?;
    office_capability(&app, &u).map_err(fail)?;
    if let Ok(mut o) = state.0.lock() { *o = Some(u.clone()); }
    window.navigate(u.join("/app").map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[tauri::command]
fn notify(app: AppHandle, title: String) -> Result<(), String> {
    // Only the title: the server writes it without passport numbers or codes, because it can appear on a lock screen.
    let title: String = title.chars().filter(|c| !c.is_control()).take(180).collect();
    app.notification().builder().title(app.package_info().name.clone()).body(title).show().map_err(|e| e.to_string())
}

#[tauri::command]
fn unread(app: AppHandle, window: WebviewWindow, count: u32) {
    let _ = window.set_badge_count((count > 0).then_some(i64::from(count)));
    if let Some(t) = app.tray_by_id("main") { let _ = t.set_tooltip(Some(if count > 0 { format!("{}: {count} unread", app.package_info().name) } else { app.package_info().name.clone() })); }
}

fn show(app: &AppHandle) { if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus(); } }
fn go(app: &AppHandle, path: &str) { if let (Some(w), Some(u)) = (app.get_webview_window("main"), app.state::<Office>().get().and_then(|o| o.join(path).ok())) { let _ = w.navigate(u); } show(app); }
fn follow(app: &AppHandle, links: &[Url]) {
    let Some(o) = app.state::<Office>().get() else { return show(app) };
    if let (Some(to), Some(w)) = (links.iter().find_map(|l| address::from_link(&o, l)), app.get_webview_window("main")) { let _ = w.navigate(to); }
    show(app);
}
fn change_office(app: &AppHandle) {
    let (app, name) = (app.clone(), app.state::<Office>().get().map(|o| o.origin().ascii_serialization()).unwrap_or_default());
    app.clone().dialog().message(format!("This window is connected to {name}. Connect it to another office?")).title("Change the office").buttons(MessageDialogButtons::OkCancelCustom("Change".into(), "Cancel".into())).show(move |yes| {
        if yes && let Some(w) = app.get_webview_window("main") {
            // Signs out here: the session of the old office is not left behind.
            let _ = w.clear_all_browsing_data();
            if let Ok(f) = file(&app) { let _ = fs::remove_file(f); }
            if let Ok(mut o) = app.state::<Office>().0.lock() { *o = None; }
            let _ = w.navigate(local()); show(&app);
        }
    });
}
fn local() -> Url { Url::parse(if cfg!(windows) { "http://tauri.localhost/index.html" } else { "tauri://localhost/index.html" }).expect("a fixed address") }
fn is_local(u: &Url) -> bool { (u.scheme() == "tauri" && u.host_str() == Some("localhost")) || (cfg!(windows) && u.scheme() == "http" && u.host_str() == Some("tauri.localhost")) }

fn window(app: &AppHandle) -> Any {
    let (a, b, c) = (app.clone(), app.clone(), app.clone());
    let start = match app.state::<Office>().get() { Some(o) => WebviewUrl::External(o.join("/app")?), None => WebviewUrl::App("index.html".into()) };
    WebviewWindowBuilder::new(app, "main", start).title(app.package_info().name.clone()).inner_size(1320.0, 860.0).min_inner_size(390.0, 560.0)
        .on_navigation(move |u| {
            if is_local(u) || u.as_str() == "about:blank" || address::same_office(a.state::<Office>().get().as_ref(), u) { return true; }
            if ["https", "mailto", "tel"].contains(&u.scheme()) { let _ = a.opener().open_url(u.as_str(), None::<&str>); }
            false
        })
        .on_new_window(move |u, _| {
            // Documents open in a second window of the same office. Everything else belongs in the browser.
            if u.as_str() == "about:blank" || address::same_office(b.state::<Office>().get().as_ref(), &u) { return NewWindowResponse::Allow; }
            if u.scheme() == "https" { let _ = b.opener().open_url(u.as_str(), None::<&str>); }
            NewWindowResponse::Deny
        })
        .on_download(move |_, e| {
            match e {
                DownloadEvent::Requested { url, destination } => {
                    if url.scheme() != "blob" && !address::same_office(c.state::<Office>().get().as_ref(), &url) { return false; }
                    let Ok(dir) = c.path().download_dir() else { return false };
                    let name = address::file_name(&destination.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    let (stem, ext) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(s, e)| (s, format!(".{e}")));
                    // Never replaces a file that is already there.
                    *destination = (0..1000).map(|i| dir.join(if i == 0 { name.clone() } else { format!("{stem} ({i}){ext}") })).find(|p| !p.exists()).unwrap_or_else(|| dir.join(&name));
                }
                DownloadEvent::Finished { success, .. } => { let _ = c.notification().builder().title(c.package_info().name.clone()).body(if success { "The file is in your downloads folder" } else { "The download did not finish" }).show(); }
                _ => {}
            }
            true
        })
        .build()?;
    Ok(())
}

fn menus(app: &AppHandle) -> Any {
    let item = |id: &str, text: &str, key: Option<&str>| MenuItem::with_id(app, id, text, true, key);
    let menu = Menu::default(app)?;
    menu.append(&Submenu::with_items(app, "Office", true, &[&item("notes", "Notifications", None)?, &item("reload", "Load again", Some("CmdOrCtrl+R"))?, &PredefinedMenuItem::separator(app)?, &item("office", "Change the office…", None)?, &item("update", "Check for updates", None)?])?)?;
    app.set_menu(menu)?;
    let tray = Menu::with_items(app, &[&item("open", "Open", None)?, &item("notes", "Notifications", None)?, &PredefinedMenuItem::separator(app)?, &item("quit", "Quit", None)?])?;
    let mut t = TrayIconBuilder::with_id("main").menu(&tray).tooltip(app.package_info().name.clone()).show_menu_on_left_click(cfg!(target_os = "macos")).on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e && cfg!(windows) { show(t.app_handle()); }
    });
    if let Some(i) = app.default_window_icon() { t = t.icon(i.clone()); }
    t.build(app)?;
    app.on_menu_event(|app, e| match e.id().as_ref() {
        "open" => show(app), "notes" => go(app, "/app/notifications"), "quit" => app.exit(0), "office" => change_office(app),
        "reload" => { if let Some(w) = app.get_webview_window("main") { let _ = w.reload(); } }
        "update" => update(app, true), _ => {}
    });
    Ok(())
}

/// Updates exist only in builds that were made with a signing key and an address (docs/deployment.md).
fn update(app: &AppHandle, asked: bool) {
    let say = |app: &AppHandle, t: &str| { app.dialog().message(t).title("Updates").show(|_| {}); };
    if !app.config().plugins.0.contains_key("updater") { if asked { say(app, "This build does not update itself. Ask your administrator for the newest version."); } return; }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let found = match app.updater() { Ok(u) => u.check().await, Err(e) => Err(e) };
        match found {
            Ok(Some(u)) => {
                let (again, text) = (app.clone(), format!("Version {} is ready. Install it now? The app starts again afterwards.", u.version));
                app.dialog().message(text).title("Updates").buttons(MessageDialogButtons::OkCancelCustom("Install".into(), "Later".into())).show(move |yes| {
                    if yes { tauri::async_runtime::spawn(async move { match u.download_and_install(|_, _| {}, || {}).await { Ok(()) => again.restart(), Err(e) => { eprintln!("update: {e}"); again.dialog().message("The update could not be installed").title("Updates").show(|_| {}); } } }); }
                });
            }
            Ok(None) => if asked { say(&app, "You have the newest version."); },
            Err(e) => { eprintln!("update: {e}"); if asked { say(&app, "The update server did not answer."); } }
        }
    });
}

pub fn run() {
    let mut b = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_deep_link::init()).plugin(tauri_plugin_notification::init()).plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::default().build());
    let context = tauri::generate_context!();
    if context.config().plugins.0.contains_key("updater") { b = b.plugin(tauri_plugin_updater::Builder::new().build()); }
    b.manage(Office::default()).invoke_handler(tauri::generate_handler![connect, office, notify, unread])
        .setup(|app| {
            let h = app.handle().clone();
            if let Some(u) = stored(&h) { office_capability(&h, &u)?; if let Ok(mut o) = app.state::<Office>().0.lock() { *o = Some(u); } }
            window(&h)?; menus(&h)?;
            let l = h.clone(); app.deep_link().on_open_url(move |e| follow(&l, &e.urls()));
            if let Ok(Some(urls)) = app.deep_link().get_current() { follow(&h, &urls); }
            update(&h, false);
            Ok(())
        })
        // Closing the window keeps the app in the tray, so that notices still arrive. Quit ends it.
        .on_window_event(|w, e| if let WindowEvent::CloseRequested { api, .. } = e && w.label() == "main" { api.prevent_close(); let _ = w.hide(); })
        .build(context).expect("start the desktop app")
        .run(|_app, _e| {
            #[cfg(target_os = "macos")]
            if let RunEvent::Reopen { .. } = _e { show(_app); }
            #[cfg(not(target_os = "macos"))]
            let _ = std::mem::size_of::<RunEvent>();
        });
}
