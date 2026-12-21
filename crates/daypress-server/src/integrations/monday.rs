//! Native Monday.com GraphQL API v2 Integration Engine (`integrations/monday.rs`).
//!
//! Handles SSRF-safe HTTP dispatch, parameterized GraphQL mutations (preventing GraphQL
//! injection), dry-run payload capture, type-aware Monday column formatting (`text`,
//! `long_text`, `email`, `phone`, `numbers`, `status`, `dropdown`, `date`, `link`,
//! `checkbox`, `country`, `raw_json`, and `auto`), automatic fallback on column/label
//! validation errors so zero lead data is ever lost, structured `create_update` follow-up
//! notes, live board/group/column introspection, and exponential-backoff retry execution.

use crate::adapters::database::crm_sync::CrmSyncJob;
use crate::db::Database;
use crate::errors::AppError;
use crate::models::{DaypressForm, FormFieldSchema, FormSettings, MondayColumnMapping};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::time::Duration;

pub const DEFAULT_MONDAY_API_URL: &str = "https://api.monday.com/v2";
pub const DEFAULT_MONDAY_API_VERSION: &str = "current";
pub const MONDAY_PROVIDER_NAME: &str = "monday";
const MONDAY_ITEM_NAME_MAX_CHARS: usize = 255;

/// Explicit client options so integration tests can allow loopback mock servers
/// without relying on `cfg!(test)` or mutating process-wide environment variables.
#[derive(Debug, Clone, Copy, Default)]
pub struct MondayClientOptions {
    pub allow_loopback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MondaySyncOutcome {
    pub crm_status: String,
    pub item_id: Option<String>,
    pub error: Option<String>,
    pub dry_run_create_payload: Option<Value>,
    pub dry_run_update_payload: Option<Value>,
    pub used_minimal_fallback: bool,
    pub dropped_columns: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MondayUpdateContext {
    pub form_id: i64,
    pub form_title: String,
    pub entry_id: i64,
    pub source_url: String,
    pub lead_score: Option<i64>,
    pub attribution: Map<String, Value>,
    pub submitted_fields: Map<String, Value>,
    pub update_template: String,
    pub submitted_at: String,
    pub create_update_note: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MondayQueuedCreatePayload {
    pub board_id: String,
    pub group_id: Option<String>,
    pub item_name: String,
    pub column_values: Map<String, Value>,
    pub create_labels_if_missing: bool,
    pub update_context: MondayUpdateContext,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MondayBoardGroup {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MondayBoardColumn {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub column_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MondayBoardInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub groups: Vec<MondayBoardGroup>,
    #[serde(default)]
    pub columns: Vec<MondayBoardColumn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MondayAccountInfo {
    pub user_id: String,
    pub user_name: String,
    pub user_email: String,
    pub account_name: String,
    pub account_slug: String,
}

/// Resolves Monday.com GraphQL API endpoint in precedence order:
/// 1. `FormSettings.monday_api_url_override`
/// 2. `std::env::var("MONDAY_API_URL")`
/// 3. `"https://api.monday.com/v2"`
///
/// Whenever `!opts.allow_loopback`, validates the resolved URL against SSRF rules.
pub fn resolve_monday_api_url(
    settings: &FormSettings,
    opts: MondayClientOptions,
) -> Result<String, AppError> {
    let candidate = settings
        .monday_api_url_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("MONDAY_API_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_MONDAY_API_URL.to_string());

    let clean = candidate.trim_end_matches('/').to_string();
    if opts.allow_loopback {
        if !clean.starts_with("http://") && !clean.starts_with("https://") {
            return Err(AppError::BadRequest(
                "Monday.com API URL must start with http:// or https://".to_string(),
            ));
        }
        reqwest::Url::parse(&clean).map_err(|_| {
            AppError::BadRequest("Monday.com API URL is not a valid URL.".to_string())
        })?;
    } else {
        Database::validate_webhook_target_url_ssrf(&clean)?;
    }
    Ok(clean)
}

/// Builds an HTTP client for Monday.com GraphQL calls: 15s timeout, redirects disabled,
/// and SSRF-pinning DNS resolution whenever `!opts.allow_loopback`.
pub fn build_monday_http_client(opts: MondayClientOptions) -> Result<reqwest::Client, AppError> {
    let timeout = Duration::from_secs(15);
    if opts.allow_loopback {
        reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| {
                AppError::Internal(format!("Failed to initialize Monday.com HTTP client: {e}"))
            })
    } else {
        crate::adapters::database::webhooks_shortlinks::build_ssrf_safe_http_client(timeout)
            .map_err(|e| {
                AppError::Internal(format!("Failed to initialize Monday.com HTTP client: {e}"))
            })
    }
}

/// Resolves and sanitizes the `API-Version` header value (e.g. `"current"` or `"2026-10"`).
pub fn resolve_monday_api_version(settings: &FormSettings) -> String {
    let clean: String = settings
        .monday_api_version
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    if clean.is_empty() {
        DEFAULT_MONDAY_API_VERSION.to_string()
    } else {
        clean
    }
}

/// Validates and normalizes a Monday.com Board ID (must be a non-empty ASCII digit string).
pub fn sanitize_monday_board_id(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(
            "Monday.com Board ID (monday_board_id) is required.".to_string(),
        ));
    }
    if trimmed.len() > 32 || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::BadRequest(
            "Monday.com Board ID must contain only numeric digits (e.g. 1234567890).".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn sanitize_monday_group_id(raw: &str) -> Option<String> {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn format_monday_auth_header(api_token: &str) -> String {
    api_token.trim().to_string()
}

fn truncate_utf8(input: &str, max_chars: usize) -> String {
    input.chars().take(max_chars).collect()
}

fn value_to_trimmed_string(val: &Value) -> String {
    match val {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Value::Array(arr) => arr
            .iter()
            .map(value_to_trimmed_string)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        Value::Null | Value::Object(_) => String::new(),
    }
}

fn lookup_field_ci(map: &Map<String, Value>, candidate_key: &str) -> Option<String> {
    if let Some(v) = map.get(candidate_key) {
        let s = value_to_trimmed_string(v);
        if !s.is_empty() {
            return Some(s);
        }
    }
    for (k, v) in map {
        if k.eq_ignore_ascii_case(candidate_key) {
            let s = value_to_trimmed_string(v);
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn lookup_attr_value(
    attribution: &Map<String, Value>,
    data_map: &Map<String, Value>,
    key_without_underscore: &str,
) -> Option<String> {
    let with_underscore = format!("_{key_without_underscore}");
    lookup_field_ci(attribution, &with_underscore)
        .or_else(|| lookup_field_ci(attribution, key_without_underscore))
        .or_else(|| lookup_field_ci(data_map, &with_underscore))
        .or_else(|| lookup_field_ci(data_map, key_without_underscore))
}

fn format_phone_with_prefix(raw: &str, field_opt: Option<&FormFieldSchema>) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(f) = field_opt {
        let addon = f.prefix_addon.trim();
        if !addon.is_empty() {
            let compact: String = trimmed
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .collect();
            if !compact.starts_with('+') && !compact.starts_with(addon) && !compact.starts_with('0')
            {
                return format!("{addon}{compact}");
            }
        }
    }
    trimmed.to_string()
}

fn interpolate_template(
    template: &str,
    data_map: &Map<String, Value>,
    attribution: &Map<String, Value>,
    form_title: &str,
    entry_id: i64,
    source_url: &str,
    lead_score: Option<i64>,
    submitted_at: &str,
) -> String {
    let mut out = template
        .replace("{{form_title}}", form_title)
        .replace("{{entry_id}}", &entry_id.to_string())
        .replace("{{source_url}}", source_url)
        .replace("{{submitted_at}}", submitted_at)
        .replace(
            "{{lead_score}}",
            &lead_score.map(|s| s.to_string()).unwrap_or_default(),
        );
    for (k, v) in data_map {
        let placeholder = format!("{{{{{k}}}}}");
        out = out.replace(&placeholder, &value_to_trimmed_string(v));
    }
    for (k, v) in attribution {
        let val = value_to_trimmed_string(v);
        out = out.replace(&format!("{{{{{k}}}}}"), &val);
        let bare = k.trim_start_matches('_');
        out = out.replace(&format!("{{{{{bare}}}}}"), &val);
    }
    out
}

/// Resolves the Monday item name using `monday_item_name_template` or smart field fallbacks,
/// safely truncated to Monday's 255-character limit.
#[allow(clippy::too_many_arguments)]
pub fn resolve_monday_item_name(
    form_rec: &DaypressForm,
    form_settings: &FormSettings,
    data_map: &Map<String, Value>,
    attribution: &Map<String, Value>,
    lead_score: Option<i64>,
    entry_id: i64,
    source_url: &str,
    submitted_at: &str,
) -> String {
    let tpl = form_settings.monday_item_name_template.trim();
    if !tpl.is_empty() {
        let rendered = interpolate_template(
            tpl,
            data_map,
            attribution,
            &form_rec.title,
            entry_id,
            source_url,
            lead_score,
            submitted_at,
        );
        let clean = rendered.trim();
        if !clean.is_empty() {
            return truncate_utf8(clean, MONDAY_ITEM_NAME_MAX_CHARS);
        }
    }

    // Smart defaults: full name -> first + last -> company -> email -> form title + entry ID
    let full_name = lookup_field_ci(data_map, "name")
        .or_else(|| lookup_field_ci(data_map, "naam"))
        .or_else(|| lookup_field_ci(data_map, "full_name"))
        .or_else(|| lookup_field_ci(data_map, "volledige_naam"));
    if let Some(n) = full_name {
        return truncate_utf8(&n, MONDAY_ITEM_NAME_MAX_CHARS);
    }

    let first = lookup_field_ci(data_map, "first_name")
        .or_else(|| lookup_field_ci(data_map, "firstName"))
        .or_else(|| lookup_field_ci(data_map, "voornaam"));
    let last = lookup_field_ci(data_map, "last_name")
        .or_else(|| lookup_field_ci(data_map, "lastName"))
        .or_else(|| lookup_field_ci(data_map, "achternaam"));
    match (first, last) {
        (Some(f), Some(l)) => {
            return truncate_utf8(&format!("{f} {l}"), MONDAY_ITEM_NAME_MAX_CHARS);
        }
        (Some(f), None) => return truncate_utf8(&f, MONDAY_ITEM_NAME_MAX_CHARS),
        (None, Some(l)) => return truncate_utf8(&l, MONDAY_ITEM_NAME_MAX_CHARS),
        (None, None) => {}
    }

    if let Some(company) = lookup_field_ci(data_map, "company")
        .or_else(|| lookup_field_ci(data_map, "company_name"))
        .or_else(|| lookup_field_ci(data_map, "bedrijf"))
        .or_else(|| lookup_field_ci(data_map, "bedrijfsnaam"))
    {
        return truncate_utf8(&company, MONDAY_ITEM_NAME_MAX_CHARS);
    }

    if let Some(email) = lookup_field_ci(data_map, "email")
        .or_else(|| lookup_field_ci(data_map, "e_mail"))
        .or_else(|| lookup_field_ci(data_map, "e-mail"))
    {
        return truncate_utf8(&email, MONDAY_ITEM_NAME_MAX_CHARS);
    }

    let title = if form_rec.title.trim().is_empty() {
        "Daypress Form"
    } else {
        form_rec.title.trim()
    };
    truncate_utf8(&format!("{title} #{entry_id}"), MONDAY_ITEM_NAME_MAX_CHARS)
}

fn infer_monday_column_type(explicit_type: &str, field_opt: Option<&FormFieldSchema>) -> String {
    let clean = explicit_type.trim().to_ascii_lowercase();
    if !clean.is_empty() && clean != "auto" {
        return clean;
    }
    if let Some(f) = field_opt {
        return match f.field_type.trim().to_ascii_lowercase().as_str() {
            "email" => "email".to_string(),
            "tel" => "phone".to_string(),
            "number" | "range" => "numbers".to_string(),
            "date" => "date".to_string(),
            "url" => "link".to_string(),
            "textarea" => "long_text".to_string(),
            "checkbox" | "consent" => "checkbox".to_string(),
            _ => "text".to_string(),
        };
    }
    "text".to_string()
}

fn normalize_iso_date_parts(raw: &str) -> Option<(String, Option<String>)> {
    let trimmed = raw.trim();
    if trimmed.len() >= 10 {
        let date_part: String = trimmed.chars().take(10).collect();
        let b = date_part.as_bytes();
        if b.len() == 10
            && b[0..4].iter().all(|c| c.is_ascii_digit())
            && b[4] == b'-'
            && b[5..7].iter().all(|c| c.is_ascii_digit())
            && b[7] == b'-'
            && b[8..10].iter().all(|c| c.is_ascii_digit())
        {
            let rest = trimmed[10..].trim().trim_start_matches('T');
            if rest.len() >= 8 {
                let time_part: String = rest.chars().take(8).collect();
                let tb = time_part.as_bytes();
                if tb.len() == 8
                    && tb[0..2].iter().all(|c| c.is_ascii_digit())
                    && tb[2] == b':'
                    && tb[3..5].iter().all(|c| c.is_ascii_digit())
                    && tb[5] == b':'
                    && tb[6..8].iter().all(|c| c.is_ascii_digit())
                {
                    return Some((date_part, Some(time_part)));
                }
            }
            return Some((date_part, None));
        }
    }
    // Support DD-MM-YYYY or DD/MM/YYYY (common in EU/NL forms)
    let parts: Vec<&str> = trimmed.split(['-', '/']).collect();
    if parts.len() == 3
        && parts[0].len() == 2
        && parts[1].len() == 2
        && parts[2].len() == 4
        && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        return Some((format!("{}-{}-{}", parts[2], parts[1], parts[0]), None));
    }
    None
}

/// Converts a raw string value into the exact JSON structure expected by Monday.com's
/// `column_values` for the specified column type.
pub fn format_monday_column_value(
    raw_val: &str,
    explicit_type: &str,
    field_opt: Option<&FormFieldSchema>,
) -> Option<Value> {
    let trimmed = raw_val.trim();
    if trimmed.is_empty() {
        return None;
    }
    let col_type = infer_monday_column_type(explicit_type, field_opt);
    match col_type.as_str() {
        "long_text" | "long-text" => Some(serde_json::json!({ "text": trimmed })),
        "email" => {
            if trimmed.contains('@') && !trimmed.chars().any(|c| c.is_whitespace()) {
                Some(serde_json::json!({ "email": trimmed, "text": trimmed }))
            } else {
                None
            }
        }
        "phone" => {
            let with_prefix = format_phone_with_prefix(trimmed, field_opt);
            let compact: String = with_prefix
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '+')
                .collect();
            if compact.is_empty() {
                None
            } else {
                Some(serde_json::json!({ "phone": compact, "text": with_prefix }))
            }
        }
        "numbers" | "numeric" => {
            let cleaned: String = trimmed
                .trim_start_matches(['€', '$', '£'])
                .trim()
                .replace(',', ".")
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect();
            if cleaned.parse::<f64>().ok().is_some_and(|n| n.is_finite()) {
                Some(Value::String(cleaned))
            } else {
                None
            }
        }
        "status" | "color" => Some(serde_json::json!({ "label": trimmed })),
        "dropdown" => {
            let labels: Vec<String> = trimmed
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if labels.is_empty() {
                None
            } else {
                Some(serde_json::json!({ "labels": labels }))
            }
        }
        "date" => {
            let (date_str, time_opt) = normalize_iso_date_parts(trimmed)?;
            if let Some(t) = time_opt {
                Some(serde_json::json!({ "date": date_str, "time": t }))
            } else {
                Some(serde_json::json!({ "date": date_str }))
            }
        }
        "link" => {
            let normalized = if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                trimmed.to_string()
            } else if trimmed.contains('.') && !trimmed.contains(' ') {
                format!("https://{trimmed}")
            } else {
                return None;
            };
            if reqwest::Url::parse(&normalized).is_ok() {
                Some(serde_json::json!({ "url": normalized, "text": trimmed }))
            } else {
                None
            }
        }
        "checkbox" => {
            let lower = trimmed.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "true" | "1" | "yes" | "on" | "ja" | "checked"
            ) {
                Some(serde_json::json!({ "checked": "true" }))
            } else {
                None
            }
        }
        "country" => {
            let upper = trimmed.to_ascii_uppercase();
            if upper.len() == 2 && upper.chars().all(|c| c.is_ascii_alphabetic()) {
                Some(serde_json::json!({ "countryCode": upper, "countryName": upper }))
            } else {
                let code = match trimmed.to_ascii_lowercase().as_str() {
                    "netherlands" | "nederland" | "the netherlands" => Some(("NL", "Netherlands")),
                    "belgium" | "belgie" | "belgië" => Some(("BE", "Belgium")),
                    "germany" | "duitsland" | "deutschland" => Some(("DE", "Germany")),
                    "united kingdom" | "uk" | "great britain" => Some(("GB", "United Kingdom")),
                    "united states" | "usa" | "us" => Some(("US", "United States")),
                    "france" | "frankrijk" => Some(("FR", "France")),
                    "spain" | "spanje" => Some(("ES", "Spain")),
                    _ => None,
                };
                code.map(|(cc, cn)| serde_json::json!({ "countryCode": cc, "countryName": cn }))
            }
        }
        "raw_json" => serde_json::from_str::<Value>(trimmed)
            .ok()
            .or_else(|| Some(Value::String(trimmed.to_string()))),
        _ => Some(Value::String(trimmed.to_string())),
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_source_value<'a>(
    source_field: &str,
    static_value: &str,
    field_map: &HashMap<String, &'a FormFieldSchema>,
    data_map: &Map<String, Value>,
    attribution: &Map<String, Value>,
    lead_score: Option<i64>,
    source_url: &str,
    submitted_at: &str,
) -> (Option<String>, Option<&'a FormFieldSchema>) {
    let src = source_field.trim();
    if src.is_empty() || src == "__static__" {
        let sv = static_value.trim();
        return if sv.is_empty() {
            (None, None)
        } else {
            (Some(sv.to_string()), None)
        };
    }
    if let Some(sv) = src.strip_prefix("static:") {
        let clean = sv.trim();
        return if clean.is_empty() {
            (None, None)
        } else {
            (Some(clean.to_string()), None)
        };
    }

    let bare = src.trim_start_matches('_');
    if bare.eq_ignore_ascii_case("lead_score") {
        return (lead_score.map(|s| s.to_string()), None);
    }
    if bare.eq_ignore_ascii_case("submitted_at") {
        let date_only: String = submitted_at.chars().take(10).collect();
        return (Some(date_only), None);
    }
    if bare.eq_ignore_ascii_case("source_url") {
        let resolved = lookup_attr_value(attribution, data_map, "source_url").or_else(|| {
            let s = source_url.trim();
            (!s.is_empty()).then(|| s.to_string())
        });
        return (resolved, None);
    }

    // Check form field first (including dual_range min-max)
    let schema_opt = field_map.get(&src.to_ascii_lowercase()).copied();
    if let Some(field) = schema_opt {
        if field.field_type == "dual_range" {
            let min_v = lookup_field_ci(data_map, &field.name);
            let max_v = field
                .max_name
                .as_deref()
                .and_then(|mn| lookup_field_ci(data_map, mn));
            let combined = match (min_v, max_v) {
                (Some(a), Some(b)) => Some(format!("{a} - {b}")),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            return (combined, Some(field));
        }
    }

    if let Some(val) = lookup_field_ci(data_map, src) {
        return (Some(val), schema_opt);
    }

    // Fallback to attribution keys (e.g. utm_source, _utm_source, gclid, fbclid, landing_url, referrer)
    (lookup_attr_value(attribution, data_map, bare), None)
}

/// Builds the Monday.com `column_values` JSON object combining per-field `monday_column_id`
/// annotations and `FormSettings.monday_column_mappings` (explicit mappings win on conflict).
#[allow(clippy::too_many_arguments)]
pub fn build_monday_column_values(
    form_fields: &[FormFieldSchema],
    form_settings: &FormSettings,
    data_map: &Map<String, Value>,
    attribution: &Map<String, Value>,
    lead_score: Option<i64>,
    source_url: &str,
    submitted_at: &str,
) -> Map<String, Value> {
    let mut columns = Map::new();
    let mut field_lookup: HashMap<String, &FormFieldSchema> = HashMap::new();
    for f in form_fields {
        if !f.name.trim().is_empty() {
            field_lookup.insert(f.name.trim().to_ascii_lowercase(), f);
        }
    }

    // 1. Per-field `monday_column_id`
    for field in form_fields {
        let col_id = field.monday_column_id.trim();
        if col_id.is_empty() {
            continue;
        }
        let (val_opt, schema_opt) = resolve_source_value(
            &field.name,
            "",
            &field_lookup,
            data_map,
            attribution,
            lead_score,
            source_url,
            submitted_at,
        );
        if let Some(val_str) = val_opt {
            if let Some(formatted) =
                format_monday_column_value(&val_str, &field.monday_column_type, schema_opt)
            {
                columns.insert(col_id.to_string(), formatted);
            }
        }
    }

    // 2. Explicit `monday_column_mappings` (overrides per-field mapping on identical column_id)
    for mapping in &form_settings.monday_column_mappings {
        apply_column_mapping(
            mapping,
            &field_lookup,
            data_map,
            attribution,
            lead_score,
            source_url,
            submitted_at,
            &mut columns,
        );
    }

    columns
}

#[allow(clippy::too_many_arguments)]
fn apply_column_mapping(
    mapping: &MondayColumnMapping,
    field_lookup: &HashMap<String, &FormFieldSchema>,
    data_map: &Map<String, Value>,
    attribution: &Map<String, Value>,
    lead_score: Option<i64>,
    source_url: &str,
    submitted_at: &str,
    columns: &mut Map<String, Value>,
) {
    let col_id = mapping.column_id.trim();
    if col_id.is_empty() {
        return;
    }
    let (val_opt, schema_opt) = resolve_source_value(
        &mapping.source_field,
        &mapping.static_value,
        field_lookup,
        data_map,
        attribution,
        lead_score,
        source_url,
        submitted_at,
    );
    if let Some(val_str) = val_opt {
        if let Some(formatted) =
            format_monday_column_value(&val_str, &mapping.column_type, schema_opt)
        {
            columns.insert(col_id.to_string(), formatted);
        }
    }
}

/// Builds a parameterized GraphQL `create_item` JSON request body (never interpolates user data
/// into the GraphQL query string).
pub fn build_monday_create_item_request(
    board_id: &str,
    group_id: Option<&str>,
    item_name: &str,
    column_values: &Map<String, Value>,
    create_labels_if_missing: bool,
) -> Value {
    let col_vals_str = serde_json::to_string(&Value::Object(column_values.clone()))
        .unwrap_or_else(|_| "{}".to_string());

    let (query, mut variables) = if let Some(gid) = group_id.filter(|s| !s.trim().is_empty()) {
        let q = if create_labels_if_missing {
            "mutation ($boardId: ID!, $groupId: String!, $itemName: String!, $columnValues: JSON!, $createLabels: Boolean) { create_item(board_id: $boardId, group_id: $groupId, item_name: $itemName, column_values: $columnValues, create_labels_if_missing: $createLabels) { id name } }"
        } else {
            "mutation ($boardId: ID!, $groupId: String!, $itemName: String!, $columnValues: JSON!) { create_item(board_id: $boardId, group_id: $groupId, item_name: $itemName, column_values: $columnValues) { id name } }"
        };
        let mut vars = Map::new();
        vars.insert("boardId".to_string(), Value::String(board_id.to_string()));
        vars.insert("groupId".to_string(), Value::String(gid.trim().to_string()));
        vars.insert("itemName".to_string(), Value::String(item_name.to_string()));
        vars.insert("columnValues".to_string(), Value::String(col_vals_str));
        (q, vars)
    } else {
        let q = if create_labels_if_missing {
            "mutation ($boardId: ID!, $itemName: String!, $columnValues: JSON!, $createLabels: Boolean) { create_item(board_id: $boardId, item_name: $itemName, column_values: $columnValues, create_labels_if_missing: $createLabels) { id name } }"
        } else {
            "mutation ($boardId: ID!, $itemName: String!, $columnValues: JSON!) { create_item(board_id: $boardId, item_name: $itemName, column_values: $columnValues) { id name } }"
        };
        let mut vars = Map::new();
        vars.insert("boardId".to_string(), Value::String(board_id.to_string()));
        vars.insert("itemName".to_string(), Value::String(item_name.to_string()));
        vars.insert("columnValues".to_string(), Value::String(col_vals_str));
        (q, vars)
    };

    if create_labels_if_missing {
        variables.insert("createLabels".to_string(), Value::Bool(true));
    }

    serde_json::json!({
        "query": query,
        "variables": Value::Object(variables),
    })
}

/// Builds a parameterized GraphQL `create_update` JSON request body for posting a note/comment
/// onto the created Monday.com item.
pub fn build_monday_create_update_request(item_id: &str, body: &str) -> Value {
    serde_json::json!({
        "query": "mutation ($itemId: ID!, $body: String!) { create_update(item_id: $itemId, body: $body) { id } }",
        "variables": {
            "itemId": item_id.trim(),
            "body": body,
        }
    })
}

/// Formats the structured Monday item update note body, including timestamp, form title,
/// source page, lead score, attribution, all submitted fields, and any column values
/// dropped during automatic minimal fallback.
pub fn build_monday_update_body(
    ctx: &MondayUpdateContext,
    dropped_columns: &Map<String, Value>,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    let tpl = ctx.update_template.trim();
    if !tpl.is_empty() {
        let rendered = interpolate_template(
            tpl,
            &ctx.submitted_fields,
            &ctx.attribution,
            &ctx.form_title,
            ctx.entry_id,
            &ctx.source_url,
            ctx.lead_score,
            &ctx.submitted_at,
        );
        lines.push(rendered);
    } else {
        lines.push(format!(
            "Daypress Form Submission — {} (Entry #{})",
            ctx.form_title, ctx.entry_id
        ));
        lines.push(format!("Submitted: {}", ctx.submitted_at));
        if !ctx.source_url.trim().is_empty() {
            lines.push(format!("Source URL: {}", ctx.source_url.trim()));
        }
        if let Some(score) = ctx.lead_score {
            lines.push(format!("Lead Score: {score}"));
        }

        let mut field_keys: Vec<&String> = ctx.submitted_fields.keys().collect();
        field_keys.sort();
        let mut field_lines = Vec::new();
        for k in field_keys {
            if k.starts_with('_') {
                continue;
            }
            if let Some(v) = ctx.submitted_fields.get(k) {
                let s = value_to_trimmed_string(v);
                if !s.is_empty() {
                    field_lines.push(format!("• {k}: {s}"));
                }
            }
        }
        if !field_lines.is_empty() {
            lines.push(String::new());
            lines.push("Submitted Fields:".to_string());
            lines.extend(field_lines);
        }

        let mut attr_keys: Vec<&String> = ctx.attribution.keys().collect();
        attr_keys.sort();
        let mut attr_lines = Vec::new();
        for k in attr_keys {
            if let Some(v) = ctx.attribution.get(k) {
                let s = value_to_trimmed_string(v);
                if !s.is_empty() {
                    attr_lines.push(format!("• {}: {s}", k.trim_start_matches('_')));
                }
            }
        }
        if !attr_lines.is_empty() {
            lines.push(String::new());
            lines.push("Attribution:".to_string());
            lines.extend(attr_lines);
        }
    }

    if !dropped_columns.is_empty() {
        lines.push(String::new());
        lines.push(
            "Fallback Notice: Monday.com rejected one or more column values; preserved below:"
                .to_string(),
        );
        let mut keys: Vec<&String> = dropped_columns.keys().collect();
        keys.sort();
        for k in keys {
            if let Some(v) = dropped_columns.get(k) {
                lines.push(format!("• {k}: {v}"));
            }
        }
    }

    lines.join("\n")
}

fn is_transient_http_status(status: u16) -> bool {
    status == 408 || status == 425 || status == 429 || (500..=599).contains(&status)
}

fn is_transient_monday_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("complexityexception")
        || lower.contains("complexity budget")
        || lower.contains("ratelimit")
        || lower.contains("rate limit")
        || lower.contains("daily_limit")
        || lower.contains("internal_server_error")
        || lower.contains("temporarily unavailable")
        || lower.contains("timeout")
}

fn is_column_validation_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("columnvalueexception")
        || lower.contains("invalidcolumnidexception")
        || lower.contains("column_values")
        || lower.contains("invalid value")
        || lower.contains("column id")
        || lower.contains("create_labels_if_missing")
        || lower.contains("status label")
        || lower.contains("dropdown label")
        || lower.contains("cannot change board structure")
}

fn is_label_permission_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("create_labels_if_missing")
        || lower.contains("cannot change board structure")
        || lower.contains("change_board_structure")
}

#[derive(Debug)]
enum MondayGraphqlOutcome {
    Success {
        status: u16,
        data: Value,
    },
    ColumnValidationError {
        http_status: Option<i64>,
        error: String,
        label_permission_issue: bool,
    },
    TransientError {
        http_status: Option<i64>,
        error: String,
    },
    PermanentError {
        http_status: Option<i64>,
        error: String,
    },
}

fn extract_graphql_error_message(json: &Value) -> Option<String> {
    if let Some(errors) = json.get("errors").and_then(Value::as_array) {
        if !errors.is_empty() {
            let msgs: Vec<String> = errors
                .iter()
                .map(|err| {
                    let msg = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("GraphQL error");
                    let code = err
                        .get("extensions")
                        .and_then(|e| e.get("code"))
                        .and_then(Value::as_str);
                    match code {
                        Some(c) if !c.is_empty() => format!("[{c}] {msg}"),
                        _ => msg.to_string(),
                    }
                })
                .collect();
            return Some(truncate_utf8(&msgs.join("; "), 800));
        }
    }
    if let Some(err_msg) = json.get("error_message").and_then(Value::as_str) {
        if !err_msg.trim().is_empty() {
            let code = json.get("error_code").and_then(Value::as_str).unwrap_or("");
            let combined = if code.is_empty() {
                err_msg.to_string()
            } else {
                format!("[{code}] {err_msg}")
            };
            return Some(truncate_utf8(&combined, 800));
        }
    }
    None
}

async fn post_monday_graphql(
    client: &reqwest::Client,
    api_url: &str,
    api_token: &str,
    api_version: &str,
    body: &Value,
) -> MondayGraphqlOutcome {
    let resp = client
        .post(api_url)
        .header("Authorization", format_monday_auth_header(api_token))
        .header("API-Version", api_version)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(body)
        .send()
        .await;

    let response = match resp {
        Ok(r) => r,
        Err(e) => {
            return MondayGraphqlOutcome::TransientError {
                http_status: None,
                error: format!(
                    "Monday.com network error: {}",
                    truncate_utf8(&e.to_string(), 400)
                ),
            };
        }
    };

    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    let snippet = truncate_utf8(&text, 600);

    if !(200..300).contains(&status) {
        let msg = format!("Monday.com HTTP {status}: {snippet}");
        if is_transient_http_status(status) || is_transient_monday_error(&text) {
            return MondayGraphqlOutcome::TransientError {
                http_status: Some(status as i64),
                error: msg,
            };
        }
        if (status == 400 || status == 422) && is_column_validation_error(&text) {
            return MondayGraphqlOutcome::ColumnValidationError {
                http_status: Some(status as i64),
                error: msg,
                label_permission_issue: is_label_permission_error(&text),
            };
        }
        return MondayGraphqlOutcome::PermanentError {
            http_status: Some(status as i64),
            error: msg,
        };
    }

    let parsed: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            return MondayGraphqlOutcome::TransientError {
                http_status: Some(status as i64),
                error: format!("Monday.com returned non-JSON response ({e}): {snippet}"),
            };
        }
    };

    if let Some(err_msg) = extract_graphql_error_message(&parsed) {
        if is_transient_monday_error(&err_msg) {
            return MondayGraphqlOutcome::TransientError {
                http_status: Some(status as i64),
                error: format!("Monday.com GraphQL error: {err_msg}"),
            };
        }
        if is_column_validation_error(&err_msg) {
            return MondayGraphqlOutcome::ColumnValidationError {
                http_status: Some(status as i64),
                error: format!("Monday.com GraphQL validation error: {err_msg}"),
                label_permission_issue: is_label_permission_error(&err_msg),
            };
        }
        return MondayGraphqlOutcome::PermanentError {
            http_status: Some(status as i64),
            error: format!("Monday.com GraphQL error: {err_msg}"),
        };
    }

    let data = parsed.get("data").cloned().unwrap_or(Value::Null);
    MondayGraphqlOutcome::Success { status, data }
}

fn extract_created_item_id(data: &Value) -> Option<String> {
    let id_val = data.get("create_item")?.get("id")?;
    match id_val {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

enum CreateItemAttempt {
    Succeeded {
        status: u16,
        item_id: Option<String>,
        used_minimal_fallback: bool,
        dropped_columns: Map<String, Value>,
    },
    TransientFailure {
        http_status: Option<i64>,
        error: String,
    },
    PermanentFailure {
        http_status: Option<i64>,
        error: String,
    },
}

#[allow(clippy::too_many_arguments)]
async fn send_create_item_with_fallback(
    client: &reqwest::Client,
    api_url: &str,
    api_token: &str,
    api_version: &str,
    board_id: &str,
    group_id: Option<&str>,
    item_name: &str,
    column_values: &Map<String, Value>,
    create_labels_if_missing: bool,
) -> CreateItemAttempt {
    let req_body = build_monday_create_item_request(
        board_id,
        group_id,
        item_name,
        column_values,
        create_labels_if_missing,
    );

    match post_monday_graphql(client, api_url, api_token, api_version, &req_body).await {
        MondayGraphqlOutcome::Success { status, data } => CreateItemAttempt::Succeeded {
            status,
            item_id: extract_created_item_id(&data),
            used_minimal_fallback: false,
            dropped_columns: Map::new(),
        },
        MondayGraphqlOutcome::ColumnValidationError {
            http_status,
            error,
            label_permission_issue,
        } => {
            // Tier 1: If `create_labels_if_missing: true` caused a board-structure permission
            // error, retry once with `create_labels_if_missing: false` preserving all column values.
            if create_labels_if_missing && label_permission_issue {
                let no_labels_req = build_monday_create_item_request(
                    board_id,
                    group_id,
                    item_name,
                    column_values,
                    false,
                );
                if let MondayGraphqlOutcome::Success { status, data } =
                    post_monday_graphql(client, api_url, api_token, api_version, &no_labels_req)
                        .await
                {
                    return CreateItemAttempt::Succeeded {
                        status,
                        item_id: extract_created_item_id(&data),
                        used_minimal_fallback: false,
                        dropped_columns: Map::new(),
                    };
                }
            }

            // Tier 2: Minimal item fallback (empty column_values) so lead is NEVER lost;
            // all dropped columns are appended to the follow-up update note.
            if !column_values.is_empty() {
                let empty_cols = Map::new();
                let minimal_req = build_monday_create_item_request(
                    board_id,
                    group_id,
                    item_name,
                    &empty_cols,
                    false,
                );
                match post_monday_graphql(client, api_url, api_token, api_version, &minimal_req)
                    .await
                {
                    MondayGraphqlOutcome::Success { status, data } => {
                        return CreateItemAttempt::Succeeded {
                            status,
                            item_id: extract_created_item_id(&data),
                            used_minimal_fallback: true,
                            dropped_columns: column_values.clone(),
                        };
                    }
                    MondayGraphqlOutcome::TransientError {
                        http_status: hs,
                        error: err,
                    } => {
                        return CreateItemAttempt::TransientFailure {
                            http_status: hs,
                            error: err,
                        };
                    }
                    MondayGraphqlOutcome::ColumnValidationError {
                        http_status: hs,
                        error: err,
                        ..
                    }
                    | MondayGraphqlOutcome::PermanentError {
                        http_status: hs,
                        error: err,
                    } => {
                        return CreateItemAttempt::PermanentFailure {
                            http_status: hs,
                            error: err,
                        };
                    }
                }
            }

            CreateItemAttempt::PermanentFailure { http_status, error }
        }
        MondayGraphqlOutcome::TransientError { http_status, error } => {
            CreateItemAttempt::TransientFailure { http_status, error }
        }
        MondayGraphqlOutcome::PermanentError { http_status, error } => {
            CreateItemAttempt::PermanentFailure { http_status, error }
        }
    }
}

/// Immediately dispatches (or dry-runs, or enqueues on transient failure) a Monday.com
/// board item creation + optional follow-up update note for a committed form entry.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_monday_job_with_options(
    db: &Database,
    form_rec: &DaypressForm,
    form_fields: &[FormFieldSchema],
    form_settings: &FormSettings,
    entry_id: i64,
    data_map: &Map<String, Value>,
    attribution: &Map<String, Value>,
    lead_score: Option<i64>,
    source_url: &str,
    opts: MondayClientOptions,
) -> Result<MondaySyncOutcome, AppError> {
    let submitted_at = Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string();
    let board_id_res = sanitize_monday_board_id(&form_settings.monday_board_id);
    let group_id = sanitize_monday_group_id(&form_settings.monday_group_id);
    let item_name = resolve_monday_item_name(
        form_rec,
        form_settings,
        data_map,
        attribution,
        lead_score,
        entry_id,
        source_url,
        &submitted_at,
    );
    let column_values = build_monday_column_values(
        form_fields,
        form_settings,
        data_map,
        attribution,
        lead_score,
        source_url,
        &submitted_at,
    );
    let update_context = MondayUpdateContext {
        form_id: form_rec.id,
        form_title: form_rec.title.clone(),
        entry_id,
        source_url: source_url.to_string(),
        lead_score,
        attribution: attribution.clone(),
        submitted_fields: data_map.clone(),
        update_template: form_settings.monday_update_template.clone(),
        submitted_at,
        create_update_note: form_settings.monday_create_update_note,
    };

    if form_settings.monday_dry_run {
        let board_preview = board_id_res
            .as_deref()
            .unwrap_or(form_settings.monday_board_id.trim());
        let create_payload = build_monday_create_item_request(
            board_preview,
            group_id.as_deref(),
            &item_name,
            &column_values,
            form_settings.monday_create_labels_if_missing,
        );
        let update_payload = if form_settings.monday_create_update_note {
            let body = build_monday_update_body(&update_context, &Map::new());
            Some(build_monday_create_update_request(
                "<dry_run_item_id>",
                &body,
            ))
        } else {
            None
        };
        let inspection_payload = serde_json::json!({
            "create_item": create_payload,
            "create_update": update_payload,
            "column_values_decoded": Value::Object(column_values),
        });
        let inspection_str =
            serde_json::to_string(&inspection_payload).unwrap_or_else(|_| "{}".to_string());
        db.enqueue_crm_sync_job(
            MONDAY_PROVIDER_NAME,
            entry_id,
            form_rec.id,
            "create_item",
            &inspection_str,
            None,
            true,
            Some("succeeded"),
            1,
            Some(200),
            None,
            0,
        )?;
        if !form_settings.ghl_enabled {
            let _ = db.update_form_entry_crm_status(entry_id, "dry_run", None, None);
        }
        return Ok(MondaySyncOutcome {
            crm_status: "dry_run".to_string(),
            item_id: None,
            error: None,
            dry_run_create_payload: Some(create_payload),
            dry_run_update_payload: update_payload,
            used_minimal_fallback: false,
            dropped_columns: Map::new(),
        });
    }

    let board_id = match board_id_res {
        Ok(b) => b,
        Err(e) => {
            let msg = e.to_string();
            if !form_settings.ghl_enabled {
                let _ = db.update_form_entry_crm_status(entry_id, "failed", None, Some(&msg));
            }
            return Ok(MondaySyncOutcome {
                crm_status: "failed".to_string(),
                item_id: None,
                error: Some(msg),
                dry_run_create_payload: None,
                dry_run_update_payload: None,
                used_minimal_fallback: false,
                dropped_columns: Map::new(),
            });
        }
    };

    let api_token_opt = db
        .get_secret_or_form_override("monday_api_token", form_rec.id)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let Some(api_token) = api_token_opt else {
        let msg = "Monday.com API token (monday_api_token) is not configured.";
        if !form_settings.ghl_enabled {
            let _ = db.update_form_entry_crm_status(entry_id, "failed", None, Some(msg));
        }
        return Ok(MondaySyncOutcome {
            crm_status: "failed".to_string(),
            item_id: None,
            error: Some(msg.to_string()),
            dry_run_create_payload: None,
            dry_run_update_payload: None,
            used_minimal_fallback: false,
            dropped_columns: Map::new(),
        });
    };

    let api_url = match resolve_monday_api_url(form_settings, opts) {
        Ok(u) => u,
        Err(e) => {
            let msg = e.to_string();
            if !form_settings.ghl_enabled {
                let _ = db.update_form_entry_crm_status(entry_id, "failed", None, Some(&msg));
            }
            return Ok(MondaySyncOutcome {
                crm_status: "failed".to_string(),
                item_id: None,
                error: Some(msg),
                dry_run_create_payload: None,
                dry_run_update_payload: None,
                used_minimal_fallback: false,
                dropped_columns: Map::new(),
            });
        }
    };

    let client = build_monday_http_client(opts)?;
    let api_version = resolve_monday_api_version(form_settings);

    match send_create_item_with_fallback(
        &client,
        &api_url,
        &api_token,
        &api_version,
        &board_id,
        group_id.as_deref(),
        &item_name,
        &column_values,
        form_settings.monday_create_labels_if_missing,
    )
    .await
    {
        CreateItemAttempt::Succeeded {
            status,
            item_id,
            used_minimal_fallback,
            dropped_columns,
        } => {
            let should_post_update =
                form_settings.monday_create_update_note || !dropped_columns.is_empty();
            if should_post_update {
                if let Some(ref iid) = item_id {
                    let update_body = build_monday_update_body(&update_context, &dropped_columns);
                    let update_req = build_monday_create_update_request(iid, &update_body);
                    match post_monday_graphql(
                        &client,
                        &api_url,
                        &api_token,
                        &api_version,
                        &update_req,
                    )
                    .await
                    {
                        MondayGraphqlOutcome::Success { .. } => {
                            let create_record = build_monday_create_item_request(
                                &board_id,
                                group_id.as_deref(),
                                &item_name,
                                &column_values,
                                form_settings.monday_create_labels_if_missing,
                            );
                            let _ = db.enqueue_crm_sync_job(
                                MONDAY_PROVIDER_NAME,
                                entry_id,
                                form_rec.id,
                                "create_item",
                                &serde_json::to_string(&create_record)
                                    .unwrap_or_else(|_| "{}".to_string()),
                                Some(iid),
                                false,
                                Some("succeeded"),
                                1,
                                Some(status as i64),
                                None,
                                0,
                            );
                            if !form_settings.ghl_enabled {
                                let _ = db.update_form_entry_crm_status(
                                    entry_id,
                                    "synced",
                                    Some(&format!("monday:{iid}")),
                                    None,
                                );
                            }
                            return Ok(MondaySyncOutcome {
                                crm_status: "synced".to_string(),
                                item_id,
                                error: None,
                                dry_run_create_payload: None,
                                dry_run_update_payload: None,
                                used_minimal_fallback,
                                dropped_columns,
                            });
                        }
                        MondayGraphqlOutcome::TransientError { http_status, error } => {
                            let payload_str =
                                serde_json::to_string(&serde_json::json!({ "body": update_body }))
                                    .unwrap_or_else(|_| "{}".to_string());
                            let _ = db.enqueue_crm_sync_job(
                                MONDAY_PROVIDER_NAME,
                                entry_id,
                                form_rec.id,
                                "create_update",
                                &payload_str,
                                Some(iid),
                                false,
                                Some("pending"),
                                1,
                                http_status,
                                Some(&error),
                                30,
                            );
                            if !form_settings.ghl_enabled {
                                let _ = db.update_form_entry_crm_status(
                                    entry_id,
                                    "queued",
                                    Some(&format!("monday:{iid}")),
                                    Some(&error),
                                );
                            }
                            return Ok(MondaySyncOutcome {
                                crm_status: "queued".to_string(),
                                item_id,
                                error: Some(error),
                                dry_run_create_payload: None,
                                dry_run_update_payload: None,
                                used_minimal_fallback,
                                dropped_columns,
                            });
                        }
                        MondayGraphqlOutcome::PermanentError { error, .. }
                        | MondayGraphqlOutcome::ColumnValidationError { error, .. } => {
                            if !form_settings.ghl_enabled {
                                let _ = db.update_form_entry_crm_status(
                                    entry_id,
                                    "synced",
                                    Some(&format!("monday:{iid}")),
                                    Some(&error),
                                );
                            }
                            return Ok(MondaySyncOutcome {
                                crm_status: "synced".to_string(),
                                item_id,
                                error: Some(error),
                                dry_run_create_payload: None,
                                dry_run_update_payload: None,
                                used_minimal_fallback,
                                dropped_columns,
                            });
                        }
                    }
                }
            }

            let create_record = build_monday_create_item_request(
                &board_id,
                group_id.as_deref(),
                &item_name,
                &column_values,
                form_settings.monday_create_labels_if_missing,
            );
            let _ = db.enqueue_crm_sync_job(
                MONDAY_PROVIDER_NAME,
                entry_id,
                form_rec.id,
                "create_item",
                &serde_json::to_string(&create_record).unwrap_or_else(|_| "{}".to_string()),
                item_id.as_deref(),
                false,
                Some("succeeded"),
                1,
                Some(status as i64),
                None,
                0,
            );
            if !form_settings.ghl_enabled {
                let ref_id = item_id.as_deref().map(|id| format!("monday:{id}"));
                let _ =
                    db.update_form_entry_crm_status(entry_id, "synced", ref_id.as_deref(), None);
            }
            Ok(MondaySyncOutcome {
                crm_status: "synced".to_string(),
                item_id,
                error: None,
                dry_run_create_payload: None,
                dry_run_update_payload: None,
                used_minimal_fallback,
                dropped_columns,
            })
        }
        CreateItemAttempt::TransientFailure { http_status, error } => {
            let queued = MondayQueuedCreatePayload {
                board_id,
                group_id,
                item_name,
                column_values,
                create_labels_if_missing: form_settings.monday_create_labels_if_missing,
                update_context,
            };
            let queued_json = serde_json::to_string(&queued).unwrap_or_else(|_| "{}".to_string());
            let _ = db.enqueue_crm_sync_job(
                MONDAY_PROVIDER_NAME,
                entry_id,
                form_rec.id,
                "create_item",
                &queued_json,
                None,
                false,
                Some("pending"),
                1,
                http_status,
                Some(&error),
                30,
            );
            if !form_settings.ghl_enabled {
                let _ = db.update_form_entry_crm_status(entry_id, "queued", None, Some(&error));
            }
            Ok(MondaySyncOutcome {
                crm_status: "queued".to_string(),
                item_id: None,
                error: Some(error),
                dry_run_create_payload: None,
                dry_run_update_payload: None,
                used_minimal_fallback: false,
                dropped_columns: Map::new(),
            })
        }
        CreateItemAttempt::PermanentFailure { http_status, error } => {
            let queued = MondayQueuedCreatePayload {
                board_id,
                group_id,
                item_name,
                column_values,
                create_labels_if_missing: form_settings.monday_create_labels_if_missing,
                update_context,
            };
            let queued_json = serde_json::to_string(&queued).unwrap_or_else(|_| "{}".to_string());
            let _ = db.enqueue_crm_sync_job(
                MONDAY_PROVIDER_NAME,
                entry_id,
                form_rec.id,
                "create_item",
                &queued_json,
                None,
                false,
                Some("dead_letter"),
                1,
                http_status,
                Some(&error),
                0,
            );
            if !form_settings.ghl_enabled {
                let _ = db.update_form_entry_crm_status(entry_id, "failed", None, Some(&error));
            }
            Ok(MondaySyncOutcome {
                crm_status: "failed".to_string(),
                item_id: None,
                error: Some(error),
                dry_run_create_payload: None,
                dry_run_update_payload: None,
                used_minimal_fallback: false,
                dropped_columns: Map::new(),
            })
        }
    }
}

/// Executes a single queued Monday.com job from `daypress_crm_sync_queue`.
pub async fn execute_queued_monday_job(db: &Database, job: &CrmSyncJob, opts: MondayClientOptions) {
    let form_rec_opt = db.get_form(job.form_id).ok().flatten();
    let form_settings: FormSettings = form_rec_opt
        .as_ref()
        .and_then(|f| serde_json::from_str(&f.settings_json).ok())
        .unwrap_or_default();

    let api_token_opt = db
        .get_secret_or_form_override("monday_api_token", job.form_id)
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let Some(api_token) = api_token_opt else {
        let err = "Monday.com API token missing during retry execution.";
        let _ = db.mark_crm_sync_job_failed_or_retry(job.id, None, err, true);
        if !form_settings.ghl_enabled {
            let _ = db.update_form_entry_crm_status(job.entry_id, "failed", None, Some(err));
        }
        return;
    };

    let api_url = match resolve_monday_api_url(&form_settings, opts) {
        Ok(u) => u,
        Err(e) => {
            let err = e.to_string();
            let _ = db.mark_crm_sync_job_failed_or_retry(job.id, None, &err, true);
            if !form_settings.ghl_enabled {
                let _ = db.update_form_entry_crm_status(job.entry_id, "failed", None, Some(&err));
            }
            return;
        }
    };

    let client = match build_monday_http_client(opts) {
        Ok(c) => c,
        Err(e) => {
            let err = e.to_string();
            let new_st = db
                .mark_crm_sync_job_failed_or_retry(job.id, None, &err, false)
                .unwrap_or_else(|_| "pending".to_string());
            if !form_settings.ghl_enabled {
                let entry_st = if new_st == "dead_letter" {
                    "failed"
                } else {
                    "queued"
                };
                let _ = db.update_form_entry_crm_status(job.entry_id, entry_st, None, Some(&err));
            }
            return;
        }
    };

    let api_version = resolve_monday_api_version(&form_settings);

    match job.action.as_str() {
        "create_update" => {
            let Some(ref iid) = job.contact_id else {
                let err = "Missing item_id for Monday create_update job";
                let _ = db.mark_crm_sync_job_failed_or_retry(job.id, None, err, true);
                if !form_settings.ghl_enabled {
                    let _ =
                        db.update_form_entry_crm_status(job.entry_id, "failed", None, Some(err));
                }
                return;
            };
            let body_str = serde_json::from_str::<Value>(&job.payload_json)
                .ok()
                .and_then(|v| v.get("body").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_else(|| job.payload_json.clone());
            let req = build_monday_create_update_request(iid, &body_str);
            match post_monday_graphql(&client, &api_url, &api_token, &api_version, &req).await {
                MondayGraphqlOutcome::Success { status, .. } => {
                    let _ = db.mark_crm_sync_job_succeeded(job.id, Some(iid), Some(status as i64));
                    if !form_settings.ghl_enabled {
                        let _ = db.update_form_entry_crm_status(
                            job.entry_id,
                            "synced",
                            Some(&format!("monday:{iid}")),
                            None,
                        );
                    }
                }
                MondayGraphqlOutcome::TransientError { http_status, error } => {
                    let new_st = db
                        .mark_crm_sync_job_failed_or_retry(job.id, http_status, &error, false)
                        .unwrap_or_else(|_| "pending".to_string());
                    if !form_settings.ghl_enabled {
                        let entry_st = if new_st == "dead_letter" {
                            "failed"
                        } else {
                            "queued"
                        };
                        let _ = db.update_form_entry_crm_status(
                            job.entry_id,
                            entry_st,
                            Some(&format!("monday:{iid}")),
                            Some(&error),
                        );
                    }
                }
                MondayGraphqlOutcome::PermanentError { http_status, error }
                | MondayGraphqlOutcome::ColumnValidationError {
                    http_status, error, ..
                } => {
                    let _ = db.mark_crm_sync_job_failed_or_retry(job.id, http_status, &error, true);
                    if !form_settings.ghl_enabled {
                        let _ = db.update_form_entry_crm_status(
                            job.entry_id,
                            "failed",
                            Some(&format!("monday:{iid}")),
                            Some(&error),
                        );
                    }
                }
            }
        }
        _ => {
            let queued: MondayQueuedCreatePayload = match serde_json::from_str(&job.payload_json) {
                Ok(q) => q,
                Err(e) => {
                    let err = format!("Invalid queued Monday create_item payload: {e}");
                    let _ = db.mark_crm_sync_job_failed_or_retry(job.id, None, &err, true);
                    if !form_settings.ghl_enabled {
                        let _ = db.update_form_entry_crm_status(
                            job.entry_id,
                            "failed",
                            None,
                            Some(&err),
                        );
                    }
                    return;
                }
            };

            match send_create_item_with_fallback(
                &client,
                &api_url,
                &api_token,
                &api_version,
                &queued.board_id,
                queued.group_id.as_deref(),
                &queued.item_name,
                &queued.column_values,
                queued.create_labels_if_missing,
            )
            .await
            {
                CreateItemAttempt::Succeeded {
                    status,
                    item_id,
                    dropped_columns,
                    ..
                } => {
                    let _ = db.mark_crm_sync_job_succeeded(
                        job.id,
                        item_id.as_deref(),
                        Some(status as i64),
                    );
                    let should_post_update =
                        queued.update_context.create_update_note || !dropped_columns.is_empty();
                    if should_post_update {
                        if let Some(ref iid) = item_id {
                            let update_body =
                                build_monday_update_body(&queued.update_context, &dropped_columns);
                            let req = build_monday_create_update_request(iid, &update_body);
                            match post_monday_graphql(
                                &client,
                                &api_url,
                                &api_token,
                                &api_version,
                                &req,
                            )
                            .await
                            {
                                MondayGraphqlOutcome::Success { .. } => {
                                    if !form_settings.ghl_enabled {
                                        let _ = db.update_form_entry_crm_status(
                                            job.entry_id,
                                            "synced",
                                            Some(&format!("monday:{iid}")),
                                            None,
                                        );
                                    }
                                }
                                MondayGraphqlOutcome::TransientError { http_status, error } => {
                                    let payload_str = serde_json::to_string(
                                        &serde_json::json!({ "body": update_body }),
                                    )
                                    .unwrap_or_else(|_| "{}".to_string());
                                    let _ = db.enqueue_crm_sync_job(
                                        MONDAY_PROVIDER_NAME,
                                        job.entry_id,
                                        job.form_id,
                                        "create_update",
                                        &payload_str,
                                        Some(iid),
                                        false,
                                        Some("pending"),
                                        0,
                                        http_status,
                                        Some(&error),
                                        30,
                                    );
                                    if !form_settings.ghl_enabled {
                                        let _ = db.update_form_entry_crm_status(
                                            job.entry_id,
                                            "queued",
                                            Some(&format!("monday:{iid}")),
                                            Some(&error),
                                        );
                                    }
                                }
                                MondayGraphqlOutcome::PermanentError { error, .. }
                                | MondayGraphqlOutcome::ColumnValidationError { error, .. } => {
                                    if !form_settings.ghl_enabled {
                                        let _ = db.update_form_entry_crm_status(
                                            job.entry_id,
                                            "synced",
                                            Some(&format!("monday:{iid}")),
                                            Some(&error),
                                        );
                                    }
                                }
                            }
                            return;
                        }
                    }
                    if !form_settings.ghl_enabled {
                        let ref_id = item_id.as_deref().map(|id| format!("monday:{id}"));
                        let _ = db.update_form_entry_crm_status(
                            job.entry_id,
                            "synced",
                            ref_id.as_deref(),
                            None,
                        );
                    }
                }
                CreateItemAttempt::TransientFailure { http_status, error } => {
                    let new_st = db
                        .mark_crm_sync_job_failed_or_retry(job.id, http_status, &error, false)
                        .unwrap_or_else(|_| "pending".to_string());
                    if !form_settings.ghl_enabled {
                        let entry_st = if new_st == "dead_letter" {
                            "failed"
                        } else {
                            "queued"
                        };
                        let _ = db.update_form_entry_crm_status(
                            job.entry_id,
                            entry_st,
                            None,
                            Some(&error),
                        );
                    }
                }
                CreateItemAttempt::PermanentFailure { http_status, error } => {
                    let _ = db.mark_crm_sync_job_failed_or_retry(job.id, http_status, &error, true);
                    if !form_settings.ghl_enabled {
                        let _ = db.update_form_entry_crm_status(
                            job.entry_id,
                            "failed",
                            None,
                            Some(&error),
                        );
                    }
                }
            }
        }
    }
}

/// Tests Monday.com API v2 connectivity via `query { me { id name email account { name slug } } }`.
pub async fn test_monday_connection(
    client: &reqwest::Client,
    api_url: &str,
    api_token: &str,
    api_version: &str,
) -> Result<MondayAccountInfo, String> {
    let body = serde_json::json!({
        "query": "query { me { id name email account { name slug } } }"
    });
    match post_monday_graphql(client, api_url, api_token, api_version, &body).await {
        MondayGraphqlOutcome::Success { data, .. } => {
            let me = data.get("me").ok_or_else(|| {
                "Monday.com API responded without 'me' profile (check token permissions)."
                    .to_string()
            })?;
            let id_str = match me.get("id") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                _ => String::new(),
            };
            if id_str.is_empty() {
                return Err("Monday.com API returned an empty user profile.".to_string());
            }
            let account = me.get("account");
            Ok(MondayAccountInfo {
                user_id: id_str,
                user_name: me
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                user_email: me
                    .get("email")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                account_name: account
                    .and_then(|a| a.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                account_slug: account
                    .and_then(|a| a.get("slug"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        }
        MondayGraphqlOutcome::TransientError { error, .. }
        | MondayGraphqlOutcome::PermanentError { error, .. }
        | MondayGraphqlOutcome::ColumnValidationError { error, .. } => Err(error),
    }
}

/// Fetches accessible Monday.com boards or inspects a specific board's groups & columns.
pub async fn fetch_monday_boards(
    client: &reqwest::Client,
    api_url: &str,
    api_token: &str,
    api_version: &str,
    board_id_opt: Option<&str>,
) -> Result<Vec<MondayBoardInfo>, String> {
    let body = if let Some(bid) = board_id_opt {
        let clean_bid = sanitize_monday_board_id(bid).map_err(|e| e.to_string())?;
        serde_json::json!({
            "query": "query ($boardIds: [ID!]) { boards(ids: $boardIds) { id name groups { id title } columns { id title type } } }",
            "variables": {
                "boardIds": [clean_bid]
            }
        })
    } else {
        serde_json::json!({
            "query": "query { boards(limit: 50, state: active) { id name groups { id title } columns { id title type } } }"
        })
    };

    match post_monday_graphql(client, api_url, api_token, api_version, &body).await {
        MondayGraphqlOutcome::Success { data, .. } => {
            let boards_arr = data
                .get("boards")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut out = Vec::with_capacity(boards_arr.len());
            for b in boards_arr {
                let id = match b.get("id") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => continue,
                };
                let name = b
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let groups = b
                    .get("groups")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|g| {
                                let gid = g.get("id").and_then(Value::as_str)?.to_string();
                                let gtitle = g
                                    .get("title")
                                    .and_then(Value::as_str)
                                    .unwrap_or(&gid)
                                    .to_string();
                                Some(MondayBoardGroup {
                                    id: gid,
                                    title: gtitle,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let columns = b
                    .get("columns")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|c| {
                                let cid = c.get("id").and_then(Value::as_str)?.to_string();
                                let ctype = c
                                    .get("type")
                                    .and_then(Value::as_str)
                                    .unwrap_or("text")
                                    .to_string();
                                // Skip Monday's built-in non-writable `name` column in column_values
                                if cid == "name" || ctype == "name" {
                                    return None;
                                }
                                let ctitle = c
                                    .get("title")
                                    .and_then(Value::as_str)
                                    .unwrap_or(&cid)
                                    .to_string();
                                Some(MondayBoardColumn {
                                    id: cid,
                                    title: ctitle,
                                    column_type: ctype,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                out.push(MondayBoardInfo {
                    id,
                    name,
                    groups,
                    columns,
                });
            }
            Ok(out)
        }
        MondayGraphqlOutcome::TransientError { error, .. }
        | MondayGraphqlOutcome::PermanentError { error, .. }
        | MondayGraphqlOutcome::ColumnValidationError { error, .. } => Err(error),
    }
}

fn monday_secret_key_for_scope(form_id: Option<i64>) -> String {
    match form_id.filter(|&id| id > 0) {
        Some(fid) => format!("monday_api_token:form:{fid}"),
        None => "monday_api_token".to_string(),
    }
}

fn read_monday_masked_status(db: &Database, form_id: Option<i64>) -> Result<Value, AppError> {
    let meta_list = db.list_secret_metadata()?;
    let site_meta = meta_list.iter().find(|m| m.key == "monday_api_token");
    let form_meta = form_id
        .filter(|&id| id > 0)
        .map(|fid| format!("monday_api_token:form:{fid}"))
        .and_then(|k| meta_list.iter().find(|m| m.key == k));
    let effective = form_meta
        .filter(|m| m.configured)
        .or_else(|| site_meta.filter(|m| m.configured));
    Ok(serde_json::json!({
        "configured": effective.is_some(),
        "scope": effective.map(|m| if m.key.contains(":form:") { "form_override" } else { "site" }).unwrap_or("none"),
        "masked_preview": effective.map(|m| m.masked_preview.clone()).unwrap_or_default(),
        "site_configured": site_meta.is_some_and(|m| m.configured),
        "form_override_configured": form_meta.is_some_and(|m| m.configured),
    }))
}

/// Executes a secure, write-only `daypress_manage_monday_integration` MCP tool action.
///
/// Security guarantees:
/// - `api_token` is encrypted at rest via AEAD (`daypress_site_secrets`) and NEVER echoed back.
/// - Never accepts an `api_url_override` parameter, preventing token exfiltration to
///   attacker-controlled hosts via prompt injection.
/// - Always uses SSRF-safe HTTP client (`allow_loopback: false`, redirects disabled).
pub async fn handle_monday_mcp_action(db: &Database, args: &Value) -> Result<Value, AppError> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("status")
        .trim()
        .to_ascii_lowercase();
    let form_id = args
        .get("form_id")
        .and_then(Value::as_i64)
        .filter(|&i| i > 0);
    let api_version_override = args
        .get("api_version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match action.as_str() {
        "status" => {
            let token_status = read_monday_masked_status(db, form_id)?;
            let summary = db.get_crm_sync_queue_summary()?;
            let forms: Vec<Value> = db
                .list_forms()?
                .into_iter()
                .filter_map(|(f, entries)| {
                    let s: FormSettings = serde_json::from_str(&f.settings_json).ok()?;
                    if !s.monday_enabled {
                        return None;
                    }
                    Some(serde_json::json!({
                        "id": f.id,
                        "title": f.title,
                        "entries": entries,
                        "monday_board_id": s.monday_board_id,
                        "monday_group_id": s.monday_group_id,
                        "monday_dry_run": s.monday_dry_run,
                        "column_mappings_count": s.monday_column_mappings.len(),
                    }))
                })
                .collect();
            Ok(serde_json::json!({
                "provider": MONDAY_PROVIDER_NAME,
                "token": token_status,
                "enabled_forms": forms,
                "queue_summary": summary,
            }))
        }
        "set_token" => {
            let raw_token = args
                .get("api_token")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    AppError::BadRequest("'api_token' is required for action 'set_token'.".to_string())
                })?;
            if raw_token.chars().any(|c| c.is_control()) || raw_token.len() > 4096 {
                return Err(AppError::BadRequest(
                    "Invalid Monday.com API token format.".to_string(),
                ));
            }
            if let Some(fid) = form_id {
                if db.get_form(fid)?.is_none() {
                    return Err(AppError::NotFound(format!("Form #{fid} not found")));
                }
            }
            let secret_key = monday_secret_key_for_scope(form_id);
            db.set_secret(&secret_key, raw_token)?;
            let token_status = read_monday_masked_status(db, form_id)?;
            Ok(serde_json::json!({
                "success": true,
                "action": "set_token",
                "secret_key": secret_key,
                "token": token_status,
                "message": "Monday.com API token encrypted and stored in AEAD secret vault (write-only)."
            }))
        }
        "clear_token" => {
            let secret_key = monday_secret_key_for_scope(form_id);
            let removed = db.delete_secret(&secret_key)?;
            let token_status = read_monday_masked_status(db, form_id)?;
            Ok(serde_json::json!({
                "success": true,
                "action": "clear_token",
                "secret_key": secret_key,
                "removed": removed,
                "token": token_status,
            }))
        }
        "test" => {
            let fid = form_id.unwrap_or(0);
            let api_token = db
                .get_secret_or_form_override("monday_api_token", fid)?
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    AppError::BadRequest(
                        "Monday.com API token (monday_api_token) is not configured.".to_string(),
                    )
                })?;
            let mut safe_settings = FormSettings::default();
            if let Some(ver) = api_version_override {
                safe_settings.monday_api_version = ver.to_string();
            }
            // Strictly locked to official API URL (or operator MONDAY_API_URL env); never accepts MCP URL overrides.
            let api_url = resolve_monday_api_url(&safe_settings, MondayClientOptions::default())?;
            let client = build_monday_http_client(MondayClientOptions::default())?;
            let api_version = resolve_monday_api_version(&safe_settings);
            let token_status = read_monday_masked_status(db, form_id)?;
            match test_monday_connection(&client, &api_url, &api_token, &api_version).await {
                Ok(acct) => Ok(serde_json::json!({
                    "success": true,
                    "connected": true,
                    "token": token_status,
                    "account": acct,
                })),
                Err(err) => Ok(serde_json::json!({
                    "success": false,
                    "connected": false,
                    "token": token_status,
                    "error": err,
                })),
            }
        }
        "list_boards" => {
            let fid = form_id.unwrap_or(0);
            let api_token = db
                .get_secret_or_form_override("monday_api_token", fid)?
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    AppError::BadRequest(
                        "Monday.com API token (monday_api_token) is not configured.".to_string(),
                    )
                })?;
            let mut safe_settings = FormSettings::default();
            if let Some(ver) = api_version_override {
                safe_settings.monday_api_version = ver.to_string();
            }
            let api_url = resolve_monday_api_url(&safe_settings, MondayClientOptions::default())?;
            let client = build_monday_http_client(MondayClientOptions::default())?;
            let api_version = resolve_monday_api_version(&safe_settings);
            let board_id_opt = args
                .get("board_id")
                .and_then(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .or_else(|| v.as_i64().map(|n| n.to_string()))
                })
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let boards = fetch_monday_boards(
                &client,
                &api_url,
                &api_token,
                &api_version,
                board_id_opt.as_deref(),
            )
            .await
            .map_err(AppError::BadRequest)?;
            Ok(serde_json::json!({
                "success": true,
                "boards": boards,
            }))
        }
        "queue" => {
            let entry_id = args.get("entry_id").and_then(Value::as_i64);
            let status_filter = args.get("status").and_then(Value::as_str);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(50)
                .clamp(1, 200) as usize;
            let summary = db.get_crm_sync_queue_summary()?;
            let jobs: Vec<_> = db
                .list_crm_sync_jobs(entry_id, status_filter, limit)?
                .into_iter()
                .filter(|j| j.provider == MONDAY_PROVIDER_NAME)
                .collect();
            Ok(serde_json::json!({
                "provider": MONDAY_PROVIDER_NAME,
                "summary": summary,
                "jobs": jobs,
            }))
        }
        "retry" => {
            let job_id = args
                .get("job_id")
                .and_then(Value::as_i64)
                .ok_or_else(|| {
                    AppError::BadRequest("'job_id' is required for action 'retry'.".to_string())
                })?;
            let existing = db
                .list_crm_sync_jobs(None, None, 500)?
                .into_iter()
                .find(|j| j.id == job_id && j.provider == MONDAY_PROVIDER_NAME)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Monday.com sync job #{job_id} not found"))
                })?;
            if existing.dry_run {
                return Err(AppError::BadRequest(
                    "Dry-run Monday.com jobs cannot be retried against the live API.".to_string(),
                ));
            }
            db.reset_crm_sync_job_for_immediate_retry(job_id)?;
            let _ = crate::adapters::database::crm_sync::process_due_crm_sync_jobs_once(
                db,
                20,
                crate::integrations::ghl::GhlClientOptions::default(),
            )
            .await;
            let refreshed = db
                .list_crm_sync_jobs(None, None, 500)?
                .into_iter()
                .find(|j| j.id == job_id);
            Ok(serde_json::json!({
                "success": true,
                "job_id": job_id,
                "job": refreshed,
            }))
        }
        other => Err(AppError::BadRequest(format!(
            "Unknown Monday.com MCP action '{other}'. Use 'status', 'set_token', 'clear_token', 'test', 'list_boards', 'queue', or 'retry'."
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::post, Json, Router};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    };

    fn sample_form() -> DaypressForm {
        DaypressForm {
            id: 10,
            title: "Offerte Aanvraag".to_string(),
            schema_json: "[]".to_string(),
            settings_json: "{}".to_string(),
            created_at: "2026-12-21 10:00:00".to_string(),
            updated_at: "2026-12-21 10:00:00".to_string(),
        }
    }

    #[test]
    fn test_monday_column_value_formatting_all_types() {
        let email_field = FormFieldSchema {
            name: "email".to_string(),
            field_type: "email".to_string(),
            ..Default::default()
        };
        let tel_field = FormFieldSchema {
            name: "telefoon".to_string(),
            field_type: "tel".to_string(),
            prefix_addon: "+316".to_string(),
            ..Default::default()
        };

        assert_eq!(
            format_monday_column_value("jan@bedrijf.nl", "auto", Some(&email_field)),
            Some(serde_json::json!({"email": "jan@bedrijf.nl", "text": "jan@bedrijf.nl"}))
        );
        assert_eq!(
            format_monday_column_value("12345678", "auto", Some(&tel_field)),
            Some(serde_json::json!({"phone": "+31612345678", "text": "+31612345678"}))
        );
        assert_eq!(
            format_monday_column_value("€ 1250,50", "numbers", None),
            Some(Value::String("1250.50".to_string()))
        );
        assert_eq!(
            format_monday_column_value("Nieuwe Lead", "status", None),
            Some(serde_json::json!({"label": "Nieuwe Lead"}))
        );
        assert_eq!(
            format_monday_column_value("Zonnepanelen, Thuisbatterij", "dropdown", None),
            Some(serde_json::json!({"labels": ["Zonnepanelen", "Thuisbatterij"]}))
        );
        assert_eq!(
            format_monday_column_value("21-12-2026", "date", None),
            Some(serde_json::json!({"date": "2026-12-21"}))
        );
        assert_eq!(
            format_monday_column_value("example.nl", "link", None),
            Some(serde_json::json!({"url": "https://example.nl", "text": "example.nl"}))
        );
        assert_eq!(
            format_monday_column_value("ja", "checkbox", None),
            Some(serde_json::json!({"checked": "true"}))
        );
        assert_eq!(
            format_monday_column_value("Nederland", "country", None),
            Some(serde_json::json!({"countryCode": "NL", "countryName": "Netherlands"}))
        );
        assert_eq!(
            format_monday_column_value("Lange omschrijving", "long_text", None),
            Some(serde_json::json!({"text": "Lange omschrijving"}))
        );
    }

    #[test]
    fn test_monday_ssrf_and_board_id_validation() {
        let settings = FormSettings {
            monday_api_url_override: Some("http://127.0.0.1:9999/v2".to_string()),
            ..FormSettings::default()
        };
        assert!(
            resolve_monday_api_url(
                &settings,
                MondayClientOptions {
                    allow_loopback: false
                }
            )
            .is_err(),
            "Loopback URL must be blocked by SSRF guard in production mode"
        );
        assert!(resolve_monday_api_url(
            &settings,
            MondayClientOptions {
                allow_loopback: true
            }
        )
        .is_ok());

        assert!(sanitize_monday_board_id("1234567890").is_ok());
        assert!(sanitize_monday_board_id("").is_err());
        assert!(sanitize_monday_board_id("123; mutation { evil }").is_err());
    }

    #[test]
    fn test_monday_payload_uses_graphql_variables_and_handles_special_chars() {
        let fields = vec![
            FormFieldSchema {
                name: "email".to_string(),
                field_type: "email".to_string(),
                monday_column_id: "email_mk1".to_string(),
                ..Default::default()
            },
            FormFieldSchema {
                name: "notes".to_string(),
                field_type: "textarea".to_string(),
                ..Default::default()
            },
        ];
        let settings = FormSettings {
            monday_enabled: true,
            monday_board_id: "987654321".to_string(),
            monday_group_id: "topics".to_string(),
            monday_item_name_template: "{{name}} — {{company}}".to_string(),
            monday_column_mappings: vec![
                MondayColumnMapping {
                    source_field: "notes".to_string(),
                    column_id: "long_text_mk2".to_string(),
                    column_type: "long_text".to_string(),
                    static_value: String::new(),
                },
                MondayColumnMapping {
                    source_field: "__static__".to_string(),
                    column_id: "status".to_string(),
                    column_type: "status".to_string(),
                    static_value: "Website Lead".to_string(),
                },
                MondayColumnMapping {
                    source_field: "_utm_campaign".to_string(),
                    column_id: "text_utm".to_string(),
                    column_type: "text".to_string(),
                    static_value: String::new(),
                },
                MondayColumnMapping {
                    source_field: "_lead_score".to_string(),
                    column_id: "numbers_score".to_string(),
                    column_type: "numbers".to_string(),
                    static_value: String::new(),
                },
            ],
            ..Default::default()
        };

        let mut data = Map::new();
        data.insert(
            "name".to_string(),
            Value::String("Jan \"de Vries\" ) { delete_board }".to_string()),
        );
        data.insert("company".to_string(), Value::String("Zon & Co".to_string()));
        data.insert("email".to_string(), Value::String("jan@zon.nl".to_string()));
        data.insert(
            "notes".to_string(),
            Value::String("Regel 1\nRegel 2 \"quote\"".to_string()),
        );
        let mut attr = Map::new();
        attr.insert(
            "_utm_campaign".to_string(),
            Value::String("winter_2026".to_string()),
        );

        let cols = build_monday_column_values(
            &fields,
            &settings,
            &data,
            &attr,
            Some(9),
            "https://example.nl/offerte",
            "2026-12-21 10:00:00 UTC",
        );
        let item_name = resolve_monday_item_name(
            &sample_form(),
            &settings,
            &data,
            &attr,
            Some(9),
            42,
            "https://example.nl/offerte",
            "2026-12-21 10:00:00 UTC",
        );
        let req =
            build_monday_create_item_request("987654321", Some("topics"), &item_name, &cols, true);

        // User input must NEVER appear in the GraphQL query text itself
        let q = req["query"].as_str().unwrap();
        assert!(!q.contains("delete_board"));
        assert!(!q.contains("jan@zon.nl"));
        assert!(q.contains("$boardId: ID!"));
        assert!(q.contains("$itemName: String!"));
        assert!(q.contains("$columnValues: JSON!"));

        let vars = &req["variables"];
        assert_eq!(vars["boardId"], "987654321");
        assert_eq!(vars["groupId"], "topics");
        assert_eq!(
            vars["itemName"],
            "Jan \"de Vries\" ) { delete_board } — Zon & Co"
        );
        let parsed_cols: Value =
            serde_json::from_str(vars["columnValues"].as_str().unwrap()).unwrap();
        assert_eq!(parsed_cols["email_mk1"]["email"], "jan@zon.nl");
        assert_eq!(parsed_cols["status"]["label"], "Website Lead");
        assert_eq!(parsed_cols["text_utm"], "winter_2026");
        assert_eq!(parsed_cols["numbers_score"], "9");
        assert_eq!(
            parsed_cols["long_text_mk2"]["text"],
            "Regel 1\nRegel 2 \"quote\""
        );
    }

    #[tokio::test]
    async fn test_monday_dispatch_live_fallback_retry_and_dry_run_e2e() {
        let db = Database::new_in_memory().expect("in-memory db");
        db.set_secret("monday_api_token", "eyJhbGciOiJIUzI1NiJ9.mock_monday_token")
            .unwrap();

        let captured: Arc<Mutex<Vec<(String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
        let call_counter = Arc::new(AtomicUsize::new(0));
        let mode = Arc::new(Mutex::new("normal".to_string()));

        let cap_clone = captured.clone();
        let cnt_clone = call_counter.clone();
        let mode_clone = mode.clone();

        let app = Router::new().route(
            "/v2",
            post(move |headers: axum::http::HeaderMap, Json(body): Json<Value>| {
                let cap = cap_clone.clone();
                let cnt = cnt_clone.clone();
                let mode = mode_clone.clone();
                async move {
                    let auth = headers
                        .get("Authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    assert_eq!(auth, "eyJhbGciOiJIUzI1NiJ9.mock_monday_token");
                    let query = body["query"].as_str().unwrap_or("").to_string();
                    cap.lock().unwrap().push((query.clone(), body.clone()));
                    let cur_mode = mode.lock().unwrap().clone();
                    let n = cnt.fetch_add(1, Ordering::SeqCst);

                    if query.contains("create_update") {
                        return (
                            axum::http::StatusCode::OK,
                            Json(serde_json::json!({ "data": { "create_update": { "id": "upd_777" } } })),
                        );
                    }
                    if cur_mode == "column_error_then_ok" {
                        let cv_str = body["variables"]["columnValues"].as_str().unwrap_or("{}");
                        if cv_str != "{}" {
                            return (
                                axum::http::StatusCode::OK,
                                Json(serde_json::json!({
                                    "errors": [{
                                        "message": "invalid value for column status",
                                        "extensions": { "code": "ColumnValueException" }
                                    }]
                                })),
                            );
                        }
                        return (
                            axum::http::StatusCode::OK,
                            Json(serde_json::json!({
                                "data": { "create_item": { "id": "900002", "name": "Fallback Item" } }
                            })),
                        );
                    }
                    if cur_mode == "transient_once" && n == 0 {
                        return (
                            axum::http::StatusCode::TOO_MANY_REQUESTS,
                            Json(serde_json::json!({ "error_message": "Rate limit exceeded" })),
                        );
                    }
                    (
                        axum::http::StatusCode::OK,
                        Json(serde_json::json!({
                            "data": { "create_item": { "id": "900001", "name": "Test Item" } }
                        })),
                    )
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let mock_url = format!("http://{addr}/v2");
        let opts = MondayClientOptions {
            allow_loopback: true,
        };

        let fields = vec![FormFieldSchema {
            name: "email".to_string(),
            field_type: "email".to_string(),
            monday_column_id: "email_col".to_string(),
            ..Default::default()
        }];
        let settings = FormSettings {
            monday_enabled: true,
            monday_board_id: "555111222".to_string(),
            monday_group_id: "topics".to_string(),
            monday_create_update_note: true,
            monday_api_url_override: Some(mock_url.clone()),
            ..Default::default()
        };
        let form_id = db
            .save_form_record(&crate::models::CreateFormRequest {
                id: None,
                title: "Monday Contact".to_string(),
                fields: fields.clone(),
                settings: settings.clone(),
            })
            .unwrap();
        let form_rec = db.get_form(form_id).unwrap().unwrap();

        let mut data = Map::new();
        data.insert("name".to_string(), Value::String("Piet Jansen".to_string()));
        data.insert(
            "email".to_string(),
            Value::String("piet@jansen.nl".to_string()),
        );
        let attr = Map::new();

        // 1. Live success (create_item + create_update)
        let e1 = db
            .submit_form_entry(
                form_id,
                r#"{"name":"Piet Jansen","email":"piet@jansen.nl"}"#,
                "h",
                "ua",
            )
            .unwrap();
        let out1 = dispatch_monday_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e1,
            &data,
            &attr,
            Some(8),
            "https://site.nl/contact",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(out1.crm_status, "synced");
        assert_eq!(out1.item_id.as_deref(), Some("900001"));
        assert!(!out1.used_minimal_fallback);
        let info1 = db.get_form_entry_crm_info(e1).unwrap().unwrap();
        assert_eq!(info1.crm_status, "synced");
        assert_eq!(info1.crm_contact_id.as_deref(), Some("monday:900001"));

        // 2. ColumnValueException -> automatic minimal fallback + update note preserves dropped columns
        *mode.lock().unwrap() = "column_error_then_ok".to_string();
        captured.lock().unwrap().clear();
        let e2 = db
            .submit_form_entry(
                form_id,
                r#"{"name":"Piet Jansen","email":"piet@jansen.nl"}"#,
                "h",
                "ua",
            )
            .unwrap();
        let out2 = dispatch_monday_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e2,
            &data,
            &attr,
            None,
            "https://site.nl/contact",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(out2.crm_status, "synced");
        assert_eq!(out2.item_id.as_deref(), Some("900002"));
        assert!(out2.used_minimal_fallback);
        assert!(out2.dropped_columns.contains_key("email_col"));
        let update_call = captured
            .lock()
            .unwrap()
            .iter()
            .find(|(q, _)| q.contains("create_update"))
            .cloned()
            .expect("update note posted after fallback");
        assert!(update_call.1["variables"]["body"]
            .as_str()
            .unwrap()
            .contains("email_col"));

        // 3. Transient 429 -> queued -> background worker retries and succeeds
        *mode.lock().unwrap() = "transient_once".to_string();
        call_counter.store(0, Ordering::SeqCst);
        let e3 = db
            .submit_form_entry(
                form_id,
                r#"{"name":"Piet Jansen","email":"piet@jansen.nl"}"#,
                "h",
                "ua",
            )
            .unwrap();
        let out3 = dispatch_monday_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e3,
            &data,
            &attr,
            None,
            "https://site.nl/contact",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(out3.crm_status, "queued");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE daypress_crm_sync_queue SET next_retry_at = datetime('now', '-1 second') WHERE entry_id = ?1",
                rusqlite::params![e3],
            )
            .unwrap();
        }
        let processed = crate::adapters::database::crm_sync::process_due_crm_sync_jobs_once(
            &db,
            10,
            crate::integrations::ghl::GhlClientOptions {
                allow_loopback: true,
            },
        )
        .await;
        assert_eq!(processed, 1);
        let info3 = db.get_form_entry_crm_info(e3).unwrap().unwrap();
        assert_eq!(info3.crm_status, "synced");
        assert_eq!(info3.crm_contact_id.as_deref(), Some("monday:900001"));

        // 4. Dry-run mode makes zero HTTP calls and logs full inspection payload
        captured.lock().unwrap().clear();
        let mut dry_settings = settings.clone();
        dry_settings.monday_dry_run = true;
        let e4 = db
            .submit_form_entry(form_id, r#"{"name":"Dry Run"}"#, "h", "ua")
            .unwrap();
        let out4 = dispatch_monday_job_with_options(
            &db,
            &form_rec,
            &fields,
            &dry_settings,
            e4,
            &data,
            &attr,
            None,
            "https://site.nl/contact",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(out4.crm_status, "dry_run");
        assert!(out4.dry_run_create_payload.is_some());
        assert!(captured.lock().unwrap().is_empty());
        let dry_jobs = db.list_crm_sync_jobs(Some(e4), None, 10).unwrap();
        assert_eq!(dry_jobs.len(), 1);
        assert_eq!(dry_jobs[0].provider, "monday");
        assert!(dry_jobs[0].dry_run);
    }
}
