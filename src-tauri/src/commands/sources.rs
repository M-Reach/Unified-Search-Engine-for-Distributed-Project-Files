use std::path::Path;
use std::time::Duration;

use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;
use tracing::info;
use unified_search_connectors::{
    await_oauth_callback, build_authorize_url, build_gdrive_authorize_url,
    build_onedrive_authorize_url, exchange_code_for_tokens, exchange_gdrive_code,
    exchange_onedrive_code, BoxConnector, BoxCredentials, BoxOAuthConfig, Connector,
    GoogleDriveConnector, GoogleDriveCredentials, GoogleDriveOAuthConfig, ImapConnector,
    ImapCredentials, OneDriveConnector, OneDriveCredentials, OneDriveOAuthConfig, SftpConnector,
    SftpCredentials, BOX_OAUTH_CALLBACK_PORT, GDRIVE_OAUTH_CALLBACK_PORT,
    ONEDRIVE_OAUTH_CALLBACK_PORT,
};
use unified_search_core::{SourceInfo, SourceKind};
use uuid::Uuid;

use crate::state::{
    load_box_connector, load_gdrive_connector, load_imap_connector, load_onedrive_connector,
    load_sftp_connector, AppState, SyncResultDto,
};
use crate::workers::start_source_watcher;

#[tauri::command]
pub async fn list_sources(state: State<'_, AppState>) -> Result<Vec<SourceInfo>, String> {
    state.store.list_sources().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_local_source(
    app: AppHandle,
    state: State<'_, AppState>,
    name: Option<String>,
    root_path: String,
) -> Result<SourceInfo, String> {
    let path = Path::new(&root_path);
    if !path.is_dir() {
        return Err(format!("Selected path is not a directory: {root_path}"));
    }

    let normalized_root = root_path.replace('\\', "/");
    let display_name = name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| {
            path.file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| normalized_root.clone())
        });

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::LocalFs,
        root_path: normalized_root,
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let items = state
        .local_connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, source.kind, &items)
        .await
        .map_err(|e| e.to_string())?;

    info!(
        "Added local source '{}' ({}): {} folders, {} docs",
        source.name, source.root_path, summary.folders_synced, summary.documents_added
    );

    start_source_watcher(
        app.clone(),
        state.store.clone(),
        state.local_connector.clone(),
        state.extract_signal.clone(),
        state.watchers.clone(),
        source.clone(),
    )
    .await;

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "source disappeared after insert".to_string())
}

async fn finalize_box_source(
    app: &AppHandle,
    state: &State<'_, AppState>,
    creds: BoxCredentials,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let connector = BoxConnector::new(
        creds.access_token.clone(),
        state.app_data_dir.join("box_cache"),
    );

    let account_name = connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("Box ({account_name})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::Box,
        root_path: "0".to_string(),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::Box, &items)
        .await
        .map_err(|e| e.to_string())?;

    // Initialize Events API stream_position cursor for incremental change detection
    if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
        let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
    }

    info!(
        "Connected Box source '{}': {} folders, {} docs",
        source.name, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Box source disappeared after insert".to_string())
}

#[tauri::command]
pub async fn connect_box_oauth(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let config = BoxOAuthConfig::new(client_id.trim(), client_secret.trim());
    let csrf_state = Uuid::new_v4().to_string();
    let auth_url = build_authorize_url(&config, &csrf_state).map_err(|e| e.to_string())?;

    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| format!("Failed to open browser for Box OAuth: {e}"))?;

    let code = await_oauth_callback(
        BOX_OAUTH_CALLBACK_PORT,
        &csrf_state,
        Duration::from_secs(180),
    )
    .await
    .map_err(|e| e.to_string())?;

    let creds = exchange_code_for_tokens(&config, &code)
        .await
        .map_err(|e| e.to_string())?;

    finalize_box_source(&app, &state, creds, source_name).await
}

#[tauri::command]
pub async fn connect_box_token(
    app: AppHandle,
    state: State<'_, AppState>,
    access_token: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let token = access_token.trim();
    if token.is_empty() {
        return Err("Box access token cannot be empty".to_string());
    }
    let creds = BoxCredentials::from_developer_token(token);
    finalize_box_source(&app, &state, creds, source_name).await
}

#[tauri::command]
pub async fn connect_imap_source(
    app: AppHandle,
    state: State<'_, AppState>,
    host: String,
    port: Option<u16>,
    username: String,
    password: String,
    mailbox: Option<String>,
    max_messages: Option<u32>,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let host = host.trim().to_string();
    let username = username.trim().to_string();
    if host.is_empty() || username.is_empty() || password.is_empty() {
        return Err("IMAP host, username, and password are required".to_string());
    }

    let mbox = mailbox
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "INBOX".to_string());

    let creds = ImapCredentials::new(
        host.clone(),
        port.unwrap_or(993),
        username.clone(),
        password,
        mbox.clone(),
        max_messages.unwrap_or(100),
    );

    let connector = ImapConnector::new(creds.clone(), state.app_data_dir.join("imap_cache"));
    connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("Email ({username})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::Imap,
        root_path: format!("{host}:{}/{mbox}", creds.port),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::Imap, &items)
        .await
        .map_err(|e| e.to_string())?;

    info!(
        "Connected IMAP source '{}' ({}): {} folders, {} items",
        source.name, source.root_path, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "IMAP source disappeared after insert".to_string())
}

#[tauri::command]
pub async fn connect_sftp_source(
    app: AppHandle,
    state: State<'_, AppState>,
    host: String,
    port: Option<u16>,
    username: String,
    password: String,
    remote_path: Option<String>,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let host = host.trim().to_string();
    let username = username.trim().to_string();
    if host.is_empty() || username.is_empty() || password.is_empty() {
        return Err("SFTP host, username, and password are required".to_string());
    }

    let rpath = remote_path
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "/".to_string());

    let creds = SftpCredentials::new(
        host.clone(),
        port.unwrap_or(22),
        username,
        password,
        rpath,
    );

    let connector = SftpConnector::new(creds.clone(), state.app_data_dir.join("sftp_cache"));
    connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("NAS ({host})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::Sftp,
        root_path: format!("{}:{}{}", creds.host, creds.port, creds.remote_path),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::Sftp, &items)
        .await
        .map_err(|e| e.to_string())?;

    info!(
        "Connected SFTP source '{}' ({}): {} folders, {} docs",
        source.name, source.root_path, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "SFTP source disappeared after insert".to_string())
}

async fn finalize_gdrive_source(
    app: &AppHandle,
    state: &State<'_, AppState>,
    creds: GoogleDriveCredentials,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let connector = GoogleDriveConnector::new(
        creds.access_token.clone(),
        state.app_data_dir.join("gdrive_cache"),
    );

    let account = connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("Google Drive ({account})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::GoogleDrive,
        root_path: "GDrive:/".to_string(),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::GoogleDrive, &items)
        .await
        .map_err(|e| e.to_string())?;

    if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
        let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
    }

    info!(
        "Connected Google Drive source '{}': {} folders, {} docs",
        source.name, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Google Drive source disappeared after insert".to_string())
}

async fn finalize_onedrive_source(
    app: &AppHandle,
    state: &State<'_, AppState>,
    creds: OneDriveCredentials,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let connector = OneDriveConnector::new(
        creds.access_token.clone(),
        state.app_data_dir.join("onedrive_cache"),
    );

    let account = connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("OneDrive ({account})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::OneDrive,
        root_path: "OneDrive:/".to_string(),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::OneDrive, &items)
        .await
        .map_err(|e| e.to_string())?;

    if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
        let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
    }

    info!(
        "Connected OneDrive source '{}': {} folders, {} docs",
        source.name, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "OneDrive source disappeared after insert".to_string())
}

#[tauri::command]
pub async fn connect_gdrive_oauth(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let config = GoogleDriveOAuthConfig::new(client_id.trim(), client_secret.trim());
    let csrf = Uuid::new_v4().to_string();
    let auth_url = build_gdrive_authorize_url(&config, &csrf).map_err(|e| e.to_string())?;

    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| format!("Failed to open browser for Google OAuth: {e}"))?;

    let code = await_oauth_callback(GDRIVE_OAUTH_CALLBACK_PORT, &csrf, Duration::from_secs(180))
        .await
        .map_err(|e| e.to_string())?;

    let creds = exchange_gdrive_code(&config, &code)
        .await
        .map_err(|e| e.to_string())?;

    finalize_gdrive_source(&app, &state, creds, source_name).await
}

#[tauri::command]
pub async fn connect_gdrive_token(
    app: AppHandle,
    state: State<'_, AppState>,
    access_token: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let token = access_token.trim();
    if token.is_empty() {
        return Err("Google Drive access token cannot be empty".to_string());
    }
    finalize_gdrive_source(
        &app,
        &state,
        GoogleDriveCredentials::from_access_token(token),
        source_name,
    )
    .await
}

#[tauri::command]
pub async fn connect_onedrive_oauth(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let config = OneDriveOAuthConfig::new(client_id.trim(), client_secret.trim());
    let csrf = Uuid::new_v4().to_string();
    let auth_url = build_onedrive_authorize_url(&config, &csrf).map_err(|e| e.to_string())?;

    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| format!("Failed to open browser for Microsoft OAuth: {e}"))?;

    let code = await_oauth_callback(ONEDRIVE_OAUTH_CALLBACK_PORT, &csrf, Duration::from_secs(180))
        .await
        .map_err(|e| e.to_string())?;

    let creds = exchange_onedrive_code(&config, &code)
        .await
        .map_err(|e| e.to_string())?;

    finalize_onedrive_source(&app, &state, creds, source_name).await
}

#[tauri::command]
pub async fn connect_onedrive_token(
    app: AppHandle,
    state: State<'_, AppState>,
    access_token: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let token = access_token.trim();
    if token.is_empty() {
        return Err("OneDrive access token cannot be empty".to_string());
    }
    finalize_onedrive_source(
        &app,
        &state,
        OneDriveCredentials::from_access_token(token),
        source_name,
    )
    .await
}

#[tauri::command]
pub async fn remove_source(
    app: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
) -> Result<(), String> {
    if let Some(handle) = state.watchers.lock().await.remove(&source_id) {
        handle.abort();
    }
    state
        .search_engine
        .delete_source_documents(&source_id)
        .map_err(|e| e.to_string())?;
    state.search_engine.commit().map_err(|e| e.to_string())?;
    state
        .store
        .delete_source(&source_id)
        .await
        .map_err(|e| e.to_string())?;
    let _ = app.emit("sync-updated", &source_id);
    Ok(())
}

#[tauri::command]
pub async fn sync_source(
    app: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
) -> Result<SyncResultDto, String> {
    let source = state
        .store
        .get_source(&source_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Source not found: {source_id}"))?;

    let items = match source.kind {
        SourceKind::LocalFs => state
            .local_connector
            .full_scan(&source)
            .await
            .map_err(|e| e.to_string())?,
        SourceKind::Box => {
            let connector =
                load_box_connector(&state.store, &state.app_data_dir, &source.id).await?;
            let scanned = connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?;
            if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
                let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
            }
            scanned
        }
        SourceKind::Imap => {
            let connector =
                load_imap_connector(&state.store, &state.app_data_dir, &source.id).await?;
            connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?
        }
        SourceKind::GoogleDrive => {
            let connector =
                load_gdrive_connector(&state.store, &state.app_data_dir, &source.id).await?;
            let scanned = connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?;
            if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
                let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
            }
            scanned
        }
        SourceKind::OneDrive => {
            let connector =
                load_onedrive_connector(&state.store, &state.app_data_dir, &source.id).await?;
            let scanned = connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?;
            if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
                let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
            }
            scanned
        }
        SourceKind::Sftp => {
            let connector =
                load_sftp_connector(&state.store, &state.app_data_dir, &source.id).await?;
            connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?
        }
    };

    let summary = state
        .store
        .sync_source_items(&source.id, source.kind, &items)
        .await
        .map_err(|e| e.to_string())?;

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    Ok(SyncResultDto {
        source_id: source.id,
        folders_synced: summary.folders_synced,
        documents_added: summary.documents_added,
        documents_updated: summary.documents_updated,
        documents_unchanged: summary.documents_unchanged,
        documents_removed: summary.documents_removed,
    })
}
