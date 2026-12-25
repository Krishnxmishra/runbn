//! Looks for a newer runbn on GitHub and installs it when the user says so. Every update is
//! signed, and only ones that match the public key in `tauri.conf.json` are installed.

use tauri::ipc::Channel;
use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};

async fn find(handle: &AppHandle) -> Result<Option<Update>, tauri_plugin_updater::Error> {
    handle.updater()?.check().await
}

/// The new version, if there is one. Being offline is no reason to bother anyone.
#[tauri::command]
pub async fn check_update(handle: AppHandle) -> Option<String> {
    find(&handle).await.ok().flatten().map(|u| u.version)
}

/// Downloads and starts the installer, which closes runbn and opens the new version.
#[tauri::command]
pub async fn install_update(handle: AppHandle, progress: Channel<f64>) -> Result<(), String> {
    let update = find(&handle)
        .await
        .map_err(|_| "Couldn't reach GitHub. Check your internet and try again.")?
        .ok_or("runbn is already up to date.")?;
    let mut received = 0;
    update
        .download_and_install(
            |chunk, total| {
                received += chunk;
                if let Some(total) = total.filter(|t| *t > 0) {
                    let _ = progress.send(received as f64 / total as f64);
                }
            },
            || {},
        )
        .await
        .map_err(|e| format!("The update couldn't be installed: {e}"))
}
