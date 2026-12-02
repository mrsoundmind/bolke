//! Getting the Bolke browser add-on into the user's browsers
//! (design/wireframes/OnboardingAddon.dc.html and MeetingsAddon.dc.html).
//!
//! The add-on gives meetings real names (see `call_names`). Only the user can
//! add an add-on to a browser, so Bolke lists the browsers on this computer,
//! and for the one picked opens Bolke's page in that browser's add-on store
//! (one click there), or, until it's listed, the browser's own add-ons page
//! with the add-on's folder copied to paste. It knows the add-on is in when
//! the add-on says hello.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use log::{info, warn};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Emitter};

/// Bolke's pages in the add-on stores, once it's listed there.
const CHROME_STORE: Option<&str> = None;
const FIREFOX_STORE: Option<&str> = None;

/// After "Not now", the Meetings card stays away this long.
const SNOOZE_MS: i64 = 14 * 24 * 3600 * 1000;
/// A hello this soon after "Add to …" means the add-on went into that browser.
const ADDED_WITHIN_MS: i64 = 30 * 60 * 1000;
/// Tells the app's screens to look again.
pub const CHANGED_EVENT: &str = "addon-changed";

/// The call services the add-on reads names from (as `call_place` names them).
const SERVICES: &[&str] = &["Google Meet", "Microsoft Teams", "Zoom"];

/// The add-on's files, built into Bolke so every copy can hand them out.
const FILES: &[(&str, &[u8])] = &[
    (
        "manifest.json",
        include_bytes!("../../browser-addon/manifest.json"),
    ),
    (
        "background.js",
        include_bytes!("../../browser-addon/background.js"),
    ),
    ("meet.js", include_bytes!("../../browser-addon/meet.js")),
    ("calls.js", include_bytes!("../../browser-addon/calls.js")),
    (
        "popup.html",
        include_bytes!("../../browser-addon/popup.html"),
    ),
    ("popup.js", include_bytes!("../../browser-addon/popup.js")),
    (
        "icons/16.png",
        include_bytes!("../../browser-addon/icons/16.png"),
    ),
    (
        "icons/32.png",
        include_bytes!("../../browser-addon/icons/32.png"),
    ),
    (
        "icons/48.png",
        include_bytes!("../../browser-addon/icons/48.png"),
    ),
    (
        "icons/128.png",
        include_bytes!("../../browser-addon/icons/128.png"),
    ),
];

#[derive(Clone, Copy, PartialEq)]
enum Store {
    Chrome,
    Firefox,
    /// No add-on for this browser yet.
    Never,
}

/// A browser Bolke knows how to add the add-on to. Each computer reads
/// only its own system's fields.
#[allow(dead_code)]
struct Known {
    /// As `call_watch` names it.
    name: &'static str,
    mac: &'static [&'static str],
    /// Where its program usually is, with %VARIABLES%.
    windows: &'static [&'static str],
    /// Its program's name on the PATH.
    linux: &'static [&'static str],
    /// The start of its ProgId on Windows, of its .desktop file on Linux.
    windows_default: &'static str,
    linux_default: &'static str,
    /// Its own add-ons page.
    page: &'static str,
    store: Store,
    /// A word only this browser puts in its brands, for the add-on's hello.
    brand: Option<&'static str>,
}

const BROWSERS: &[Known] = &[
    Known {
        name: "Chrome",
        mac: &["com.google.Chrome"],
        windows: &[
            "%ProgramFiles%\\Google\\Chrome\\Application\\chrome.exe",
            "%ProgramFiles(x86)%\\Google\\Chrome\\Application\\chrome.exe",
            "%LocalAppData%\\Google\\Chrome\\Application\\chrome.exe",
        ],
        linux: &["google-chrome", "google-chrome-stable"],
        windows_default: "ChromeHTML",
        linux_default: "google-chrome",
        page: "chrome://extensions",
        store: Store::Chrome,
        brand: None,
    },
    Known {
        name: "Edge",
        mac: &["com.microsoft.edgemac"],
        windows: &[
            "%ProgramFiles(x86)%\\Microsoft\\Edge\\Application\\msedge.exe",
            "%ProgramFiles%\\Microsoft\\Edge\\Application\\msedge.exe",
        ],
        linux: &["microsoft-edge", "microsoft-edge-stable"],
        windows_default: "MSEdge",
        linux_default: "microsoft-edge",
        page: "edge://extensions",
        store: Store::Chrome,
        brand: Some("Edge"),
    },
    Known {
        name: "Dia",
        mac: &["company.thebrowser.dia"],
        windows: &[],
        linux: &[],
        windows_default: "",
        linux_default: "",
        page: "dia://extensions",
        store: Store::Chrome,
        brand: None,
    },
    Known {
        name: "Arc",
        mac: &["company.thebrowser.Browser"],
        windows: &[],
        linux: &[],
        windows_default: "Arc",
        linux_default: "",
        page: "arc://extensions",
        store: Store::Chrome,
        brand: None,
    },
    Known {
        name: "Brave",
        mac: &["com.brave.Browser"],
        windows: &[
            "%ProgramFiles%\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
            "%LocalAppData%\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
        ],
        linux: &["brave-browser", "brave"],
        windows_default: "BraveHTML",
        linux_default: "brave",
        page: "brave://extensions",
        store: Store::Chrome,
        brand: Some("Brave"),
    },
    Known {
        name: "Opera",
        mac: &["com.operasoftware.Opera"],
        windows: &["%LocalAppData%\\Programs\\Opera\\opera.exe"],
        linux: &["opera"],
        windows_default: "Opera",
        linux_default: "opera",
        page: "opera://extensions",
        store: Store::Chrome,
        brand: Some("Opera"),
    },
    Known {
        name: "Vivaldi",
        mac: &["com.vivaldi.Vivaldi"],
        windows: &["%LocalAppData%\\Vivaldi\\Application\\vivaldi.exe"],
        linux: &["vivaldi", "vivaldi-stable"],
        windows_default: "Vivaldi",
        linux_default: "vivaldi",
        page: "vivaldi://extensions",
        store: Store::Chrome,
        brand: Some("Vivaldi"),
    },
    Known {
        name: "Comet",
        mac: &["ai.perplexity.comet"],
        windows: &["%LocalAppData%\\Perplexity\\Comet\\Application\\comet.exe"],
        linux: &[],
        windows_default: "Comet",
        linux_default: "",
        page: "chrome://extensions",
        store: Store::Chrome,
        brand: None,
    },
    Known {
        name: "Chromium",
        mac: &["org.chromium.Chromium"],
        windows: &[],
        linux: &["chromium", "chromium-browser"],
        windows_default: "Chromium",
        linux_default: "chromium",
        page: "chrome://extensions",
        store: Store::Chrome,
        brand: None,
    },
    Known {
        name: "Firefox",
        mac: &["org.mozilla.firefox"],
        windows: &[
            "%ProgramFiles%\\Mozilla Firefox\\firefox.exe",
            "%ProgramFiles(x86)%\\Mozilla Firefox\\firefox.exe",
        ],
        linux: &["firefox", "firefox-esr"],
        windows_default: "FirefoxURL",
        linux_default: "firefox",
        page: "about:addons",
        store: Store::Firefox,
        brand: Some("Firefox"),
    },
    Known {
        name: "Safari",
        mac: &["com.apple.Safari"],
        windows: &[],
        linux: &[],
        windows_default: "",
        linux_default: "",
        page: "",
        store: Store::Never,
        brand: None,
    },
];

fn known(name: &str) -> Option<&'static Known> {
    BROWSERS.iter().find(|b| b.name == name)
}

impl Known {
    fn store_page(&self) -> Option<&'static str> {
        match self.store {
            Store::Chrome => CHROME_STORE,
            Store::Firefox => FIREFOX_STORE,
            Store::Never => None,
        }
    }

    /// Whether Bolke can help add the add-on to it now: through its store,
    /// or by hand from its add-ons page (Chrome's kind only; Firefox keeps
    /// an add-on added by hand only until it restarts).
    fn can_add(&self) -> bool {
        self.store_page().is_some() || self.store == Store::Chrome
    }
}

/// A browser on this computer, for the screens that add the add-on.
#[derive(Clone, Debug, Serialize, Type)]
pub struct AddonBrowser {
    pub name: String,
    /// It opens web links.
    pub default: bool,
    /// Bolke can help add the add-on to it.
    pub can_add: bool,
    /// One click in its add-on store; otherwise three steps on its
    /// add-ons page.
    pub in_store: bool,
    /// The add-on is known to be in it.
    pub added: bool,
}

/// What the Meetings tab shows about the add-on.
#[derive(Clone, Debug, Serialize, Type)]
pub struct AddonStatus {
    /// Suggest adding it here: the browser of a recent call that got no
    /// names from it, unless the user said "Not now".
    pub suggest: Option<AddonBrowser>,
    /// The browser of the last call that got no names from the add-on,
    /// "Not now" or not (for a meeting's People tab).
    pub missing_in: Option<AddonBrowser>,
}

/// What "Add to …" did.
#[derive(Clone, Debug, Serialize, Type)]
pub struct AddonOpened {
    /// It opened the store page: one click there.
    pub store: bool,
    /// The add-on's folder, copied for "Load unpacked".
    pub folder: String,
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    /// Browsers the add-on is known to be in.
    added: Vec<String>,
    last_hello_ms: i64,
    /// The browser of the last call that got no names from the add-on.
    missing_in: Option<String>,
    snoozed_until_ms: i64,
    /// "Add to …" was pressed for this browser, at this time.
    asked: Option<(String, i64)>,
}

struct Here {
    app: AppHandle,
    state_file: PathBuf,
    folder: PathBuf,
}

static HERE: OnceLock<Here> = OnceLock::new();
static STATE: Mutex<Option<State>> = Mutex::new(None);
/// The browser and service of the call being recorded, if a browser.
static CALL: Mutex<Option<(String, Option<String>)>> = Mutex::new(None);

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Runs `f` on the saved state, saving what it changes.
fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let here = HERE.get();
    let state = guard.get_or_insert_with(|| {
        here.and_then(|h| std::fs::read_to_string(&h.state_file).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    });
    let out = f(state);
    if let Some(h) = here {
        if let Ok(json) = serde_json::to_string(state) {
            let _ = std::fs::write(&h.state_file, json);
        }
    }
    out
}

fn changed() {
    if let Some(h) = HERE.get() {
        let _ = h.app.emit(CHANGED_EVENT, ());
    }
}

/// Puts the add-on's files where browsers can load them from, and keeps them
/// up to date with this Bolke: a browser reloads an add-on added by hand from
/// its folder when it starts.
pub fn init(app: &AppHandle) {
    let Ok(dir) = crate::portable::app_data_dir(app) else {
        return;
    };
    let folder = dir.join("browser-addon");
    if let Err(e) = write_files(&folder) {
        warn!("Couldn't put the browser add-on's files in place: {e}");
    }
    let _ = HERE.set(Here {
        app: app.clone(),
        state_file: dir.join("browser-addon.json"),
        folder,
    });
}

fn write_files(folder: &Path) -> std::io::Result<()> {
    for (name, bytes) in FILES {
        let path = folder.join(name);
        if std::fs::read(&path).ok().as_deref() == Some(*bytes) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, bytes)?;
    }
    Ok(())
}

/// The add-on said hello: it's running in some browser. `brands` are the
/// names the browser gives itself.
pub fn hello(brands: &[String]) {
    let now = now_ms();
    let call = CALL.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let new = with_state(|s| {
        s.last_hello_ms = now;
        let mut found: Vec<String> = BROWSERS
            .iter()
            .filter(|b| {
                b.brand
                    .is_some_and(|w| brands.iter().any(|x| x.contains(w)))
            })
            .map(|b| b.name.to_string())
            .collect();
        if let Some((name, at)) = s.asked.clone() {
            if now - at <= ADDED_WITHIN_MS && found.is_empty() {
                found.push(name);
                s.asked = None;
            }
        }
        // Reporting during a call in a browser: it's in that one.
        if let Some((name, _)) = call {
            if found.is_empty() {
                found.push(name);
            }
        }
        let mut new = false;
        for name in found {
            if s.missing_in.as_deref() == Some(&name) {
                s.missing_in = None;
            }
            if !s.added.contains(&name) {
                info!("The browser add-on is in {name}");
                s.added.push(name);
                new = true;
            }
        }
        new
    });
    if new {
        changed();
    }
}

/// The call being recorded is in this app (`call_watch`'s name), on this
/// service if known.
pub fn call_in(app: &str, service: Option<&str>) {
    let browser = known(app).map(|b| (b.name.to_string(), service.map(String::from)));
    *CALL.lock().unwrap_or_else(|e| e.into_inner()) = browser;
}

/// The meeting ended. `from_addon`: the add-on sent names during it.
pub fn meeting_ended(from_addon: bool) {
    let Some((name, service)) = CALL.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    let Some(browser) = known(&name) else {
        return;
    };
    // A call the add-on can't read (Webex, say) is no reason to ask.
    let readable = service.as_deref().is_none_or(|s| SERVICES.contains(&s));
    if from_addon || !readable || !browser.can_add() {
        return;
    }
    let new = with_state(|s| {
        if s.added.contains(&name) || s.missing_in.as_deref() == Some(&name) {
            return false;
        }
        s.missing_in = Some(name.clone());
        true
    });
    if new {
        info!("A call in {name} got no names from the add-on; offering to add it");
        changed();
    }
}

fn describe(b: &Known, default: bool, added: &[String]) -> AddonBrowser {
    AddonBrowser {
        name: b.name.to_string(),
        default,
        can_add: b.can_add(),
        in_store: b.store_page().is_some(),
        added: added.iter().any(|a| a == b.name),
    }
}

/// The browsers on this computer, the default first.
pub fn browsers() -> Vec<AddonBrowser> {
    let added = with_state(|s| s.added.clone());
    let default = imp::default_browser();
    let mut out: Vec<AddonBrowser> = BROWSERS
        .iter()
        .filter(|b| imp::installed(b).is_some())
        .map(|b| describe(b, default == Some(b.name), &added))
        .collect();
    out.sort_by_key(|b| !b.default);
    out
}

pub fn status() -> AddonStatus {
    let now = now_ms();
    let (added, missing, snoozed) = with_state(|s| {
        (
            s.added.clone(),
            s.missing_in.clone(),
            s.snoozed_until_ms > now,
        )
    });
    let default = imp::default_browser();
    let missing_in = missing
        .as_deref()
        .and_then(known)
        .map(|b| describe(b, default == Some(b.name), &added));
    AddonStatus {
        suggest: missing_in.clone().filter(|_| !snoozed),
        missing_in,
    }
}

/// "Not now" on the Meetings tab.
pub fn snooze() {
    with_state(|s| s.snoozed_until_ms = now_ms() + SNOOZE_MS);
    changed();
}

/// The add-on's folder, for "Load unpacked".
pub fn folder() -> Option<PathBuf> {
    HERE.get().map(|h| h.folder.clone())
}

/// "Add to …": opens Bolke's store page in that browser, or its add-ons
/// page.
pub fn add(name: &str) -> Result<AddonOpened, String> {
    let b = known(name).ok_or_else(|| format!("Bolke doesn't know the browser {name}"))?;
    if !b.can_add() {
        return Err(format!("Bolke's add-on isn't available for {name} yet"));
    }
    let program = imp::installed(b).ok_or_else(|| format!("{name} isn't installed"))?;
    let folder = folder()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    with_state(|s| s.asked = Some((name.to_string(), now_ms())));
    let store = b.store_page();
    let url = store.unwrap_or(b.page);
    imp::open_in(&program, url).map_err(|e| format!("Couldn't open {name}: {e}"))?;
    info!(
        "Opened {} in {name} to add the add-on",
        if store.is_some() {
            "the store"
        } else {
            "the add-ons page"
        }
    );
    Ok(AddonOpened {
        store: store.is_some(),
        folder,
    })
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{Known, BROWSERS};
    use std::ffi::{c_char, CStr, CString};

    extern "C" {
        fn bolke_app_path(bundle_id: *const c_char) -> *mut c_char;
        fn bolke_default_browser() -> *mut c_char;
        fn bolke_free_string(s: *mut c_char);
    }

    fn take(raw: *mut c_char) -> Option<String> {
        if raw.is_null() {
            return None;
        }
        // SAFETY: the bridge returns a strdup'd C string, freed here.
        unsafe {
            let text = CStr::from_ptr(raw).to_string_lossy().into_owned();
            bolke_free_string(raw);
            Some(text)
        }
    }

    /// Its bundle id, if installed.
    pub fn installed(b: &Known) -> Option<String> {
        b.mac.iter().find_map(|id| {
            let c = CString::new(*id).ok()?;
            // SAFETY: plain C call; the result is freed by `take`.
            let path = take(unsafe { bolke_app_path(c.as_ptr()) })?;
            // Not a copy a tool keeps in a cache (a test browser, say).
            let home = std::env::var("HOME").unwrap_or_default();
            let real = path.starts_with("/Applications/")
                || path.starts_with("/System/")
                || path.starts_with(&format!("{home}/Applications/"));
            real.then(|| id.to_string())
        })
    }

    pub fn default_browser() -> Option<&'static str> {
        // SAFETY: plain C call; the result is freed by `take`.
        let id = take(unsafe { bolke_default_browser() })?.to_lowercase();
        BROWSERS
            .iter()
            .find(|b| b.mac.iter().any(|m| m.to_lowercase() == id))
            .map(|b| b.name)
    }

    pub fn open_in(bundle_id: &str, url: &str) -> std::io::Result<()> {
        std::process::Command::new("/usr/bin/open")
            .args(["-b", bundle_id, url])
            .spawn()
            .map(|_| ())
    }
}

#[cfg(windows)]
mod imp {
    use super::{Known, BROWSERS};
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;

    const NO_WINDOW: u32 = 0x0800_0000;

    fn expand(path: &str) -> Option<PathBuf> {
        let mut out = String::new();
        let mut rest = path;
        while let Some(start) = rest.find('%') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let end = after.find('%')?;
            out.push_str(&std::env::var(&after[..end]).ok()?);
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Some(PathBuf::from(out))
    }

    /// Its program, if installed.
    pub fn installed(b: &Known) -> Option<String> {
        b.windows
            .iter()
            .filter_map(|p| expand(p))
            .find(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned())
    }

    pub fn default_browser() -> Option<&'static str> {
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
                "/v",
                "ProgId",
            ])
            .creation_flags(NO_WINDOW)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let prog = text
            .lines()
            .find(|l| l.contains("ProgId"))?
            .split_whitespace()
            .last()?
            .to_string();
        BROWSERS
            .iter()
            .find(|b| !b.windows_default.is_empty() && prog.starts_with(b.windows_default))
            .map(|b| b.name)
    }

    pub fn open_in(program: &str, url: &str) -> std::io::Result<()> {
        std::process::Command::new(program)
            .arg(url)
            .spawn()
            .map(|_| ())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::{Known, BROWSERS};

    /// Its program, if on the PATH.
    pub fn installed(b: &Known) -> Option<String> {
        let path = std::env::var_os("PATH")?;
        b.linux.iter().find_map(|name| {
            std::env::split_paths(&path)
                .map(|dir| dir.join(name))
                .find(|p| p.is_file())
                .map(|p| p.to_string_lossy().into_owned())
        })
    }

    pub fn default_browser() -> Option<&'static str> {
        let out = std::process::Command::new("xdg-settings")
            .args(["get", "default-web-browser"])
            .output()
            .ok()?;
        let desktop = String::from_utf8_lossy(&out.stdout).to_lowercase();
        BROWSERS
            .iter()
            .find(|b| !b.linux_default.is_empty() && desktop.starts_with(b.linux_default))
            .map(|b| b.name)
    }

    pub fn open_in(program: &str, url: &str) -> std::io::Result<()> {
        std::process::Command::new(program)
            .arg(url)
            .spawn()
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_call_browser_is_known_by_its_call_watch_name() {
        for name in ["Chrome", "Edge", "Dia", "Arc", "Brave", "Firefox", "Safari"] {
            assert!(known(name).is_some(), "{name}");
        }
        assert!(known("Zoom").is_none());
    }

    /// `cargo test --lib browsers_here -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn browsers_here() {
        for b in browsers() {
            println!("{b:?}");
        }
    }

    #[test]
    fn firefox_and_safari_wait_for_a_store() {
        assert!(known("Dia").unwrap().can_add());
        assert_eq!(known("Firefox").unwrap().can_add(), FIREFOX_STORE.is_some());
        assert!(!known("Safari").unwrap().can_add());
    }

    #[test]
    fn the_add_on_files_are_all_built_in() {
        let manifest: serde_json::Value = serde_json::from_slice(FILES[0].1).unwrap();
        for script in manifest["content_scripts"].as_array().unwrap() {
            for js in script["js"].as_array().unwrap() {
                let js = js.as_str().unwrap();
                assert!(FILES.iter().any(|(n, _)| *n == js), "{js}");
            }
        }
    }
}
