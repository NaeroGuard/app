use std::sync::Mutex;
use std::time::Duration;

use naeroguard_core::{compile_all, CompileStats, Matcher};
use tauri::{Manager, State};
use tauri_plugin_http::reqwest;

/// Shared app state: the compiled DNS matcher, reloaded after every compile,
/// plus the extension-whitelist mirror kept in sync with `bridge_state.json`.
#[derive(Default)]
pub struct AppState {
    pub matcher: Mutex<Option<Matcher>>,
    pub whitelist: Mutex<Vec<String>>,
}

/// Serializable mirror of [`CompileStats`] for the IPC boundary.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsDto {
    pub dns_rules: usize,
    pub browser_rules: usize,
    pub skipped: usize,
    pub safari_written: usize,
    pub safari_skipped: usize,
    pub dnr_written: usize,
    pub dnr_skipped: usize,
    pub dnr_rulesets: usize,
    pub firefox_domains: usize,
    pub firefox_url_rules: usize,
}

impl From<CompileStats> for StatsDto {
    fn from(s: CompileStats) -> Self {
        Self {
            dns_rules: s.dns_rules,
            browser_rules: s.browser_rules,
            skipped: s.skipped,
            safari_written: s.safari_written,
            safari_skipped: s.safari_skipped,
            dnr_written: s.dnr_written,
            dnr_skipped: s.dnr_skipped,
            dnr_rulesets: s.dnr_rulesets,
            firefox_domains: s.firefox_domains,
            firefox_url_rules: s.firefox_url_rules,
        }
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileOutcome {
    pub stats: StatsDto,
    pub output_dir: String,
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(format!("NaeroGuard/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

/// Download every list URL, compile lists + custom rules into
/// `<app_data_dir>/blocklist/` (`dns_rules.bin`, `blocker_1..6.json`)
/// and reload the in-memory matcher.
#[tauri::command]
pub async fn update_filters(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    urls: Vec<String>,
    custom_rules: Vec<String>,
) -> Result<CompileOutcome, String> {
    let http = http_client()?;
    let mut texts = Vec::with_capacity(urls.len());
    for url in urls.iter().map(|u| u.trim()).filter(|u| !u.is_empty()) {
        let resp = http
            .get(url)
            .send()
            .await
            .map_err(|e| format!("{url}: {e}"))?
            .error_for_status()
            .map_err(|e| format!("{url}: {e}"))?;
        texts.push(resp.text().await.map_err(|e| format!("{url}: {e}"))?);
    }

    let out_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("blocklist");

    let stats = compile_all(&texts, &custom_rules, &out_dir).map_err(|e| e.to_string())?;

    let matcher = Matcher::open(out_dir.join("dns_rules.bin")).map_err(|e| e.to_string())?;
    *state.matcher.lock().map_err(|e| e.to_string())? = Some(matcher);

    Ok(CompileOutcome {
        stats: stats.into(),
        output_dir: out_dir.to_string_lossy().into_owned(),
    })
}

/// Check a domain against the compiled rules. Returns the matched rule
/// domain when blocked (allow/exception rules win), `None` otherwise.
#[tauri::command]
pub fn check_domain(
    state: State<'_, AppState>,
    domain: String,
) -> Result<Option<String>, String> {
    let guard = state.matcher.lock().map_err(|e| e.to_string())?;
    let matcher = guard.as_ref().ok_or("no compiled rules yet — run update_filters first")?;
    Ok(matcher.check_domain(domain.trim()))
}

/// Current extension whitelist (normalized hostnames).
#[tauri::command]
pub fn get_whitelist(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state
        .whitelist
        .lock()
        .map(|g| g.clone())
        .map_err(|e| e.to_string())
}

/// Persist the whitelist into the bridge state file (extension source of truth).
#[tauri::command]
pub fn set_whitelist(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    domains: Vec<String>,
) -> Result<Vec<String>, String> {
    let app_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let store = crate::bridge::WhitelistStore::open(&app_data);
    let saved = store.set(domains, "app");
    *state.whitelist.lock().map_err(|e| e.to_string())? = saved.clone();
    Ok(saved)
}

/// Detected browsers + pattern-scan suggestions for the UI.
#[tauri::command]
pub fn detect_browsers() -> Result<Vec<crate::bridge::BrowserCandidate>, String> {
    Ok(crate::bridge::detect_browsers())
}

/// Detected well-known browser NativeMessagingHosts dirs (auto-covered on start).
#[tauri::command]
pub fn list_well_known_host_paths() -> Result<Vec<String>, String> {
    Ok(crate::bridge::list_well_known_host_paths())
}

/// User-added native-messaging target dirs (beyond the well-known browsers).
#[tauri::command]
pub fn list_custom_host_paths() -> Result<Vec<String>, String> {
    Ok(crate::bridge::list_custom_host_paths()
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect())
}

/// Install the bridge host into a user-chosen browser profile directory.
#[tauri::command]
pub fn add_custom_host_path(path: String) -> Result<String, String> {
    let dir = std::path::PathBuf::from(path.trim());
    if dir.as_os_str().is_empty() {
        return Err("Pfad darf nicht leer sein".into());
    }
    crate::bridge::add_custom_host_path(&dir)
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| e.to_string())
}

/// Remove the bridge host from a user-chosen directory.
#[tauri::command]
pub fn remove_custom_host_path(path: String) -> Result<(), String> {
    let dir = std::path::PathBuf::from(path.trim());
    crate::bridge::remove_custom_host_path(&dir).map_err(|e| e.to_string())
}
