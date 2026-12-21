//! Hybrid 2-Tier Transactional Email Engine for Daypress Core & Daypress Pro.
//!
//! Supports:
//! - **2-Tier Ownership**: Inherited Agency Relay (env-injected by Daypress Pro) + optional per-site Custom Override in SQLite with AEAD-encrypted secrets (`daypress_site_secrets`).
//! - **4 Native Transports**: Postmark HTTP API, Resend HTTP API, AWS SES (native v2 HTTP API with AWS SigV4 + SES SMTP relay), and Generic SMTP (`lettre` over rustls/ring).
//! - **3 Delivery Safety Modes**: `live`, `catch_all` (intercept to internal test address with banner), and `log_only` (zero outbound network calls) + automatic staging clone guard.
//! - **Persistent 6x Retry Queue + AVG/GDPR Data Minimization**: Metadata-only delivery log (30-day default retention) and immediate message body wipe upon delivery.

use crate::adapters::database::email_queue::{
    ClaimedEmailJob, EmailLogMetadata, DEFAULT_EMAIL_LOG_RETENTION_DAYS,
};
use crate::adapters::database::secrets_repo::SecretMetadata;
use crate::db::Database;
use crate::errors::AppError;
use crate::models::{EmailDeliveryStats, EmailQueueSummary};
use chrono::Utc;
use hmac::{Hmac, Mac};
use lettre::message::{header::ContentType, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

type HmacSha256 = Hmac<Sha256>;

pub const EMAIL_SETTINGS_OPTION_KEY: &str = "daypress_email_settings";

pub const EMAIL_SECRET_POSTMARK_TOKEN: &str = "email_postmark_token";
pub const EMAIL_SECRET_RESEND_API_KEY: &str = "email_resend_api_key";
pub const EMAIL_SECRET_SES_ACCESS_KEY_ID: &str = "email_ses_access_key_id";
pub const EMAIL_SECRET_SES_SECRET_ACCESS_KEY: &str = "email_ses_secret_access_key";
pub const EMAIL_SECRET_SES_SMTP_PASSWORD: &str = "email_ses_smtp_password";
pub const EMAIL_SECRET_SMTP_PASSWORD: &str = "email_smtp_password";

pub const ALL_EMAIL_SECRET_KEYS: &[&str] = &[
    EMAIL_SECRET_POSTMARK_TOKEN,
    EMAIL_SECRET_RESEND_API_KEY,
    EMAIL_SECRET_SES_ACCESS_KEY_ID,
    EMAIL_SECRET_SES_SECRET_ACCESS_KEY,
    EMAIL_SECRET_SES_SMTP_PASSWORD,
    EMAIL_SECRET_SMTP_PASSWORD,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailConfig {
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_user: String,
    pub smtp_pass: String,
    pub from_email: String,
    pub from_name: String,
    pub encryption: String, // "tls", "starttls", "none"
}

impl Default for EmailConfig {
    fn default() -> Self {
        Self {
            smtp_host: "localhost".to_string(),
            smtp_port: 587,
            smtp_user: String::new(),
            smtp_pass: String::new(),
            from_email: "noreply@daypress.local".to_string(),
            from_name: "Daypress System".to_string(),
            encryption: "tls".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EmailMessage {
    pub to: String,
    pub subject: String,
    pub body_html: String,
    #[serde(default)]
    pub body_text: String,
    #[serde(default)]
    pub reply_to: Option<String>,
    #[serde(default)]
    pub from_email: Option<String>,
    #[serde(default)]
    pub from_name: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub related_entry_id: Option<i64>,
}

/// Persisted site-level non-secret email settings (`options.daypress_email_settings`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteEmailSettings {
    /// `"agency"` (inherit Daypress Pro Agency Relay if configured) or `"custom"` (site override).
    #[serde(default = "default_source_mode")]
    pub source: String,
    /// `"none"`, `"postmark"`, `"resend"`, `"ses"`, or `"smtp"` (used when `source == "custom"`).
    #[serde(default = "default_provider")]
    pub provider: String,
    /// `"inherit"`, `"live"`, `"catch_all"`, or `"log_only"`.
    #[serde(default = "default_delivery_mode_pref")]
    pub delivery_mode: String,
    #[serde(default)]
    pub catch_all_to: String,
    #[serde(default)]
    pub from_email: String,
    #[serde(default)]
    pub from_name: String,
    #[serde(default)]
    pub reply_to: String,
    #[serde(default = "default_postmark_stream")]
    pub postmark_stream: String,
    #[serde(default)]
    pub postmark_endpoint: String,
    #[serde(default)]
    pub resend_endpoint: String,
    #[serde(default = "default_ses_region")]
    pub ses_region: String,
    /// `"sigv4"` (native AWS SES v2 HTTP API) or `"smtp"` (SES SMTP relay).
    #[serde(default = "default_ses_auth_mode")]
    pub ses_auth_mode: String,
    #[serde(default)]
    pub ses_endpoint: String,
    #[serde(default)]
    pub ses_smtp_user: String,
    #[serde(default)]
    pub smtp_host: String,
    #[serde(default = "default_smtp_port")]
    pub smtp_port: u16,
    #[serde(default = "default_smtp_security")]
    pub smtp_security: String,
    #[serde(default)]
    pub smtp_user: String,
    #[serde(default = "default_retention_days")]
    pub retention_days: i64,
}

fn default_source_mode() -> String {
    "agency".to_string()
}
fn default_provider() -> String {
    "none".to_string()
}
fn default_delivery_mode_pref() -> String {
    "inherit".to_string()
}
fn default_postmark_stream() -> String {
    "outbound".to_string()
}
fn default_ses_region() -> String {
    "eu-west-1".to_string()
}
fn default_ses_auth_mode() -> String {
    "sigv4".to_string()
}
fn default_smtp_port() -> u16 {
    587
}
fn default_smtp_security() -> String {
    "starttls".to_string()
}
fn default_retention_days() -> i64 {
    DEFAULT_EMAIL_LOG_RETENTION_DAYS
}

impl Default for SiteEmailSettings {
    fn default() -> Self {
        Self {
            source: default_source_mode(),
            provider: default_provider(),
            delivery_mode: default_delivery_mode_pref(),
            catch_all_to: String::new(),
            from_email: String::new(),
            from_name: String::new(),
            reply_to: String::new(),
            postmark_stream: default_postmark_stream(),
            postmark_endpoint: String::new(),
            resend_endpoint: String::new(),
            ses_region: default_ses_region(),
            ses_auth_mode: default_ses_auth_mode(),
            ses_endpoint: String::new(),
            ses_smtp_user: String::new(),
            smtp_host: String::new(),
            smtp_port: default_smtp_port(),
            smtp_security: default_smtp_security(),
            smtp_user: String::new(),
            retention_days: default_retention_days(),
        }
    }
}

/// Partial update request accepted by `POST /wp-json/daypress/v1/email/settings` and MCP `daypress_update_email_settings`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateEmailSettingsRequest {
    pub source: Option<String>,
    pub provider: Option<String>,
    pub delivery_mode: Option<String>,
    pub catch_all_to: Option<String>,
    pub from_email: Option<String>,
    pub from_name: Option<String>,
    pub reply_to: Option<String>,
    pub postmark_stream: Option<String>,
    pub postmark_endpoint: Option<String>,
    pub resend_endpoint: Option<String>,
    pub ses_region: Option<String>,
    pub ses_auth_mode: Option<String>,
    pub ses_endpoint: Option<String>,
    pub ses_smtp_user: Option<String>,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<u16>,
    pub smtp_security: Option<String>,
    pub smtp_user: Option<String>,
    pub retention_days: Option<i64>,
    // Plaintext secret updates (stored AEAD encrypted in `daypress_site_secrets`, never returned!)
    pub postmark_token: Option<String>,
    pub resend_api_key: Option<String>,
    pub ses_access_key_id: Option<String>,
    pub ses_secret_access_key: Option<String>,
    pub ses_smtp_password: Option<String>,
    pub smtp_password: Option<String>,
    #[serde(default)]
    pub clear_secrets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgencyRelaySummary {
    pub available: bool,
    pub provider: String,
    pub delivery_mode: String,
    pub from_email: String,
    pub from_name: String,
    pub reply_to: String,
    pub catch_all_to: String,
    pub staging_guard: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailStatusResponse {
    pub ready: bool,
    pub effective_source: String, // "agency" | "custom" | "env" | "none"
    pub effective_provider: String, // "postmark" | "resend" | "ses" | "smtp" | "none"
    pub delivery_mode: String,    // "live" | "catch_all" | "log_only"
    pub staging_guard: bool,
    pub effective_from_email: String,
    pub effective_from_name: String,
    pub effective_reply_to: String,
    pub effective_catch_all_to: String,
    pub retention_days: i64,
    pub agency_relay: AgencyRelaySummary,
    pub site_settings: SiteEmailSettings,
    pub secrets: Vec<SecretMetadata>,
    pub queue_summary: EmailQueueSummary,
    pub stats_30d: EmailDeliveryStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailSendOutcome {
    pub success: bool,
    pub status: String, // "delivered" | "intercepted" | "logged_only" | "queued" | "not_sent" | "failed"
    pub transport: String,
    pub source: String,
    pub delivery_mode: String,
    pub recipient: String,
    pub effective_recipient: String,
    pub from_email: String,
    pub reply_to: String,
    pub latency_ms: i64,
    pub provider_message_id: Option<String>,
    pub queue_id: Option<i64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
enum ResolvedTransport {
    None,
    Postmark {
        server_token: String,
        stream: String,
        endpoint: String,
    },
    Resend {
        api_key: String,
        endpoint: String,
    },
    SesSigV4 {
        region: String,
        access_key_id: String,
        secret_access_key: String,
        endpoint: String,
    },
    Smtp {
        label: &'static str, // "smtp" or "ses"
        config: EmailConfig,
    },
}

impl ResolvedTransport {
    fn label(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Postmark { .. } => "postmark",
            Self::Resend { .. } => "resend",
            Self::SesSigV4 { .. } => "ses",
            Self::Smtp { label, .. } => label,
        }
    }

    fn is_configured(&self) -> bool {
        !matches!(self, Self::None)
    }
}

#[derive(Debug, Clone)]
struct EffectiveEmailRuntime {
    source: String,
    delivery_mode: String,
    staging_guard: bool,
    catch_all_to: String,
    from_email: String,
    from_name: String,
    reply_to: String,
    retention_days: i64,
    transport: ResolvedTransport,
}

fn env_value(name: &str) -> Option<String> {
    crate::legacy::env_var(name).filter(|v| !v.trim().is_empty())
}

fn env_flag(name: &str) -> bool {
    env_value(name).is_some_and(|v| {
        let l = v.trim().to_ascii_lowercase();
        l == "1" || l == "true" || l == "yes"
    })
}

fn sanitize_header_value(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ").trim().to_string()
}

pub fn is_valid_single_email(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 254
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, ',' | ';' | '<' | '>'))
    {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return false;
    }
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !host.is_empty() && !tld.is_empty() && !domain.starts_with('.') && !domain.ends_with('.')
}

fn normalize_provider(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "postmark" => "postmark".to_string(),
        "resend" => "resend".to_string(),
        "ses" | "aws_ses" | "aws-ses" => "ses".to_string(),
        "smtp" => "smtp".to_string(),
        _ => "none".to_string(),
    }
}

fn normalize_delivery_mode(raw: &str, allow_inherit: bool) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "live" => "live".to_string(),
        "catch_all" | "catch-all" | "intercept" => "catch_all".to_string(),
        "log_only" | "log-only" | "log" => "log_only".to_string(),
        "inherit" if allow_inherit => "inherit".to_string(),
        _ if allow_inherit => "inherit".to_string(),
        _ => "live".to_string(),
    }
}

fn normalize_source(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "custom" | "site" | "override" => "custom".to_string(),
        _ => "agency".to_string(),
    }
}

fn normalize_smtp_security(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "tls" | "ssl" => "tls".to_string(),
        "none" | "plain" => "none".to_string(),
        _ => "starttls".to_string(),
    }
}

fn is_blocked_endpoint_host(host: &str, multi_tenant_hosted: bool) -> bool {
    let h = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if h.is_empty() {
        return true;
    }
    if h == "metadata.google.internal"
        || h == "metadata.goog"
        || h == "metadata"
        || h.ends_with(".internal")
    {
        return true;
    }
    if let Ok(ip) = h.parse::<std::net::IpAddr>() {
        match ip {
            std::net::IpAddr::V4(v4) => {
                if v4.is_link_local() || v4.is_unspecified() || v4.is_broadcast() {
                    return true;
                }
                if multi_tenant_hosted && (v4.is_loopback() || v4.is_private()) {
                    return true;
                }
            }
            std::net::IpAddr::V6(v6) => {
                let segs = v6.segments();
                let is_unique_local = (segs[0] & 0xfe00) == 0xfc00;
                let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
                if is_link_local || v6.is_unspecified() || h == "fd00:ec2::254" {
                    return true;
                }
                if let Some(mapped) = v6.to_ipv4_mapped() {
                    if mapped.is_link_local()
                        || mapped.is_unspecified()
                        || (multi_tenant_hosted && (mapped.is_loopback() || mapped.is_private()))
                    {
                        return true;
                    }
                }
                if multi_tenant_hosted && (v6.is_loopback() || is_unique_local) {
                    return true;
                }
            }
        }
    } else if multi_tenant_hosted
        && (h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local"))
    {
        return true;
    }
    false
}

fn validate_endpoint_url(raw: &str, default_url: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(default_url.to_string());
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| "Email API endpoint must be a valid https:// or http:// URL".to_string())?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return Err("Email API endpoint must start with https:// or http://".to_string());
    }
    let Some(host) = parsed.host_str() else {
        return Err("Email API endpoint is missing a hostname".to_string());
    };
    let multi_tenant_hosted = env_flag("DAYPRESS_AGENCY_EMAIL_ENABLED")
        && !env_flag("DAYPRESS_ALLOW_LOCAL_EMAIL_ENDPOINTS");
    if is_blocked_endpoint_host(host, multi_tenant_hosted) {
        return Err("Blocked internal or cloud metadata endpoint URL".to_string());
    }
    Ok(trimmed.to_string())
}

/// Loads `SiteEmailSettings` from SQLite `options` (falling back to legacy individual options).
pub fn load_site_email_settings(db: &Database) -> SiteEmailSettings {
    let opt = |name: &str| {
        db.get_option(name)
            .ok()
            .flatten()
            .filter(|v| !v.trim().is_empty())
    };
    let mut cfg: SiteEmailSettings = opt(EMAIL_SETTINGS_OPTION_KEY)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    // Backward-compatible hydration from legacy options when JSON option isn't set yet
    if opt(EMAIL_SETTINGS_OPTION_KEY).is_none() {
        if let Some(legacy_tr) = opt("daypress_email_transport") {
            let l = legacy_tr.trim().to_ascii_lowercase();
            if l == "log_only" {
                cfg.delivery_mode = "log_only".to_string();
            } else if matches!(l.as_str(), "postmark" | "resend" | "ses" | "smtp") {
                cfg.source = "custom".to_string();
                cfg.provider = l;
            }
        }
        if let Some(host) = opt("daypress_smtp_host") {
            if cfg.provider == "none" {
                cfg.source = "custom".to_string();
                cfg.provider = "smtp".to_string();
            }
            cfg.smtp_host = host;
        }
        if let Some(port) = opt("daypress_smtp_port").and_then(|p| p.parse::<u16>().ok()) {
            cfg.smtp_port = port;
        }
        if let Some(from) = opt("daypress_smtp_from_email") {
            cfg.from_email = from;
        }
        if let Some(name) = opt("daypress_smtp_from_name") {
            cfg.from_name = name;
        }
        if let Some(ep) = opt("daypress_resend_endpoint") {
            cfg.resend_endpoint = ep;
        }
        if let Some(reg) = opt("daypress_ses_region") {
            cfg.ses_region = reg;
        }
        if let Some(u) = opt("daypress_ses_smtp_user") {
            cfg.ses_smtp_user = u;
        }
        if opt("daypress_resend_api_key").is_some() && cfg.provider == "none" {
            cfg.source = "custom".to_string();
            cfg.provider = "resend".to_string();
        }
    }

    cfg.retention_days = cfg.retention_days.clamp(1, 365);
    cfg
}

/// Persists updated site email settings and AEAD-encrypts any provided secrets into `daypress_site_secrets`.
pub fn save_site_email_settings(
    db: &Database,
    req: &UpdateEmailSettingsRequest,
) -> Result<EmailStatusResponse, AppError> {
    let mut cfg = load_site_email_settings(db);

    if let Some(ref s) = req.source {
        cfg.source = normalize_source(s);
    }
    if let Some(ref p) = req.provider {
        cfg.provider = normalize_provider(p);
    }
    if let Some(ref m) = req.delivery_mode {
        cfg.delivery_mode = normalize_delivery_mode(m, true);
    }
    if let Some(ref ca) = req.catch_all_to {
        let clean = sanitize_header_value(ca);
        if !clean.is_empty() && !is_valid_single_email(&clean) {
            return Err(AppError::BadRequest(format!(
                "Invalid catch-all email address: '{clean}'"
            )));
        }
        cfg.catch_all_to = clean;
    }
    if let Some(ref fe) = req.from_email {
        let clean = sanitize_header_value(fe);
        if !clean.is_empty() && !is_valid_single_email(&clean) {
            return Err(AppError::BadRequest(format!(
                "Invalid From email address: '{clean}'"
            )));
        }
        cfg.from_email = clean;
    }
    if let Some(ref fnm) = req.from_name {
        cfg.from_name = sanitize_header_value(fnm);
    }
    if let Some(ref rt) = req.reply_to {
        let clean = sanitize_header_value(rt);
        if !clean.is_empty() && !is_valid_single_email(&clean) {
            return Err(AppError::BadRequest(format!(
                "Invalid Reply-To email address: '{clean}'"
            )));
        }
        cfg.reply_to = clean;
    }
    if let Some(ref st) = req.postmark_stream {
        let clean = sanitize_header_value(st);
        cfg.postmark_stream = if clean.is_empty() {
            "outbound".to_string()
        } else {
            clean
        };
    }
    if let Some(ref ep) = req.postmark_endpoint {
        let clean = ep.trim().to_string();
        if !clean.is_empty() {
            validate_endpoint_url(&clean, "https://api.postmarkapp.com/email")
                .map_err(AppError::BadRequest)?;
        }
        cfg.postmark_endpoint = clean;
    }
    if let Some(ref ep) = req.resend_endpoint {
        let clean = ep.trim().to_string();
        if !clean.is_empty() {
            validate_endpoint_url(&clean, "https://api.resend.com/emails")
                .map_err(AppError::BadRequest)?;
        }
        cfg.resend_endpoint = clean;
    }
    if let Some(ref reg) = req.ses_region {
        let clean: String = reg
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if !clean.is_empty() {
            cfg.ses_region = clean;
        }
    }
    if let Some(ref am) = req.ses_auth_mode {
        cfg.ses_auth_mode = if am.trim().eq_ignore_ascii_case("smtp") {
            "smtp".to_string()
        } else {
            "sigv4".to_string()
        };
    }
    if let Some(ref ep) = req.ses_endpoint {
        let clean = ep.trim().to_string();
        if !clean.is_empty() {
            validate_endpoint_url(&clean, "https://email.eu-west-1.amazonaws.com")
                .map_err(AppError::BadRequest)?;
        }
        cfg.ses_endpoint = clean;
    }
    if let Some(ref u) = req.ses_smtp_user {
        cfg.ses_smtp_user = sanitize_header_value(u);
    }
    if let Some(ref h) = req.smtp_host {
        cfg.smtp_host = sanitize_header_value(h);
    }
    if let Some(port) = req.smtp_port {
        if port == 0 {
            return Err(AppError::BadRequest("SMTP port must be 1..=65535".into()));
        }
        cfg.smtp_port = port;
    }
    if let Some(ref sec) = req.smtp_security {
        cfg.smtp_security = normalize_smtp_security(sec);
    }
    if let Some(ref u) = req.smtp_user {
        cfg.smtp_user = sanitize_header_value(u);
    }
    if let Some(days) = req.retention_days {
        cfg.retention_days = days.clamp(1, 365);
    }

    // Encrypt any provided secrets via ChaCha20-Poly1305 AEAD in `daypress_site_secrets`
    let secret_updates = [
        (EMAIL_SECRET_POSTMARK_TOKEN, req.postmark_token.as_deref()),
        (EMAIL_SECRET_RESEND_API_KEY, req.resend_api_key.as_deref()),
        (
            EMAIL_SECRET_SES_ACCESS_KEY_ID,
            req.ses_access_key_id.as_deref(),
        ),
        (
            EMAIL_SECRET_SES_SECRET_ACCESS_KEY,
            req.ses_secret_access_key.as_deref(),
        ),
        (
            EMAIL_SECRET_SES_SMTP_PASSWORD,
            req.ses_smtp_password.as_deref(),
        ),
        (EMAIL_SECRET_SMTP_PASSWORD, req.smtp_password.as_deref()),
    ];
    for (slot, val_opt) in secret_updates {
        if let Some(val) = val_opt {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                db.set_secret(slot, trimmed)?;
            }
        }
    }
    for clear_key in &req.clear_secrets {
        let trimmed = clear_key.trim();
        if ALL_EMAIL_SECRET_KEYS.contains(&trimmed) {
            let _ = db.delete_secret(trimmed)?;
        }
    }

    // Migrate and remove any legacy plaintext secret options
    for (legacy_opt, secret_slot) in [
        ("daypress_resend_api_key", EMAIL_SECRET_RESEND_API_KEY),
        ("daypress_email_api_key", EMAIL_SECRET_RESEND_API_KEY),
        ("daypress_ses_smtp_password", EMAIL_SECRET_SES_SMTP_PASSWORD),
    ] {
        if let Ok(Some(legacy_val)) = db.get_option(legacy_opt) {
            if !legacy_val.trim().is_empty() && db.get_secret(secret_slot).ok().flatten().is_none()
            {
                let _ = db.set_secret(secret_slot, legacy_val.trim());
            }
            let _ = db.set_option(legacy_opt, "");
        }
    }

    let serialized = serde_json::to_string(&cfg)
        .map_err(|e| AppError::Internal(format!("Failed to serialize email settings: {e}")))?;
    db.set_option(EMAIL_SETTINGS_OPTION_KEY, &serialized)?;

    Ok(get_email_status(db))
}

fn inspect_agency_relay_env(
    settings_title: &str,
    settings_email: &str,
) -> (AgencyRelaySummary, ResolvedTransport) {
    let staging_guard = env_flag("DAYPRESS_STAGING_EMAIL_GUARD");
    let agency_enabled = env_flag("DAYPRESS_AGENCY_EMAIL_ENABLED")
        || env_value("DAYPRESS_AGENCY_EMAIL_PROVIDER").is_some()
        || env_value("DAYPRESS_AGENCY_SMTP_HOST").is_some();

    let raw_provider = env_value("DAYPRESS_AGENCY_EMAIL_PROVIDER")
        .map(|v| normalize_provider(&v))
        .unwrap_or_else(|| {
            if env_value("DAYPRESS_AGENCY_POSTMARK_TOKEN").is_some() {
                "postmark".to_string()
            } else if env_value("DAYPRESS_AGENCY_RESEND_API_KEY").is_some() {
                "resend".to_string()
            } else if env_value("DAYPRESS_AGENCY_SES_ACCESS_KEY_ID").is_some()
                || env_value("DAYPRESS_AGENCY_SES_SMTP_USER").is_some()
            {
                "ses".to_string()
            } else if env_value("DAYPRESS_AGENCY_SMTP_HOST").is_some() {
                "smtp".to_string()
            } else {
                "none".to_string()
            }
        });

    let from_email = env_value("DAYPRESS_AGENCY_EMAIL_FROM")
        .unwrap_or_else(|| settings_email.trim().to_string());
    let from_name = env_value("DAYPRESS_AGENCY_EMAIL_FROM_NAME")
        .unwrap_or_else(|| settings_title.trim().to_string());
    let reply_to = env_value("DAYPRESS_AGENCY_EMAIL_REPLY_TO").unwrap_or_default();
    let catch_all_to = env_value("DAYPRESS_AGENCY_EMAIL_CATCH_ALL_TO").unwrap_or_default();
    let delivery_mode = if staging_guard {
        "log_only".to_string()
    } else {
        env_value("DAYPRESS_AGENCY_EMAIL_DELIVERY_MODE")
            .map(|v| normalize_delivery_mode(&v, false))
            .unwrap_or_else(|| "live".to_string())
    };

    let transport = match raw_provider.as_str() {
        "postmark" => match env_value("DAYPRESS_AGENCY_POSTMARK_TOKEN") {
            Some(token) => ResolvedTransport::Postmark {
                server_token: token,
                stream: env_value("DAYPRESS_AGENCY_POSTMARK_STREAM")
                    .unwrap_or_else(|| "outbound".to_string()),
                endpoint: env_value("DAYPRESS_AGENCY_POSTMARK_ENDPOINT")
                    .unwrap_or_else(|| "https://api.postmarkapp.com/email".to_string()),
            },
            None => ResolvedTransport::None,
        },
        "resend" => match env_value("DAYPRESS_AGENCY_RESEND_API_KEY") {
            Some(key) => ResolvedTransport::Resend {
                api_key: key,
                endpoint: env_value("DAYPRESS_AGENCY_RESEND_ENDPOINT")
                    .unwrap_or_else(|| "https://api.resend.com/emails".to_string()),
            },
            None => ResolvedTransport::None,
        },
        "ses" => {
            let region = env_value("DAYPRESS_AGENCY_SES_REGION")
                .map(|r| r.trim().to_ascii_lowercase())
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| "eu-west-1".to_string());
            let auth_mode = env_value("DAYPRESS_AGENCY_SES_AUTH_MODE")
                .map(|v| v.trim().to_ascii_lowercase())
                .unwrap_or_else(|| {
                    if env_value("DAYPRESS_AGENCY_SES_ACCESS_KEY_ID").is_some() {
                        "sigv4".to_string()
                    } else {
                        "smtp".to_string()
                    }
                });
            if auth_mode == "sigv4" {
                match (
                    env_value("DAYPRESS_AGENCY_SES_ACCESS_KEY_ID"),
                    env_value("DAYPRESS_AGENCY_SES_SECRET_ACCESS_KEY"),
                ) {
                    (Some(ak), Some(sk)) => ResolvedTransport::SesSigV4 {
                        endpoint: env_value("DAYPRESS_AGENCY_SES_ENDPOINT").unwrap_or_else(|| {
                            format!(
                                "https://email.{}.amazonaws.com/v2/email/outbound-emails",
                                region.trim()
                            )
                        }),
                        region,
                        access_key_id: ak,
                        secret_access_key: sk,
                    },
                    _ => ResolvedTransport::None,
                }
            } else {
                let user = env_value("DAYPRESS_AGENCY_SES_SMTP_USER")
                    .or_else(|| env_value("DAYPRESS_AGENCY_SMTP_USER"))
                    .unwrap_or_default();
                let pass = env_value("DAYPRESS_AGENCY_SES_SMTP_PASSWORD")
                    .or_else(|| env_value("DAYPRESS_AGENCY_SMTP_PASSWORD"))
                    .unwrap_or_default();
                if user.is_empty() && pass.is_empty() {
                    ResolvedTransport::None
                } else {
                    ResolvedTransport::Smtp {
                        label: "ses",
                        config: EmailConfig {
                            smtp_host: format!("email-smtp.{}.amazonaws.com", region.trim()),
                            smtp_port: 587,
                            smtp_user: user,
                            smtp_pass: pass,
                            from_email: from_email.clone(),
                            from_name: from_name.clone(),
                            encryption: "starttls".to_string(),
                        },
                    }
                }
            }
        }
        "smtp" => match env_value("DAYPRESS_AGENCY_SMTP_HOST") {
            Some(host) => {
                let sec = env_value("DAYPRESS_AGENCY_SMTP_SECURITY")
                    .map(|v| normalize_smtp_security(&v))
                    .unwrap_or_else(|| "starttls".to_string());
                let def_port = match sec.as_str() {
                    "tls" => 465,
                    "none" => 25,
                    _ => 587,
                };
                let port = env_value("DAYPRESS_AGENCY_SMTP_PORT")
                    .and_then(|p| p.parse::<u16>().ok())
                    .unwrap_or(def_port);
                ResolvedTransport::Smtp {
                    label: "smtp",
                    config: EmailConfig {
                        smtp_host: host,
                        smtp_port: port,
                        smtp_user: env_value("DAYPRESS_AGENCY_SMTP_USER").unwrap_or_default(),
                        smtp_pass: env_value("DAYPRESS_AGENCY_SMTP_PASSWORD").unwrap_or_default(),
                        from_email: from_email.clone(),
                        from_name: from_name.clone(),
                        encryption: sec,
                    },
                }
            }
            None => ResolvedTransport::None,
        },
        _ => ResolvedTransport::None,
    };

    let summary = AgencyRelaySummary {
        available: agency_enabled && (transport.is_configured() || delivery_mode == "log_only"),
        provider: if transport.is_configured() {
            transport.label().to_string()
        } else {
            raw_provider
        },
        delivery_mode,
        from_email,
        from_name,
        reply_to,
        catch_all_to,
        staging_guard,
    };
    (summary, transport)
}

fn resolve_custom_transport(
    db: &Database,
    site_cfg: &SiteEmailSettings,
    from_email: &str,
    from_name: &str,
) -> ResolvedTransport {
    let secret = |slot: &str| {
        db.get_secret(slot)
            .ok()
            .flatten()
            .filter(|v| !v.trim().is_empty())
    };
    let legacy_opt = |name: &str| {
        db.get_option(name)
            .ok()
            .flatten()
            .filter(|v| !v.trim().is_empty())
    };
    match site_cfg.provider.as_str() {
        "postmark" => match secret(EMAIL_SECRET_POSTMARK_TOKEN) {
            Some(token) => ResolvedTransport::Postmark {
                server_token: token,
                stream: if site_cfg.postmark_stream.trim().is_empty() {
                    "outbound".to_string()
                } else {
                    site_cfg.postmark_stream.trim().to_string()
                },
                endpoint: validate_endpoint_url(
                    &site_cfg.postmark_endpoint,
                    "https://api.postmarkapp.com/email",
                )
                .unwrap_or_else(|_| "https://api.postmarkapp.com/email".to_string()),
            },
            None => ResolvedTransport::None,
        },
        "resend" => match secret(EMAIL_SECRET_RESEND_API_KEY)
            .or_else(|| legacy_opt("daypress_resend_api_key"))
            .or_else(|| legacy_opt("daypress_email_api_key"))
        {
            Some(api_key) => ResolvedTransport::Resend {
                api_key,
                endpoint: validate_endpoint_url(
                    &site_cfg.resend_endpoint,
                    "https://api.resend.com/emails",
                )
                .unwrap_or_else(|_| "https://api.resend.com/emails".to_string()),
            },
            None => ResolvedTransport::None,
        },
        "ses" => {
            let region = if site_cfg.ses_region.trim().is_empty() {
                "eu-west-1".to_string()
            } else {
                site_cfg.ses_region.trim().to_ascii_lowercase()
            };
            if site_cfg.ses_auth_mode.eq_ignore_ascii_case("smtp") {
                let pass = secret(EMAIL_SECRET_SES_SMTP_PASSWORD)
                    .or_else(|| legacy_opt("daypress_ses_smtp_password"))
                    .unwrap_or_default();
                if site_cfg.ses_smtp_user.trim().is_empty() && pass.is_empty() {
                    ResolvedTransport::None
                } else {
                    ResolvedTransport::Smtp {
                        label: "ses",
                        config: EmailConfig {
                            smtp_host: if site_cfg.smtp_host.trim().is_empty() {
                                format!("email-smtp.{region}.amazonaws.com")
                            } else {
                                site_cfg.smtp_host.trim().to_string()
                            },
                            smtp_port: 587,
                            smtp_user: site_cfg.ses_smtp_user.trim().to_string(),
                            smtp_pass: pass,
                            from_email: from_email.to_string(),
                            from_name: from_name.to_string(),
                            encryption: "starttls".to_string(),
                        },
                    }
                }
            } else {
                match (
                    secret(EMAIL_SECRET_SES_ACCESS_KEY_ID),
                    secret(EMAIL_SECRET_SES_SECRET_ACCESS_KEY),
                ) {
                    (Some(ak), Some(sk)) => {
                        let default_ep = format!(
                            "https://email.{region}.amazonaws.com/v2/email/outbound-emails"
                        );
                        ResolvedTransport::SesSigV4 {
                            region: region.to_string(),
                            access_key_id: ak,
                            secret_access_key: sk,
                            endpoint: validate_endpoint_url(&site_cfg.ses_endpoint, &default_ep)
                                .unwrap_or(default_ep),
                        }
                    }
                    _ => ResolvedTransport::None,
                }
            }
        }
        "smtp" => {
            let host = site_cfg.smtp_host.trim();
            if host.is_empty() {
                ResolvedTransport::None
            } else {
                let sec = normalize_smtp_security(&site_cfg.smtp_security);
                let port = if site_cfg.smtp_port > 0 {
                    site_cfg.smtp_port
                } else {
                    match sec.as_str() {
                        "tls" => 465,
                        "none" => 25,
                        _ => 587,
                    }
                };
                ResolvedTransport::Smtp {
                    label: "smtp",
                    config: EmailConfig {
                        smtp_host: host.to_string(),
                        smtp_port: port,
                        smtp_user: site_cfg.smtp_user.trim().to_string(),
                        smtp_pass: secret(EMAIL_SECRET_SMTP_PASSWORD).unwrap_or_default(),
                        from_email: from_email.to_string(),
                        from_name: from_name.to_string(),
                        encryption: sec,
                    },
                }
            }
        }
        _ => ResolvedTransport::None,
    }
}

fn resolve_standalone_env_transport(
    from_email: &str,
    from_name: &str,
) -> Option<ResolvedTransport> {
    let pref = env_value("DAYPRESS_EMAIL_TRANSPORT")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();

    if pref == "postmark" || (pref.is_empty() && env_value("DAYPRESS_POSTMARK_TOKEN").is_some()) {
        if let Some(token) = env_value("DAYPRESS_POSTMARK_TOKEN") {
            return Some(ResolvedTransport::Postmark {
                server_token: token,
                stream: env_value("DAYPRESS_POSTMARK_STREAM")
                    .unwrap_or_else(|| "outbound".to_string()),
                endpoint: env_value("DAYPRESS_POSTMARK_ENDPOINT")
                    .unwrap_or_else(|| "https://api.postmarkapp.com/email".to_string()),
            });
        }
    }

    if pref == "resend" || (pref.is_empty() && env_value("DAYPRESS_RESEND_API_KEY").is_some()) {
        if let Some(key) = env_value("DAYPRESS_RESEND_API_KEY") {
            return Some(ResolvedTransport::Resend {
                api_key: key,
                endpoint: env_value("DAYPRESS_RESEND_ENDPOINT")
                    .unwrap_or_else(|| "https://api.resend.com/emails".to_string()),
            });
        }
    }

    if pref == "ses" || (pref.is_empty() && env_value("DAYPRESS_SES_ACCESS_KEY_ID").is_some()) {
        let region = env_value("DAYPRESS_SES_REGION").unwrap_or_else(|| "us-east-1".to_string());
        if let (Some(ak), Some(sk)) = (
            env_value("DAYPRESS_SES_ACCESS_KEY_ID"),
            env_value("DAYPRESS_SES_SECRET_ACCESS_KEY"),
        ) {
            return Some(ResolvedTransport::SesSigV4 {
                endpoint: env_value("DAYPRESS_SES_ENDPOINT").unwrap_or_else(|| {
                    format!(
                        "https://email.{}.amazonaws.com/v2/email/outbound-emails",
                        region.trim()
                    )
                }),
                region,
                access_key_id: ak,
                secret_access_key: sk,
            });
        }
        let user = env_value("DAYPRESS_SES_SMTP_USER")
            .or_else(|| env_value("DAYPRESS_SMTP_USER"))
            .unwrap_or_default();
        let pass = env_value("DAYPRESS_SES_SMTP_PASSWORD")
            .or_else(|| env_value("DAYPRESS_SMTP_PASSWORD"))
            .unwrap_or_default();
        if !user.is_empty() || !pass.is_empty() {
            return Some(ResolvedTransport::Smtp {
                label: "ses",
                config: EmailConfig {
                    smtp_host: env_value("DAYPRESS_SMTP_HOST")
                        .unwrap_or_else(|| format!("email-smtp.{}.amazonaws.com", region.trim())),
                    smtp_port: 587,
                    smtp_user: user,
                    smtp_pass: pass,
                    from_email: from_email.to_string(),
                    from_name: from_name.to_string(),
                    encryption: "starttls".to_string(),
                },
            });
        }
    }

    if let Some(host) = env_value("DAYPRESS_SMTP_HOST") {
        let sec = env_value("DAYPRESS_SMTP_SECURITY")
            .map(|v| normalize_smtp_security(&v))
            .unwrap_or_else(|| "starttls".to_string());
        let def_port = match sec.as_str() {
            "tls" => 465,
            "none" => 25,
            _ => 587,
        };
        let port = env_value("DAYPRESS_SMTP_PORT")
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(def_port);
        return Some(ResolvedTransport::Smtp {
            label: "smtp",
            config: EmailConfig {
                smtp_host: host,
                smtp_port: port,
                smtp_user: env_value("DAYPRESS_SMTP_USER").unwrap_or_default(),
                smtp_pass: env_value("DAYPRESS_SMTP_PASSWORD").unwrap_or_default(),
                from_email: from_email.to_string(),
                from_name: from_name.to_string(),
                encryption: sec,
            },
        });
    }

    None
}

fn resolve_effective_email_runtime(
    db: &Database,
) -> (EffectiveEmailRuntime, AgencyRelaySummary, SiteEmailSettings) {
    let settings = db.get_settings().unwrap_or_default();
    let site_cfg = load_site_email_settings(db);
    let (agency_summary, agency_transport) =
        inspect_agency_relay_env(&settings.title, &settings.email);

    let from_email = if !site_cfg.from_email.trim().is_empty() {
        site_cfg.from_email.trim().to_string()
    } else if !agency_summary.from_email.trim().is_empty() && agency_summary.available {
        agency_summary.from_email.clone()
    } else {
        env_value("DAYPRESS_SMTP_FROM").unwrap_or_else(|| settings.email.trim().to_string())
    };
    let from_name = if !site_cfg.from_name.trim().is_empty() {
        site_cfg.from_name.trim().to_string()
    } else if !agency_summary.from_name.trim().is_empty() && agency_summary.available {
        agency_summary.from_name.clone()
    } else {
        env_value("DAYPRESS_SMTP_FROM_NAME").unwrap_or_else(|| settings.title.trim().to_string())
    };
    let reply_to = if !site_cfg.reply_to.trim().is_empty() {
        site_cfg.reply_to.trim().to_string()
    } else if !agency_summary.reply_to.trim().is_empty() && agency_summary.available {
        agency_summary.reply_to.clone()
    } else if is_valid_single_email(&settings.email) {
        settings.email.trim().to_string()
    } else {
        String::new()
    };

    let catch_all_to = if !site_cfg.catch_all_to.trim().is_empty() {
        site_cfg.catch_all_to.trim().to_string()
    } else if !agency_summary.catch_all_to.trim().is_empty() {
        agency_summary.catch_all_to.clone()
    } else {
        env_value("DAYPRESS_EMAIL_CATCH_ALL_TO").unwrap_or_default()
    };

    let staging_guard = agency_summary.staging_guard;
    let mode_rank = |m: &str| match m {
        "log_only" => 2u8,
        "catch_all" => 1u8,
        _ => 0u8,
    };
    let delivery_mode = if staging_guard {
        "log_only".to_string()
    } else if agency_summary.available {
        // Daypress Pro enforces the site-level delivery safety ceiling:
        // a site admin may tighten (live -> catch_all -> log_only), never loosen above Agency Pro's mode.
        let agency_mode = normalize_delivery_mode(&agency_summary.delivery_mode, false);
        if site_cfg.delivery_mode != "inherit" {
            let site_req = normalize_delivery_mode(&site_cfg.delivery_mode, false);
            if mode_rank(&site_req) >= mode_rank(&agency_mode) {
                site_req
            } else {
                agency_mode
            }
        } else {
            agency_mode
        }
    } else if site_cfg.delivery_mode != "inherit" {
        normalize_delivery_mode(&site_cfg.delivery_mode, false)
    } else if let Some(env_mode) = env_value("DAYPRESS_EMAIL_DELIVERY_MODE") {
        normalize_delivery_mode(&env_mode, false)
    } else if env_value("DAYPRESS_EMAIL_TRANSPORT")
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("log_only"))
    {
        "log_only".to_string()
    } else {
        "live".to_string()
    };

    let (source, transport) = if site_cfg.source == "custom" {
        let custom = resolve_custom_transport(db, &site_cfg, &from_email, &from_name);
        if custom.is_configured() {
            ("custom".to_string(), custom)
        } else if agency_transport.is_configured() {
            ("agency".to_string(), agency_transport)
        } else if let Some(env_tr) = resolve_standalone_env_transport(&from_email, &from_name) {
            ("env".to_string(), env_tr)
        } else {
            ("custom".to_string(), ResolvedTransport::None)
        }
    } else if agency_transport.is_configured() {
        ("agency".to_string(), agency_transport)
    } else if let Some(env_tr) = resolve_standalone_env_transport(&from_email, &from_name) {
        ("env".to_string(), env_tr)
    } else {
        let fallback_custom = resolve_custom_transport(db, &site_cfg, &from_email, &from_name);
        if fallback_custom.is_configured() {
            ("custom".to_string(), fallback_custom)
        } else if agency_summary.available {
            ("agency".to_string(), ResolvedTransport::None)
        } else {
            ("none".to_string(), ResolvedTransport::None)
        }
    };

    let runtime = EffectiveEmailRuntime {
        source,
        delivery_mode,
        staging_guard,
        catch_all_to,
        from_email,
        from_name,
        reply_to,
        retention_days: site_cfg.retention_days,
        transport,
    };

    (runtime, agency_summary, site_cfg)
}

/// Returns true when the site can handle outbound emails (either a real transport is configured
/// or `log_only` mode is explicitly active).
pub fn is_email_configured(db: &Database) -> bool {
    let (rt, _, _) = resolve_effective_email_runtime(db);
    rt.transport.is_configured() || rt.delivery_mode == "log_only"
}

/// Returns complete non-secret email status for `/d-admin/options-email`, Form Builder badge, REST API, and MCP.
pub fn get_email_status(db: &Database) -> EmailStatusResponse {
    let (rt, agency_relay, site_settings) = resolve_effective_email_runtime(db);
    let all_secrets = db.list_secret_metadata().unwrap_or_default();
    let email_secrets: Vec<SecretMetadata> = all_secrets
        .into_iter()
        .filter(|m| ALL_EMAIL_SECRET_KEYS.contains(&m.key.as_str()))
        .collect();
    let queue_summary = db.get_email_queue_summary().unwrap_or_default();
    let stats_30d = db
        .get_email_delivery_stats(rt.retention_days)
        .unwrap_or_default();

    EmailStatusResponse {
        ready: rt.transport.is_configured() || rt.delivery_mode == "log_only",
        effective_source: rt.source,
        effective_provider: rt.transport.label().to_string(),
        delivery_mode: rt.delivery_mode,
        staging_guard: rt.staging_guard,
        effective_from_email: rt.from_email,
        effective_from_name: rt.from_name,
        effective_reply_to: rt.reply_to,
        effective_catch_all_to: rt.catch_all_to,
        retention_days: rt.retention_days,
        agency_relay,
        site_settings,
        secrets: email_secrets,
        queue_summary,
        stats_30d,
    }
}

/// Backward-compatible SMTP config helper (env vars or legacy/custom SQLite SMTP).
pub fn smtp_config(db: &Database) -> Option<EmailConfig> {
    let option = |name: &str| {
        db.get_option(name)
            .ok()
            .flatten()
            .filter(|v| !v.trim().is_empty())
    };
    let smtp_host = env_value("DAYPRESS_SMTP_HOST")
        .or_else(|| env_value("DAYPRESS_AGENCY_SMTP_HOST"))
        .or_else(|| option("daypress_smtp_host"))
        .or_else(|| {
            let s = load_site_email_settings(db);
            if s.source == "custom" && s.provider == "smtp" && !s.smtp_host.trim().is_empty() {
                Some(s.smtp_host)
            } else {
                None
            }
        })?;
    let encryption = env_value("DAYPRESS_SMTP_SECURITY")
        .or_else(|| env_value("DAYPRESS_AGENCY_SMTP_SECURITY"))
        .map(|v| normalize_smtp_security(&v))
        .unwrap_or_else(|| "starttls".to_string());
    let default_port = match encryption.as_str() {
        "tls" | "ssl" => 465,
        "none" => 25,
        _ => 587,
    };
    let smtp_port = env_value("DAYPRESS_SMTP_PORT")
        .or_else(|| env_value("DAYPRESS_AGENCY_SMTP_PORT"))
        .or_else(|| option("daypress_smtp_port"))
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(default_port);
    let settings = db.get_settings().unwrap_or_default();
    let from_email = env_value("DAYPRESS_SMTP_FROM")
        .or_else(|| env_value("DAYPRESS_AGENCY_EMAIL_FROM"))
        .or_else(|| option("daypress_smtp_from_email"))
        .unwrap_or(settings.email);
    let from_name = env_value("DAYPRESS_SMTP_FROM_NAME")
        .or_else(|| env_value("DAYPRESS_AGENCY_EMAIL_FROM_NAME"))
        .or_else(|| option("daypress_smtp_from_name"))
        .unwrap_or(settings.title);
    Some(EmailConfig {
        smtp_host: smtp_host.trim().to_string(),
        smtp_port,
        smtp_user: env_value("DAYPRESS_SMTP_USER")
            .or_else(|| env_value("DAYPRESS_AGENCY_SMTP_USER"))
            .unwrap_or_default(),
        smtp_pass: env_value("DAYPRESS_SMTP_PASSWORD")
            .or_else(|| env_value("DAYPRESS_AGENCY_SMTP_PASSWORD"))
            .or_else(|| db.get_secret(EMAIL_SECRET_SMTP_PASSWORD).ok().flatten())
            .unwrap_or_default(),
        from_email: from_email.trim().to_string(),
        from_name: from_name.trim().to_string(),
        encryption,
    })
}

/// Plain-text alternative for an HTML body when the caller did not provide one.
pub fn html_to_text(html: &str) -> String {
    let with_breaks = html
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p>", "\n\n")
        .replace("</tr>", "\n")
        .replace("</td>", "  ")
        .replace("</li>", "\n")
        .replace("</h3>", "\n");
    regex::Regex::new(r"<[^>]*>")
        .map(|re| re.replace_all(&with_breaks, "").into_owned())
        .unwrap_or(with_breaks)
        .trim()
        .to_string()
}

fn format_from_header(from_name: &str, from_email: &str) -> String {
    let clean_email = sanitize_header_value(from_email);
    let clean_name = sanitize_header_value(from_name);
    if clean_name.is_empty() {
        return clean_email;
    }
    let needs_quotes = clean_name.chars().any(|c| {
        matches!(
            c,
            '(' | ')' | '<' | '>' | '@' | ',' | ';' | ':' | '\\' | '"' | '.' | '[' | ']'
        )
    });
    if needs_quotes {
        let escaped = clean_name.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\" <{clean_email}>")
    } else {
        format!("{clean_name} <{clean_email}>")
    }
}

fn inject_catch_all_banner_html(body_html: &str, banner_html: &str) -> String {
    let lower = body_html.to_ascii_lowercase();
    if let Some(body_pos) = lower.find("<body") {
        if let Some(rel_end) = lower[body_pos..].find('>') {
            let insert_at = body_pos + rel_end + 1;
            if body_html.is_char_boundary(insert_at) {
                let mut out = String::with_capacity(body_html.len() + banner_html.len());
                out.push_str(&body_html[..insert_at]);
                out.push_str(banner_html);
                out.push_str(&body_html[insert_at..]);
                return out;
            }
        }
    }
    format!("{banner_html}{body_html}")
}

fn parse_recipient_list(to: &str) -> Result<Vec<String>, String> {
    let list: Vec<String> = to
        .split(',')
        .map(sanitize_header_value)
        .filter(|a| !a.is_empty())
        .collect();
    if list.is_empty() {
        return Err("No recipient address".to_string());
    }
    for addr in &list {
        if !is_valid_single_email(addr) {
            return Err(format!("Invalid recipient '{addr}'"));
        }
    }
    Ok(list)
}

fn build_message(
    from_email: &str,
    from_name: &str,
    reply_to: Option<&str>,
    to_list: &[String],
    subject: &str,
    body_html: &str,
    body_text: &str,
) -> Result<Message, String> {
    let clean_email = sanitize_header_value(from_email);
    let addr: Address = clean_email
        .parse()
        .map_err(|e| format!("Invalid sender address '{from_email}': {e}"))?;
    let clean_name = sanitize_header_value(from_name);
    let from = Mailbox::new(
        if clean_name.is_empty() {
            None
        } else {
            Some(clean_name)
        },
        addr,
    );

    let mut builder = Message::builder()
        .from(from)
        .subject(sanitize_header_value(subject));

    if let Some(rt) = reply_to
        .map(sanitize_header_value)
        .filter(|s| !s.is_empty())
    {
        if is_valid_single_email(&rt) {
            if let Ok(rt_mb) = rt.parse::<Mailbox>() {
                builder = builder.reply_to(rt_mb);
            }
        }
    }

    if to_list.is_empty() {
        return Err("No recipient address".to_string());
    }
    for addr in to_list {
        let mailbox: Mailbox = addr
            .parse()
            .map_err(|e| format!("Invalid recipient '{addr}': {e}"))?;
        builder = builder.to(mailbox);
    }

    let text = if body_text.trim().is_empty() {
        html_to_text(body_html)
    } else {
        body_text.to_string()
    };

    builder
        .multipart(
            MultiPart::alternative()
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_PLAIN)
                        .body(text),
                )
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_HTML)
                        .body(body_html.to_string()),
                ),
        )
        .map_err(|e| format!("Could not build message: {e}"))
}

#[derive(Debug)]
struct TransportDeliveryError {
    message: String,
    permanent: bool,
}

async fn deliver_smtp(
    cfg: &EmailConfig,
    message: Message,
) -> Result<Option<String>, TransportDeliveryError> {
    let host = cfg.smtp_host.as_str();
    let builder = match cfg.encryption.as_str() {
        "tls" | "ssl" => AsyncSmtpTransport::<Tokio1Executor>::relay(host),
        "none" => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(
            host,
        )),
        _ => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host),
    }
    .map_err(|e| TransportDeliveryError {
        message: format!("SMTP setup failed: {e}"),
        permanent: false,
    })?;
    let mut builder = builder
        .port(cfg.smtp_port)
        .timeout(Some(Duration::from_secs(20)));
    if !cfg.smtp_user.is_empty() {
        builder = builder.credentials(Credentials::new(
            cfg.smtp_user.clone(),
            cfg.smtp_pass.clone(),
        ));
    }
    builder
        .build()
        .send(message)
        .await
        .map(|resp| {
            let msg = resp.message().collect::<Vec<_>>().join(" ");
            if msg.trim().is_empty() {
                None
            } else {
                Some(msg.chars().take(120).collect())
            }
        })
        .map_err(|e| {
            let permanent = e.is_permanent();
            TransportDeliveryError {
                message: format!("SMTP delivery failed: {e}"),
                permanent,
            }
        })
}

async fn deliver_postmark(
    server_token: &str,
    stream: &str,
    endpoint: &str,
    from_header: &str,
    to_list: &[String],
    reply_to: Option<&str>,
    subject: &str,
    body_html: &str,
    body_text: &str,
) -> Result<Option<String>, TransportDeliveryError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| TransportDeliveryError {
            message: format!("HTTP client error: {e}"),
            permanent: false,
        })?;
    let mut payload = serde_json::json!({
        "From": from_header,
        "To": to_list.join(", "),
        "Subject": sanitize_header_value(subject),
        "HtmlBody": body_html,
        "TextBody": body_text,
        "MessageStream": stream,
    });
    if let Some(rt) = reply_to
        .map(sanitize_header_value)
        .filter(|s| !s.is_empty())
    {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("ReplyTo".to_string(), serde_json::Value::String(rt));
        }
    }
    let resp = client
        .post(endpoint)
        .header("Accept", "application/json")
        .header("X-Postmark-Server-Token", server_token.trim())
        .json(&payload)
        .send()
        .await
        .map_err(|e| TransportDeliveryError {
            message: format!("Postmark request failed: {e}"),
            permanent: false,
        })?;

    let status = resp.status();
    let body_str = resp.text().await.unwrap_or_default();
    if status.is_success() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body_str) {
            let err_code = v.get("ErrorCode").and_then(|c| c.as_i64()).unwrap_or(0);
            if err_code != 0 {
                let msg = v
                    .get("Message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("Postmark rejected message");
                return Err(TransportDeliveryError {
                    message: format!("Postmark ErrorCode {err_code}: {msg}"),
                    permanent: true,
                });
            }
            let msg_id = v
                .get("MessageID")
                .and_then(|m| m.as_str())
                .map(ToString::to_string);
            return Ok(msg_id);
        }
        Ok(None)
    } else {
        let detail: String = body_str.chars().take(240).collect();
        let permanent = matches!(status.as_u16(), 400 | 401 | 403 | 404 | 422);
        Err(TransportDeliveryError {
            message: format!("Postmark HTTP {}: {}", status.as_u16(), detail),
            permanent,
        })
    }
}

async fn deliver_resend(
    api_key: &str,
    endpoint: &str,
    from_header: &str,
    to_list: &[String],
    reply_to: Option<&str>,
    subject: &str,
    body_html: &str,
    body_text: &str,
) -> Result<Option<String>, TransportDeliveryError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| TransportDeliveryError {
            message: format!("HTTP client error: {e}"),
            permanent: false,
        })?;
    let mut payload = serde_json::json!({
        "from": from_header,
        "to": to_list,
        "subject": sanitize_header_value(subject),
        "html": body_html,
        "text": body_text,
    });
    if let Some(rt) = reply_to
        .map(sanitize_header_value)
        .filter(|s| !s.is_empty())
    {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("reply_to".to_string(), serde_json::json!([rt]));
        }
    }
    let resp = client
        .post(endpoint)
        .bearer_auth(api_key.trim())
        .json(&payload)
        .send()
        .await
        .map_err(|e| TransportDeliveryError {
            message: format!("Resend request failed: {e}"),
            permanent: false,
        })?;

    let status = resp.status();
    let body_str = resp.text().await.unwrap_or_default();
    if status.is_success() {
        let msg_id = serde_json::from_str::<serde_json::Value>(&body_str)
            .ok()
            .and_then(|v| {
                v.get("id")
                    .and_then(|m| m.as_str())
                    .map(ToString::to_string)
            });
        Ok(msg_id)
    } else {
        let detail: String = body_str.chars().take(240).collect();
        let permanent = matches!(status.as_u16(), 400 | 401 | 403 | 404 | 422);
        Err(TransportDeliveryError {
            message: format!("Resend HTTP {}: {}", status.as_u16(), detail),
            permanent,
        })
    }
}

fn sha256_hex_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn hmac_sha256_bytes(key: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let mut mac = HmacSha256::new_from_slice(key).map_err(|_| "HMAC init failed".to_string())?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

/// Computes AWS Signature Version 4 (`AWS4-HMAC-SHA256`) headers for an AWS SES v2 HTTP POST request.
pub(crate) fn compute_aws_sigv4_headers(
    method: &str,
    host: &str,
    canonical_uri: &str,
    region: &str,
    service: &str,
    access_key_id: &str,
    secret_access_key: &str,
    payload: &[u8],
    amz_date: &str,
) -> Result<(String, String, String), String> {
    let date_stamp: String = amz_date.chars().take(8).collect();
    if date_stamp.len() != 8 {
        return Err("Invalid amz_date format".to_string());
    }
    let payload_hash = sha256_hex_bytes(payload);
    let content_type = "application/json";
    let host_lc = host.trim().to_ascii_lowercase();
    let region_lc = region.trim().to_ascii_lowercase();
    let canonical_headers = format!(
        "content-type:{content_type}\nhost:{host_lc}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n"
    );
    let signed_headers = "content-type;host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );

    let credential_scope = format!("{date_stamp}/{region_lc}/{service}/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex_bytes(canonical_request.as_bytes())
    );

    let k_secret = format!("AWS4{secret_access_key}");
    let k_date = hmac_sha256_bytes(k_secret.as_bytes(), date_stamp.as_bytes())?;
    let k_region = hmac_sha256_bytes(&k_date, region_lc.as_bytes())?;
    let k_service = hmac_sha256_bytes(&k_region, service.as_bytes())?;
    let k_signing = hmac_sha256_bytes(&k_service, b"aws4_request")?;
    let sig_bytes = hmac_sha256_bytes(&k_signing, string_to_sign.as_bytes())?;
    let signature = hex::encode(sig_bytes);

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={access_key_id}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );
    Ok((authorization, payload_hash, amz_date.to_string()))
}

fn parse_host_and_uri(endpoint: &str) -> Result<(String, String), String> {
    let without_scheme = endpoint
        .strip_prefix("https://")
        .or_else(|| endpoint.strip_prefix("http://"))
        .ok_or_else(|| "SES endpoint must start with https:// or http://".to_string())?;
    let (host, path) = match without_scheme.split_once('/') {
        Some((h, p)) => (
            h.to_string(),
            format!("/{}", p.split('?').next().unwrap_or(p)),
        ),
        None => (
            without_scheme.to_string(),
            "/v2/email/outbound-emails".to_string(),
        ),
    };
    if host.trim().is_empty() {
        return Err("SES endpoint host is empty".to_string());
    }
    Ok((host.to_ascii_lowercase(), path))
}

async fn deliver_ses_sigv4(
    region: &str,
    access_key_id: &str,
    secret_access_key: &str,
    endpoint: &str,
    from_header: &str,
    to_list: &[String],
    reply_to: Option<&str>,
    subject: &str,
    body_html: &str,
    body_text: &str,
) -> Result<Option<String>, TransportDeliveryError> {
    let full_endpoint = if endpoint.contains("/v2/email/outbound-emails") {
        endpoint.to_string()
    } else {
        format!(
            "{}/v2/email/outbound-emails",
            endpoint.trim_end_matches('/')
        )
    };
    let (host, canonical_uri) =
        parse_host_and_uri(&full_endpoint).map_err(|m| TransportDeliveryError {
            message: m,
            permanent: true,
        })?;

    let mut payload = serde_json::json!({
        "FromEmailAddress": from_header,
        "Destination": {
            "ToAddresses": to_list
        },
        "Content": {
            "Simple": {
                "Subject": { "Data": sanitize_header_value(subject), "Charset": "UTF-8" },
                "Body": {
                    "Text": { "Data": body_text, "Charset": "UTF-8" },
                    "Html": { "Data": body_html, "Charset": "UTF-8" }
                }
            }
        }
    });
    if let Some(rt) = reply_to
        .map(sanitize_header_value)
        .filter(|s| !s.is_empty())
    {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("ReplyToAddresses".to_string(), serde_json::json!([rt]));
        }
    }
    let payload_bytes = serde_json::to_vec(&payload).map_err(|e| TransportDeliveryError {
        message: format!("SES payload serialization failed: {e}"),
        permanent: true,
    })?;
    let amz_date = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let (authorization, payload_hash, amz_date_hdr) = compute_aws_sigv4_headers(
        "POST",
        &host,
        &canonical_uri,
        region.trim(),
        "ses",
        access_key_id.trim(),
        secret_access_key.trim(),
        &payload_bytes,
        &amz_date,
    )
    .map_err(|m| TransportDeliveryError {
        message: format!("AWS SigV4 signing failed: {m}"),
        permanent: true,
    })?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| TransportDeliveryError {
            message: format!("HTTP client error: {e}"),
            permanent: false,
        })?;
    let resp = client
        .post(&full_endpoint)
        .header("Content-Type", "application/json")
        .header("Host", &host)
        .header("X-Amz-Date", &amz_date_hdr)
        .header("X-Amz-Content-Sha256", &payload_hash)
        .header("Authorization", &authorization)
        .body(payload_bytes)
        .send()
        .await
        .map_err(|e| TransportDeliveryError {
            message: format!("AWS SES request failed: {e}"),
            permanent: false,
        })?;

    let status = resp.status();
    let body_str = resp.text().await.unwrap_or_default();
    if status.is_success() {
        let msg_id = serde_json::from_str::<serde_json::Value>(&body_str)
            .ok()
            .and_then(|v| {
                v.get("MessageId")
                    .or_else(|| v.get("messageId"))
                    .and_then(|m| m.as_str())
                    .map(ToString::to_string)
            });
        Ok(msg_id)
    } else {
        let detail: String = body_str.chars().take(240).collect();
        let permanent = matches!(status.as_u16(), 400 | 401 | 403 | 404 | 422);
        Err(TransportDeliveryError {
            message: format!("AWS SES HTTP {}: {}", status.as_u16(), detail),
            permanent,
        })
    }
}

/// Core transport dispatch honoring `live`, `catch_all`, and `log_only` safety modes.
async fn execute_single_attempt(
    rt: &EffectiveEmailRuntime,
    msg: &EmailMessage,
) -> (EmailSendOutcome, bool) {
    let start = Instant::now();
    let from_email = msg
        .from_email
        .as_deref()
        .map(sanitize_header_value)
        .filter(|s| is_valid_single_email(s))
        .unwrap_or_else(|| rt.from_email.clone());
    let from_name = msg
        .from_name
        .as_deref()
        .map(sanitize_header_value)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| rt.from_name.clone());
    let reply_to = msg
        .reply_to
        .as_deref()
        .map(sanitize_header_value)
        .filter(|s| is_valid_single_email(s))
        .or_else(|| {
            if is_valid_single_email(&rt.reply_to) {
                Some(rt.reply_to.clone())
            } else {
                None
            }
        });
    let reply_to_str = reply_to.clone().unwrap_or_default();
    let transport_label = rt.transport.label().to_string();

    // 1. Log-Only mode: NEVER make any external network call
    if rt.delivery_mode == "log_only" {
        let outcome = EmailSendOutcome {
            success: true,
            status: "logged_only".to_string(),
            transport: if rt.transport.is_configured() {
                transport_label
            } else {
                "log_only".to_string()
            },
            source: rt.source.clone(),
            delivery_mode: "log_only".to_string(),
            recipient: msg.to.clone(),
            effective_recipient: String::new(),
            from_email,
            reply_to: reply_to_str,
            latency_ms: start.elapsed().as_millis() as i64,
            provider_message_id: None,
            queue_id: None,
            error: None,
        };
        return (outcome, false);
    }

    // 2. Unconfigured transport: fail explicitly as `not_sent` (never fake delivery!)
    if !rt.transport.is_configured() {
        let reason = "Email transport is not configured; open Settings → Email or set Agency Relay / DAYPRESS_SMTP_HOST.".to_string();
        let outcome = EmailSendOutcome {
            success: false,
            status: "not_sent".to_string(),
            transport: "none".to_string(),
            source: rt.source.clone(),
            delivery_mode: rt.delivery_mode.clone(),
            recipient: msg.to.clone(),
            effective_recipient: String::new(),
            from_email,
            reply_to: reply_to_str,
            latency_ms: 0,
            provider_message_id: None,
            queue_id: None,
            error: Some(reason),
        };
        return (outcome, true);
    }

    // 3. Apply Catch-All / Intercept safety rewrite if active
    let (
        effective_to_list,
        effective_recipient_str,
        effective_subject,
        effective_html,
        effective_text,
        success_status,
    ) = if rt.delivery_mode == "catch_all" {
        let intercept_target = rt.catch_all_to.trim();
        if !is_valid_single_email(intercept_target) {
            let reason = "Catch-All delivery mode is active, but no valid Catch-All inbox address is configured. Refusing to send to real recipient.".to_string();
            return (
                EmailSendOutcome {
                    success: false,
                    status: "failed".to_string(),
                    transport: transport_label,
                    source: rt.source.clone(),
                    delivery_mode: "catch_all".to_string(),
                    recipient: msg.to.clone(),
                    effective_recipient: String::new(),
                    from_email,
                    reply_to: reply_to_str,
                    latency_ms: 0,
                    provider_message_id: None,
                    queue_id: None,
                    error: Some(reason),
                },
                true,
            );
        }
        let banner_html = format!(
            r#"<div style="background:#fef3c7;border:1px solid #d9a42a;padding:10px 14px;margin-bottom:16px;font-family:monospace;font-size:12px;color:#16171a;"><strong>[DAYPRESS CATCH-ALL INTERCEPT]</strong> Original To: {} | Reply-To: {}</div>"#,
            crate::templates::utils::escape_html(&msg.to),
            crate::templates::utils::escape_html(if reply_to_str.is_empty() {
                "-"
            } else {
                &reply_to_str
            }),
        );
        let base_text = if msg.body_text.trim().is_empty() {
            html_to_text(&msg.body_html)
        } else {
            msg.body_text.clone()
        };
        let banner_text = format!(
            "[DAYPRESS CATCH-ALL INTERCEPT] Original To: {} | Reply-To: {}\n\n{}",
            msg.to,
            if reply_to_str.is_empty() {
                "-"
            } else {
                &reply_to_str
            },
            base_text
        );
        let subj = format!(
            "[CATCH-ALL -> {}] {}",
            msg.to,
            sanitize_header_value(&msg.subject)
        );
        (
            vec![intercept_target.to_string()],
            intercept_target.to_string(),
            subj,
            inject_catch_all_banner_html(&msg.body_html, &banner_html),
            banner_text,
            "intercepted".to_string(),
        )
    } else {
        match parse_recipient_list(&msg.to) {
            Ok(list) => {
                let base_text = if msg.body_text.trim().is_empty() {
                    html_to_text(&msg.body_html)
                } else {
                    msg.body_text.clone()
                };
                (
                    list.clone(),
                    list.join(", "),
                    sanitize_header_value(&msg.subject),
                    msg.body_html.clone(),
                    base_text,
                    "delivered".to_string(),
                )
            }
            Err(e) => {
                return (
                    EmailSendOutcome {
                        success: false,
                        status: "failed".to_string(),
                        transport: transport_label,
                        source: rt.source.clone(),
                        delivery_mode: rt.delivery_mode.clone(),
                        recipient: msg.to.clone(),
                        effective_recipient: String::new(),
                        from_email,
                        reply_to: reply_to_str,
                        latency_ms: 0,
                        provider_message_id: None,
                        queue_id: None,
                        error: Some(e),
                    },
                    true,
                );
            }
        }
    };

    let from_header = format_from_header(&from_name, &from_email);

    let delivery_res = match &rt.transport {
        ResolvedTransport::Postmark {
            server_token,
            stream,
            endpoint,
        } => {
            deliver_postmark(
                server_token,
                stream,
                endpoint,
                &from_header,
                &effective_to_list,
                reply_to.as_deref(),
                &effective_subject,
                &effective_html,
                &effective_text,
            )
            .await
        }
        ResolvedTransport::Resend { api_key, endpoint } => {
            deliver_resend(
                api_key,
                endpoint,
                &from_header,
                &effective_to_list,
                reply_to.as_deref(),
                &effective_subject,
                &effective_html,
                &effective_text,
            )
            .await
        }
        ResolvedTransport::SesSigV4 {
            region,
            access_key_id,
            secret_access_key,
            endpoint,
        } => {
            deliver_ses_sigv4(
                region,
                access_key_id,
                secret_access_key,
                endpoint,
                &from_header,
                &effective_to_list,
                reply_to.as_deref(),
                &effective_subject,
                &effective_html,
                &effective_text,
            )
            .await
        }
        ResolvedTransport::Smtp { config, .. } => {
            match build_message(
                &from_email,
                &from_name,
                reply_to.as_deref(),
                &effective_to_list,
                &effective_subject,
                &effective_html,
                &effective_text,
            ) {
                Ok(built) => deliver_smtp(config, built).await,
                Err(e) => Err(TransportDeliveryError {
                    message: e,
                    permanent: true,
                }),
            }
        }
        ResolvedTransport::None => Err(TransportDeliveryError {
            message: "No email transport configured".to_string(),
            permanent: true,
        }),
    };

    let latency_ms = start.elapsed().as_millis() as i64;
    match delivery_res {
        Ok(provider_message_id) => (
            EmailSendOutcome {
                success: true,
                status: success_status,
                transport: transport_label,
                source: rt.source.clone(),
                delivery_mode: rt.delivery_mode.clone(),
                recipient: msg.to.clone(),
                effective_recipient: effective_recipient_str,
                from_email,
                reply_to: reply_to_str,
                latency_ms,
                provider_message_id,
                queue_id: None,
                error: None,
            },
            false,
        ),
        Err(err) => (
            EmailSendOutcome {
                success: false,
                status: "failed".to_string(),
                transport: transport_label,
                source: rt.source.clone(),
                delivery_mode: rt.delivery_mode.clone(),
                recipient: msg.to.clone(),
                effective_recipient: effective_recipient_str,
                from_email,
                reply_to: reply_to_str,
                latency_ms,
                provider_message_id: None,
                queue_id: None,
                error: Some(err.message),
            },
            err.permanent,
        ),
    }
}

fn record_outcome_log(db: &Database, outcome: &EmailSendOutcome, subject: &str, category: &str) {
    let _ = db.log_email_metadata(&EmailLogMetadata {
        recipient: &outcome.recipient,
        effective_recipient: &outcome.effective_recipient,
        subject,
        from_email: &outcome.from_email,
        reply_to: &outcome.reply_to,
        transport: &outcome.transport,
        source: &outcome.source,
        delivery_mode: &outcome.delivery_mode,
        status: &outcome.status,
        latency_ms: outcome.latency_ms,
        provider_message_id: outcome.provider_message_id.as_deref(),
        error_message: outcome.error.as_deref(),
        category,
    });
}

/// Sends a synchronous email directly (bypasses the retry queue) and records a metadata-only delivery log.
/// Used by `POST /wp-json/daypress/v1/email/send` and synchronous Test Email (`POST /wp-json/daypress/v1/email/test`).
pub async fn send_email_sync(db: &Database, msg: &EmailMessage) -> EmailSendOutcome {
    let (rt, _, _) = resolve_effective_email_runtime(db);
    let category = msg.category.as_deref().unwrap_or("transactional");
    let (outcome, _) = execute_single_attempt(&rt, msg).await;
    record_outcome_log(db, &outcome, &msg.subject, category);
    outcome
}

/// Renders a clean, email-client-safe HTML wrapper styled in the Daypress Dawn brand palette
/// (Dawn `#dbe1f2` wash, `#f7f7f4` paper card, `#141833` ink, `#ff7657` coral sun dot, pill CTA).
pub fn render_brand_email_html(
    site_name: &str,
    kicker: &str,
    heading_html: &str,
    body_html: &str,
    cta: Option<(&str, &str)>,
    footer_note: &str,
) -> String {
    let safe_site = crate::templates::utils::escape_html(if site_name.trim().is_empty() {
        "Daypress"
    } else {
        site_name.trim()
    });
    let safe_kicker = crate::templates::utils::escape_html(kicker);
    let safe_footer = crate::templates::utils::escape_html(footer_note);
    let cta_block = match cta {
        Some((label, href)) => format!(
            r#"<p style="margin:26px 0 22px;"><a href="{href}" style="display:inline-block;background:#141833;color:#f7f7f4;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;font-size:15px;font-weight:500;text-decoration:none;padding:13px 26px;border-radius:999px;">{label}</a></p>"#,
            href = crate::templates::utils::escape_html(href),
            label = crate::templates::utils::escape_html(label),
        ),
        None => String::new(),
    };
    format!(
        r#"<!doctype html><html lang="en"><body style="margin:0;padding:28px 16px;background:#dbe1f2;color:#141833;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;-webkit-font-smoothing:antialiased;"><table role="presentation" width="100%" cellspacing="0" cellpadding="0" style="max-width:560px;margin:0 auto;background:#f7f7f4;border:1px solid rgba(20,24,51,0.16);border-radius:18px;"><tr><td style="padding:28px 28px 0;"><span style="font-family:Georgia,'Times New Roman',serif;font-size:24px;letter-spacing:-0.03em;color:#141833;">daypress</span><span style="font-size:13px;color:#525870;margin-left:10px;">{safe_site}</span></td></tr><tr><td style="padding:24px 28px 28px;"><div style="font-size:13px;color:#525870;margin-bottom:10px;"><span style="display:inline-block;width:8px;height:8px;border-radius:50%;background:#ff7657;margin-right:8px;vertical-align:middle;"></span>{safe_kicker}</div><h1 style="margin:0 0 14px;font-family:Georgia,'Times New Roman',serif;font-size:34px;line-height:1.05;font-weight:400;letter-spacing:-0.025em;color:#141833;">{heading_html}</h1><div style="font-size:15px;line-height:1.6;color:#2c3148;">{body_html}</div>{cta_block}<p style="margin:22px 0 0;padding-top:16px;border-top:1px solid rgba(20,24,51,0.14);font-size:12.5px;line-height:1.5;color:#525870;">{safe_footer}</p></td></tr></table></body></html>"#
    )
}

/// Synchronous Test Email helper used by `/d-admin/options-email`, REST `/email/test`, and MCP `daypress_send_test_email`.
/// Always honors `log_only` and `catch_all` delivery safety modes so preview/staging sites never leak external mail.
pub async fn send_test_email_sync(
    db: &Database,
    to_override: Option<&str>,
    subject_override: Option<&str>,
) -> Result<EmailSendOutcome, AppError> {
    let settings = db.get_settings().unwrap_or_default();
    let target = to_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(settings.email.trim());
    if !is_valid_single_email(target) {
        return Err(AppError::BadRequest(format!(
            "Please provide a valid recipient email address (got '{target}')."
        )));
    }
    let (rt, _, _) = resolve_effective_email_runtime(db);
    let subject = subject_override
        .map(sanitize_header_value)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("[{}] Daypress test email", settings.title));
    let safe_site = crate::templates::utils::escape_html(&settings.title);
    let safe_provider = crate::templates::utils::escape_html(rt.transport.label());
    let safe_source = crate::templates::utils::escape_html(&rt.source);
    let safe_mode = crate::templates::utils::escape_html(&rt.delivery_mode);
    let safe_from = crate::templates::utils::escape_html(&rt.from_email);
    let now_str = Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string();

    let inner_html = format!(
        r#"<p style="margin:0 0 18px;">This diagnostic message was sent from <strong>{safe_site}</strong> to verify your active email configuration.</p>
        <table role="presentation" style="width:100%;border-collapse:collapse;font-size:13.5px;border-top:1px solid rgba(20,24,51,0.18);">
            <tr><td style="padding:8px 0;color:#525870;border-bottom:1px solid rgba(20,24,51,0.12);">Transport</td><td style="padding:8px 0;font-family:ui-monospace,Menlo,Consolas,monospace;text-align:right;border-bottom:1px solid rgba(20,24,51,0.12);">{safe_provider} ({safe_source})</td></tr>
            <tr><td style="padding:8px 0;color:#525870;border-bottom:1px solid rgba(20,24,51,0.12);">Delivery mode</td><td style="padding:8px 0;font-family:ui-monospace,Menlo,Consolas,monospace;text-align:right;border-bottom:1px solid rgba(20,24,51,0.12);">{safe_mode}</td></tr>
            <tr><td style="padding:8px 0;color:#525870;border-bottom:1px solid rgba(20,24,51,0.12);">From</td><td style="padding:8px 0;font-family:ui-monospace,Menlo,Consolas,monospace;text-align:right;border-bottom:1px solid rgba(20,24,51,0.12);">{safe_from}</td></tr>
            <tr><td style="padding:8px 0;color:#525870;">Timestamp</td><td style="padding:8px 0;font-family:ui-monospace,Menlo,Consolas,monospace;text-align:right;">{now_str}</td></tr>
        </table>"#
    );
    let body_html = render_brand_email_html(
        &settings.title,
        "Email diagnostics",
        "Your email delivery is <i>working</i>.",
        &inner_html,
        None,
        "Sent automatically by Daypress email diagnostics.",
    );
    let body_text = format!(
        "Daypress Email Diagnostics — {site}\n\nYour email delivery is working.\nTransport: {prov} ({src})\nDelivery mode: {mode}\nFrom: {from}\nTimestamp: {now_str}\n",
        site = settings.title,
        prov = rt.transport.label(),
        src = rt.source,
        mode = rt.delivery_mode,
        from = rt.from_email,
    );

    let msg = EmailMessage {
        to: target.to_string(),
        subject,
        body_html,
        body_text,
        reply_to: None,
        from_email: None,
        from_name: None,
        category: Some("test".to_string()),
        related_entry_id: None,
    };
    Ok(send_email_sync(db, &msg).await)
}

/// Backward-compatible synchronous transactional email dispatcher.
pub async fn send_transactional_email(db: &Database, msg: &EmailMessage) -> Result<(), AppError> {
    let outcome = send_email_sync(db, msg).await;
    if outcome.success {
        Ok(())
    } else if outcome.status == "not_sent" {
        Err(AppError::BadRequest(outcome.error.unwrap_or_else(|| {
            "Email transport is not configured.".to_string()
        })))
    } else {
        Err(AppError::Internal(
            outcome
                .error
                .unwrap_or_else(|| "Email delivery failed.".to_string()),
        ))
    }
}

/// Persists an email into `daypress_email_queue`, immediately executes Attempt #1,
/// wipes `body_html` & `body_text` upon delivery, or schedules 6x exponential backoff retries
/// on transient failure. Always logs metadata-only to `daypress_email_log`.
pub async fn enqueue_and_dispatch_email(
    db: &Database,
    msg: &EmailMessage,
) -> Result<EmailSendOutcome, AppError> {
    let (rt, _, _) = resolve_effective_email_runtime(db);
    let category = msg.category.as_deref().unwrap_or("transactional");

    // Fast path for Log-Only: record metadata-only delivery log without keeping bodies in queue
    if rt.delivery_mode == "log_only" {
        let (outcome, _) = execute_single_attempt(&rt, msg).await;
        record_outcome_log(db, &outcome, &msg.subject, category);
        return Ok(outcome);
    }

    // Unconfigured transport: log `not_sent` (no dead queue spam) and return clear outcome
    if !rt.transport.is_configured() {
        let (outcome, _) = execute_single_attempt(&rt, msg).await;
        record_outcome_log(db, &outcome, &msg.subject, category);
        return Ok(outcome);
    }

    let job_id = db.enqueue_email_job(
        &msg.to,
        &msg.subject,
        &msg.body_html,
        &msg.body_text,
        msg.from_email.as_deref().unwrap_or(""),
        msg.from_name.as_deref().unwrap_or(""),
        msg.reply_to.as_deref().unwrap_or(""),
        category,
        msg.related_entry_id,
        "processing",
    )?;

    let (mut outcome, permanent) = execute_single_attempt(&rt, msg).await;
    outcome.queue_id = Some(job_id);

    if outcome.success {
        let entry_st = if outcome.status == "intercepted" {
            "intercepted"
        } else if outcome.status == "logged_only" {
            "logged_only"
        } else {
            "sent"
        };
        let _ = db.mark_email_job_sent_and_wipe_body(
            job_id,
            &outcome.transport,
            &outcome.delivery_mode,
            outcome.provider_message_id.as_deref(),
            msg.related_entry_id,
            entry_st,
        );
        record_outcome_log(db, &outcome, &msg.subject, category);
    } else {
        let err_str = outcome.error.as_deref().unwrap_or("Email delivery failed");
        let new_q_status = db
            .mark_email_job_failed_or_retry(
                job_id,
                &outcome.transport,
                &outcome.delivery_mode,
                err_str,
                permanent,
                msg.related_entry_id,
            )
            .unwrap_or_else(|_| "dead_letter".to_string());
        if new_q_status == "pending" {
            outcome.status = "retrying".to_string();
        } else {
            outcome.status = "dead_letter".to_string();
        }
        record_outcome_log(db, &outcome, &msg.subject, category);
    }

    Ok(outcome)
}

/// Executes a single claimed queued email job.
pub async fn execute_claimed_email_job(db: &Database, job: &ClaimedEmailJob) -> EmailSendOutcome {
    let (rt, _, _) = resolve_effective_email_runtime(db);
    let msg = EmailMessage {
        to: job.recipient.clone(),
        subject: job.subject.clone(),
        body_html: job.body_html.clone(),
        body_text: job.body_text.clone(),
        reply_to: if job.reply_to.trim().is_empty() {
            None
        } else {
            Some(job.reply_to.clone())
        },
        from_email: if job.from_email.trim().is_empty() {
            None
        } else {
            Some(job.from_email.clone())
        },
        from_name: if job.from_name.trim().is_empty() {
            None
        } else {
            Some(job.from_name.clone())
        },
        category: Some(job.category.clone()),
        related_entry_id: job.related_entry_id,
    };

    let (mut outcome, permanent) = execute_single_attempt(&rt, &msg).await;
    outcome.queue_id = Some(job.id);

    if outcome.success {
        let entry_st = if outcome.status == "intercepted" {
            "intercepted"
        } else if outcome.status == "logged_only" {
            "logged_only"
        } else {
            "sent"
        };
        let _ = db.mark_email_job_sent_and_wipe_body(
            job.id,
            &outcome.transport,
            &outcome.delivery_mode,
            outcome.provider_message_id.as_deref(),
            job.related_entry_id,
            entry_st,
        );
        record_outcome_log(db, &outcome, &job.subject, &job.category);
    } else {
        let err_str = outcome.error.as_deref().unwrap_or("Email delivery failed");
        let new_q_status = db
            .mark_email_job_failed_or_retry(
                job.id,
                &outcome.transport,
                &outcome.delivery_mode,
                err_str,
                permanent,
                job.related_entry_id,
            )
            .unwrap_or_else(|_| "dead_letter".to_string());
        outcome.status = if new_q_status == "pending" {
            "retrying".to_string()
        } else {
            "dead_letter".to_string()
        };
        record_outcome_log(db, &outcome, &job.subject, &job.category);
    }

    outcome
}

/// Drains up to `limit` due email retry jobs immediately.
/// Exposed publicly for deterministic integration tests as well as the background worker.
pub async fn process_due_email_jobs_once(db: &Database, limit: usize) -> usize {
    let jobs = match db.claim_due_email_jobs(limit) {
        Ok(list) => list,
        Err(e) => {
            tracing::warn!("Email retry worker failed claiming due jobs: {e}");
            return 0;
        }
    };
    let count = jobs.len();
    for job in jobs {
        let _ = execute_claimed_email_job(db, &job).await;
    }
    count
}

/// Dispatches a newsletter email (double opt-in confirmation, broadcast campaign, magic unlock,
/// or automated post digest). Uses the unified 2-tier email queue when any transport or `log_only`
/// mode is configured; otherwise falls back to local SQLite audit logging (`newsletter_local`)
/// for zero-config self-hosted setups.
pub fn dispatch_newsletter_email(db: &Database, mut msg: EmailMessage) -> Result<(), AppError> {
    if msg.category.is_none() {
        msg.category = Some("newsletter".to_string());
    }
    let (rt, _, _) = resolve_effective_email_runtime(db);
    if rt.transport.is_configured() || rt.delivery_mode == "log_only" {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let db_clone = db.clone();
            handle.spawn(async move {
                let _ = enqueue_and_dispatch_email(&db_clone, &msg).await;
            });
            return Ok(());
        }
    }
    db.log_email_metadata(&EmailLogMetadata {
        recipient: &msg.to,
        effective_recipient: &msg.to,
        subject: &msg.subject,
        from_email: &rt.from_email,
        reply_to: &rt.reply_to,
        transport: "newsletter_local",
        source: "local",
        delivery_mode: "log_only",
        status: "delivered",
        latency_ms: 1,
        provider_message_id: None,
        error_message: None,
        category: "newsletter",
    })?;
    Ok(())
}

/// Sends a clean non-blocking User Welcome email (never containing the password!) when a new
/// user is provisioned and email delivery is configured.
pub fn spawn_user_welcome_email(db: &Database, username: &str, email: &str, role: &str) {
    let clean_email = email.trim().to_string();
    if !is_valid_single_email(&clean_email) || !is_email_configured(db) {
        return;
    }
    let settings = db.get_settings().unwrap_or_default();
    let base_url = crate::password_reset::site_base_url(db);
    let login_url = format!("{}/login", base_url.trim_end_matches('/'));
    let safe_site = crate::templates::utils::escape_html(&settings.title);
    let safe_user = crate::templates::utils::escape_html(username);
    let safe_role = crate::templates::utils::escape_html(role);
    let safe_login = crate::templates::utils::escape_html(&login_url);

    let body_html = format!(
        r#"<div style="font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;max-width:560px;margin:0 auto;padding:28px;background:#fbf8f2;border:1px solid #d6cfc2;color:#16171a;">
            <div style="font-family:monospace;font-size:11px;letter-spacing:0.08em;text-transform:uppercase;color:#a8401b;margin-bottom:8px;">Account Created</div>
            <h2 style="margin:0 0 12px;font-size:22px;font-weight:500;">Welcome to {safe_site}</h2>
            <p style="font-size:14px;line-height:1.6;color:#5a5852;">An administrator created an account for you on <strong>{safe_site}</strong>.</p>
            <p style="font-size:14px;line-height:1.6;color:#16171a;">Username: <strong>{safe_user}</strong><br/>Role: <strong>{safe_role}</strong></p>
            <p style="margin:22px 0;"><a href="{safe_login}" style="display:inline-block;background:#a8401b;color:#ffffff;font-weight:600;text-decoration:none;padding:11px 20px;">Sign In to {safe_site} &rarr;</a></p>
            <p style="font-size:12px;color:#5a5852;">Need to choose a new password? Use the "Lost your password?" link on the sign-in screen.</p>
        </div>"#
    );
    let body_text = format!(
        "Welcome to {site}\n\nAn administrator created an account for you.\nUsername: {username}\nRole: {role}\nSign in: {login_url}\n",
        site = settings.title,
    );
    let msg = EmailMessage {
        to: clean_email,
        subject: format!("[{}] Your account is ready", settings.title),
        body_html,
        body_text,
        reply_to: None,
        from_email: None,
        from_name: None,
        category: Some("user_welcome".to_string()),
        related_entry_id: None,
    };
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        let db_clone = db.clone();
        handle.spawn(async move {
            let _ = enqueue_and_dispatch_email(&db_clone, &msg).await;
        });
    }
}

/// Sends a non-blocking comment notification email to the site administrator when a visitor posts a comment.
pub fn spawn_comment_notification_email(
    db: &Database,
    post_title: &str,
    author_name: &str,
    author_email: &str,
    comment_content: &str,
    comment_status: &str,
) {
    if !is_email_configured(db) {
        return;
    }
    let settings = db.get_settings().unwrap_or_default();
    let admin_email = settings.email.trim().to_string();
    if !is_valid_single_email(&admin_email) {
        return;
    }
    let base_url = crate::password_reset::site_base_url(db);
    let mod_url = format!("{}/d-admin/edit-comments", base_url.trim_end_matches('/'));
    let excerpt: String = comment_content.trim().chars().take(400).collect();
    let status_label = if comment_status == "hold" || comment_status == "0" {
        "Awaiting moderation"
    } else {
        "Published"
    };
    let safe_site = crate::templates::utils::escape_html(&settings.title);
    let safe_post = crate::templates::utils::escape_html(post_title);
    let safe_author = crate::templates::utils::escape_html(author_name);
    let safe_excerpt = crate::templates::utils::escape_html(&excerpt).replace('\n', "<br/>");
    let safe_mod = crate::templates::utils::escape_html(&mod_url);

    let body_html = format!(
        r#"<div style="font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;max-width:580px;margin:0 auto;padding:28px;background:#fbf8f2;border:1px solid #d6cfc2;color:#16171a;">
            <div style="font-family:monospace;font-size:11px;letter-spacing:0.08em;text-transform:uppercase;color:#a8401b;margin-bottom:8px;">Comment Notification &middot; {status_label}</div>
            <h2 style="margin:0 0 12px;font-size:20px;font-weight:500;">New comment on &ldquo;{safe_post}&rdquo;</h2>
            <p style="font-size:13.5px;color:#5a5852;margin:0 0 12px;">Author: <strong style="color:#16171a;">{safe_author}</strong></p>
            <blockquote style="margin:0 0 20px;padding:12px 16px;background:#f3eee4;border-left:3px solid #16171a;font-size:14px;line-height:1.55;">{safe_excerpt}</blockquote>
            <p style="margin:0;"><a href="{safe_mod}" style="display:inline-block;background:#16171a;color:#fbf8f2;font-weight:600;text-decoration:none;padding:10px 18px;font-size:13px;">Moderate Comments on {safe_site} &rarr;</a></p>
        </div>"#
    );
    let body_text = format!(
        "New comment on \"{post_title}\" ({status_label})\nAuthor: {author_name}\n\n{excerpt}\n\nModerate: {mod_url}\n"
    );
    let reply_to = if is_valid_single_email(author_email) {
        Some(author_email.trim().to_string())
    } else {
        None
    };
    let msg = EmailMessage {
        to: admin_email,
        subject: format!("[{}] New comment on \"{}\"", settings.title, post_title),
        body_html,
        body_text,
        reply_to,
        from_email: None,
        from_name: None,
        category: Some("comment_notification".to_string()),
        related_entry_id: None,
    };
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        let db_clone = db.clone();
        handle.spawn(async move {
            let _ = enqueue_and_dispatch_email(&db_clone, &msg).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_multipart_message_with_reply_to_and_rejects_bad_addresses() {
        let to_ok = parse_recipient_list("a@example.com, b@example.com").expect("valid list");
        let built = build_message(
            "site@example.com",
            "Bus Whisky B.V., (NL) — Café Éclair",
            Some("lead@client.nl"),
            &to_ok,
            "Hello\r\nInjected",
            "<p>Hi <b>there</b></p>",
            "",
        );
        assert!(
            built.is_ok(),
            "Punctuated & UTF-8 display name must build cleanly: {:?}",
            built.err()
        );
        assert_eq!(
            format_from_header("Bus Whisky B.V., Inc.", "noreply@site.nl"),
            "\"Bus Whisky B.V., Inc.\" <noreply@site.nl>"
        );
        assert_eq!(
            format_from_header("OnlyForward", "noreply@site.nl"),
            "OnlyForward <noreply@site.nl>"
        );
        assert_eq!(
            inject_catch_all_banner_html("<!doctype html><html><body style=\"margin:0\"><p>Hi</p></body></html>", "<div>BANNER</div>"),
            "<!doctype html><html><body style=\"margin:0\"><div>BANNER</div><p>Hi</p></body></html>"
        );
        assert_eq!(html_to_text("<p>Hi <b>there</b></p>"), "Hi there");

        assert!(parse_recipient_list("not-an-address").is_err());
        assert!(!is_valid_single_email("evil@a.com\r\nBcc: x@y.com"));
        assert!(is_valid_single_email("billy@onlyforward.nl"));
    }

    #[test]
    fn computes_deterministic_aws_sigv4_authorization_header() {
        let payload = br#"{"FromEmailAddress":"noreply@example.com"}"#;
        let (auth, hash, date) = compute_aws_sigv4_headers(
            "POST",
            "EMAIL.EU-WEST-1.AMAZONAWS.COM",
            "/v2/email/outbound-emails",
            "EU-WEST-1",
            "ses",
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            payload,
            "20261212T033000Z",
        )
        .expect("sigv4");
        assert_eq!(date, "20261212T033000Z");
        assert_eq!(hash.len(), 64);
        assert_eq!(
            auth,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20261212/eu-west-1/ses/aws4_request, SignedHeaders=content-type;host;x-amz-content-sha256;x-amz-date, Signature=7e4d735f270a7a3abaeb4c5352c0ba2d7ee0809d84009c8eb821962cc15f3bbd"
        );
    }

    #[test]
    fn blocks_cloud_metadata_and_multitenant_ssrf_endpoint_override() {
        assert!(validate_endpoint_url(
            "http://169.254.169.254/latest/meta-data",
            "https://api.resend.com/emails"
        )
        .is_err());
        assert!(validate_endpoint_url(
            "http://[::ffff:169.254.169.254]/latest/meta-data",
            "https://api.resend.com/emails"
        )
        .is_err());
        assert!(validate_endpoint_url(
            "http://metadata.google.internal/",
            "https://api.resend.com/emails"
        )
        .is_err());
        assert!(is_blocked_endpoint_host("127.0.0.1", true));
        assert!(is_blocked_endpoint_host("10.0.0.5", true));
        assert!(is_blocked_endpoint_host("localhost", true));
        assert!(!is_blocked_endpoint_host("127.0.0.1", false));
        assert!(validate_endpoint_url(
            "https://api.postmarkapp.com/email",
            "https://api.postmarkapp.com/email"
        )
        .is_ok());
    }
}
