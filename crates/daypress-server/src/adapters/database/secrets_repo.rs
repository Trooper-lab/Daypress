//! Repository for server-only AEAD-encrypted site secrets (`daypress_site_secrets`).

use super::Database;
use crate::crypto::secrets::{
    decrypt_secret, encrypt_secret, mask_secret_value, resolve_secrets_key,
};
use crate::errors::AppError;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Canonical secret keys managed in Daypress Core & Daypress Pro / Agency Desk.
pub const CANONICAL_SECRET_KEYS: &[&str] = &[
    "ghl_location_id",
    "ghl_api_token",
    "ghl_webhook_signing_secret",
    "monday_api_token",
    "captcha_secret_key",
    "email_postmark_token",
    "email_resend_api_key",
    "email_ses_access_key_id",
    "email_ses_secret_access_key",
    "email_ses_smtp_password",
    "email_smtp_password",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SecretMetadata {
    pub key: String,
    pub configured: bool,
    pub masked_preview: String,
    pub key_version: i64,
    pub updated_at: Option<String>,
}

impl Database {
    /// Reads and decrypts a server-only secret from `daypress_site_secrets`.
    pub fn get_secret(&self, secret_key: &str) -> Result<Option<String>, AppError> {
        let key_name = secret_key.trim();
        if key_name.is_empty() {
            return Err(AppError::BadRequest(
                "Secret key name must not be empty".to_string(),
            ));
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let ciphertext: Option<String> = conn
            .query_row(
                "SELECT ciphertext FROM daypress_site_secrets WHERE secret_key = ?1 LIMIT 1",
                params![key_name],
                |r| r.get(0),
            )
            .optional()?;
        let Some(ct) = ciphertext else {
            return Ok(None);
        };
        let master = resolve_secrets_key(&conn)?;
        let plaintext = decrypt_secret(&master, key_name, &ct)?;
        Ok(Some(plaintext))
    }

    /// Resolves a per-form override (`{base_key}:form:{form_id}`) if present and non-empty,
    /// otherwise falls back to the sitewide secret (`{base_key}`).
    pub fn get_secret_or_form_override(
        &self,
        base_key: &str,
        form_id: i64,
    ) -> Result<Option<String>, AppError> {
        if form_id > 0 {
            let scoped_key = format!("{}:form:{}", base_key.trim(), form_id);
            if let Some(val) = self.get_secret(&scoped_key)? {
                if !val.trim().is_empty() {
                    return Ok(Some(val));
                }
            }
        }
        self.get_secret(base_key)
    }

    /// Encrypts and persists a server-only secret into `daypress_site_secrets`.
    pub fn set_secret(&self, secret_key: &str, plaintext: &str) -> Result<(), AppError> {
        let key_name = secret_key.trim();
        if key_name.is_empty() || key_name.len() > 160 {
            return Err(AppError::BadRequest(
                "Secret key name must be between 1 and 160 characters".to_string(),
            ));
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let master = resolve_secrets_key(&conn)?;
        let ciphertext = encrypt_secret(&master, key_name, plaintext)?;
        conn.execute(
            r#"INSERT INTO daypress_site_secrets (secret_key, ciphertext, key_version, updated_at)
               VALUES (?1, ?2, 1, datetime('now'))
               ON CONFLICT(secret_key) DO UPDATE SET
                   ciphertext = excluded.ciphertext,
                   key_version = excluded.key_version,
                   updated_at = datetime('now')"#,
            params![key_name, ciphertext],
        )?;
        Ok(())
    }

    /// Deletes a secret from `daypress_site_secrets`.
    pub fn delete_secret(&self, secret_key: &str) -> Result<bool, AppError> {
        let key_name = secret_key.trim();
        if key_name.is_empty() {
            return Ok(false);
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let rows = conn.execute(
            "DELETE FROM daypress_site_secrets WHERE secret_key = ?1",
            params![key_name],
        )?;
        Ok(rows > 0)
    }

    /// Lists secret metadata (configured status, safe UTF-8 masked preview, version, updated_at).
    /// NEVER exposes plaintext or encrypted ciphertext envelopes.
    pub fn list_secret_metadata(&self) -> Result<Vec<SecretMetadata>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let master = resolve_secrets_key(&conn)?;

        let mut map: BTreeMap<String, SecretMetadata> = BTreeMap::new();
        for &canonical in CANONICAL_SECRET_KEYS {
            map.insert(
                canonical.to_string(),
                SecretMetadata {
                    key: canonical.to_string(),
                    configured: false,
                    masked_preview: String::new(),
                    key_version: 1,
                    updated_at: None,
                },
            );
        }

        let mut stmt = conn.prepare(
            "SELECT secret_key, ciphertext, key_version, updated_at FROM daypress_site_secrets ORDER BY secret_key ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;

        for row_res in rows {
            let (secret_key, ciphertext, key_version, updated_at) = row_res?;
            let masked_preview = match decrypt_secret(&master, &secret_key, &ciphertext) {
                Ok(pt) => mask_secret_value(&pt),
                Err(_) => "••••••••".to_string(),
            };
            map.insert(
                secret_key.clone(),
                SecretMetadata {
                    key: secret_key,
                    configured: true,
                    masked_preview,
                    key_version,
                    updated_at: Some(updated_at),
                },
            );
        }

        Ok(map.into_values().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::secrets::{ENVELOPE_PREFIX, INSTANCE_SECRETS_SEED_OPTION};

    #[test]
    fn test_secrets_repo_crud_metadata_masking_and_form_override() {
        let db = Database::new_in_memory().expect("in-memory db");

        // Initially canonical keys are listed as unconfigured
        let initial = db.list_secret_metadata().expect("list initial");
        assert!(initial
            .iter()
            .any(|m| m.key == "ghl_api_token" && !m.configured));

        // Set global GHL secrets
        let token = "pit-super-secret-ghl-token-9988";
        db.set_secret("ghl_api_token", token)
            .expect("set ghl_api_token");
        db.set_secret("ghl_location_id", "loc_xyz_123456")
            .expect("set ghl_location_id");

        // Verify stored ciphertext in DB is encrypted and never plaintext
        {
            let conn = db.conn.lock().unwrap();
            let raw_ct: String = conn
                .query_row(
                    "SELECT ciphertext FROM daypress_site_secrets WHERE secret_key = 'ghl_api_token'",
                    [],
                    |r| r.get(0),
                )
                .expect("stored row");
            assert!(raw_ct.starts_with(ENVELOPE_PREFIX));
            assert!(!raw_ct.contains(token));
        }

        // Roundtrip read
        assert_eq!(
            db.get_secret("ghl_api_token").expect("get").as_deref(),
            Some(token)
        );

        // Metadata exposes only masked preview, never plaintext or envelope
        let listed = db.list_secret_metadata().expect("list after set");
        let meta = listed
            .iter()
            .find(|m| m.key == "ghl_api_token")
            .expect("ghl_api_token meta");
        assert!(meta.configured);
        assert_eq!(meta.masked_preview, "••••9988");
        let json_str = serde_json::to_string(&listed).unwrap();
        assert!(!json_str.contains(token));
        assert!(!json_str.contains(ENVELOPE_PREFIX));

        // Per-form override resolution
        assert_eq!(
            db.get_secret_or_form_override("ghl_location_id", 42)
                .expect("fallback")
                .as_deref(),
            Some("loc_xyz_123456")
        );
        db.set_secret("ghl_location_id:form:42", "loc_override_42")
            .expect("set override");
        assert_eq!(
            db.get_secret_or_form_override("ghl_location_id", 42)
                .expect("override")
                .as_deref(),
            Some("loc_override_42")
        );

        // Delete secret
        assert!(db.delete_secret("ghl_api_token").expect("delete"));
        assert!(db.get_secret("ghl_api_token").expect("deleted").is_none());

        // `get_settings()` must never crash and `daypress_instance_secrets_seed` must remain excluded from bulk options
        let settings = db.get_settings().expect("get_settings");
        let settings_json = serde_json::to_string(&settings).unwrap();
        assert!(!settings_json.contains(INSTANCE_SECRETS_SEED_OPTION));
    }
}
