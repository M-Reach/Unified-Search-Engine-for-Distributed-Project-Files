use std::path::PathBuf;

use tauri::{Manager, State};
use tracing_subscriber::EnvFilter;
use unified_search_core::{SourceInfo, SystemStatus};
use unified_search_storage::MetadataStore;

pub struct AppState {
    pub store: MetadataStore,
    pub app_data_dir: PathBuf,
}

#[tauri::command]
async fn get_system_status(state: State<'_, AppState>) -> Result<SystemStatus, String> {
    let (sources_count, documents_count, indexed_count) = state
        .store
        .counts()
        .await
        .map_err(|e| e.to_string())?;

    Ok(SystemStatus {
        sources_count,
        documents_count,
        indexed_count,
        app_data_dir: state.app_data_dir.display().to_string(),
    })
}

#[tauri::command]
async fn list_sources(state: State<'_, AppState>) -> Result<Vec<SourceInfo>, String> {
    state.store.list_sources().await.map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse().unwrap()))
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from(".unified-search-data"));
            let db_path = app_data_dir.join("metadata.db");

            let store = tauri::async_runtime::block_on(MetadataStore::connect_file(&db_path))
                .expect("failed to initialize SQLite metadata store");

            app.manage(AppState {
                store,
                app_data_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_system_status, list_sources])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
