use std::sync::Mutex;
use std::time::Duration;

use naeroguard_core::{compile_all, CompileStats, Matcher};
use tauri::{Manager, State};
use tauri_plugin_http::reqwest;

/// Shared app state: the compiled DNS matcher, reloaded after every compile.
#[derive(Default)]
pub struct AppState {
    pub matcher: Mutex<Option<Matcher>>,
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
}

impl From<CompileStats> for StatsDto {
    fn from(s: CompileStats) -> Self {
        Self {
            dns_rules: s.dns_rules,
            browser_rules: s.browser_rules,
            skipped: s.skipped,
            safari_written: s.safari_written,
            safari_skipped: s.safari_skipped,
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
