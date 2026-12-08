use chrono::Utc;
use unified_search_core::{CoreError, Result, SourceInfo};

use crate::keyring_store::CredentialVault;
use crate::schema::parse_source_row;
use crate::MetadataStore;

impl MetadataStore {
    pub async fn upsert_source(&self, source: &SourceInfo) -> Result<()> {
        let last_synced = source.last_synced_at.map(|dt| dt.to_rfc3339());
        sqlx::query(
            r#"
            INSERT INTO sources (id, name, kind, root_path, enabled, last_synced_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                root_path = excluded.root_path,
                enabled = excluded.enabled,
                last_synced_at = excluded.last_synced_at
            "#,
        )
        .bind(&source.id)
        .bind(&source.name)
        .bind(source.kind.as_str())
        .bind(&source.root_path)
        .bind(if source.enabled { 1_i64 } else { 0_i64 })
        .bind(last_synced)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn get_source(&self, source_id: &str) -> Result<Option<SourceInfo>> {
        let row = sqlx::query(
            "SELECT id, name, kind, root_path, enabled, last_synced_at FROM sources WHERE id = ?1",
        )
        .bind(source_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok(row.map(|r| parse_source_row(&r)))
    }

    pub async fn delete_source(&self, source_id: &str) -> Result<()> {
        if self.use_os_keyring {
            let _ = CredentialVault::delete(source_id);
        }
        sqlx::query("DELETE FROM sources WHERE id = ?1")
            .bind(source_id)
            .execute(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn list_sources(&self) -> Result<Vec<SourceInfo>> {
        let rows = sqlx::query(
            "SELECT id, name, kind, root_path, enabled, last_synced_at FROM sources ORDER BY name ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok(rows.iter().map(parse_source_row).collect())
    }

    pub async fn save_credentials(&self, source_id: &str, credentials_json: &str) -> Result<()> {
        if self.use_os_keyring {
            CredentialVault::save(source_id, credentials_json)?;
            // Remove any legacy plaintext copy from SQLite once safely stored in OS Keyring
            let _ = sqlx::query("DELETE FROM source_credentials WHERE source_id = ?1")
                .bind(source_id)
                .execute(&self.pool)
                .await;
            return Ok(());
        }

        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO source_credentials (source_id, credentials_json, updated_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(source_id) DO UPDATE SET
                credentials_json = excluded.credentials_json,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(source_id)
        .bind(credentials_json)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn get_credentials(&self, source_id: &str) -> Result<Option<String>> {
        if self.use_os_keyring {
            if let Ok(Some(secret)) = CredentialVault::load(source_id) {
                return Ok(Some(secret));
            }
            // Transparently migrate any legacy plaintext credential from SQLite -> OS Keyring
            let legacy: Option<String> = sqlx::query_scalar(
                "SELECT credentials_json FROM source_credentials WHERE source_id = ?1",
            )
            .bind(source_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

            if let Some(secret) = legacy {
                if CredentialVault::save(source_id, &secret).is_ok() {
                    let _ = sqlx::query("DELETE FROM source_credentials WHERE source_id = ?1")
                        .bind(source_id)
                        .execute(&self.pool)
                        .await;
                }
                return Ok(Some(secret));
            }
            return Ok(None);
        }

        let val: Option<String> = sqlx::query_scalar(
            "SELECT credentials_json FROM source_credentials WHERE source_id = ?1",
        )
        .bind(source_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(val)
    }

    pub async fn get_sync_cursor(&self, source_id: &str) -> Result<Option<String>> {
        let val: Option<Option<String>> =
            sqlx::query_scalar("SELECT sync_cursor FROM sources WHERE id = ?1")
                .bind(source_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(val.flatten())
    }

    pub async fn set_sync_cursor(&self, source_id: &str, cursor: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE sources SET sync_cursor = ?1 WHERE id = ?2")
            .bind(cursor)
            .bind(source_id)
            .execute(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }
}
