use tauri::State;

use crate::companion::{self, CompanionStatus};
use crate::state::AppState;

#[tauri::command]
pub async fn start_companion(state: State<'_, AppState>) -> Result<CompanionStatus, String> {
    let mut guard = state.companion.lock().await;
    if let Some(existing) = guard.as_ref() {
        return Ok(existing.status.clone());
    }
    let handle = companion::start_companion_server(
        state.store.clone(),
        state.search_engine.clone(),
        state.embedder.clone(),
        state.app_data_dir.display().to_string(),
    )
    .await?;
    let status = handle.status.clone();
    *guard = Some(handle);
    Ok(status)
}

#[tauri::command]
pub async fn stop_companion(state: State<'_, AppState>) -> Result<CompanionStatus, String> {
    let mut guard = state.companion.lock().await;
    if let Some(handle) = guard.take() {
        let _ = handle.shutdown_tx.send(());
    }
    Ok(CompanionStatus {
        running: false,
        url: None,
        token: None,
        qr_svg: None,
    })
}

#[tauri::command]
pub async fn get_companion_status(state: State<'_, AppState>) -> Result<CompanionStatus, String> {
    let guard = state.companion.lock().await;
    Ok(guard.as_ref().map(|h| h.status.clone()).unwrap_or(CompanionStatus {
        running: false,
        url: None,
        token: None,
        qr_svg: None,
    }))
}
