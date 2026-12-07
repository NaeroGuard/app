//! Shared whitelist bridge between the desktop app, the native-messaging
//! host, and the browser extensions.
//!
//! Layout:
//! - `bridge_state.json` — durable source of truth for the extension whitelist
//! - Unix socket `{app_data}/bridge.sock` — live notify/RPC to a running app
//! - Native-messaging host (`--native-messaging`) speaks Chrome/Firefox stdio
//!   protocol and forwards into the socket, falling back to the state file.

use std::io::{BufReader, Read, Write};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const HOST_NAME: &str = "com.naeroguard.bridge";
pub const CHROMIUM_EXT_ID: &str = "djnoaoiedkgjionadcpmpaogahdkbojd";
pub const FIREFOX_EXT_ID: &str = "naeroguard@naeroguard.app";

/// Durable whitelist state shared with the extensions.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BridgeState {
    #[serde(default)]
    pub whitelist: Vec<String>,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub source: String,
}

/// Request/response protocol over stdio and the unix socket.
/// Tag names match the extensions (`whitelist.get`, not `whitelist_get`).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type")]
pub enum BridgeRequest {
    #[serde(rename = "ping")]
    Ping,
    #[serde(rename = "whitelist.get")]
    WhitelistGet,
    #[serde(rename = "whitelist.set")]
    WhitelistSet { domains: Vec<String> },
    #[serde(rename = "whitelist.add")]
    WhitelistAdd { domain: String },
    #[serde(rename = "whitelist.remove")]
    WhitelistRemove { domain: String },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type")]
pub enum BridgeResponse {
    #[serde(rename = "pong")]
    Pong { version: String },
    #[serde(rename = "whitelist")]
    Whitelist { domains: Vec<String> },
    #[serde(rename = "ok")]
    Ok,
    #[serde(rename = "error")]
    Error { message: String },
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn normalize_domains(domains: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = domains
        .into_iter()
        .map(|d| d.trim().to_ascii_lowercase())
        .filter(|d| !d.is_empty())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Read/write the durable state file.
pub fn load_state(path: &Path) -> BridgeState {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_state(path: &Path, state: &BridgeState) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(state)?)?;
    std::fs::rename(&tmp, path)
}

/// Shared in-memory + on-disk whitelist store used by the app and socket server.
#[derive(Clone)]
pub struct WhitelistStore {
    state_path: PathBuf,
    inner: Arc<Mutex<BridgeState>>,
}

impl WhitelistStore {
    pub fn open(app_data: &Path) -> Self {
        let state_path = app_data.join("bridge_state.json");
        let inner = Arc::new(Mutex::new(load_state(&state_path)));
        Self { state_path, inner }
    }

    pub fn get(&self) -> Vec<String> {
        self.inner
            .lock()
            .map(|s| s.whitelist.clone())
            .unwrap_or_default()
    }

    pub fn set(&self, domains: Vec<String>, source: &str) -> Vec<String> {
        let domains = normalize_domains(domains);
        if let Ok(mut guard) = self.inner.lock() {
            guard.whitelist = domains.clone();
            guard.updated_at = now_ms();
            guard.source = source.to_string();
            let _ = save_state(&self.state_path, &guard);
        }
        domains
    }

    pub fn add(&self, domain: &str, source: &str) -> Vec<String> {
        let mut list = self.get();
        list.push(domain.to_string());
        self.set(list, source)
    }

    pub fn remove(&self, domain: &str, source: &str) -> Vec<String> {
        let d = domain.trim().to_ascii_lowercase();
        let list = self
            .get()
            .into_iter()
            .filter(|x| x != &d)
            .collect::<Vec<_>>();
        self.set(list, source)
    }

    /// Re-read from disk (e.g. after an external writer while app was closed).
    #[allow(dead_code)]
    pub fn reload(&self) {
        let fresh = load_state(&self.state_path);
        if let Ok(mut guard) = self.inner.lock() {
            *guard = fresh;
        }
    }

    pub fn handle(&self, req: BridgeRequest) -> BridgeResponse {
        match req {
            BridgeRequest::Ping => BridgeResponse::Pong {
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            BridgeRequest::WhitelistGet => BridgeResponse::Whitelist {
                domains: self.get(),
            },
            BridgeRequest::WhitelistSet { domains } => {
                let _ = self.set(domains, "extension");
                BridgeResponse::Ok
            }
            BridgeRequest::WhitelistAdd { domain } => {
                let _ = self.add(&domain, "extension");
                BridgeResponse::Ok
            }
            BridgeRequest::WhitelistRemove { domain } => {
                let _ = self.remove(&domain, "extension");
                BridgeResponse::Ok
            }
        }
    }
}

// ── Native messaging stdio framing ──────────────────────────────────────

fn read_frame(reader: &mut impl Read) -> std::io::Result<Option<String>> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "native message too large",
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok(Some(String::from_utf8_lossy(&payload).into_owned()))
}

fn write_frame(writer: &mut impl Write, json: &str) -> std::io::Result<()> {
    let bytes = json.as_bytes();
    writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
    writer.write_all(bytes)?;
    writer.flush()
}

/// Run the native-messaging host loop on stdin/stdout (Chrome/Firefox spawn).
pub fn run_native_host(sock: &Path) {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();

    loop {
        let frame = match read_frame(&mut reader) {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => {
                let _ = write_frame(
                    &mut writer,
                    &serde_json::to_string(&BridgeResponse::Error {
                        message: e.to_string(),
                    })
                    .unwrap_or_else(|_| r#"{"type":"error","message":"read failed"}"#.into()),
                );
                break;
            }
        };

        let resp = match serde_json::from_str::<BridgeRequest>(&frame) {
            Ok(req) => forward_or_local(sock, req),
            Err(e) => BridgeResponse::Error {
                message: format!("bad request: {e}"),
            },
        };

        let json = serde_json::to_string(&resp)
            .unwrap_or_else(|_| r#"{"type":"error","message":"serialize failed"}"#.into());
        if write_frame(&mut writer, &json).is_err() {
            break;
        }
    }
}

/// Prefer the running app over the socket; fall back to the state file.
/// On non-Unix targets (Windows) there is no Unix socket — the durable
/// state file is the channel, so the app and the host stay in sync
/// through `bridge_state.json` alone.
fn forward_or_local(sock: &Path, req: BridgeRequest) -> BridgeResponse {
    #[cfg(unix)]
    {
        if let Ok(mut stream) = UnixStream::connect(sock) {
            let json = match serde_json::to_string(&req) {
                Ok(j) => j,
                Err(e) => {
                    return BridgeResponse::Error {
                        message: e.to_string(),
                    };
                }
            };
            if write_frame(&mut stream, &json).is_ok() {
                let mut reader = BufReader::new(stream);
                if let Ok(Some(resp)) = read_frame(&mut reader)
                    && let Ok(parsed) = serde_json::from_str::<BridgeResponse>(&resp)
                {
                    return parsed;
                }
            }
        }
    }
    let _ = sock;

    // App not running — operate on the durable state file directly.
    let app_data = default_app_data();
    let store = WhitelistStore::open(&app_data);
    store.handle(req)
}

/// App-data directory for the desktop app, per OS (mirrors Tauri's
/// `app_data_dir()`). Was previously hardcoded to the macOS layout on
/// every platform, so the native host looked in the wrong place on
/// Linux and Windows.
pub(crate) fn default_app_data() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        PathBuf::from(home).join("Library/Application Support/app.comboompunktsucht.Naeroguard")
    }
    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| String::new());
        PathBuf::from(appdata).join("app.comboompunktsucht.Naeroguard")
    }
    #[cfg(target_os = "linux")]
    {
        let base = std::env::var("XDG_DATA_HOME").unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
            format!("{home}/.local/share")
        });
        PathBuf::from(base).join("app.comboompunktsucht.Naeroguard")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        PathBuf::from("/tmp/app.comboompunktsucht.Naeroguard")
    }
}

/// Spawn the unix-socket server. Returns the socket path.
/// Unix only — on Windows there is no socket; the state file is the
/// channel (see [`forward_or_local`]), so this is a no-op there.
#[cfg(unix)]
pub fn start_socket_server(store: WhitelistStore, sock: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_file(sock);
    if let Some(parent) = sock.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let listener = UnixListener::bind(sock)?;
    // Blocking accept loop on its own thread.
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let store = store.clone();
            std::thread::spawn(move || {
                let _ = handle_socket_client(stream, store);
            });
        }
    });
    Ok(())
}

/// No-op on non-Unix targets (no Unix socket available).
#[cfg(not(unix))]
pub fn start_socket_server(_store: WhitelistStore, _sock: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn handle_socket_client(mut stream: UnixStream, store: WhitelistStore) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let Some(frame) = read_frame(&mut reader)? else {
        return Ok(());
    };
    let req: BridgeRequest = serde_json::from_str(&frame)?;
    let resp = store.handle(req);
    write_frame(&mut stream, &serde_json::to_string(&resp)?)
}

// ── Native messaging host manifests ─────────────────────────────────────

/// Canonical folder **we** own for host manifests. Browsers only *scan* their
/// own `NativeMessagingHosts` dirs — we copy the JSON into each target so the
/// file lives where the browser expects it (no symlinks).
fn our_manifest_dir() -> PathBuf {
    default_app_data().join("native-messaging")
}

/// User-editable extra target dirs (`custom-paths.json` next to the manifest).
fn custom_paths_file() -> PathBuf {
    our_manifest_dir().join("custom-paths.json")
}

/// One known browser layout for the current OS: where its profile lives and
/// where Chromium/Firefox expect the host JSON.
#[derive(Clone, Debug)]
struct WellKnownBrowser {
    id: &'static str,
    name: &'static str,
    engine: &'static str,
    /// Profile/config root used to decide whether the browser is present.
    detect_root: PathBuf,
    /// Directory that should contain `com.naeroguard.bridge.json`.
    host_dir: PathBuf,
}

/// Well-known browser layouts for the current OS.
fn well_known_browsers() -> Vec<WellKnownBrowser> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let base = PathBuf::from(home).join("Library/Application Support");
        vec![
            WellKnownBrowser {
                id: "chrome",
                name: "Google Chrome",
                engine: "chromium",
                detect_root: base.join("Google/Chrome"),
                host_dir: base.join("Google/Chrome/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "chromium",
                name: "Chromium",
                engine: "chromium",
                detect_root: base.join("Chromium"),
                host_dir: base.join("Chromium/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "edge",
                name: "Microsoft Edge",
                engine: "chromium",
                detect_root: base.join("Microsoft Edge"),
                host_dir: base.join("Microsoft Edge/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "brave",
                name: "Brave",
                engine: "chromium",
                detect_root: base.join("BraveSoftware/Brave-Browser"),
                host_dir: base.join("BraveSoftware/Brave-Browser/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "vivaldi",
                name: "Vivaldi",
                engine: "chromium",
                detect_root: base.join("Vivaldi"),
                host_dir: base.join("Vivaldi/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "opera",
                name: "Opera",
                engine: "chromium",
                detect_root: base.join("Opera Software/Opera Stable"),
                host_dir: base.join("Opera Software/Opera Stable/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "firefox",
                name: "Firefox",
                engine: "gecko",
                detect_root: base.join("Firefox"),
                host_dir: base.join("Mozilla/NativeMessagingHosts"),
            },
        ]
    }
    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| String::new());
        let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| String::new());
        vec![
            WellKnownBrowser {
                id: "chrome",
                name: "Google Chrome",
                engine: "chromium",
                detect_root: PathBuf::from(&local).join("Google/Chrome/User Data"),
                host_dir: PathBuf::from(&local).join("Google/Chrome/User Data/Default/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "chromium",
                name: "Chromium",
                engine: "chromium",
                detect_root: PathBuf::from(&local).join("Chromium/User Data"),
                host_dir: PathBuf::from(&local).join("Chromium/User Data/Default/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "edge",
                name: "Microsoft Edge",
                engine: "chromium",
                detect_root: PathBuf::from(&local).join("Microsoft/Edge/User Data"),
                host_dir: PathBuf::from(&local).join("Microsoft/Edge/User Data/Default/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "brave",
                name: "Brave",
                engine: "chromium",
                detect_root: PathBuf::from(&local).join("BraveSoftware/Brave-Browser/User Data"),
                host_dir: PathBuf::from(&local).join("BraveSoftware/Brave-Browser/User Data/Default/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "vivaldi",
                name: "Vivaldi",
                engine: "chromium",
                detect_root: PathBuf::from(&local).join("Vivaldi/User Data"),
                host_dir: PathBuf::from(&local).join("Vivaldi/User Data/Default/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "opera",
                name: "Opera",
                engine: "chromium",
                detect_root: PathBuf::from(&appdata).join("Opera Software/Opera Stable"),
                host_dir: PathBuf::from(&appdata).join("Opera Software/Opera Stable/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "firefox",
                name: "Firefox",
                engine: "gecko",
                detect_root: PathBuf::from(&appdata).join("Mozilla/Firefox"),
                host_dir: PathBuf::from(&appdata).join("Mozilla/NativeMessagingHosts"),
            },
        ]
    }
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let base = PathBuf::from(&home).join(".config");
        vec![
            WellKnownBrowser {
                id: "chrome",
                name: "Google Chrome",
                engine: "chromium",
                detect_root: base.join("google-chrome"),
                host_dir: base.join("google-chrome/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "chromium",
                name: "Chromium",
                engine: "chromium",
                detect_root: base.join("chromium"),
                host_dir: base.join("chromium/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "edge",
                name: "Microsoft Edge",
                engine: "chromium",
                detect_root: base.join("microsoft-edge"),
                host_dir: base.join("microsoft-edge/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "brave",
                name: "Brave",
                engine: "chromium",
                detect_root: base.join("BraveSoftware/Brave-Browser"),
                host_dir: base.join("BraveSoftware/Brave-Browser/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "vivaldi",
                name: "Vivaldi",
                engine: "chromium",
                detect_root: base.join("vivaldi"),
                host_dir: base.join("vivaldi/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "opera",
                name: "Opera",
                engine: "chromium",
                detect_root: base.join("opera"),
                host_dir: base.join("opera/NativeMessagingHosts"),
            },
            WellKnownBrowser {
                id: "firefox",
                name: "Firefox",
                engine: "gecko",
                detect_root: PathBuf::from(&home).join(".mozilla/firefox"),
                host_dir: PathBuf::from(home).join(".mozilla/native-messaging-hosts"),
            },
        ]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Vec::new()
    }
}

/// A browser NaeroGuard can talk to: detected on disk, suggested by pattern
/// scan, or explicitly added by the user.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCandidate {
    pub id: String,
    pub name: String,
    pub engine: String,
    /// Profile/config root on disk (empty for pure path suggestions).
    pub root: String,
    /// Target dir for `com.naeroguard.bridge.json`.
    pub host_path: String,
    /// `well-known` | `scanned` | `custom`
    pub source: String,
    /// Whether the browser profile/config root exists.
    pub detected: bool,
    /// Whether our host JSON is already present in `host_path`.
    pub installed: bool,
    /// Whether the path is in `custom-paths.json`.
    pub custom: bool,
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn host_manifest_path(host_dir: &Path) -> PathBuf {
    host_dir.join(format!("{HOST_NAME}.json"))
}

/// Chromium profile marker: `Local State` plus a real user profile folder.
fn looks_like_chromium_root(root: &Path) -> bool {
    if !root.join("Local State").is_file() {
        return false;
    }
    root.join("Default/Preferences").is_file()
        || root.join("Default/History").is_file()
        || root.join("First Run").is_file()
}

/// Gecko profile marker: `profiles.ini`.
fn looks_like_gecko_root(root: &Path) -> bool {
    root.join("profiles.ini").is_file()
}

/// Directory names that are Chromium-based browsers but not in the well-known
/// list (matched case-insensitively against the profile folder name).
const CHROMIUM_NAME_HINTS: &[&str] = &[
    "arc",
    "brave",
    "chrome",
    "chromium",
    "edge",
    "floorp",
    "helium",
    "opera",
    "orion",
    "sidekick",
    "thorium",
    "ungoogled",
    "vivaldi",
];

const GECKO_NAME_HINTS: &[&str] = &[
    "firefox",
    "floorp",
    "librewolf",
    "waterfox",
    "zen",
];

fn name_matches_hints(name: &str, hints: &[&str]) -> bool {
    let lower = name.to_ascii_lowercase();
    hints.iter().any(|h| lower.contains(h))
}

/// Top-level dirs we never treat as browsers during the pattern scan.
const SCAN_DENY: &[&str] = &[
    "crashreporter",
    "electron",
    "fontbook",
    "google",
    "mozilla",
    "naeroguard",
    "signal",
    "syncservices",
];

fn scan_roots() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let base = PathBuf::from(&home).join("Library/Application Support");
        vec![
            base.clone(),
            base.join("Firefox/Profiles"),
        ]
    }
    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| String::new());
        let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| String::new());
        vec![
            PathBuf::from(&local),
            PathBuf::from(&appdata).join("Mozilla/Firefox/Profiles"),
        ]
    }
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        vec![
            PathBuf::from(&home).join(".config"),
            PathBuf::from(home).join(".mozilla/firefox"),
        ]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Vec::new()
    }
}

/// Chromium/Firefox host dir for a profile root (profile dir → parent for gecko).
fn host_dir_for_root(root: &Path, engine: &str) -> PathBuf {
    if engine == "gecko" {
        // Profile dirs live under Firefox/Profiles/<id>; host goes beside profiles.ini.
        if let Some(parent) = root.parent()
            && parent.file_name().map(|n| n.eq_ignore_ascii_case("Profiles")) == Some(true)
            && let Some(browser_root) = parent.parent()
        {
            return browser_root.join("NativeMessagingHosts");
        }
        // Already a browser root (has profiles.ini).
        return root.join("NativeMessagingHosts");
    }
    root.join("NativeMessagingHosts")
}

fn push_candidate(
    out: &mut Vec<BrowserCandidate>,
    seen: &mut Vec<String>,
    kb: BrowserCandidateInput,
) {
    let BrowserCandidateInput {
        id,
        name,
        engine,
        root,
        host_dir,
        source,
    } = kb;
    let key = path_str(&host_dir);
    if seen.iter().any(|s| s == &key) {
        return;
    }
    seen.push(key.clone());

    let custom = load_custom_paths().iter().any(|p| p == &host_dir);
    let detected = root.is_dir();
    let installed = host_manifest_path(&host_dir).is_file();
    // Only surface custom entries that already exist, or candidates whose
    // profile root is actually present (no empty placeholder dirs).
    if !detected && !custom && !installed {
        return;
    }

    out.push(BrowserCandidate {
        id,
        name,
        engine,
        root: if root.is_dir() { path_str(&root) } else { String::new() },
        host_path: key,
        source: source.into(),
        detected,
        installed,
        custom,
    });
}

struct BrowserCandidateInput {
    id: String,
    name: String,
    engine: String,
    root: PathBuf,
    host_dir: PathBuf,
    source: &'static str,
}

/// Detect installed browsers and scan the system for Chromium/Firefox-like
/// profiles we do not know by name.
pub fn detect_browsers() -> Vec<BrowserCandidate> {
    let mut out = Vec::new();
    let mut seen = Vec::new();

    for kb in well_known_browsers() {
        push_candidate(
            &mut out,
            &mut seen,
            BrowserCandidateInput {
                id: kb.id.into(),
                name: kb.name.into(),
                engine: kb.engine.into(),
                root: kb.detect_root,
                host_dir: kb.host_dir,
                source: "well-known",
            },
        );
    }

    // Pattern scan: Chromium roots (Local State + Default profile) and
    // Gecko roots (profiles.ini), including name hints without those files.
    for base in scan_roots() {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if SCAN_DENY.iter().any(|d| *d == lower) {
                continue;
            }

            if looks_like_chromium_root(&path) || name_matches_hints(&name, CHROMIUM_NAME_HINTS) {
                // Skip if this is already a well-known detect root.
                let is_known = well_known_browsers()
                    .iter()
                    .any(|kb| kb.detect_root == path || kb.host_dir.starts_with(&path));
                if !is_known {
                    push_candidate(
                        &mut out,
                        &mut seen,
                        BrowserCandidateInput {
                            id: format!("scan-{}", lower.replace(' ', "-")),
                            name: name.clone(),
                            engine: "chromium".into(),
                            root: path.clone(),
                            host_dir: host_dir_for_root(&path, "chromium"),
                            source: "scanned",
                        },
                    );
                }
            }

            if looks_like_gecko_root(&path) || name_matches_hints(&name, GECKO_NAME_HINTS) {
                let is_known = well_known_browsers()
                    .iter()
                    .any(|kb| kb.detect_root == path || kb.host_dir.starts_with(&path));
                if !is_known {
                    push_candidate(
                        &mut out,
                        &mut seen,
                        BrowserCandidateInput {
                            id: format!("scan-{}", lower.replace(' ', "-")),
                            name: name.clone(),
                            engine: "gecko".into(),
                            root: path.clone(),
                            host_dir: host_dir_for_root(&path, "gecko"),
                            source: "scanned",
                        },
                    );
                }
            }
        }
    }

    // Nested gecko profiles: Firefox/Profiles/<id> with profiles.ini parent handled
    // above; also pick up standalone profile dirs under the Firefox root.
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let profiles = PathBuf::from(home).join("Library/Application Support/Firefox/Profiles");
        if let Ok(entries) = std::fs::read_dir(&profiles) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    push_candidate(
                        &mut out,
                        &mut seen,
                        BrowserCandidateInput {
                            id: format!(
                                "firefox-profile-{}",
                                entry.file_name().to_string_lossy().to_ascii_lowercase()
                            ),
                            name: format!("Firefox ({})", entry.file_name().to_string_lossy()),
                            engine: "gecko".into(),
                            root: path.clone(),
                            host_dir: host_dir_for_root(&path, "gecko"),
                            source: "scanned",
                        },
                    );
                }
            }
        }
    }

    // User custom paths that are not already listed.
for custom in load_custom_paths() {
        push_candidate(
            &mut out,
            &mut seen,
            BrowserCandidateInput {
                id: format!("custom-{}", custom.to_string_lossy().to_ascii_lowercase()),
                name: "Eigener Pfad".into(),
                engine: "custom".into(),
                root: custom.clone(),
                host_dir: custom,
                source: "custom",
            },
        );
    }

    out
}

/// Detected well-known browsers only (profile root present).
fn detected_well_known_host_dirs() -> Vec<PathBuf> {
    well_known_browsers()
        .into_iter()
        .filter(|kb| kb.detect_root.is_dir() || host_manifest_path(&kb.host_dir).is_file())
        .map(|kb| kb.host_dir)
        .collect()
}

/// Host dirs for every browser we should install into right now:
/// detected well-known + user custom paths. Never creates empty browser dirs.
fn install_targets() -> Vec<PathBuf> {
    let mut targets = detected_well_known_host_dirs();
    for p in load_custom_paths() {
        if !targets.contains(&p) {
            targets.push(p);
        }
    }
    targets
}

fn load_custom_paths() -> Vec<PathBuf> {
    std::fs::read_to_string(custom_paths_file())
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .map(|v| v.into_iter().map(PathBuf::from).collect())
        .unwrap_or_default()
}

fn save_custom_paths(paths: &[PathBuf]) -> std::io::Result<()> {
    let dir = our_manifest_dir();
    std::fs::create_dir_all(&dir)?;
    let json: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    std::fs::write(custom_paths_file(), serde_json::to_vec_pretty(&json)?)
}

/// Write the host manifest JSON into `dir` (overwrite if present).
fn install_into(our_file: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let target = dir.join(format!("{HOST_NAME}.json"));
    let _ = std::fs::remove_file(&target);
    std::fs::copy(our_file, &target)?;
    Ok(target)
}

/// Add a user-chosen browser profile dir; install the manifest immediately.
pub fn add_custom_host_path(dir: &Path) -> std::io::Result<PathBuf> {
    let mut paths = load_custom_paths();
    let canon = dir.to_path_buf();
    if !paths.contains(&canon) {
        paths.push(canon.clone());
        save_custom_paths(&paths)?;
    }
    // Ensure canonical manifest exists, then copy into the target dir.
    install_host_manifests()?;
    let our_file = our_manifest_dir().join(format!("{HOST_NAME}.json"));
    install_into(&our_file, dir)
}

/// Remove a user-chosen path (and its host manifest file).
pub fn remove_custom_host_path(dir: &Path) -> std::io::Result<()> {
    let mut paths = load_custom_paths();
    paths.retain(|p| p != dir);
    save_custom_paths(&paths)?;
    let file = dir.join(format!("{HOST_NAME}.json"));
    let _ = std::fs::remove_file(file);
    Ok(())
}

/// List user-added paths (not the well-known defaults).
pub fn list_custom_host_paths() -> Vec<PathBuf> {
    load_custom_paths()
}

/// Detected browser host dirs as strings for the UI.
pub fn list_well_known_host_paths() -> Vec<String> {
    detected_well_known_host_dirs()
        .into_iter()
        .map(|p| path_str(&p))
        .collect()
}

/// Write one canonical host manifest into our folder and copy it into every
/// **detected** well-known browser dir plus any user-configured custom paths.
///
/// Known limitation (Windows + Chrome): Chrome on Windows registers native
/// hosts through the registry
/// (`HKCU\Software\Google\Chrome\NativeMessagingHosts\<name>`), not through
/// a file in `User Data/Default/NativeMessagingHosts` — copying the JSON
/// there does not register the host. Firefox on Windows
/// (`%APPDATA%\Mozilla\NativeMessagingHosts`) and Chrome/Firefox on
/// macOS/Linux work with the file copy. A registry writer is out of scope
/// for the Desktop MVP; until then, Windows Chrome users need the registry
/// entry created once (e.g. by the installer).
pub fn install_host_manifests() -> std::io::Result<Vec<PathBuf>> {
    let exe = std::env::current_exe()?;
    let exe_str = exe.to_string_lossy().to_string();

    // Single JSON serving both: Chrome ignores allowed_extensions, Firefox
    // ignores allowed_origins.
    let body = serde_json::json!({
        "name": HOST_NAME,
        "description": "NaeroGuard desktop bridge",
        "path": exe_str,
        "type": "stdio",
        "allowed_origins": [
            format!("chrome-extension://{CHROMIUM_EXT_ID}/")
        ],
        "allowed_extensions": [FIREFOX_EXT_ID]
    });

    let our_dir = our_manifest_dir();
    std::fs::create_dir_all(&our_dir)?;
    let our_file = our_dir.join(format!("{HOST_NAME}.json"));
    std::fs::write(&our_file, serde_json::to_vec_pretty(&body)?)?;

    let mut installed = vec![our_file.clone()];
    for dir in install_targets() {
        // Only create the target when the browser profile root already exists
        // (custom paths are explicit, so always allowed).
        let parent_ok = dir
            .parent()
            .map(|p| p.as_os_str().is_empty() || p.is_dir())
            .unwrap_or(true);
        if !parent_ok {
            continue;
        }
        installed.push(install_into(&our_file, &dir)?);
    }

    Ok(installed)
}

#[cfg(test)]
mod browser_detect_tests {
    use super::*;

    #[test]
    fn detect_returns_only_present_or_custom() {
        let browsers = detect_browsers();
        for b in &browsers {
            assert!(
                b.detected || b.custom || b.installed,
                "phantom candidate: {} ({})",
                b.name,
                b.host_path
            );
        }
        // Well-known entries must never invent missing browsers.
        let chrome = browsers.iter().find(|b| b.id == "chrome");
        if let Some(c) = chrome {
            assert!(c.detected || c.installed || c.custom);
            assert!(c.host_path.contains("NativeMessagingHosts") || c.custom);
        }
    }

    #[test]
    fn install_targets_exclude_undetected_well_known() {
        let targets = install_targets();
        for t in &targets {
            let custom = load_custom_paths().contains(t);
            let known = well_known_browsers()
                .iter()
                .find(|kb| &kb.host_dir == t)
                .map(|kb| kb.detect_root.is_dir() || host_manifest_path(&kb.host_dir).is_file())
                .unwrap_or(false);
            assert!(
                custom || known,
                "install target without browser present: {}",
                t.display()
            );
        }
    }

    #[test]
    fn extension_request_wire_names_roundtrip() {
        // Wire format the Chromium/Firefox bridge.ts actually sends.
        let cases = [
            (r#"{"type":"ping"}"#, "ping"),
            (r#"{"type":"whitelist.get"}"#, "whitelist.get"),
            (r#"{"type":"whitelist.set","domains":["a.example"]}"#, "whitelist.set"),
            (r#"{"type":"whitelist.add","domain":"b.example"}"#, "whitelist.add"),
            (r#"{"type":"whitelist.remove","domain":"b.example"}"#, "whitelist.remove"),
        ];
        for (json, _) in cases {
            let req: BridgeRequest = serde_json::from_str(json)
                .unwrap_or_else(|e| panic!("failed to parse {json}: {e}"));
            let back = serde_json::to_value(&req).expect("serialize");
            assert_eq!(back["type"], serde_json::Value::String(json.parse::<serde_json::Value>().unwrap()["type"].as_str().unwrap().into()));
        }

        let ok = BridgeResponse::Ok;
        assert_eq!(
            serde_json::to_string(&ok).unwrap(),
            r#"{"type":"ok"}"#
        );
        let pong = BridgeResponse::Pong { version: "0.1.0".into() };
        assert_eq!(
            serde_json::to_string(&pong).unwrap(),
            r#"{"type":"pong","version":"0.1.0"}"#
        );
        let wl = BridgeResponse::Whitelist { domains: vec!["x.test".into()] };
        assert_eq!(
            serde_json::to_string(&wl).unwrap(),
            r#"{"type":"whitelist","domains":["x.test"]}"#
        );
    }

    #[test]
    fn native_stdio_roundtrip_ping() {
        use std::io::Cursor;
        let mut out = Cursor::new(Vec::new());
        let req = r#"{"type":"ping"}"#;
        write_frame(&mut out, req).unwrap();
        out.set_position(0);
        let frame = read_frame(&mut out).unwrap().expect("frame");
        assert_eq!(frame, req);
        let parsed: BridgeRequest = serde_json::from_str(&frame).unwrap();
        let store = WhitelistStore {
            // not used for ping — construct via open on temp
            state_path: std::env::temp_dir().join(format!("ng-bridge-test-{}.json", std::process::id())),
            inner: std::sync::Arc::new(Mutex::new(BridgeState::default())),
        };
        let resp = store.handle(parsed);
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains(r#""type":"pong""#), "got {json}");
    }
}
