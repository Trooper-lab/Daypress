//! AEAD Secret Vault (`ChaCha20-Poly1305`) for server-only encrypted site secrets.
//!
//! Secrets are encrypted with a 256-bit key bound via AAD to the `secret_key` slot name,
//! using random 96-bit nonces from `ring::rand::SystemRandom`.

use crate::errors::AppError;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{Hmac, Mac};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305};
use ring::rand::{SecureRandom, SystemRandom};
use rusqlite::{params, Connection};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Envelope prefix for ChaCha20-Poly1305 encrypted secrets.
pub const ENVELOPE_PREFIX: &str = "dp_enc:v1:";

/// Option name in `options` storing the per-instance 256-bit random seed when no
/// external `DAYPRESS_SECRETS_KEY` or `DAYPRESS_PRO_MASTER_SECRET` is configured.
pub const INSTANCE_SECRETS_SEED_OPTION: &str = "daypress_instance_secrets_seed";

/// Domain separation label used with HMAC-SHA256 when deriving the 32-byte AEAD key.
const SECRETS_KEY_DOMAIN_LABEL: &[u8] = b"daypress:secrets:v1";

/// Derives a 256-bit AEAD key from an arbitrary non-empty secret string using HMAC-SHA256
/// with domain label `"daypress:secrets:v1"`.
pub fn derive_secrets_key(raw_secret: &str) -> Result<[u8; 32], AppError> {
    let trimmed = raw_secret.trim();
    if trimmed.is_empty() {
        return Err(AppError::Internal(
            "Secrets master key material must not be empty".to_string(),
        ));
    }
    let mut mac = HmacSha256::new_from_slice(trimmed.as_bytes())
        .map_err(|_| AppError::Internal("Failed to initialize HMAC-SHA256 key".to_string()))?;
    mac.update(SECRETS_KEY_DOMAIN_LABEL);
    let digest = mac.finalize().into_bytes();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    Ok(key)
}

/// Resolves the 256-bit AEAD secrets key in precedence order:
/// 1. `DAYPRESS_SECRETS_KEY` environment variable (trimmed, non-empty)
/// 2. `DAYPRESS_PRO_MASTER_SECRET` environment variable (trimmed, non-empty)
/// 3. Persistent 32-byte random hex seed stored in SQLite `options`
///    (`daypress_instance_secrets_seed`) via atomic `INSERT OR IGNORE`.
pub fn resolve_secrets_key(conn: &Connection) -> Result<[u8; 32], AppError> {
    if let Ok(env_key) = std::env::var("DAYPRESS_SECRETS_KEY") {
        if !env_key.trim().is_empty() {
            return derive_secrets_key(&env_key);
        }
    }

    if let Ok(master_key) = std::env::var("DAYPRESS_PRO_MASTER_SECRET") {
        if !master_key.trim().is_empty() {
            return derive_secrets_key(&master_key);
        }
    }

    resolve_instance_seed_key(conn)
}

/// Resolves (or atomically initializes) the SQLite-backed `daypress_instance_secrets_seed`
/// key without consulting environment variables.
pub fn resolve_instance_seed_key(conn: &Connection) -> Result<[u8; 32], AppError> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT option_value FROM options WHERE option_name = ?1 LIMIT 1",
            params![INSTANCE_SECRETS_SEED_OPTION],
            |r| r.get(0),
        )
        .ok()
        .filter(|s: &String| !s.trim().is_empty());

    if let Some(seed) = existing {
        return derive_secrets_key(&seed);
    }

    let mut seed_bytes = [0u8; 32];
    let rng = SystemRandom::new();
    rng.fill(&mut seed_bytes).map_err(|_| {
        AppError::Internal("SystemRandom failed generating secrets seed".to_string())
    })?;
    let seed_hex = hex::encode(seed_bytes);

    conn.execute(
        "INSERT OR IGNORE INTO options (option_name, option_value, autoload) VALUES (?1, ?2, 'no')",
        params![INSTANCE_SECRETS_SEED_OPTION, seed_hex],
    )?;

    let stored_seed: String = conn.query_row(
        "SELECT option_value FROM options WHERE option_name = ?1 LIMIT 1",
        params![INSTANCE_SECRETS_SEED_OPTION],
        |r| r.get(0),
    )?;
    if stored_seed.trim().is_empty() {
        return Err(AppError::Internal(
            "Persisted instance secrets seed is unexpectedly empty".to_string(),
        ));
    }
    derive_secrets_key(&stored_seed)
}

/// Encrypts `plaintext` with `CHACHA20_POLY1305`, binding it via AAD to `secret_key`.
/// Output envelope format: `dp_enc:v1:<base64url_nopad(nonce_12B)>.<base64url_nopad(ct_and_tag)>`.
pub fn encrypt_secret(
    key: &[u8; 32],
    secret_key: &str,
    plaintext: &str,
) -> Result<String, AppError> {
    let mut nonce_bytes = [0u8; 12];
    let rng = SystemRandom::new();
    rng.fill(&mut nonce_bytes)
        .map_err(|_| AppError::Internal("SystemRandom failed generating AEAD nonce".to_string()))?;

    let unbound = UnboundKey::new(&CHACHA20_POLY1305, key)
        .map_err(|_| AppError::Internal("Failed to construct ChaCha20-Poly1305 key".to_string()))?;
    let aead_key = LessSafeKey::new(unbound);

    let mut in_out = plaintext.as_bytes().to_vec();
    aead_key
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(secret_key.as_bytes()),
            &mut in_out,
        )
        .map_err(|_| AppError::Internal("AEAD encryption failed".to_string()))?;

    let nonce_b64 = URL_SAFE_NO_PAD.encode(nonce_bytes);
    let ct_b64 = URL_SAFE_NO_PAD.encode(&in_out);
    Ok(format!("{ENVELOPE_PREFIX}{nonce_b64}.{ct_b64}"))
}

/// Decrypts an `envelope` produced by [`encrypt_secret`], verifying AAD matches `secret_key`.
pub fn decrypt_secret(
    key: &[u8; 32],
    secret_key: &str,
    envelope: &str,
) -> Result<String, AppError> {
    let rest = envelope
        .trim()
        .strip_prefix(ENVELOPE_PREFIX)
        .ok_or_else(|| AppError::Internal("Invalid secret envelope prefix".to_string()))?;

    let mut parts = rest.split('.');
    let nonce_b64 = parts
        .next()
        .ok_or_else(|| AppError::Internal("Missing nonce in secret envelope".to_string()))?;
    let ct_b64 = parts
        .next()
        .ok_or_else(|| AppError::Internal("Missing ciphertext in secret envelope".to_string()))?;
    if parts.next().is_some() {
        return Err(AppError::Internal(
            "Malformed secret envelope: unexpected extra segments".to_string(),
        ));
    }

    let nonce_bytes = URL_SAFE_NO_PAD
        .decode(nonce_b64)
        .map_err(|_| AppError::Internal("Invalid base64 nonce in secret envelope".to_string()))?;
    let nonce = Nonce::try_assume_unique_for_key(&nonce_bytes)
        .map_err(|_| AppError::Internal("Invalid nonce length in secret envelope".to_string()))?;

    let mut ct_bytes = URL_SAFE_NO_PAD.decode(ct_b64).map_err(|_| {
        AppError::Internal("Invalid base64 ciphertext in secret envelope".to_string())
    })?;

    let unbound = UnboundKey::new(&CHACHA20_POLY1305, key)
        .map_err(|_| AppError::Internal("Failed to construct ChaCha20-Poly1305 key".to_string()))?;
    let aead_key = LessSafeKey::new(unbound);

    let pt = aead_key
        .open_in_place(nonce, Aad::from(secret_key.as_bytes()), &mut ct_bytes)
        .map_err(|_| {
            AppError::Internal("Secret decryption failed (wrong key or AAD mismatch)".to_string())
        })?;

    String::from_utf8(pt.to_vec())
        .map_err(|_| AppError::Internal("Decrypted secret is not valid UTF-8".to_string()))
}

/// Masks a plaintext secret safely using UTF-8 scalar values (never raw byte slicing).
///
/// - Empty -> `""`
/// - Length <= 8 chars -> `"••••••••"`
/// - Length > 8 chars -> `"••••<last 4 chars>"`
pub fn mask_secret_value(plaintext: &str) -> String {
    let count = plaintext.chars().count();
    if count == 0 {
        return String::new();
    }
    if count <= 8 {
        return "••••••••".to_string();
    }
    let tail_rev: Vec<char> = plaintext.chars().rev().take(4).collect();
    let tail: String = tail_rev.into_iter().rev().collect();
    format!("••••{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_secrets_encrypt_decrypt_roundtrip_and_aad_binding() {
        let key = derive_secrets_key("unit-test-master-secret-value").expect("key derivation");
        let secret_key = "ghl_api_token";
        let plaintext = "pit-12345678-abcd-efgh-ijkl-mnopqrstuvwx";

        let env1 = encrypt_secret(&key, secret_key, plaintext).expect("encrypt 1");
        let env2 = encrypt_secret(&key, secret_key, plaintext).expect("encrypt 2");
        assert!(env1.starts_with(ENVELOPE_PREFIX));
        assert_ne!(
            env1, env2,
            "Random 96-bit nonces must differ per encryption"
        );
        assert!(!env1.contains(plaintext));

        let dec = decrypt_secret(&key, secret_key, &env1).expect("decrypt");
        assert_eq!(dec, plaintext);

        // Wrong AAD (key-swap attack) must fail
        assert!(
            decrypt_secret(&key, "ghl_location_id", &env1).is_err(),
            "Decrypting with a different secret_key AAD must fail"
        );

        // Wrong encryption key must fail
        let other_key = derive_secrets_key("different-master-secret").expect("other key");
        assert!(
            decrypt_secret(&other_key, secret_key, &env1).is_err(),
            "Decrypting with wrong key must fail"
        );

        // Tampered ciphertext must fail
        let mut tampered = env1.clone();
        let last = tampered.pop().unwrap_or('A');
        tampered.push(if last == 'A' { 'B' } else { 'A' });
        assert!(decrypt_secret(&key, secret_key, &tampered).is_err());
    }

    #[test]
    fn test_mask_secret_value_utf8_safety() {
        assert_eq!(mask_secret_value(""), "");
        assert_eq!(mask_secret_value("short"), "••••••••");
        assert_eq!(mask_secret_value("12345678"), "••••••••");
        assert_eq!(mask_secret_value("123456789"), "••••6789");
        assert_eq!(mask_secret_value("pit-token-987654"), "••••7654");

        // Multi-byte UTF-8 characters (Dutch accents + emojis) never panic
        assert_eq!(mask_secret_value("één-twee"), "••••••••");
        assert_eq!(mask_secret_value("geheim-sleutel-één€"), "••••één€");
        assert_eq!(mask_secret_value("🔐🔑🔓abcd"), "••••••••");
        assert_eq!(mask_secret_value("🔐🔑🗝️🔓abcd"), "••••abcd");
        assert_eq!(mask_secret_value("12345🔐🔑🗝️🔓"), "••••🔑🗝️🔓");
    }

    #[test]
    fn test_resolve_instance_seed_key_is_persistent_and_idempotent() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        conn.execute_batch(
            "CREATE TABLE options (option_id INTEGER PRIMARY KEY AUTOINCREMENT, option_name TEXT NOT NULL UNIQUE, option_value TEXT NOT NULL, autoload TEXT NOT NULL DEFAULT 'yes');",
        )
        .expect("create options table");

        let k1 = resolve_instance_seed_key(&conn).expect("first seed key");
        let k2 = resolve_instance_seed_key(&conn).expect("second seed key");
        assert_eq!(k1, k2, "Subsequent calls must derive the exact same key");

        let autoload: String = conn
            .query_row(
                "SELECT autoload FROM options WHERE option_name = ?1",
                params![INSTANCE_SECRETS_SEED_OPTION],
                |r| r.get(0),
            )
            .expect("seed row exists");
        assert_eq!(autoload, "no");
    }
}
