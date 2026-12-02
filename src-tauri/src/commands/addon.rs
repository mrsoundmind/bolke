//! The browser add-on's screens: onboarding and the Meetings tab
//! (see `browser_addon`).

use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;

use crate::browser_addon::{self, AddonBrowser, AddonOpened, AddonStatus};

/// The browsers on this computer, the default first.
#[tauri::command]
#[specta::specta]
pub fn addon_browsers() -> Vec<AddonBrowser> {
    browser_addon::browsers()
}

/// Whether the Meetings tab should offer the add-on, and for which browser.
#[tauri::command]
#[specta::specta]
pub fn addon_status() -> AddonStatus {
    browser_addon::status()
}

/// Opens Bolke's store page in that browser, or its add-ons page with the
/// add-on's folder copied for "Load unpacked".
#[tauri::command]
#[specta::specta]
pub fn add_addon(app: AppHandle, browser: String) -> Result<AddonOpened, String> {
    let opened = browser_addon::add(&browser)?;
    if !opened.store {
        if let Err(e) = app.clipboard().write_text(opened.folder.clone()) {
            log::warn!("Couldn't copy the add-on's folder: {e}");
        }
    }
    Ok(opened)
}

/// "Not now" on the Meetings tab.
#[tauri::command]
#[specta::specta]
pub fn snooze_addon() {
    browser_addon::snooze();
}

/// Shows the add-on's folder in Finder or Explorer.
#[tauri::command]
#[specta::specta]
pub fn show_addon_folder(app: AppHandle) -> Result<(), String> {
    let folder = browser_addon::folder().ok_or("The add-on's folder isn't ready")?;
    app.opener()
        .reveal_item_in_dir(folder.join("manifest.json"))
        .map_err(|e| e.to_string())
}
