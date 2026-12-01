// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod github;
mod i18n;
mod install;
mod license;
mod paths;
mod updater;

use futures_util::StreamExt;
use github::{CatalogPlugin, ReleaseInfo};
use install::InstalledInfo;
use license::LicenseInfo;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{Emitter, State};

const RELEASE_CACHE_TTL: Duration = Duration::from_secs(10 * 60);

struct AppState {
    client: reqwest::Client,
    catalog: Mutex<Option<(github::Catalog, bool)>>,
    releases: Mutex<HashMap<String, (Instant, Result<ReleaseInfo, String>)>>,
    busy: AtomicBool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default = "yes")]
    install_apps: bool,
    #[serde(default = "english")]
    language: String,
}
fn english() -> String {
    "en".into()
}
fn yes() -> bool {
    true
}
impl Default for Settings {
    fn default() -> Self {
        Settings { install_apps: true, language: english() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Profile {
    holder: String,
    email: String,
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(name: &str) -> T {
    std::fs::read_to_string(paths::data_dir().join(name))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(name: &str, v: &T) -> Result<(), String> {
    std::fs::create_dir_all(paths::data_dir()).map_err(|e| e.to_string())?;
    let s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    std::fs::write(paths::data_dir().join(name), s).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginView {
    #[serde(flatten)]
    meta: CatalogPlugin,
    latest: Option<ReleaseInfo>,
    error: Option<String>,
    installed: Option<InstalledInfo>,
    license: Option<LicenseInfo>,
    update_available: bool,
    supported: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Overview {
    app_version: String,
    platform: String,
    catalog_online: bool,
    plugins: Vec<PluginView>,
    manager_update: Option<ReleaseInfo>,
    profile: Profile,
    settings: Settings,
    licensing_available: bool,
    licenses_dir: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: String,
    stage: String,
    downloaded: u64,
    total: u64,
}

fn emit_progress(app: &tauri::AppHandle, id: &str, stage: &str, downloaded: u64, total: u64) {
    let _ = app.emit(
        "install-progress",
        Progress { id: id.to_string(), stage: stage.to_string(), downloaded, total },
    );
}

async fn catalog(state: &AppState, force: bool) -> (github::Catalog, bool) {
    if !force {
        let cached = { state.catalog.lock().unwrap().clone() };
        if let Some(c) = cached {
            return c;
        }
    }
    let c = github::load_catalog(&state.client).await;
    *state.catalog.lock().unwrap() = Some(c.clone());
    c
}

async fn release_for(state: &AppState, repo: &str, pattern: Option<&str>, force: bool) -> Result<ReleaseInfo, String> {
    let key = format!("{repo}|{}", pattern.unwrap_or(""));
    if !force {
        let cached = { state.releases.lock().unwrap().get(&key).cloned() };
        if let Some((t, r)) = cached {
            if t.elapsed() < RELEASE_CACHE_TTL {
                return r;
            }
        }
    }
    let r = github::latest_release(&state.client, repo, pattern).await;
    // keep a good cached answer if GitHub is temporarily unreachable / rate limited
    let mut cache = state.releases.lock().unwrap();
    if r.is_err() {
        if let Some((_, Ok(prev))) = cache.get(&key) {
            return Ok(prev.clone());
        }
    }
    cache.insert(key, (Instant::now(), r.clone()));
    r
}

fn installed_for(p: &CatalogPlugin, st: &install::InstalledState) -> Option<InstalledInfo> {
    if let Some(i) = st.plugins.get(&p.id) {
        // still on disk?
        if i.paths.iter().any(|x| std::path::Path::new(x).exists()) {
            return Some(i.clone());
        }
    }
    install::detect_existing(&p.bundles, &p.detect)
}

#[tauri::command]
async fn get_overview(state: State<'_, AppState>, force: bool) -> Result<Overview, String> {
    let (cat, online) = catalog(&state, force).await;
    let plat = paths::platform();
    let st = install::load_state();

    let mut plugins = Vec::new();
    for p in cat.plugins {
        let pattern = p.assets.get(plat).cloned();
        let supported = pattern.is_some();
        let (latest, error) = match release_for(&state, &p.repo, pattern.as_deref(), force).await {
            Ok(r) => {
                let err = if supported && r.asset_url.is_none() {
                    Some(i18n::t("no_asset"))
                } else {
                    None
                };
                (Some(r), err)
            }
            Err(e) => (None, Some(e)),
        };
        let installed = installed_for(&p, &st);
        let update_available = match (&installed, &latest) {
            (Some(i), Some(l)) if l.asset_url.is_some() => {
                i.version.is_empty() || github::cmp_versions(&l.version, &i.version) == std::cmp::Ordering::Greater
            }
            _ => false,
        };
        let license = license::load(&p.id);
        plugins.push(PluginView { meta: p, latest, error, installed, license, update_available, supported });
    }

    let manager_pattern = updater::asset_pattern();
    let app_version = env!("CARGO_PKG_VERSION").to_string();
    let manager_update = release_for(&state, github::MANAGER_REPO, manager_pattern, force)
        .await
        .ok()
        .filter(|r| github::cmp_versions(&r.version, &app_version) == std::cmp::Ordering::Greater);

    Ok(Overview {
        app_version,
        platform: plat.to_string(),
        catalog_online: online,
        plugins,
        manager_update,
        profile: read_json("profile.json"),
        settings: read_json("settings.json"),
        licensing_available: license::signing_available(),
        licenses_dir: paths::licenses_dir().to_string_lossy().to_string(),
    })
}

struct BusyGuard<'a>(&'a AtomicBool);
impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn acquire(state: &AppState) -> Result<BusyGuard<'_>, String> {
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err(i18n::t("busy"));
    }
    Ok(BusyGuard(&state.busy))
}

/// Streams `url` to `dest`, emitting "download" progress events for `id`.
async fn download(
    app: &tauri::AppHandle,
    client: &reqwest::Client,
    url: &str,
    dest: &std::path::Path,
    id: &str,
    size_hint: u64,
) -> Result<(), String> {
    emit_progress(app, id, "download", 0, size_hint);
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| i18n::tf("download_failed", &[&e]))?;
    if !resp.status().is_success() {
        return Err(i18n::tf("download_status", &[&resp.status().as_u16()]));
    }
    let total = resp.content_length().unwrap_or(size_hint);
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut stream = resp.bytes_stream();
    let (mut done, mut last) = (0u64, 0u64);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| i18n::tf("download_interrupted", &[&e]))?;
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        if done - last >= 512 * 1024 {
            last = done;
            emit_progress(app, id, "download", done, total);
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    emit_progress(app, id, "download", done, total);
    Ok(())
}

#[tauri::command]
async fn update_manager(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _guard = acquire(&state)?;
    let pattern = updater::asset_pattern().ok_or_else(|| i18n::t("not_for_system"))?;
    let rel = release_for(&state, github::MANAGER_REPO, Some(pattern), true).await?;
    let current = env!("CARGO_PKG_VERSION");
    if github::cmp_versions(&rel.version, current) != std::cmp::Ordering::Greater {
        return Err(i18n::t("upd_none"));
    }
    let url = rel.asset_url.clone().ok_or_else(|| i18n::t("no_asset"))?;
    let work = paths::work_dir().join("self-update");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let pkg = work.join(rel.asset_name.clone().unwrap_or_else(|| "update.bin".into()));

    download(&app, &state.client, &url, &pkg, "manager", rel.size).await?;
    emit_progress(&app, "manager", "install", 0, 0);

    let version = rel.version.clone();
    tauri::async_runtime::spawn_blocking(move || updater::apply(&pkg, &version, &work))
        .await
        .map_err(|e| i18n::tf("internal", &[&e]))??;

    emit_progress(&app, "manager", "done", 0, 0);
    updater::relaunch();
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn install_plugin(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> Result<InstalledInfo, String> {
    let _guard = acquire(&state)?;
    let (cat, _) = catalog(&state, false).await;
    let plugin = cat
        .plugins
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| i18n::t("not_in_catalog"))?;
    let pattern = plugin
        .assets
        .get(paths::platform())
        .cloned()
        .ok_or_else(|| i18n::t("not_for_system"))?;
    let rel = release_for(&state, &plugin.repo, Some(&pattern), true).await?;
    let url = rel.asset_url.clone().ok_or_else(|| i18n::t("no_asset"))?;

    // 1. download
    let work = paths::work_dir().join(&plugin.id);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let zip_path = work.join(rel.asset_name.clone().unwrap_or_else(|| "package.zip".into()));

    download(&app, &state.client, &url, &zip_path, &id, rel.size).await?;

    // 2. unpack + copy (blocking work off the async runtime)
    let settings: Settings = read_json("settings.json");
    let app2 = app.clone();
    let id2 = id.clone();
    let name = plugin.name.clone();
    let version = rel.version.clone();
    let plugin2 = plugin.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<InstalledInfo, String> {
        emit_progress(&app2, &id2, "extract", 0, 0);
        let extracted = work.join("x");
        install::extract_zip(&zip_path, &extracted)?;

        // Apps that carry their own installer (e.g. Alpha DJ Bud): run it as the current user.
        if plugin2.is_script() {
            let script_name = plugin2
                .script
                .get(paths::platform())
                .cloned()
                .ok_or_else(|| i18n::t("not_for_system"))?;
            let script = install::find_file(&extracted, &script_name)
                .ok_or_else(|| i18n::tf("no_script", &[&script_name]))?;
            emit_progress(&app2, &id2, "script", 0, 0);
            install::run_script(&script)?;
            let paths_found: Vec<String> = plugin2
                .detect
                .iter()
                .map(|d| install::expand_home(d))
                .filter(|p| p.exists())
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            let info = InstalledInfo {
                version: version.clone(),
                installed_at: install::now_secs(),
                paths: paths_found,
                managed: true,
            };
            let mut st = install::load_state();
            st.plugins.insert(id2.clone(), info.clone());
            install::save_state(&st)?;
            let _ = std::fs::remove_dir_all(&work);
            return Ok(info);
        }
        let mut found = Vec::new();
        install::scan(&extracted, &mut found);
        let plan = install::plan_copies(&found, &name, settings.install_apps);
        if plan.is_empty() {
            return Err(i18n::t("empty_package"));
        }

        emit_progress(&app2, &id2, "install", 0, 0);
        // old copies of the same plug-in in the per-user folders would appear twice in the DAW
        let dups = install::user_duplicates(&plan);
        // files from a previous version that the new package no longer contains
        let new_dests: Vec<String> = plan.iter().map(|(_, d)| d.to_string_lossy().to_string()).collect();
        let mut remove: Vec<std::path::PathBuf> = install::load_state()
            .plugins
            .get(&id2)
            .map(|i| {
                i.paths
                    .iter()
                    .filter(|p| !new_dests.contains(p))
                    .map(std::path::PathBuf::from)
                    .collect()
            })
            .unwrap_or_default();
        remove.extend(dups);
        remove.retain(|p| p.exists());

        let reason = i18n::tf("prompt_install", &[&name, &version]);
        install::run_privileged(&plan, &remove, &reason, &work)?;

        let info = InstalledInfo {
            version: version.clone(),
            installed_at: install::now_secs(),
            paths: new_dests,
            managed: true,
        };
        let mut st = install::load_state();
        st.plugins.insert(id2.clone(), info.clone());
        install::save_state(&st)?;
        let _ = std::fs::remove_dir_all(&work);
        Ok(info)
    })
    .await
    .map_err(|e| i18n::tf("internal", &[&e]))?;

    emit_progress(&app, &id, if result.is_ok() { "done" } else { "error" }, 0, 0);
    result
}

#[tauri::command]
async fn uninstall_plugin(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _guard = acquire(&state)?;
    let (cat, _) = catalog(&state, false).await;
    let plugin = cat.plugins.iter().find(|p| p.id == id).cloned().ok_or_else(|| i18n::t("not_in_catalog"))?;
    let st = install::load_state();
    let info = installed_for(&plugin, &st).ok_or_else(|| i18n::t("not_installed"))?;

    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if plugin.is_script() {
            // user-level app: remove only the paths the catalog declares (user data is kept)
            let allowed: Vec<std::path::PathBuf> = plugin.detect.iter().map(|d| install::expand_home(d)).collect();
            for p in info.paths.iter().map(std::path::PathBuf::from) {
                if allowed.contains(&p) && p.exists() {
                    let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
                    r.map_err(|e| i18n::tf("copy_failed", &[&e]))?;
                }
            }
            let mut st = install::load_state();
            st.plugins.remove(&id);
            return install::save_state(&st);
        }
        let mut remove: Vec<std::path::PathBuf> = info
            .paths
            .iter()
            .map(std::path::PathBuf::from)
            .filter(|p| p.exists())
            .collect();
        // empty "Alpha Audio\<name>" app folder on Windows
        let app_dir = paths::apps_root().join(&plugin.name);
        if cfg!(target_os = "windows") && app_dir.exists() {
            remove.push(app_dir);
        }
        let reason = i18n::tf("prompt_uninstall", &[&plugin.name]);
        if !remove.is_empty() {
            install::run_privileged(&[], &remove, &reason, &paths::work_dir())?;
        }
        let mut st = install::load_state();
        st.plugins.remove(&id);
        install::save_state(&st)
    })
    .await
    .map_err(|e| i18n::tf("internal", &[&e]))?
}

#[tauri::command]
async fn activate_license(
    state: State<'_, AppState>,
    id: String,
    holder: String,
    email: String,
) -> Result<LicenseInfo, String> {
    let (cat, _) = catalog(&state, false).await;
    let plugin = cat.plugins.iter().find(|p| p.id == id).ok_or_else(|| i18n::t("not_in_catalog"))?;
    let info = license::issue(&plugin.id, &plugin.name, &holder, &email)?;
    let _ = write_json("profile.json", &Profile { holder: holder.trim().into(), email: email.trim().to_lowercase() });
    Ok(info)
}

#[tauri::command]
fn remove_license(id: String) -> Result<(), String> {
    license::remove(&id)
}

#[tauri::command]
fn set_settings(settings: Settings) -> Result<(), String> {
    i18n::set_lang(&settings.language);
    write_json("settings.json", &settings)
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(i18n::t("bad_url"));
    }
    open_target(&url, false)
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    if !(paths::is_under_managed_root(&p) || p.starts_with(paths::licenses_dir()) || p == paths::licenses_dir()) {
        return Err(i18n::tf("path_not_allowed", &[&path]));
    }
    open_target(&path, p.exists() && p != paths::licenses_dir())
}

fn open_target(target: &str, reveal: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let r = {
        let mut c = std::process::Command::new("/usr/bin/open");
        if reveal {
            c.arg("-R");
        }
        c.arg(target).spawn()
    };
    #[cfg(target_os = "windows")]
    let r = {
        use std::os::windows::process::CommandExt;
        if reveal {
            std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{target}\"")).spawn()
        } else if target.starts_with("http") {
            std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", target]).spawn()
        } else {
            std::process::Command::new("explorer.exe").arg(target).spawn()
        }
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = {
        let _ = reveal;
        std::process::Command::new("xdg-open").arg(target).spawn()
    };
    r.map(|_| ()).map_err(|e| e.to_string())
}

fn main() {
    let settings: Settings = read_json("settings.json");
    i18n::set_lang(&settings.language);
    tauri::Builder::default()
        .manage(AppState {
            client: github::client(),
            catalog: Mutex::new(None),
            releases: Mutex::new(HashMap::new()),
            busy: AtomicBool::new(false),
        })
        .invoke_handler(tauri::generate_handler![
            get_overview,
            install_plugin,
            uninstall_plugin,
            activate_license,
            remove_license,
            set_settings,
            update_manager,
            open_url,
            reveal_path
        ])
        .run(tauri::generate_context!())
        .expect("error while running Alpha Plugin Manager");
}
