//! Repository & Retry Queue Worker for CRM Sync (`daypress_crm_sync_queue`),
//! Lead Scoring / Attribution metadata (`daypress_form_entries`), and
//! One-Time Thank-You PRG Tokens (`daypress_thankyou_tokens`).

use super::Database;
use crate::errors::AppError;
use crate::integrations::ghl::{execute_queued_ghl_job, GhlClientOptions};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{Duration as ChronoDuration, Utc};
use ring::rand::{SecureRandom, SystemRandom};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Exponential backoff schedule in seconds: 30s, 2m, 10m, 30m, 2h, 6h.
pub const CRM_RETRY_BACKOFF_SECS: &[i64] = &[30, 120, 600, 1800, 7200, 21600];

/// Default maximum attempts before transitioning a job to `'dead_letter'`.
pub const CRM_DEFAULT_MAX_ATTEMPTS: i64 = 6;

/// One-time thank-you token default TTL (15 minutes).
pub const THANKYOU_TOKEN_DEFAULT_TTL_SECS: i64 = 900;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CrmSyncJob {
    pub id: i64,
    pub provider: String,
    pub entry_id: i64,
    pub form_id: i64,
    pub action: String,
    pub payload_json: String,
    pub contact_id: Option<String>,
    pub status: String,
    pub attempt_count: i64,
    pub max_attempts: i64,
    pub next_retry_at: String,
    pub last_http_status: Option<i64>,
    pub last_error: Option<String>,
    pub dry_run: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CrmSyncQueueSummary {
    pub pending: i64,
    pub processing: i64,
    pub succeeded: i64,
    pub dead_letter: i64,
    pub dry_run: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct FormEntryCrmInfo {
    pub lead_score: Option<i64>,
    pub attribution_json: String,
    pub crm_status: String,
    pub crm_contact_id: Option<String>,
    pub crm_error: Option<String>,
}

fn utc_sqlite_now_plus_secs(secs: i64) -> String {
    (Utc::now() + ChronoDuration::seconds(secs))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

fn hash_token_sha256(raw_token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.trim().as_bytes());
    hex::encode(hasher.finalize())
}

fn truncate_utf8(input: &str, max_chars: usize) -> String {
    input.chars().take(max_chars).collect()
}

impl Database {
    /// Updates `lead_score` and `attribution_json` on an existing `daypress_form_entries` row.
    pub fn update_form_entry_lead_metadata(
        &self,
        entry_id: i64,
        lead_score: Option<i64>,
        attribution_json: &str,
    ) -> Result<bool, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let attr_clean = if attribution_json.trim().is_empty() {
            "{}"
        } else {
            attribution_json
        };
        let rows = conn.execute(
            "UPDATE daypress_form_entries SET lead_score = ?1, attribution_json = ?2 WHERE id = ?3",
            params![lead_score, attr_clean, entry_id],
        )?;
        Ok(rows > 0)
    }

    /// Updates `crm_status`, `crm_contact_id`, and `crm_error` on `daypress_form_entries`.
    pub fn update_form_entry_crm_status(
        &self,
        entry_id: i64,
        crm_status: &str,
        crm_contact_id: Option<&str>,
        crm_error: Option<&str>,
    ) -> Result<bool, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let err_truncated = crm_error.map(|s| truncate_utf8(s, 1000));
        let rows = conn.execute(
            "UPDATE daypress_form_entries SET crm_status = ?1, crm_contact_id = COALESCE(?2, crm_contact_id), crm_error = ?3 WHERE id = ?4",
            params![crm_status, crm_contact_id, err_truncated, entry_id],
        )?;
        Ok(rows > 0)
    }

    /// Reads CRM & scoring metadata for a single `daypress_form_entries` row.
    pub fn get_form_entry_crm_info(
        &self,
        entry_id: i64,
    ) -> Result<Option<FormEntryCrmInfo>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let row = conn
            .query_row(
                r#"SELECT lead_score, COALESCE(attribution_json, '{}'), COALESCE(crm_status, 'none'), crm_contact_id, crm_error
                   FROM daypress_form_entries WHERE id = ?1"#,
                params![entry_id],
                |r| {
                    Ok(FormEntryCrmInfo {
                        lead_score: r.get(0)?,
                        attribution_json: r.get(1)?,
                        crm_status: r.get(2)?,
                        crm_contact_id: r.get(3)?,
                        crm_error: r.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Enqueues a CRM sync job into `daypress_crm_sync_queue`.
    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_crm_sync_job(
        &self,
        provider: &str,
        entry_id: i64,
        form_id: i64,
        action: &str,
        payload_json: &str,
        contact_id: Option<&str>,
        dry_run: bool,
        initial_status: Option<&str>,
        attempt_count: i64,
        last_http_status: Option<i64>,
        last_error: Option<&str>,
        delay_secs: i64,
    ) -> Result<i64, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let status = initial_status.unwrap_or(if dry_run { "succeeded" } else { "pending" });
        let next_retry_at = utc_sqlite_now_plus_secs(delay_secs.max(0));
        let now_str = utc_sqlite_now_plus_secs(0);
        let err_truncated = last_error.map(|s| truncate_utf8(s, 1000));

        conn.execute(
            r#"INSERT INTO daypress_crm_sync_queue
               (provider, entry_id, form_id, action, payload_json, contact_id, status, attempt_count, max_attempts, next_retry_at, last_http_status, last_error, dry_run, created_at, updated_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)"#,
            params![
                provider,
                entry_id,
                form_id,
                action,
                payload_json,
                contact_id,
                status,
                attempt_count.max(0),
                CRM_DEFAULT_MAX_ATTEMPTS,
                next_retry_at,
                last_http_status,
                err_truncated,
                if dry_run { 1_i64 } else { 0_i64 },
                now_str,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    fn map_crm_sync_job_row(r: &rusqlite::Row) -> rusqlite::Result<CrmSyncJob> {
        Ok(CrmSyncJob {
            id: r.get(0)?,
            provider: r.get(1)?,
            entry_id: r.get(2)?,
            form_id: r.get(3)?,
            action: r.get(4)?,
            payload_json: r.get(5)?,
            contact_id: r.get(6)?,
            status: r.get(7)?,
            attempt_count: r.get(8)?,
            max_attempts: r.get(9)?,
            next_retry_at: r.get(10)?,
            last_http_status: r.get(11)?,
            last_error: r.get(12)?,
            dry_run: r.get::<_, i64>(13)? != 0,
            created_at: r.get(14)?,
            updated_at: r.get(15)?,
        })
    }

    /// Atomically claims up to `limit` due `'pending'` jobs (where `next_retry_at <= datetime('now')`)
    /// by transitioning them to `'processing'`.
    pub fn claim_due_crm_sync_jobs(&self, limit: usize) -> Result<Vec<CrmSyncJob>, AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let tx = conn.transaction()?;
        let lim = limit.clamp(1, 200) as i64;
        let now_str = utc_sqlite_now_plus_secs(0);

        let jobs: Vec<CrmSyncJob> = {
            let mut stmt = tx.prepare(
                r#"SELECT id, provider, entry_id, form_id, action, payload_json, contact_id, status,
                          attempt_count, max_attempts, next_retry_at, last_http_status, last_error,
                          dry_run, created_at, updated_at
                   FROM daypress_crm_sync_queue
                   WHERE status = 'pending' AND dry_run = 0 AND next_retry_at <= ?1
                   ORDER BY id ASC
                   LIMIT ?2"#,
            )?;
            let rows = stmt.query_map(params![now_str, lim], Self::map_crm_sync_job_row)?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        for job in &jobs {
            tx.execute(
                "UPDATE daypress_crm_sync_queue SET status = 'processing', updated_at = ?1 WHERE id = ?2 AND status = 'pending'",
                params![now_str, job.id],
            )?;
        }
        tx.commit()?;
        Ok(jobs)
    }

    /// Marks a claimed CRM sync job as `'succeeded'`.
    pub fn mark_crm_sync_job_succeeded(
        &self,
        job_id: i64,
        contact_id: Option<&str>,
        http_status: Option<i64>,
    ) -> Result<(), AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let now_str = utc_sqlite_now_plus_secs(0);
        conn.execute(
            r#"UPDATE daypress_crm_sync_queue
               SET status = 'succeeded',
                   attempt_count = attempt_count + 1,
                   contact_id = COALESCE(?1, contact_id),
                   last_http_status = ?2,
                   last_error = NULL,
                   updated_at = ?3
               WHERE id = ?4"#,
            params![contact_id, http_status, now_str, job_id],
        )?;
        Ok(())
    }

    /// Records a failed attempt and either schedules exponential backoff (`30s`, `2m`, `10m`, `30m`, `2h`, `6h`)
    /// or moves the job to `'dead_letter'` when `non_retryable` is true or `attempt_count >= max_attempts`.
    /// Returns the resulting status (`"pending"` or `"dead_letter"`).
    pub fn mark_crm_sync_job_failed_or_retry(
        &self,
        job_id: i64,
        http_status: Option<i64>,
        error_msg: &str,
        non_retryable: bool,
    ) -> Result<String, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let row: Option<(i64, i64)> = conn
            .query_row(
                "SELECT attempt_count, max_attempts FROM daypress_crm_sync_queue WHERE id = ?1",
                params![job_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((attempt_count, max_attempts)) = row else {
            return Err(AppError::NotFound(format!(
                "CRM sync job {job_id} not found"
            )));
        };

        let next_attempt = attempt_count + 1;
        let max_att = max_attempts.max(1);
        let now_str = utc_sqlite_now_plus_secs(0);
        let err_truncated = truncate_utf8(error_msg, 1000);

        if non_retryable || next_attempt >= max_att {
            conn.execute(
                r#"UPDATE daypress_crm_sync_queue
                   SET status = 'dead_letter',
                       attempt_count = ?1,
                       last_http_status = ?2,
                       last_error = ?3,
                       updated_at = ?4
                   WHERE id = ?5"#,
                params![next_attempt, http_status, err_truncated, now_str, job_id],
            )?;
            return Ok("dead_letter".to_string());
        }

        let idx = (next_attempt - 1).max(0) as usize;
        let backoff_secs = CRM_RETRY_BACKOFF_SECS
            .get(idx)
            .copied()
            .unwrap_or(*CRM_RETRY_BACKOFF_SECS.last().unwrap_or(&21600));
        let next_retry_at = utc_sqlite_now_plus_secs(backoff_secs);

        conn.execute(
            r#"UPDATE daypress_crm_sync_queue
               SET status = 'pending',
                   attempt_count = ?1,
                   next_retry_at = ?2,
                   last_http_status = ?3,
                   last_error = ?4,
                   updated_at = ?5
               WHERE id = ?6"#,
            params![
                next_attempt,
                next_retry_at,
                http_status,
                err_truncated,
                now_str,
                job_id
            ],
        )?;
        Ok("pending".to_string())
    }

    /// Resets a failed/dead_letter/pending job so it becomes immediately eligible for retry.
    pub fn reset_crm_sync_job_for_immediate_retry(&self, job_id: i64) -> Result<bool, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let now_str = utc_sqlite_now_plus_secs(0);
        let rows = conn.execute(
            r#"UPDATE daypress_crm_sync_queue
               SET status = 'pending',
                   next_retry_at = ?1,
                   attempt_count = CASE WHEN attempt_count >= max_attempts THEN max_attempts - 1 ELSE attempt_count END,
                   updated_at = ?1
               WHERE id = ?2 AND dry_run = 0"#,
            params![now_str, job_id],
        )?;
        Ok(rows > 0)
    }

    /// Lists CRM sync queue jobs (optionally filtered by `entry_id` and/or `status`) for `/d-admin/forms` and REST APIs.
    pub fn list_crm_sync_jobs(
        &self,
        entry_id: Option<i64>,
        status_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CrmSyncJob>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let lim = limit.clamp(1, 500) as i64;
        let status_clean = status_filter
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "all");

        let jobs = match (entry_id, status_clean) {
            (Some(eid), Some(st)) => {
                let mut stmt = conn.prepare(
                    r#"SELECT id, provider, entry_id, form_id, action, payload_json, contact_id, status,
                              attempt_count, max_attempts, next_retry_at, last_http_status, last_error,
                              dry_run, created_at, updated_at
                       FROM daypress_crm_sync_queue
                       WHERE entry_id = ?1 AND status = ?2
                       ORDER BY id DESC LIMIT ?3"#,
                )?;
                let rows = stmt.query_map(params![eid, st, lim], Self::map_crm_sync_job_row)?;
                rows.collect::<Result<Vec<_>, _>>()?
            }
            (Some(eid), None) => {
                let mut stmt = conn.prepare(
                    r#"SELECT id, provider, entry_id, form_id, action, payload_json, contact_id, status,
                              attempt_count, max_attempts, next_retry_at, last_http_status, last_error,
                              dry_run, created_at, updated_at
                       FROM daypress_crm_sync_queue
                       WHERE entry_id = ?1
                       ORDER BY id DESC LIMIT ?2"#,
                )?;
                let rows = stmt.query_map(params![eid, lim], Self::map_crm_sync_job_row)?;
                rows.collect::<Result<Vec<_>, _>>()?
            }
            (None, Some(st)) => {
                let mut stmt = conn.prepare(
                    r#"SELECT id, provider, entry_id, form_id, action, payload_json, contact_id, status,
                              attempt_count, max_attempts, next_retry_at, last_http_status, last_error,
                              dry_run, created_at, updated_at
                       FROM daypress_crm_sync_queue
                       WHERE status = ?1
                       ORDER BY id DESC LIMIT ?2"#,
                )?;
                let rows = stmt.query_map(params![st, lim], Self::map_crm_sync_job_row)?;
                rows.collect::<Result<Vec<_>, _>>()?
            }
            (None, None) => {
                let mut stmt = conn.prepare(
                    r#"SELECT id, provider, entry_id, form_id, action, payload_json, contact_id, status,
                              attempt_count, max_attempts, next_retry_at, last_http_status, last_error,
                              dry_run, created_at, updated_at
                       FROM daypress_crm_sync_queue
                       ORDER BY id DESC LIMIT ?1"#,
                )?;
                let rows = stmt.query_map(params![lim], Self::map_crm_sync_job_row)?;
                rows.collect::<Result<Vec<_>, _>>()?
            }
        };
        Ok(jobs)
    }

    /// Returns aggregate counts of CRM sync queue statuses for `/d-admin/forms`.
    pub fn get_crm_sync_queue_summary(&self) -> Result<CrmSyncQueueSummary, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let summary = conn.query_row(
            r#"SELECT
                   COALESCE(SUM(CASE WHEN status = 'pending' AND dry_run = 0 THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'processing' AND dry_run = 0 THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'succeeded' AND dry_run = 0 THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'dead_letter' AND dry_run = 0 THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN dry_run = 1 THEN 1 ELSE 0 END), 0)
               FROM daypress_crm_sync_queue"#,
            [],
            |r| {
                Ok(CrmSyncQueueSummary {
                    pending: r.get(0)?,
                    processing: r.get(1)?,
                    succeeded: r.get(2)?,
                    dead_letter: r.get(3)?,
                    dry_run: r.get(4)?,
                })
            },
        )?;
        Ok(summary)
    }

    /// Issues a cryptographically random one-time `dp_lead` token stored SHA-256 hashed
    /// in `daypress_thankyou_tokens` with a bounded TTL.
    pub fn create_thankyou_token(
        &self,
        form_id: i64,
        entry_id: i64,
        ttl_secs: i64,
    ) -> Result<String, AppError> {
        let mut raw_bytes = [0u8; 24];
        let rng = SystemRandom::new();
        rng.fill(&mut raw_bytes).map_err(|_| {
            AppError::Internal("SystemRandom failed generating thank-you token".to_string())
        })?;
        let raw_token = URL_SAFE_NO_PAD.encode(raw_bytes);
        let token_hash = hash_token_sha256(&raw_token);
        let expires_at = utc_sqlite_now_plus_secs(ttl_secs.max(30));

        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        conn.execute(
            r#"INSERT INTO daypress_thankyou_tokens (token_hash, form_id, entry_id, expires_at, consumed_at)
               VALUES (?1, ?2, ?3, ?4, NULL)"#,
            params![token_hash, form_id, entry_id, expires_at],
        )?;
        Ok(raw_token)
    }

    /// Validates and atomically consumes a one-time `dp_lead` token.
    /// Returns `Ok(Some((form_id, entry_id)))` once, and `Ok(None)` if missing, expired, or already consumed.
    pub fn consume_thankyou_token(&self, raw_token: &str) -> Result<Option<(i64, i64)>, AppError> {
        let trimmed = raw_token.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let token_hash = hash_token_sha256(trimmed);
        let now_str = utc_sqlite_now_plus_secs(0);

        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let tx = conn.transaction()?;
        let updated = tx.execute(
            r#"UPDATE daypress_thankyou_tokens
               SET consumed_at = ?1
               WHERE token_hash = ?2 AND consumed_at IS NULL AND expires_at > ?1"#,
            params![now_str, token_hash],
        )?;
        if updated == 0 {
            tx.commit()?;
            return Ok(None);
        }
        let ids: Option<(i64, i64)> = tx
            .query_row(
                "SELECT form_id, entry_id FROM daypress_thankyou_tokens WHERE token_hash = ?1",
                params![token_hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        tx.commit()?;
        Ok(ids)
    }
}

/// Processes up to `limit` due CRM sync jobs immediately.
/// Exposed publicly for deterministic integration tests (`GhlClientOptions { allow_loopback }`)
/// as well as the background retry worker.
pub async fn process_due_crm_sync_jobs_once(
    db: &Database,
    limit: usize,
    opts: GhlClientOptions,
) -> usize {
    let jobs = match db.claim_due_crm_sync_jobs(limit) {
        Ok(list) => list,
        Err(e) => {
            tracing::warn!("CRM retry worker failed claiming due jobs: {e}");
            return 0;
        }
    };
    let count = jobs.len();
    for job in jobs {
        match job.provider.as_str() {
            crate::integrations::monday::MONDAY_PROVIDER_NAME => {
                let monday_opts = crate::integrations::monday::MondayClientOptions {
                    allow_loopback: opts.allow_loopback,
                };
                crate::integrations::monday::execute_queued_monday_job(db, &job, monday_opts).await;
            }
            _ => {
                execute_queued_ghl_job(db, &job, opts).await;
            }
        }
    }
    count
}

/// Spawns the background CRM retry worker (15s interval, single-flight guarded).
pub fn spawn_crm_retry_worker(db: Database) {
    let in_flight = Arc::new(AtomicBool::new(false));
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(15));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if in_flight
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                continue;
            }
            let _ = process_due_crm_sync_jobs_once(&db, 20, GhlClientOptions::default()).await;
            in_flight.store(false, Ordering::SeqCst);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crm_queue_exponential_backoff_and_dead_letter() {
        let db = Database::new_in_memory().expect("in-memory db");
        let entry_id = db
            .submit_form_entry(1, r#"{"email":"lead@example.com"}"#, "h", "ua")
            .expect("entry");

        let job_id = db
            .enqueue_crm_sync_job(
                "gohighlevel",
                entry_id,
                1,
                "upsert_contact",
                "{}",
                None,
                false,
                Some("pending"),
                0,
                None,
                None,
                0,
            )
            .expect("enqueue");

        // Verify backoff progression through 5 failures (attempts 1..5 stay pending),
        // and attempt 6 transitions to dead_letter.
        for expected_attempt in 1..=6 {
            let claimed = db.claim_due_crm_sync_jobs(10).expect("claim");
            assert_eq!(claimed.len(), 1);
            assert_eq!(claimed[0].id, job_id);

            let new_status = db
                .mark_crm_sync_job_failed_or_retry(job_id, Some(503), "Upstream 503", false)
                .expect("mark fail");

            let jobs = db
                .list_crm_sync_jobs(Some(entry_id), None, 10)
                .expect("list");
            assert_eq!(jobs[0].attempt_count, expected_attempt);
            if expected_attempt < 6 {
                assert_eq!(new_status, "pending");
                assert_eq!(jobs[0].status, "pending");
                // Make it due again immediately for the next loop iteration
                let conn = db.conn.lock().unwrap();
                conn.execute(
                    "UPDATE daypress_crm_sync_queue SET next_retry_at = datetime('now', '-1 second') WHERE id = ?1",
                    params![job_id],
                )
                .unwrap();
            } else {
                assert_eq!(new_status, "dead_letter");
                assert_eq!(jobs[0].status, "dead_letter");
            }
        }

        // Dead-letter job is no longer claimed
        assert!(db.claim_due_crm_sync_jobs(10).expect("claim").is_empty());

        let summary = db.get_crm_sync_queue_summary().expect("summary");
        assert_eq!(summary.dead_letter, 1);
        assert_eq!(summary.pending, 0);
    }

    #[test]
    fn test_thankyou_token_single_use_and_expiry() {
        let db = Database::new_in_memory().expect("in-memory db");
        let token = db.create_thankyou_token(1, 99, 900).expect("create token");
        assert!(!token.is_empty());

        // Stored hashed, never plaintext
        {
            let conn = db.conn.lock().unwrap();
            let count_plain: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM daypress_thankyou_tokens WHERE token_hash = ?1",
                    params![&token],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count_plain, 0);
        }

        // First consumption succeeds
        let first = db.consume_thankyou_token(&token).expect("consume 1");
        assert_eq!(first, Some((1, 99)));

        // Second consumption (replay) returns None
        let second = db.consume_thankyou_token(&token).expect("consume 2");
        assert_eq!(second, None);

        // Expired token returns None
        let exp_token = db.create_thankyou_token(1, 100, 60).expect("create exp");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE daypress_thankyou_tokens SET expires_at = datetime('now', '-10 seconds') WHERE entry_id = 100",
                [],
            )
            .unwrap();
        }
        assert_eq!(db.consume_thankyou_token(&exp_token).expect("exp"), None);
    }
}
