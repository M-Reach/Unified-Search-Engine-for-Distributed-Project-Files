mod commands;
mod companion;
mod state;
mod workers;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use tauri::Manager;
use tokio::sync::{Mutex, Notify};
use tracing::info;
use tracing_subscriber::EnvFilter;
use unified_search_connectors::LocalFsConnector;
use unified_search_extractor::ExtractousExtractor;
use unified_search_index::{LocalSemanticEmbedder, TantivySearchEngine};
use unified_search_storage::MetadataStore;

pub use state::{AppState, SyncResultDto};
use workers::{spawn_cloud_delta_poller, spawn_extraction_worker, start_source_watcher};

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
            let index_dir = app_data_dir.join("tantivy_index");

            let store = tauri::async_runtime::block_on(MetadataStore::connect_file(&db_path))
                .expect("failed to initialize SQLite metadata store");
            let search_engine = Arc::new(
                TantivySearchEngine::open_or_create(&index_dir)
                    .expect("failed to initialize Tantivy search index"),
            );

            // If Tantivy index is empty but SQLite has previously extracted docs, queue them for indexing
            if search_engine.num_docs() == 0 {
                if let Ok((_, _, indexed_count)) = tauri::async_runtime::block_on(store.counts()) {
                    if indexed_count > 0 {
                        let _ = tauri::async_runtime::block_on(store.reset_indexed_to_pending());
                        info!(
                            "Queued {} previously extracted documents for Tantivy indexing",
                            indexed_count
                        );
                    }
                }
            }

            let local_connector = LocalFsConnector::new();
            let extractor = Arc::new(ExtractousExtractor::new());
            let embedder = Arc::new(LocalSemanticEmbedder::new());
            let extract_signal = Arc::new(Notify::new());
            let watchers = Arc::new(Mutex::new(HashMap::new()));

            // Start background extraction + Tantivy + vector embedding worker
            spawn_extraction_worker(
                app.handle().clone(),
                store.clone(),
                extractor.clone(),
                search_engine.clone(),
                embedder.clone(),
                extract_signal.clone(),
                app_data_dir.clone(),
            );
            extract_signal.notify_one();

            // Start periodic cloud delta-sync poller (Box, Google Drive, OneDrive)
            spawn_cloud_delta_poller(
                app.handle().clone(),
                store.clone(),
                search_engine.clone(),
                extract_signal.clone(),
                app_data_dir.clone(),
            );

            // Start live file watchers for all existing enabled local sources
            let existing_sources = tauri::async_runtime::block_on(store.list_sources())
                .unwrap_or_default();
            let app_handle = app.handle().clone();
            let store_clone = store.clone();
            let search_clone = search_engine.clone();
            let connector_clone = local_connector.clone();
            let signal_clone = extract_signal.clone();
            let watchers_clone = watchers.clone();
            tauri::async_runtime::spawn(async move {
                for src in existing_sources {
                    start_source_watcher(
                        app_handle.clone(),
                        store_clone.clone(),
                        search_clone.clone(),
                        connector_clone.clone(),
                        signal_clone.clone(),
                        watchers_clone.clone(),
                        src,
                    )
                    .await;
                }
            });

            app.manage(AppState {
                store,
                local_connector,
                extractor,
                search_engine,
                embedder,
                extract_signal,
                watchers,
                companion: Arc::new(Mutex::new(None)),
                app_data_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search::get_system_status,
            commands::sources::list_sources,
            commands::sources::add_local_source,
            commands::sources::connect_box_oauth,
            commands::sources::connect_box_token,
            commands::sources::connect_gdrive_oauth,
            commands::sources::connect_gdrive_token,
            commands::sources::connect_onedrive_oauth,
            commands::sources::connect_onedrive_token,
            commands::sources::connect_imap_source,
            commands::sources::connect_sftp_source,
            commands::sources::remove_source,
            commands::sources::sync_source,
            commands::search::trigger_extraction,
            commands::search::retry_failed_extractions,
            commands::companion::start_companion,
            commands::companion::stop_companion,
            commands::companion::get_companion_status,
            commands::search::search_documents,
            commands::search::open_document,
            commands::preview::get_document_preview,
            commands::search::list_folders,
            commands::search::list_documents,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
