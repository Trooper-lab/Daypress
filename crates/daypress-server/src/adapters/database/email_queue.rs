//! Persistent Email Retry Queue (6x exponential backoff), AVG/GDPR Body Wipe,
//! Metadata-Only Delivery Log, and 30-day Retention Pruner.

use super::Database;
use crate::errors::AppError;
use crate::models::{EmailDeliveryStats, EmailLogEntry, EmailQueueEntry, EmailQueueSummary};
use chrono::{Duration as ChronoDuration, Utc};
use rusqlite::{params, OptionalExtension};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

/// Maximum delivery attempts before an email job transitions to `dead_letter`.
pub const EMAIL_MAX_ATTEMPTS: i64 = 6;

/// Default retention window (days) for metadata-only delivery logs and terminal queue records.
pub const DEFAULT_EMAIL_LOG_RETENTION_DAYS: i64 = 30;

/// Exponential backoff delays (in seconds) after attempts 1..=5:
/// 30s, 2m, 10m, 30m, 1h (attempt 6 transitions to `dead_letter`).
pub fn email_retry_backoff_secs(attempt_count: i64) -> i64 {
    match attempt_count {
        1 => 30,
        2 => 120,
        3 => 600,
        4 => 1800,
        _ => 3600,
    }
}

fn utc_rfc3339_plus_secs(secs: i64) -> String {
    (Utc::now() + ChronoDuration::seconds(secs)).to_rfc3339()
}

fn utc_sqlite_cutoff_days(days: i64) -> String {
    let clamped = days.clamp(1, 365);
    (Utc::now() - ChronoDuration::days(clamped)).to_rfc3339()
}

/// Internal struct for claimed due email jobs (includes message bodies only while in-flight).
#[derive(Debug, Clone)]
pub struct ClaimedEmailJob {
    pub id: i64,
    pub recipient: String,
    pub subject: String,
    pub body_html: String,
    pub body_text: String,
    pub from_email: String,
    pub from_name: String,
    pub reply_to: String,
    pub category: String,
    pub attempts: i64,
    pub max_attempts: i64,
    pub related_entry_id: Option<i64>,
}

/// Metadata written to `daypress_email_log` (strictly metadata-only: never stores message bodies).
#[derive(Debug, Clone)]
pub struct EmailLogMetadata<'a> {
    pub recipient: &'a str,
    pub effective_recipient: &'a str,
    pub subject: &'a str,
    pub from_email: &'a str,
    pub reply_to: &'a str,
    pub transport: &'a str,
    pub source: &'a str,
    pub delivery_mode: &'a str,
    pub status: &'a str,
    pub latency_ms: i64,
    pub provider_message_id: Option<&'a str>,
    pub error_message: Option<&'a str>,
    pub category: &'a str,
}

impl Database {
    /// Persists a strictly metadata-only delivery event in `daypress_email_log`.
    pub fn log_email_metadata(&self, meta: &EmailLogMetadata<'_>) -> Result<i64, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let now = Utc::now().to_rfc3339();
        let truncated_err = meta
            .error_message
            .map(|e| e.chars().take(600).collect::<String>());
        let truncated_subj: String = meta.subject.chars().take(300).collect();
        conn.execute(
            r#"INSERT INTO daypress_email_log (
                   recipient, subject, transport, status, latency_ms, error_message, created_at,
                   delivery_mode, effective_recipient, from_email, reply_to,
                   provider_message_id, source, category
               )
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"#,
            params![
                meta.recipient,
                truncated_subj,
                meta.transport,
                meta.status,
                meta.latency_ms,
                truncated_err,
                now,
                meta.delivery_mode,
                meta.effective_recipient,
                meta.from_email,
                meta.reply_to,
                meta.provider_message_id,
                meta.source,
                meta.category,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Lists recent metadata-only delivery logs (newest first).
    pub fn list_email_logs_full(&self, limit: i64) -> Result<Vec<EmailLogEntry>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let lim = limit.clamp(1, 500);
        let mut stmt = conn.prepare(
            r#"SELECT id, recipient, subject, transport, status, latency_ms, error_message, created_at,
                      COALESCE(delivery_mode, 'live'),
                      COALESCE(effective_recipient, ''),
                      COALESCE(from_email, ''),
                      COALESCE(reply_to, ''),
                      provider_message_id,
                      COALESCE(source, 'site'),
                      COALESCE(category, 'transactional')
               FROM daypress_email_log
               ORDER BY id DESC
               LIMIT ?1"#,
        )?;
        let rows = stmt.query_map(params![lim], |r| {
            Ok(EmailLogEntry {
                id: r.get(0)?,
                recipient: r.get(1)?,
                subject: r.get(2)?,
                transport: r.get(3)?,
                status: r.get(4)?,
                latency_ms: r.get(5)?,
                error_message: r.get(6)?,
                created_at: r.get(7)?,
                delivery_mode: r.get(8)?,
                effective_recipient: r.get(9)?,
                from_email: r.get(10)?,
                reply_to: r.get(11)?,
                provider_message_id: r.get(12)?,
                source: r.get(13)?,
                category: r.get(14)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Enqueues an outbound email in `daypress_email_queue`.
    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_email_job(
        &self,
        recipient: &str,
        subject: &str,
        body_html: &str,
        body_text: &str,
        from_email: &str,
        from_name: &str,
        reply_to: &str,
        category: &str,
        related_entry_id: Option<i64>,
        initial_status: &str,
    ) -> Result<i64, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            r#"INSERT INTO daypress_email_queue (
                   recipient, subject, body_html, body_text, headers_json,
                   attempts, status, created_at,
                   from_email, from_name, reply_to, category,
                   max_attempts, next_retry_at, related_entry_id, updated_at
               )
               VALUES (?1, ?2, ?3, ?4, '{}', 0, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?6, ?12, ?6)"#,
            params![
                recipient,
                subject,
                body_html,
                body_text,
                initial_status,
                now,
                from_email,
                from_name,
                reply_to,
                category,
                EMAIL_MAX_ATTEMPTS,
                related_entry_id,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Atomically claims up to `limit` due `pending` email jobs for delivery.
    pub fn claim_due_email_jobs(&self, limit: usize) -> Result<Vec<ClaimedEmailJob>, AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let now = Utc::now().to_rfc3339();
        let tx = conn.transaction()?;

        // Recover any jobs stuck in `processing` for > 5 minutes (e.g. abrupt pod restart)
        let stale_cutoff = utc_rfc3339_plus_secs(-300);
        let _ = tx.execute(
            r#"UPDATE daypress_email_queue
               SET status = 'pending', next_retry_at = ?1, updated_at = ?1
               WHERE status = 'processing' AND COALESCE(updated_at, created_at) < ?2"#,
            params![now, stale_cutoff],
        );

        let jobs: Vec<ClaimedEmailJob> = {
            let mut stmt = tx.prepare(
                r#"SELECT id, recipient, subject, body_html, body_text,
                          COALESCE(from_email, ''), COALESCE(from_name, ''),
                          COALESCE(reply_to, ''), COALESCE(category, 'transactional'),
                          attempts, COALESCE(max_attempts, 6), related_entry_id
                   FROM daypress_email_queue
                   WHERE status = 'pending'
                     AND (COALESCE(next_retry_at, '') = '' OR next_retry_at <= ?1)
                   ORDER BY id ASC
                   LIMIT ?2"#,
            )?;
            let rows = stmt.query_map(params![now, limit.clamp(1, 100) as i64], |r| {
                Ok(ClaimedEmailJob {
                    id: r.get(0)?,
                    recipient: r.get(1)?,
                    subject: r.get(2)?,
                    body_html: r.get(3)?,
                    body_text: r.get(4)?,
                    from_email: r.get(5)?,
                    from_name: r.get(6)?,
                    reply_to: r.get(7)?,
                    category: r.get(8)?,
                    attempts: r.get(9)?,
                    max_attempts: r.get(10)?,
                    related_entry_id: r.get(11)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        for job in &jobs {
            tx.execute(
                "UPDATE daypress_email_queue SET status = 'processing', updated_at = ?1 WHERE id = ?2",
                params![now, job.id],
            )?;
        }
        tx.commit()?;
        Ok(jobs)
    }

    /// Marks an email job as delivered/intercepted/logged_only and IMMEDIATELY wipes
    /// `body_html` and `body_text` for AVG/GDPR data minimization.
    pub fn mark_email_job_sent_and_wipe_body(
        &self,
        job_id: i64,
        transport: &str,
        delivery_mode: &str,
        provider_message_id: Option<&str>,
        related_entry_id: Option<i64>,
        entry_email_status: &str,
    ) -> Result<(), AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            r#"UPDATE daypress_email_queue
               SET status = 'sent',
                   attempts = attempts + 1,
                   body_html = '',
                   body_text = '',
                   transport = ?1,
                   delivery_mode = ?2,
                   provider_message_id = ?3,
                   last_error = NULL,
                   sent_at = ?4,
                   updated_at = ?4
               WHERE id = ?5"#,
            params![transport, delivery_mode, provider_message_id, now, job_id],
        )?;
        if let Some(eid) = related_entry_id {
            let _ = conn.execute(
                "UPDATE daypress_form_entries SET email_status = ?1, email_error = '' WHERE id = ?2",
                params![entry_email_status, eid],
            );
        }
        Ok(())
    }

    /// Records a failed attempt on a queued email job, scheduling exponential backoff up to
    /// `max_attempts` (default 6) or transitioning to `dead_letter`.
    /// Returns the new status (`"pending"` or `"dead_letter"`).
    pub fn mark_email_job_failed_or_retry(
        &self,
        job_id: i64,
        transport: &str,
        delivery_mode: &str,
        error_msg: &str,
        permanent: bool,
        related_entry_id: Option<i64>,
    ) -> Result<String, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let row: Option<(i64, i64)> = conn
            .query_row(
                "SELECT attempts, COALESCE(max_attempts, 6) FROM daypress_email_queue WHERE id = ?1",
                params![job_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (prev_attempts, max_attempts) = row.unwrap_or((0, EMAIL_MAX_ATTEMPTS));
        let next_attempts = prev_attempts + 1;
        let max_a = max_attempts.max(1);
        let truncated_err: String = error_msg.chars().take(600).collect();
        let now = Utc::now().to_rfc3339();

        let (new_status, next_retry_at) = if permanent || next_attempts >= max_a {
            ("dead_letter".to_string(), now.clone())
        } else {
            let delay = email_retry_backoff_secs(next_attempts);
            ("pending".to_string(), utc_rfc3339_plus_secs(delay))
        };

        conn.execute(
            r#"UPDATE daypress_email_queue
               SET attempts = ?1,
                   status = ?2,
                   next_retry_at = ?3,
                   transport = ?4,
                   delivery_mode = ?5,
                   last_error = ?6,
                   updated_at = ?7
               WHERE id = ?8"#,
            params![
                next_attempts,
                new_status,
                next_retry_at,
                transport,
                delivery_mode,
                truncated_err,
                now,
                job_id,
            ],
        )?;

        if let Some(eid) = related_entry_id {
            let entry_st = if new_status == "dead_letter" {
                "failed"
            } else {
                "queued"
            };
            let _ = conn.execute(
                "UPDATE daypress_form_entries SET email_status = ?1, email_error = ?2 WHERE id = ?3",
                params![entry_st, truncated_err, eid],
            );
        }

        Ok(new_status)
    }

    /// Re-arms a `dead_letter` or `pending` queue job for immediate retry.
    /// Returns `Ok(Some(ClaimedEmailJob))` if body is still available, or an error if body was already wiped.
    pub fn retry_email_job_now(&self, job_id: i64) -> Result<ClaimedEmailJob, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let job: Option<ClaimedEmailJob> = conn
            .query_row(
                r#"SELECT id, recipient, subject, body_html, body_text,
                          COALESCE(from_email, ''), COALESCE(from_name, ''),
                          COALESCE(reply_to, ''), COALESCE(category, 'transactional'),
                          attempts, COALESCE(max_attempts, 6), related_entry_id
                   FROM daypress_email_queue
                   WHERE id = ?1"#,
                params![job_id],
                |r| {
                    Ok(ClaimedEmailJob {
                        id: r.get(0)?,
                        recipient: r.get(1)?,
                        subject: r.get(2)?,
                        body_html: r.get(3)?,
                        body_text: r.get(4)?,
                        from_email: r.get(5)?,
                        from_name: r.get(6)?,
                        reply_to: r.get(7)?,
                        category: r.get(8)?,
                        attempts: r.get(9)?,
                        max_attempts: r.get(10)?,
                        related_entry_id: r.get(11)?,
                    })
                },
            )
            .optional()?;
        let Some(job) = job else {
            return Err(AppError::NotFound(format!(
                "Email queue job #{job_id} not found"
            )));
        };
        if job.body_html.is_empty() && job.body_text.is_empty() {
            return Err(AppError::BadRequest(
                "Message body was already wiped after delivery or cancellation and cannot be re-sent."
                    .to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        conn.execute(
            r#"UPDATE daypress_email_queue
               SET status = 'processing',
                   attempts = CASE WHEN attempts >= COALESCE(max_attempts, 6) THEN 0 ELSE attempts END,
                   next_retry_at = ?1,
                   updated_at = ?1
               WHERE id = ?2"#,
            params![now, job_id],
        )?;
        Ok(job)
    }

    /// Cancels a queued email job and immediately wipes its message body for GDPR compliance.
    pub fn cancel_email_job(&self, job_id: i64) -> Result<bool, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let now = Utc::now().to_rfc3339();
        let rows = conn.execute(
            r#"UPDATE daypress_email_queue
               SET status = 'cancelled',
                   body_html = '',
                   body_text = '',
                   updated_at = ?1
               WHERE id = ?2 AND status IN ('pending', 'dead_letter')"#,
            params![now, job_id],
        )?;
        Ok(rows > 0)
    }

    /// Lists queue metadata entries (NEVER returns `body_html` or `body_text` to UI/API/MCP).
    pub fn list_email_queue(&self, limit: i64) -> Result<Vec<EmailQueueEntry>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let lim = limit.clamp(1, 300);
        let mut stmt = conn.prepare(
            r#"SELECT id, recipient, subject,
                      COALESCE(from_email, ''), COALESCE(from_name, ''),
                      COALESCE(reply_to, ''), COALESCE(category, 'transactional'),
                      attempts, COALESCE(max_attempts, 6), status,
                      COALESCE(next_retry_at, ''), last_error,
                      COALESCE(transport, ''), COALESCE(delivery_mode, ''),
                      provider_message_id, related_entry_id,
                      (COALESCE(body_html, '') = '' AND COALESCE(body_text, '') = '') AS body_wiped,
                      sent_at, created_at, COALESCE(updated_at, created_at)
               FROM daypress_email_queue
               ORDER BY id DESC
               LIMIT ?1"#,
        )?;
        let rows = stmt.query_map(params![lim], |r| {
            let wiped_int: i64 = r.get(16)?;
            Ok(EmailQueueEntry {
                id: r.get(0)?,
                recipient: r.get(1)?,
                subject: r.get(2)?,
                from_email: r.get(3)?,
                from_name: r.get(4)?,
                reply_to: r.get(5)?,
                category: r.get(6)?,
                attempts: r.get(7)?,
                max_attempts: r.get(8)?,
                status: r.get(9)?,
                next_retry_at: r.get(10)?,
                last_error: r.get(11)?,
                transport: r.get(12)?,
                delivery_mode: r.get(13)?,
                provider_message_id: r.get(14)?,
                related_entry_id: r.get(15)?,
                body_wiped: wiped_int != 0,
                sent_at: r.get(17)?,
                created_at: r.get(18)?,
                updated_at: r.get(19)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_email_queue_summary(&self) -> Result<EmailQueueSummary, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let summary = conn.query_row(
            r#"SELECT
                   COALESCE(SUM(CASE WHEN status = 'pending' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'processing' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'sent' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'dead_letter' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'cancelled' THEN 1 ELSE 0 END), 0)
               FROM daypress_email_queue"#,
            [],
            |r| {
                Ok(EmailQueueSummary {
                    pending: r.get(0)?,
                    processing: r.get(1)?,
                    sent: r.get(2)?,
                    dead_letter: r.get(3)?,
                    cancelled: r.get(4)?,
                })
            },
        )?;
        Ok(summary)
    }

    pub fn get_email_delivery_stats(&self, days: i64) -> Result<EmailDeliveryStats, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let cutoff = utc_sqlite_cutoff_days(days);
        let stats = conn.query_row(
            r#"SELECT
                   COALESCE(SUM(CASE WHEN status = 'delivered' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'intercepted' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'logged_only' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status IN ('failed', 'not_sent', 'dead_letter') THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN status = 'retrying' THEN 1 ELSE 0 END), 0),
                   COUNT(*)
               FROM daypress_email_log
               WHERE created_at >= ?1"#,
            params![cutoff],
            |r| {
                Ok(EmailDeliveryStats {
                    delivered: r.get(0)?,
                    intercepted: r.get(1)?,
                    logged_only: r.get(2)?,
                    failed: r.get(3)?,
                    retrying: r.get(4)?,
                    total: r.get(5)?,
                })
            },
        )?;
        Ok(stats)
    }

    /// Prunes metadata-only delivery logs and terminal queue records older than `retention_days`
    /// (default 30 days) for AVG/GDPR compliance. Returns `(pruned_logs, pruned_queue)`.
    pub fn prune_expired_email_records(
        &self,
        retention_days: i64,
    ) -> Result<(usize, usize), AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let cutoff = utc_sqlite_cutoff_days(retention_days);
        let pruned_logs = conn.execute(
            "DELETE FROM daypress_email_log WHERE created_at < ?1",
            params![cutoff],
        )?;
        let pruned_queue = conn.execute(
            "DELETE FROM daypress_email_queue WHERE status IN ('sent', 'dead_letter', 'cancelled') AND created_at < ?1",
            params![cutoff],
        )?;
        Ok((pruned_logs, pruned_queue))
    }

    /// Deletes metadata-only rows from `daypress_email_log` (used by admins to scrub test-lead
    /// email audit trails), optionally filtered by `status` (e.g. `"intercepted"`, `"logged"`)
    /// and/or `since` (RFC3339 or `YYYY-MM-DD...` timestamp).
    pub fn clear_email_logs(
        &self,
        status_filter: Option<&str>,
        since: Option<&str>,
    ) -> Result<usize, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".to_string()))?;
        let st = status_filter.map(str::trim).filter(|s| !s.is_empty());
        let ts = since.map(str::trim).filter(|s| !s.is_empty());
        let deleted = match (st, ts) {
            (Some(s), Some(t)) => conn.execute(
                "DELETE FROM daypress_email_log WHERE status = ?1 AND created_at >= ?2",
                params![s, t],
            )?,
            (Some(s), None) => conn.execute(
                "DELETE FROM daypress_email_log WHERE status = ?1",
                params![s],
            )?,
            (None, Some(t)) => conn.execute(
                "DELETE FROM daypress_email_log WHERE created_at >= ?1",
                params![t],
            )?,
            (None, None) => conn.execute("DELETE FROM daypress_email_log", [])?,
        };
        Ok(deleted)
    }
}

/// Spawns the background email retry worker (15s tick, single-flight guarded) and hourly GDPR retention pruner.
pub fn spawn_email_retry_worker(db: Database) {
    let in_flight = Arc::new(AtomicBool::new(false));
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(15));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_prune: Option<Instant> = None;
        loop {
            ticker.tick().await;
            if in_flight
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                continue;
            }
            let _ = crate::email::process_due_email_jobs_once(&db, 20).await;
            if last_prune.is_none_or(|t| t.elapsed() >= Duration::from_secs(3600)) {
                let retention = crate::email::load_site_email_settings(&db).retention_days;
                let _ = db.prune_expired_email_records(retention);
                last_prune = Some(Instant::now());
            }
            in_flight.store(false, Ordering::SeqCst);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_email_logs_supports_status_filter_and_full_purge() {
        let db = Database::new_in_memory().expect("in-memory db");
        for (st, subj) in [
            ("intercepted", "Test Lead 1"),
            ("intercepted", "Test Lead 2"),
            ("sent", "Real Email"),
        ] {
            db.log_email_metadata(&EmailLogMetadata {
                recipient: "client@example.com",
                effective_recipient: "billy@onlyforward.nl",
                subject: subj,
                from_email: "noreply@example.com",
                reply_to: "",
                transport: "postmark",
                source: "agency",
                delivery_mode: "catch_all",
                status: st,
                latency_ms: 42,
                provider_message_id: None,
                error_message: None,
                category: "form_notification",
            })
            .expect("log email");
        }
        assert_eq!(db.list_email_logs_full(50).expect("list").len(), 3);

        let removed_intercepted = db
            .clear_email_logs(Some("intercepted"), None)
            .expect("clear intercepted");
        assert_eq!(removed_intercepted, 2);
        let remaining = db.list_email_logs_full(50).expect("list remaining");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].status, "sent");

        let removed_rest = db.clear_email_logs(None, None).expect("clear all");
        assert_eq!(removed_rest, 1);
        assert!(db.list_email_logs_full(50).expect("list empty").is_empty());
    }
}
