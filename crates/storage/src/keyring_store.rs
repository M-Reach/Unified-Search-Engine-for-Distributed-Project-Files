//! OS-native credential storage backed by Windows Credential Manager,
//! macOS Keychain, and Linux Secret Service via the `keyring` crate.

use keyring::Entry;
use tracing::{debug, warn};
use unified_search_core::{CoreError, Result};

const KEYRING_SERVICE: &str = "de.tum.ccbe.unified-search";

pub struct CredentialVault;

impl CredentialVault {
    fn entry(source_id: &str) -> Result<Entry> {
        Entry::new(KEYRING_SERVICE, source_id)
            .map_err(|e| CoreError::Storage(format!("keyring entry init failed: {e}")))
    }

    pub fn save(source_id: &str, secret_json: &str) -> Result<()> {
        let entry = Self::entry(source_id)?;
        entry
            .set_password(secret_json)
            .map_err(|e| CoreError::Storage(format!("keyring set_password failed: {e}")))?;
        debug!("stored credentials for source {} in OS keyring", source_id);
        Ok(())
    }

    pub fn load(source_id: &str) -> Result<Option<String>> {
        let entry = Self::entry(source_id)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => {
                warn!("keyring get_password failed for {}: {}", source_id, e);
                Err(CoreError::Storage(format!(
                    "keyring get_password failed: {e}"
                )))
            }
        }
    }

    pub fn delete(source_id: &str) -> Result<()> {
        let entry = Self::entry(source_id)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(CoreError::Storage(format!(
                "keyring delete_credential failed: {e}"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyring_roundtrip_stores_and_deletes_secret() {
        let key = format!("test-source-{}", std::process::id());
        let secret = r#"{"access_token":"secret_tok_123"}"#;

        CredentialVault::save(&key, secret).unwrap();
        let loaded = CredentialVault::load(&key).unwrap();
        assert_eq!(loaded.as_deref(), Some(secret));

        CredentialVault::delete(&key).unwrap();
        let after = CredentialVault::load(&key).unwrap();
        assert_eq!(after, None);
    }
}
