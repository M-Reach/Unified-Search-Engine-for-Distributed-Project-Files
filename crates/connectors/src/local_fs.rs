use std::path::{Path, PathBuf};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use notify::RecursiveMode;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use notify_debouncer_mini::new_debouncer;
use tokio::sync::mpsc;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tracing::debug;
use tracing::warn;
use unified_search_core::{
    ChangeEvent, ChangeKind, Connector, ConnectorCapabilities, CoreError, RemoteItem, Result,
    SourceInfo, SourceKind,
};
use walkdir::{DirEntry, WalkDir};

const IGNORED_DIR_NAMES: &[&str] = &[
    ".git",
    ".svn",
    ".hg",
    "node_modules",
    "target",
    "$RECYCLE.BIN",
    "System Volume Information",
    "__pycache__",
];

#[derive(Debug, Default, Clone)]
pub struct LocalFsConnector;

impl LocalFsConnector {
    pub fn new() -> Self {
        Self
    }
}

fn should_skip_entry(entry: &DirEntry) -> bool {
    if entry.depth() == 0 {
        return false;
    }
    let name = entry.file_name().to_string_lossy();
    if entry.file_type().is_dir() && IGNORED_DIR_NAMES.iter().any(|d| d.eq_ignore_ascii_case(&name))
    {
        return true;
    }
    // Skip Windows/Office temporary lock files (e.g. ~$Report.docx)
    if name.starts_with("~$") || name.eq_ignore_ascii_case(".DS_Store") || name.eq_ignore_ascii_case("Thumbs.db") {
        return true;
    }
    false
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn should_skip_path(path: &Path, root: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    for component in rel.components() {
        let name = component.as_os_str().to_string_lossy();
        if IGNORED_DIR_NAMES.iter().any(|d| d.eq_ignore_ascii_case(&name))
            || name.starts_with("~$")
            || name.eq_ignore_ascii_case(".DS_Store")
            || name.eq_ignore_ascii_case("Thumbs.db")
        {
            return true;
        }
    }
    false
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn build_remote_item(path: &Path, root: &Path) -> std::io::Result<RemoteItem> {
    let meta = std::fs::metadata(path)?;
    let is_folder = meta.is_dir();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| normalize_path(path));

    let norm_path = normalize_path(path);
    let norm_root = normalize_path(root);

    let parent_external_id = path.parent().and_then(|parent| {
        let p = normalize_path(parent);
        if p == norm_root || p.is_empty() {
            None
        } else {
            Some(p)
        }
    });

    let extension = if is_folder {
        None
    } else {
        path.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| !e.is_empty())
    };

    let mime_type = if is_folder {
        None
    } else {
        mime_guess::from_path(path)
            .first()
            .map(|m| m.essence_str().to_string())
    };

    let created_at = meta.created().ok().map(DateTime::<Utc>::from);
    let modified_at = meta.modified().ok().map(DateTime::<Utc>::from);

    Ok(RemoteItem {
        external_id: norm_path.clone(),
        parent_external_id,
        name,
        path: norm_path,
        is_folder,
        extension,
        mime_type,
        size_bytes: if is_folder { 0 } else { meta.len() as i64 },
        created_at,
        modified_at,
        content_hash: None,
    })
}

#[async_trait]
impl Connector for LocalFsConnector {
    fn kind(&self) -> SourceKind {
        SourceKind::LocalFs
    }

    fn capabilities(&self) -> ConnectorCapabilities {
        ConnectorCapabilities {
            supports_realtime_watch: true,
            supports_delta_sync: false,
            requires_auth: false,
        }
    }

    async fn full_scan(&self, source: &SourceInfo) -> Result<Vec<RemoteItem>> {
        let root = PathBuf::from(&source.root_path);
        if !root.exists() {
            return Err(CoreError::NotFound(format!(
                "local directory does not exist: {}",
                source.root_path
            )));
        }

        tokio::task::spawn_blocking(move || {
            let mut items = Vec::new();
            let walker = WalkDir::new(&root)
                .follow_links(false)
                .into_iter()
                .filter_entry(|e| !should_skip_entry(e));

            for entry in walker {
                match entry {
                    Ok(entry) => {
                        if entry.depth() == 0 {
                            continue;
                        }
                        match build_remote_item(entry.path(), &root) {
                            Ok(item) => items.push(item),
                            Err(err) => {
                                warn!("skipping unreadable path {:?}: {}", entry.path(), err);
                            }
                        }
                    }
                    Err(err) => {
                        warn!("walkdir error: {}", err);
                    }
                }
            }
            Ok(items)
        })
        .await
        .map_err(|e| CoreError::Connector(format!("scan task panicked: {e}")))?
    }

    async fn start_watch(
        &self,
        source: &SourceInfo,
        tx: mpsc::Sender<ChangeEvent>,
    ) -> Result<()> {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let _ = (source, tx);
            return Ok(());
        }

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let root = PathBuf::from(&source.root_path);
        if !root.exists() {
            return Err(CoreError::NotFound(format!(
                "watch directory does not exist: {}",
                source.root_path
            )));
        }

        let source_id = source.id.clone();

        tokio::task::spawn_blocking(move || {
            let (raw_tx, raw_rx) = std::sync::mpsc::channel();
            let mut debouncer = match new_debouncer(Duration::from_millis(500), raw_tx) {
                Ok(d) => d,
                Err(err) => {
                    warn!("failed to create file watcher for {}: {}", source_id, err);
                    return;
                }
            };

            if let Err(err) = debouncer.watcher().watch(&root, RecursiveMode::Recursive) {
                warn!("failed to watch {:?}: {}", root, err);
                return;
            }

            debug!("started watching {:?}", root);

            loop {
                if tx.is_closed() {
                    debug!("watcher channel closed for {}, stopping watcher", source_id);
                    break;
                }

                match raw_rx.recv_timeout(Duration::from_millis(500)) {
                    Ok(Ok(events)) => {
                        for event in events {
                            let path = event.path;
                            if path == root || should_skip_path(&path, &root) {
                                continue;
                            }

                            let norm_path = normalize_path(&path);
                            let change = if path.exists() {
                                match build_remote_item(&path, &root) {
                                    Ok(item) => ChangeEvent {
                                        source_id: source_id.clone(),
                                        kind: ChangeKind::Modified,
                                        item: Some(item),
                                        path: norm_path,
                                    },
                                    Err(_) => continue,
                                }
                            } else {
                                ChangeEvent {
                                    source_id: source_id.clone(),
                                    kind: ChangeKind::Deleted,
                                    item: None,
                                    path: norm_path,
                                }
                            };

                            if tx.blocking_send(change).is_err() {
                                return;
                            }
                        }
                    }
                    Ok(Err(err)) => {
                        warn!("watch error on {:?}: {:?}", root, err);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            });

            Ok(())
        }
    }

    async fn fetch_local_file(&self, _source: &SourceInfo, external_id: &str) -> Result<PathBuf> {
        let path = PathBuf::from(external_id);
        if !path.exists() {
            return Err(CoreError::NotFound(format!(
                "file not found: {external_id}"
            )));
        }
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "unified_search_{}_{}",
            label,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn full_scan_discovers_nested_folders_and_metadata() {
        let root = make_temp_dir("scan");
        let sub = root.join("Reports");
        let ignored = root.join("node_modules");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir_all(&ignored).unwrap();
        fs::write(sub.join("Site_Analysis.pdf"), b"%PDF-1.4 fake").unwrap();
        fs::write(ignored.join("skip.js"), b"console.log(1)").unwrap();

        let source = SourceInfo {
            id: "src-local".to_string(),
            name: "Temp".to_string(),
            kind: SourceKind::LocalFs,
            root_path: root.to_string_lossy().to_string(),
            enabled: true,
            last_synced_at: None,
        };

        let connector = LocalFsConnector::new();
        let items = connector.full_scan(&source).await.unwrap();

        // Should contain Reports folder + Site_Analysis.pdf, and ignore node_modules
        assert_eq!(items.len(), 2);
        let pdf = items.iter().find(|i| i.name == "Site_Analysis.pdf").unwrap();
        assert!(!pdf.is_folder);
        assert_eq!(pdf.extension.as_deref(), Some("pdf"));
        assert_eq!(pdf.mime_type.as_deref(), Some("application/pdf"));
        assert_eq!(pdf.size_bytes, 13);
        assert!(pdf.parent_external_id.is_some());

        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn watcher_emits_created_and_deleted_events() {
        let root = make_temp_dir("watch");
        let source = SourceInfo {
            id: "src-watch".to_string(),
            name: "Watch".to_string(),
            kind: SourceKind::LocalFs,
            root_path: root.to_string_lossy().to_string(),
            enabled: true,
            last_synced_at: None,
        };

        let connector = LocalFsConnector::new();
        let (tx, mut rx) = mpsc::channel(32);
        connector.start_watch(&source, tx).await.unwrap();

        // Give OS watcher a brief moment to register
        tokio::time::sleep(Duration::from_millis(200)).await;

        let file_path = root.join("meeting_notes.txt");
        fs::write(&file_path, b"smart-building concept").unwrap();

        let evt = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("timed out waiting for create event")
            .expect("channel closed unexpectedly");
        assert_eq!(evt.kind, ChangeKind::Modified);
        assert!(evt.path.ends_with("meeting_notes.txt"));

        fs::remove_file(&file_path).unwrap();

        let del_evt = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("timed out waiting for delete event")
            .expect("channel closed unexpectedly");
        assert_eq!(del_evt.kind, ChangeKind::Deleted);

        drop(rx);
        let _ = fs::remove_dir_all(&root);
    }
}
