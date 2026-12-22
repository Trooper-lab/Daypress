//! Native GoHighLevel (LeadConnector v2) Integration Engine (`integrations/ghl.rs`).
//!
//! Handles SSRF-safe HTTP dispatch, dry-run payload capture, LeadConnector v2
//! `POST /contacts/upsert` mapping (standard fields, dynamic tags, customFields by
//! `key` or `id`, native `attributionSource`), automatic `400`/`422` tiered fallback
//! (surgical `attributionSource` strip preserving `customFields`, then minimal-payload
//! fallback), structured `POST /contacts/{contact_id}/notes` follow-up, and retry-queue
//! execution.

use crate::adapters::database::crm_sync::CrmSyncJob;
use crate::db::Database;
use crate::errors::AppError;
use crate::models::{DaypressForm, FormFieldSchema, FormSettings};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::time::Duration;

pub const DEFAULT_GHL_API_BASE_URL: &str = "https://services.leadconnectorhq.com";
pub const DEFAULT_GHL_API_VERSION: &str = "2021-07-28";

const GHL_STANDARD_KEYS: &[&str] = &[
    "firstName",
    "lastName",
    "name",
    "email",
    "phone",
    "companyName",
    "address1",
    "city",
    "postalCode",
    "country",
    "website",
    "source",
];

const GHL_MINIMAL_FALLBACK_KEYS: &[&str] = &[
    "locationId",
    "firstName",
    "lastName",
    "name",
    "email",
    "phone",
    "tags",
    "source",
];

/// Explicit client options so integration tests can allow loopback mock servers
/// without relying on `cfg!(test)` or mutating process-wide environment variables.
#[derive(Debug, Clone, Copy, Default)]
pub struct GhlClientOptions {
    pub allow_loopback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhlSyncOutcome {
    pub crm_status: String,
    pub contact_id: Option<String>,
    pub error: Option<String>,
    pub dry_run_upsert_payload: Option<Value>,
    pub dry_run_note_payload: Option<Value>,
    pub used_minimal_fallback: bool,
    pub dropped_custom_fields: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhlNoteContext {
    pub form_id: i64,
    pub form_title: String,
    pub entry_id: i64,
    pub source_url: String,
    pub lead_score: Option<i64>,
    pub attribution: Map<String, Value>,
    pub submitted_fields: Map<String, Value>,
    pub note_template: String,
    pub submitted_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhlQueuedUpsertPayload {
    pub upsert_payload: Value,
    pub note_context: GhlNoteContext,
}

/// Resolves LeadConnector v2 base URL in precedence order:
/// 1. `FormSettings.ghl_base_url_override`
/// 2. `std::env::var("GHL_API_BASE_URL")`
/// 3. `"https://services.leadconnectorhq.com"`
///
/// Whenever `!opts.allow_loopback`, validates the resolved URL against SSRF rules.
pub fn resolve_ghl_base_url(
    settings: &FormSettings,
    opts: GhlClientOptions,
) -> Result<String, AppError> {
    let candidate = settings
        .ghl_base_url_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("GHL_API_BASE_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_GHL_API_BASE_URL.to_string());

    let clean = candidate.trim_end_matches('/').to_string();
    if opts.allow_loopback {
        if !clean.starts_with("http://") && !clean.starts_with("https://") {
            return Err(AppError::BadRequest(
                "GHL base URL must start with http:// or https://".to_string(),
            ));
        }
        reqwest::Url::parse(&clean)
            .map_err(|_| AppError::BadRequest("GHL base URL is not a valid URL.".to_string()))?;
    } else {
        Database::validate_webhook_target_url_ssrf(&clean)?;
    }
    Ok(clean)
}

/// Builds an HTTP client for GHL API calls: 15s timeout, redirects disabled, and
/// SSRF-pinning DNS resolution whenever `!opts.allow_loopback`.
pub fn build_ghl_http_client(opts: GhlClientOptions) -> Result<reqwest::Client, AppError> {
    let timeout = Duration::from_secs(15);
    if opts.allow_loopback {
        reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| AppError::Internal(format!("Failed to initialize GHL HTTP client: {e}")))
    } else {
        crate::adapters::database::webhooks_shortlinks::build_ssrf_safe_http_client(timeout)
            .map_err(|e| AppError::Internal(format!("Failed to initialize GHL HTTP client: {e}")))
    }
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

fn normalize_ghl_standard_key(raw: &str) -> Option<&'static str> {
    let norm = raw.trim().to_ascii_lowercase().replace(['_', '-', ' '], "");
    match norm.as_str() {
        "firstname" | "voornaam" => Some("firstName"),
        "lastname" | "achternaam" => Some("lastName"),
        "name" | "naam" | "fullname" => Some("name"),
        "email" | "emailaddress" => Some("email"),
        "phone" | "telefoon" | "telefoonnummer" | "tel" | "mobile" | "mobiel" | "phonenumber" => {
            Some("phone")
        }
        "companyname" | "company" | "bedrijf" | "bedrijfsnaam" => Some("companyName"),
        "address1" | "address" | "adres" | "locatie" | "straat" => Some("address1"),
        "city" | "plaats" | "woonplaats" | "stad" => Some("city"),
        "postalcode" | "postcode" | "zip" => Some("postalCode"),
        "country" | "land" => Some("country"),
        "website" | "websiteurl" | "url" => Some("website"),
        "source" | "bron" => Some("source"),
        _ => None,
    }
}

fn format_phone_with_prefix(raw: &str, form_fields: &[FormFieldSchema]) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    for f in form_fields {
        let addon = f.prefix_addon.trim();
        if !addon.is_empty()
            && (f.name.eq_ignore_ascii_case("phone")
                || f.name.eq_ignore_ascii_case("telefoon")
                || f.name.eq_ignore_ascii_case("mobiel")
                || f.field_type == "tel"
                || f.validator_preset == "nl_mobile_06_suffix")
        {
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

fn extract_source_page_slug(source_url: &str) -> String {
    let trimmed = source_url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(parsed) = reqwest::Url::parse(trimmed) {
        return parsed.path().trim_matches('/').to_ascii_lowercase();
    }
    trimmed
        .split('?')
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("")
        .trim_matches('/')
        .to_ascii_lowercase()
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

fn field_matches_value(actual: &str, expected: &str) -> bool {
    let exp = expected.trim();
    if exp.is_empty() {
        return !actual.trim().is_empty();
    }
    if actual.trim().eq_ignore_ascii_case(exp) {
        return true;
    }
    actual
        .split(',')
        .map(str::trim)
        .any(|part| part.eq_ignore_ascii_case(exp))
}

/// Builds a LeadConnector v2 `POST /contacts/upsert` JSON payload from the submitted
/// form data, schema, attribution metadata, lead score, and form GHL settings.
#[allow(clippy::too_many_arguments)]
pub fn build_ghl_upsert_payload(
    location_id: &str,
    form_rec: &DaypressForm,
    form_fields: &[FormFieldSchema],
    form_settings: &FormSettings,
    data_map: &Map<String, Value>,
    attribution: &Map<String, Value>,
    lead_score: Option<i64>,
    source_url: &str,
) -> Value {
    let mut payload = Map::new();
    payload.insert(
        "locationId".to_string(),
        Value::String(location_id.trim().to_string()),
    );

    // 1. Standard field mapping: explicit `ghl_standard_field_map` (supports both ghl->field and field->ghl)
    let mut mapped_standard: Map<String, Value> = Map::new();
    for (k, v) in &form_settings.ghl_standard_field_map {
        if let Some(ghl_key) = normalize_ghl_standard_key(k) {
            if let Some(val) = lookup_field_ci(data_map, v.trim()) {
                let final_val = if ghl_key == "phone" {
                    format_phone_with_prefix(&val, form_fields)
                } else {
                    val
                };
                mapped_standard.insert(ghl_key.to_string(), Value::String(final_val));
            }
        } else if let Some(ghl_key) = normalize_ghl_standard_key(v) {
            if let Some(val) = lookup_field_ci(data_map, k.trim()) {
                let final_val = if ghl_key == "phone" {
                    format_phone_with_prefix(&val, form_fields)
                } else {
                    val
                };
                mapped_standard.insert(ghl_key.to_string(), Value::String(final_val));
            }
        }
    }

    // 2. Smart defaults for any standard fields not explicitly mapped
    let smart_candidates: &[(&str, &[&str])] = &[
        (
            "email",
            &["email", "e-mail", "e_mail", "emailaddress", "email_address"],
        ),
        (
            "phone",
            &[
                "phone",
                "telefoon",
                "telefoonnummer",
                "tel",
                "mobiel",
                "mobile",
                "phonenumber",
                "phone_number",
            ],
        ),
        ("firstName", &["firstName", "first_name", "voornaam"]),
        ("lastName", &["lastName", "last_name", "achternaam"]),
        ("name", &["name", "naam", "full_name", "volledige_naam"]),
        (
            "companyName",
            &[
                "companyName",
                "company_name",
                "company",
                "bedrijf",
                "bedrijfsnaam",
                "organisatie",
            ],
        ),
        (
            "address1",
            &["address1", "address", "adres", "locatie", "straat"],
        ),
        ("city", &["city", "plaats", "woonplaats", "stad"]),
        (
            "postalCode",
            &["postalCode", "postal_code", "postcode", "zip"],
        ),
        ("country", &["country", "land"]),
        ("website", &["website", "website_url", "url"]),
        ("source", &["source", "bron"]),
    ];

    for (ghl_key, candidates) in smart_candidates {
        if mapped_standard.contains_key(*ghl_key) {
            continue;
        }
        for cand in *candidates {
            if let Some(val) = lookup_field_ci(data_map, cand) {
                let final_val = if *ghl_key == "phone" {
                    format_phone_with_prefix(&val, form_fields)
                } else {
                    val
                };
                mapped_standard.insert((*ghl_key).to_string(), Value::String(final_val));
                break;
            }
        }
    }

    if !mapped_standard.contains_key("source") {
        let default_src = if !source_url.trim().is_empty() {
            source_url.trim().to_string()
        } else if !form_rec.title.trim().is_empty() {
            form_rec.title.trim().to_string()
        } else {
            "Daypress Form".to_string()
        };
        mapped_standard.insert("source".to_string(), Value::String(default_src));
    }

    for &std_key in GHL_STANDARD_KEYS {
        if let Some(v) = mapped_standard.get(std_key) {
            payload.insert(std_key.to_string(), v.clone());
        }
    }

    // 3. Deduplicated Tags (`BTreeSet`)
    let mut tags = BTreeSet::<String>::new();
    for t in &form_settings.ghl_static_tags {
        let clean = t.trim();
        if !clean.is_empty() {
            tags.insert(clean.to_string());
        }
    }

    // Option-level metadata tags (`FormFieldSchema.option_meta`)
    for field in form_fields {
        if field.option_meta.is_empty() {
            continue;
        }
        if let Some(val) = lookup_field_ci(data_map, &field.name) {
            for part in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                if let Some(meta) = field.option_meta.get(part) {
                    for tag in &meta.tags {
                        let clean = tag.trim();
                        if !clean.is_empty() {
                            tags.insert(clean.to_string());
                        }
                    }
                }
            }
        }
    }

    let page_slug = extract_source_page_slug(source_url);
    for rule in &form_settings.ghl_tag_rules {
        let rtype = rule
            .rule_type
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let rule_tag = rule.tag.trim();

        match rtype.as_str() {
            "source_page_slug" => {
                if let Some(ref target_slug) = rule.source_page_slug {
                    let clean_slug = target_slug.trim().trim_matches('/').to_ascii_lowercase();
                    if !clean_slug.is_empty()
                        && (page_slug == clean_slug
                            || page_slug.ends_with(&format!("/{clean_slug}"))
                            || page_slug.split('/').any(|seg| seg == clean_slug))
                        && !rule_tag.is_empty()
                    {
                        tags.insert(rule_tag.to_string());
                    }
                }
            }
            "field_tag_prefix" => {
                if let Some(ref fname) = rule.field_name {
                    if let Some(val) = lookup_field_ci(data_map, fname.trim()) {
                        let matches_expected = match rule.field_value.as_deref() {
                            Some(exp) if !exp.trim().is_empty() => field_matches_value(&val, exp),
                            _ => true,
                        };
                        if matches_expected {
                            let prefix = rule.field_tag_prefix.as_deref().unwrap_or("");
                            for part in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                                let formatted = format!("{prefix}{part}");
                                if !formatted.trim().is_empty() {
                                    tags.insert(formatted.trim().to_string());
                                }
                            }
                        }
                    }
                }
            }
            "has_gclid" => {
                if lookup_attr_value(attribution, data_map, "gclid").is_some() {
                    tags.insert(if rule_tag.is_empty() {
                        "GCLID aanwezig".to_string()
                    } else {
                        rule_tag.to_string()
                    });
                }
            }
            "has_fbclid" => {
                if lookup_attr_value(attribution, data_map, "fbclid").is_some() {
                    tags.insert(if rule_tag.is_empty() {
                        "FBCLID aanwezig".to_string()
                    } else {
                        rule_tag.to_string()
                    });
                }
            }
            "lead_score" => {
                if let Some(score) = lead_score {
                    let rendered = if rule_tag.is_empty() {
                        format!("Lead Score: {score}")
                    } else {
                        rule_tag.replace("{score}", &score.to_string())
                    };
                    if !rendered.trim().is_empty() {
                        tags.insert(rendered.trim().to_string());
                    }
                }
            }
            "attribution_channel" => {
                if let Some(ch) = lookup_attr_value(attribution, data_map, "attribution_channel") {
                    let rendered = if rule_tag.is_empty() {
                        format!("Bron: {ch}")
                    } else {
                        rule_tag.replace("{channel}", &ch)
                    };
                    if !rendered.trim().is_empty() {
                        tags.insert(rendered.trim().to_string());
                    }
                }
            }
            "utm_campaign" => {
                if let Some(camp) = lookup_attr_value(attribution, data_map, "utm_campaign") {
                    let rendered = if rule_tag.is_empty() {
                        format!("Campagne: {camp}")
                    } else {
                        rule_tag
                            .replace("{utm_campaign}", &camp)
                            .replace("{campaign}", &camp)
                    };
                    if !rendered.trim().is_empty() {
                        tags.insert(rendered.trim().to_string());
                    }
                }
            }
            _ => {
                // Infer rule behavior from populated fields when `rule_type` is omitted or `"field_value"`
                if let Some(ref target_slug) = rule.source_page_slug {
                    let clean_slug = target_slug.trim().trim_matches('/').to_ascii_lowercase();
                    if !clean_slug.is_empty()
                        && (page_slug == clean_slug
                            || page_slug.ends_with(&format!("/{clean_slug}"))
                            || page_slug.split('/').any(|seg| seg == clean_slug))
                        && !rule_tag.is_empty()
                    {
                        tags.insert(rule_tag.to_string());
                    }
                } else if let Some(ref prefix) = rule.field_tag_prefix {
                    if let Some(ref fname) = rule.field_name {
                        if let Some(val) = lookup_field_ci(data_map, fname.trim()) {
                            let matches_expected = match rule.field_value.as_deref() {
                                Some(exp) if !exp.trim().is_empty() => {
                                    field_matches_value(&val, exp)
                                }
                                _ => true,
                            };
                            if matches_expected {
                                for part in val.split(',').map(str::trim).filter(|s| !s.is_empty())
                                {
                                    let formatted = format!("{prefix}{part}");
                                    if !formatted.trim().is_empty() {
                                        tags.insert(formatted.trim().to_string());
                                    }
                                }
                            }
                        }
                    }
                } else if let Some(ref fname) = rule.field_name {
                    if let Some(val) = lookup_field_ci(data_map, fname.trim()) {
                        let matches_expected = match rule.field_value.as_deref() {
                            Some(exp) if !exp.trim().is_empty() => field_matches_value(&val, exp),
                            _ => true,
                        };
                        if matches_expected && !rule_tag.is_empty() {
                            tags.insert(rule_tag.to_string());
                        }
                    }
                } else if !rule_tag.is_empty() {
                    tags.insert(rule_tag.to_string());
                }
            }
        }
    }

    if !tags.is_empty() {
        payload.insert(
            "tags".to_string(),
            Value::Array(tags.into_iter().map(Value::String).collect()),
        );
    }

    // 4. Custom Fields (`{ "key": k, "field_value": v }` and `{ "id": id, "value": v }`)
    let mut custom_fields: Vec<Value> = Vec::new();
    for field in form_fields {
        let cf_key = field.ghl_custom_field_key.trim();
        let cf_id = field.ghl_custom_field_id.trim();
        if cf_key.is_empty() && cf_id.is_empty() {
            continue;
        }
        let val_opt = if field.field_type == "dual_range" {
            let min_v = lookup_field_ci(data_map, &field.name);
            let max_v = field
                .max_name
                .as_deref()
                .and_then(|mn| lookup_field_ci(data_map, mn));
            match (min_v, max_v) {
                (Some(a), Some(b)) => Some(format!("{a} - {b}")),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            }
        } else {
            lookup_field_ci(data_map, &field.name)
        };

        if let Some(val_str) = val_opt {
            if !cf_key.is_empty() {
                custom_fields.push(serde_json::json!({
                    "key": cf_key,
                    "field_value": val_str,
                }));
            }
            if !cf_id.is_empty() {
                custom_fields.push(serde_json::json!({
                    "id": cf_id,
                    "value": val_str,
                }));
            }
        }
    }

    // Attribution & lead_score custom field mappings (deterministic sorted order)
    let mut attr_keys: Vec<&String> = form_settings.ghl_attribution_field_map.keys().collect();
    attr_keys.sort();
    for attr_key in attr_keys {
        let Some(target) = form_settings.ghl_attribution_field_map.get(attr_key) else {
            continue;
        };
        let clean_target = target.trim();
        if clean_target.is_empty() {
            continue;
        }
        let clean_attr = attr_key.trim().trim_start_matches('_');
        let resolved_val = if clean_attr.eq_ignore_ascii_case("lead_score") {
            lead_score.map(|s| s.to_string())
        } else {
            lookup_attr_value(attribution, data_map, clean_attr)
        };

        if let Some(val_str) = resolved_val {
            if let Some(cf_id) = clean_target.strip_prefix("id:") {
                let id_trimmed = cf_id.trim();
                if !id_trimmed.is_empty() {
                    custom_fields.push(serde_json::json!({
                        "id": id_trimmed,
                        "value": val_str,
                    }));
                }
            } else if let Some(cf_key) = clean_target.strip_prefix("key:") {
                let key_trimmed = cf_key.trim();
                if !key_trimmed.is_empty() {
                    custom_fields.push(serde_json::json!({
                        "key": key_trimmed,
                        "field_value": val_str,
                    }));
                }
            } else {
                custom_fields.push(serde_json::json!({
                    "key": clean_target,
                    "field_value": val_str,
                }));
            }
        }
    }

    if !custom_fields.is_empty() {
        payload.insert("customFields".to_string(), Value::Array(custom_fields));
    }

    // 5. Native LeadConnector v2 `attributionSource` (enabled by default; safely stripped on 400/422 fallback)
    if form_settings.ghl_send_attribution_source {
        if let Some(attr_source) = build_ghl_attribution_source(attribution, data_map, source_url) {
            payload.insert("attributionSource".to_string(), attr_source);
        }
    }

    Value::Object(payload)
}

/// Builds a LeadConnector v2 `attributionSource` object from captured attribution metadata
/// and submission URL. Returns `None` when neither attribution signals nor a non-empty URL
/// are available so empty objects are never sent.
pub fn build_ghl_attribution_source(
    attribution: &Map<String, Value>,
    data_map: &Map<String, Value>,
    source_url: &str,
) -> Option<Value> {
    let mut attr_src = Map::new();

    // Prefer full landing URL (typically `https://...` with UTMs/click IDs), then an absolute
    // request `source_url`, then captured `_source_url`, then any non-empty `source_url`.
    let trimmed_source = source_url.trim();
    let abs_source =
        if trimmed_source.starts_with("https://") || trimmed_source.starts_with("http://") {
            Some(trimmed_source.to_string())
        } else {
            None
        };
    let fallback_source = if trimmed_source.is_empty() {
        None
    } else {
        Some(trimmed_source.to_string())
    };
    let resolved_url = lookup_attr_value(attribution, data_map, "landing_url")
        .or(abs_source)
        .or_else(|| lookup_attr_value(attribution, data_map, "source_url"))
        .or(fallback_source);
    if let Some(u) = resolved_url {
        attr_src.insert("url".to_string(), Value::String(u));
    }

    if let Some(v) = lookup_attr_value(attribution, data_map, "utm_source") {
        attr_src.insert("utmSource".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "utm_medium") {
        attr_src.insert("utmMedium".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "utm_campaign") {
        // LeadConnector v2 documents `campaign` in `AttributionSource` while integrations also
        // read `utmCampaign`; populate both when `utm_campaign` is captured.
        attr_src.insert("campaign".to_string(), Value::String(v.clone()));
        attr_src.insert("utmCampaign".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "utm_content") {
        attr_src.insert("utmContent".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "utm_term") {
        attr_src.insert("utmTerm".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "gclid") {
        attr_src.insert("gclid".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "fbclid") {
        attr_src.insert("fbclid".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "msclkid") {
        // LeadConnector v2 `AttributionSource` schema spells Microsoft Click ID as `msclikid`.
        attr_src.insert("msclikid".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "referrer") {
        attr_src.insert("referrer".to_string(), Value::String(v));
    }
    if let Some(v) = lookup_attr_value(attribution, data_map, "attribution_channel") {
        attr_src.insert("sessionSource".to_string(), Value::String(v));
    }

    if attr_src.is_empty() {
        None
    } else {
        Some(Value::Object(attr_src))
    }
}

/// Returns a clone of `full_payload` with only `attributionSource` removed, or `None`
/// if `attributionSource` is not present.
fn build_payload_without_attribution_source(full_payload: &Value) -> Option<Value> {
    let obj = full_payload.as_object()?;
    if !obj.contains_key("attributionSource") {
        return None;
    }
    let mut stripped = obj.clone();
    stripped.remove("attributionSource");
    Some(Value::Object(stripped))
}

/// Detects whether a GHL `400`/`422` validation response specifically rejected the
/// `attributionSource` object or one of its properties.
fn is_attribution_source_rejection(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("attributionsource")
        || lower.contains("attribution_source")
        || lower.contains("utmsource")
        || lower.contains("utmmedium")
        || lower.contains("utmcampaign")
        || lower.contains("utmcontent")
        || lower.contains("utmterm")
        || lower.contains("sessionsource")
        || lower.contains("msclikid")
}

/// Strips `customFields`, `attributionSource`, and non-minimal properties for automatic
/// `400`/`422` fallback, returning `(minimal_payload, dropped_custom_fields)`.
pub fn build_minimal_fallback_payload(full_payload: &Value) -> (Value, Vec<Value>) {
    let mut minimal = Map::new();
    let mut dropped = Vec::new();
    if let Some(obj) = full_payload.as_object() {
        for &k in GHL_MINIMAL_FALLBACK_KEYS {
            if let Some(v) = obj.get(k) {
                minimal.insert(k.to_string(), v.clone());
            }
        }
        if let Some(Value::Array(cfs)) = obj.get("customFields") {
            dropped = cfs.clone();
        }
    }
    (Value::Object(minimal), dropped)
}

/// Formats the structured CRM note body (`POST /contacts/{contact_id}/notes`),
/// including timestamp, source page, form title, `lead_score`, attribution block,
/// all submitted fields, and any `customFields` dropped on 400/422 minimal fallback.
pub fn build_ghl_note_body(ctx: &GhlNoteContext, dropped_custom_fields: &[Value]) -> String {
    let mut body = if !ctx.note_template.trim().is_empty() {
        let mut out = ctx
            .note_template
            .replace("{{form_title}}", &ctx.form_title)
            .replace("{{entry_id}}", &ctx.entry_id.to_string())
            .replace("{{source_url}}", &ctx.source_url)
            .replace("{{submitted_at}}", &ctx.submitted_at)
            .replace(
                "{{lead_score}}",
                &ctx.lead_score.map(|s| s.to_string()).unwrap_or_default(),
            );
        for (k, v) in &ctx.submitted_fields {
            let ph = format!("{{{{{k}}}}}");
            out = out.replace(&ph, &value_to_trimmed_string(v));
        }
        for (k, v) in &ctx.attribution {
            let ph = format!("{{{{{k}}}}}");
            out = out.replace(&ph, &value_to_trimmed_string(v));
        }
        out
    } else {
        let mut lines = Vec::new();
        lines.push(format!(
            "Daypress Lead — {} (Entry #{})",
            ctx.form_title, ctx.entry_id
        ));
        lines.push(format!("Tijdstip: {}", ctx.submitted_at));
        if !ctx.source_url.trim().is_empty() {
            lines.push(format!("Bronpagina: {}", ctx.source_url.trim()));
        }
        if let Some(score) = ctx.lead_score {
            lines.push(format!("Lead Score: {score}"));
        }

        if !ctx.attribution.is_empty() {
            lines.push(String::new());
            lines.push("Attributie:".to_string());
            for (k, v) in &ctx.attribution {
                let s = value_to_trimmed_string(v);
                if !s.is_empty() {
                    lines.push(format!("- {k}: {s}"));
                }
            }
        }

        lines.push(String::new());
        lines.push("Ingevulde velden:".to_string());
        for (k, v) in &ctx.submitted_fields {
            if k.starts_with("_np_") || k.starts_with("_dp_") {
                continue;
            }
            let s = value_to_trimmed_string(v);
            if !s.is_empty() {
                lines.push(format!("- {k}: {s}"));
            }
        }
        lines.join("\n")
    };

    if !dropped_custom_fields.is_empty() {
        body.push_str("\n\nFallback Custom Fields (overgeslagen bij 400/422 upsert):\n");
        for item in dropped_custom_fields {
            let label = item
                .get("key")
                .or_else(|| item.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("field");
            let val = item
                .get("field_value")
                .or_else(|| item.get("value"))
                .map(value_to_trimmed_string)
                .unwrap_or_default();
            body.push_str(&format!("- {label}: {val}\n"));
        }
    }

    body
}

fn extract_contact_id(resp_json: &Value) -> Option<String> {
    resp_json
        .get("contact")
        .and_then(|c| c.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| resp_json.get("id").and_then(|v| v.as_str()))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn is_transient_http_status(status: u16) -> bool {
    status == 429 || status >= 500
}

enum HttpPostOutcome {
    Success { status: u16, json: Value },
    HttpError { status: u16, body: String },
    NetworkError(String),
}

async fn post_ghl_json(
    client: &reqwest::Client,
    url: &str,
    api_token: &str,
    api_version: &str,
    payload: &Value,
) -> HttpPostOutcome {
    let resp = client
        .post(url)
        .header("Authorization", format!("Bearer {api_token}"))
        .header("Version", api_version)
        .header("Content-Type", "application/json")
        .json(payload)
        .send()
        .await;

    match resp {
        Ok(r) => {
            let status = r.status().as_u16();
            let text = r.text().await.unwrap_or_default();
            if (200..300).contains(&status) {
                let json = serde_json::from_str(&text).unwrap_or(Value::Null);
                HttpPostOutcome::Success { status, json }
            } else {
                let snippet: String = text.chars().take(500).collect();
                HttpPostOutcome::HttpError {
                    status,
                    body: snippet,
                }
            }
        }
        Err(e) => {
            let msg: String = e.to_string().chars().take(500).collect();
            HttpPostOutcome::NetworkError(msg)
        }
    }
}

/// Deletes a LeadConnector v2 contact (`DELETE /contacts/{contact_id}`) using the tenant's
/// stored encrypted `ghl_api_token` (or form-scoped override). Never exposes secret values.
pub async fn delete_ghl_contact(
    db: &Database,
    form_id: i64,
    contact_id: &str,
    opts: GhlClientOptions,
) -> Result<(bool, Option<u16>, Option<String>), AppError> {
    let cid = contact_id.trim();
    if cid.is_empty()
        || !cid
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::BadRequest("Invalid CRM contact_id".to_string()));
    }
    let form_settings = db
        .get_form(form_id)?
        .and_then(|f| serde_json::from_str::<FormSettings>(&f.settings_json).ok())
        .unwrap_or_default();
    let api_token_opt = db
        .get_secret_or_form_override("ghl_api_token", form_id)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let Some(api_token) = api_token_opt else {
        return Ok((
            false,
            None,
            Some("ghl_api_token not configured".to_string()),
        ));
    };
    let base_url = resolve_ghl_base_url(&form_settings, opts)?;
    let client = build_ghl_http_client(opts)?;
    let api_version = if form_settings.ghl_api_version.trim().is_empty() {
        DEFAULT_GHL_API_VERSION
    } else {
        form_settings.ghl_api_version.trim()
    };
    let url = format!("{base_url}/contacts/{cid}");
    match client
        .delete(&url)
        .header("Authorization", format!("Bearer {api_token}"))
        .header("Version", api_version)
        .send()
        .await
    {
        Ok(r) => {
            let status = r.status().as_u16();
            if (200..300).contains(&status) || status == 404 {
                Ok((true, Some(status), None))
            } else {
                let text = r.text().await.unwrap_or_default();
                let snippet: String = text.chars().take(300).collect();
                Ok((false, Some(status), Some(snippet)))
            }
        }
        Err(e) => {
            let msg: String = e.to_string().chars().take(300).collect();
            Ok((false, None, Some(msg)))
        }
    }
}

enum UpsertAttemptResult {
    Succeeded {
        status: u16,
        contact_id: Option<String>,
        used_minimal_fallback: bool,
        dropped_custom_fields: Vec<Value>,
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

async fn send_upsert_with_fallback(
    client: &reqwest::Client,
    base_url: &str,
    api_token: &str,
    api_version: &str,
    full_payload: &Value,
) -> UpsertAttemptResult {
    let upsert_url = format!("{base_url}/contacts/upsert");
    match post_ghl_json(client, &upsert_url, api_token, api_version, full_payload).await {
        HttpPostOutcome::Success { status, json } => UpsertAttemptResult::Succeeded {
            status,
            contact_id: extract_contact_id(&json),
            used_minimal_fallback: false,
            dropped_custom_fields: Vec::new(),
        },
        HttpPostOutcome::HttpError { status, body } if status == 400 || status == 422 => {
            // Tier 1 surgical fallback: if GHL rejected `attributionSource` specifically,
            // strip ONLY `attributionSource` first so `customFields` and all standard fields
            // (`companyName`, `city`, `postalCode`, etc.) are preserved intact.
            if is_attribution_source_rejection(&body) {
                if let Some(without_attr) = build_payload_without_attribution_source(full_payload) {
                    tracing::warn!(
                        http_status = status,
                        "GHL upsert rejected attributionSource; retrying without attributionSource while preserving customFields"
                    );
                    match post_ghl_json(client, &upsert_url, api_token, api_version, &without_attr)
                        .await
                    {
                        HttpPostOutcome::Success {
                            status: retry_status,
                            json,
                        } => {
                            return UpsertAttemptResult::Succeeded {
                                status: retry_status,
                                contact_id: extract_contact_id(&json),
                                used_minimal_fallback: false,
                                dropped_custom_fields: Vec::new(),
                            };
                        }
                        HttpPostOutcome::HttpError {
                            status: retry_status,
                            body: retry_body,
                        } if retry_status == 400 || retry_status == 422 => {
                            tracing::warn!(
                                http_status = retry_status,
                                body = %retry_body,
                                "GHL upsert without attributionSource also returned 400/422; falling back to minimal payload"
                            );
                        }
                        HttpPostOutcome::HttpError {
                            status: retry_status,
                            body: retry_body,
                        } => {
                            let msg = format!(
                                "GHL upsert retry without attributionSource HTTP {retry_status}: {retry_body}"
                            );
                            return if is_transient_http_status(retry_status) {
                                UpsertAttemptResult::TransientFailure {
                                    http_status: Some(retry_status as i64),
                                    error: msg,
                                }
                            } else {
                                UpsertAttemptResult::PermanentFailure {
                                    http_status: Some(retry_status as i64),
                                    error: msg,
                                }
                            };
                        }
                        HttpPostOutcome::NetworkError(e) => {
                            return UpsertAttemptResult::TransientFailure {
                                http_status: None,
                                error: format!(
                                    "GHL upsert retry without attributionSource network error: {e}"
                                ),
                            };
                        }
                    }
                }
            }

            // Tier 2 minimal fallback: omits `customFields`, `attributionSource`, and non-minimal fields.
            let (minimal_payload, dropped) = build_minimal_fallback_payload(full_payload);
            match post_ghl_json(
                client,
                &upsert_url,
                api_token,
                api_version,
                &minimal_payload,
            )
            .await
            {
                HttpPostOutcome::Success {
                    status: fb_status,
                    json,
                } => UpsertAttemptResult::Succeeded {
                    status: fb_status,
                    contact_id: extract_contact_id(&json),
                    used_minimal_fallback: true,
                    dropped_custom_fields: dropped,
                },
                HttpPostOutcome::HttpError {
                    status: fb_status,
                    body: fb_body,
                } => {
                    let msg = format!("GHL upsert fallback HTTP {fb_status}: {fb_body}");
                    if is_transient_http_status(fb_status) {
                        UpsertAttemptResult::TransientFailure {
                            http_status: Some(fb_status as i64),
                            error: msg,
                        }
                    } else {
                        UpsertAttemptResult::PermanentFailure {
                            http_status: Some(fb_status as i64),
                            error: msg,
                        }
                    }
                }
                HttpPostOutcome::NetworkError(e) => UpsertAttemptResult::TransientFailure {
                    http_status: None,
                    error: format!("GHL upsert fallback network error: {e}"),
                },
            }
        }
        HttpPostOutcome::HttpError { status, body } => {
            let msg = format!("GHL upsert HTTP {status}: {body}");
            if is_transient_http_status(status) {
                UpsertAttemptResult::TransientFailure {
                    http_status: Some(status as i64),
                    error: msg,
                }
            } else {
                UpsertAttemptResult::PermanentFailure {
                    http_status: Some(status as i64),
                    error: msg,
                }
            }
        }
        HttpPostOutcome::NetworkError(e) => UpsertAttemptResult::TransientFailure {
            http_status: None,
            error: format!("GHL upsert network error: {e}"),
        },
    }
}

/// Immediately dispatches (or dry-runs, or enqueues on transient failure) a GoHighLevel
/// contact upsert + follow-up note for a committed form entry.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_ghl_job_with_options(
    db: &Database,
    form_rec: &DaypressForm,
    form_fields: &[FormFieldSchema],
    form_settings: &FormSettings,
    entry_id: i64,
    data_map: &Map<String, Value>,
    attribution: &Map<String, Value>,
    lead_score: Option<i64>,
    source_url: &str,
    opts: GhlClientOptions,
) -> Result<GhlSyncOutcome, AppError> {
    let location_id_opt = db
        .get_secret_or_form_override("ghl_location_id", form_rec.id)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let api_token_opt = db
        .get_secret_or_form_override("ghl_api_token", form_rec.id)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let location_id_for_payload = location_id_opt.clone().unwrap_or_default();
    let upsert_payload = build_ghl_upsert_payload(
        &location_id_for_payload,
        form_rec,
        form_fields,
        form_settings,
        data_map,
        attribution,
        lead_score,
        source_url,
    );
    let note_context = GhlNoteContext {
        form_id: form_rec.id,
        form_title: form_rec.title.clone(),
        entry_id,
        source_url: source_url.to_string(),
        lead_score,
        attribution: attribution.clone(),
        submitted_fields: data_map.clone(),
        note_template: form_settings.ghl_note_template.clone(),
        submitted_at: Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string(),
    };

    if form_settings.ghl_dry_run {
        let note_body = build_ghl_note_body(&note_context, &[]);
        let note_payload = serde_json::json!({ "body": note_body });
        let inspection_payload = serde_json::json!({
            "upsert": upsert_payload,
            "note": note_payload,
        });
        let inspection_str =
            serde_json::to_string(&inspection_payload).unwrap_or_else(|_| "{}".to_string());
        db.enqueue_crm_sync_job(
            "gohighlevel",
            entry_id,
            form_rec.id,
            "upsert_contact",
            &inspection_str,
            None,
            true,
            Some("succeeded"),
            1,
            Some(200),
            None,
            0,
        )?;
        db.update_form_entry_crm_status(entry_id, "dry_run", None, None)?;
        return Ok(GhlSyncOutcome {
            crm_status: "dry_run".to_string(),
            contact_id: None,
            error: None,
            dry_run_upsert_payload: Some(upsert_payload),
            dry_run_note_payload: Some(note_payload),
            used_minimal_fallback: false,
            dropped_custom_fields: Vec::new(),
        });
    }

    let (Some(location_id), Some(api_token)) = (location_id_opt, api_token_opt) else {
        let msg = "GHL credentials (ghl_location_id / ghl_api_token) are not configured.";
        let _ = db.update_form_entry_crm_status(entry_id, "failed", None, Some(msg));
        return Ok(GhlSyncOutcome {
            crm_status: "failed".to_string(),
            contact_id: None,
            error: Some(msg.to_string()),
            dry_run_upsert_payload: None,
            dry_run_note_payload: None,
            used_minimal_fallback: false,
            dropped_custom_fields: Vec::new(),
        });
    };
    let _ = location_id;

    let base_url = match resolve_ghl_base_url(form_settings, opts) {
        Ok(u) => u,
        Err(e) => {
            let msg = e.to_string();
            let _ = db.update_form_entry_crm_status(entry_id, "failed", None, Some(&msg));
            return Ok(GhlSyncOutcome {
                crm_status: "failed".to_string(),
                contact_id: None,
                error: Some(msg),
                dry_run_upsert_payload: None,
                dry_run_note_payload: None,
                used_minimal_fallback: false,
                dropped_custom_fields: Vec::new(),
            });
        }
    };

    let client = build_ghl_http_client(opts)?;
    let api_version = if form_settings.ghl_api_version.trim().is_empty() {
        DEFAULT_GHL_API_VERSION
    } else {
        form_settings.ghl_api_version.trim()
    };

    match send_upsert_with_fallback(&client, &base_url, &api_token, api_version, &upsert_payload)
        .await
    {
        UpsertAttemptResult::Succeeded {
            contact_id,
            used_minimal_fallback,
            dropped_custom_fields,
            ..
        } => {
            let note_body = build_ghl_note_body(&note_context, &dropped_custom_fields);
            let note_payload = serde_json::json!({ "body": note_body });
            if let Some(ref cid) = contact_id {
                let note_url = format!("{base_url}/contacts/{cid}/notes");
                match post_ghl_json(&client, &note_url, &api_token, api_version, &note_payload)
                    .await
                {
                    HttpPostOutcome::Success { .. } => {
                        db.update_form_entry_crm_status(entry_id, "synced", Some(cid), None)?;
                        return Ok(GhlSyncOutcome {
                            crm_status: "synced".to_string(),
                            contact_id,
                            error: None,
                            dry_run_upsert_payload: None,
                            dry_run_note_payload: None,
                            used_minimal_fallback,
                            dropped_custom_fields,
                        });
                    }
                    HttpPostOutcome::HttpError { status, body }
                        if is_transient_http_status(status) =>
                    {
                        let err = format!("GHL note HTTP {status}: {body}");
                        let note_str = serde_json::to_string(&note_payload)
                            .unwrap_or_else(|_| "{}".to_string());
                        let _ = db.enqueue_crm_sync_job(
                            "gohighlevel",
                            entry_id,
                            form_rec.id,
                            "create_note",
                            &note_str,
                            Some(cid),
                            false,
                            Some("pending"),
                            1,
                            Some(status as i64),
                            Some(&err),
                            30,
                        );
                        let _ = db.update_form_entry_crm_status(
                            entry_id,
                            "queued",
                            Some(cid),
                            Some(&err),
                        );
                        return Ok(GhlSyncOutcome {
                            crm_status: "queued".to_string(),
                            contact_id,
                            error: Some(err),
                            dry_run_upsert_payload: None,
                            dry_run_note_payload: None,
                            used_minimal_fallback,
                            dropped_custom_fields,
                        });
                    }
                    HttpPostOutcome::NetworkError(e) => {
                        let err = format!("GHL note network error: {e}");
                        let note_str = serde_json::to_string(&note_payload)
                            .unwrap_or_else(|_| "{}".to_string());
                        let _ = db.enqueue_crm_sync_job(
                            "gohighlevel",
                            entry_id,
                            form_rec.id,
                            "create_note",
                            &note_str,
                            Some(cid),
                            false,
                            Some("pending"),
                            1,
                            None,
                            Some(&err),
                            30,
                        );
                        let _ = db.update_form_entry_crm_status(
                            entry_id,
                            "queued",
                            Some(cid),
                            Some(&err),
                        );
                        return Ok(GhlSyncOutcome {
                            crm_status: "queued".to_string(),
                            contact_id,
                            error: Some(err),
                            dry_run_upsert_payload: None,
                            dry_run_note_payload: None,
                            used_minimal_fallback,
                            dropped_custom_fields,
                        });
                    }
                    HttpPostOutcome::HttpError { status, body } => {
                        let err = format!("GHL note HTTP {status}: {body}");
                        let _ = db.update_form_entry_crm_status(
                            entry_id,
                            "synced",
                            Some(cid),
                            Some(&err),
                        );
                        return Ok(GhlSyncOutcome {
                            crm_status: "synced".to_string(),
                            contact_id,
                            error: Some(err),
                            dry_run_upsert_payload: None,
                            dry_run_note_payload: None,
                            used_minimal_fallback,
                            dropped_custom_fields,
                        });
                    }
                }
            }
            db.update_form_entry_crm_status(entry_id, "synced", contact_id.as_deref(), None)?;
            Ok(GhlSyncOutcome {
                crm_status: "synced".to_string(),
                contact_id,
                error: None,
                dry_run_upsert_payload: None,
                dry_run_note_payload: None,
                used_minimal_fallback,
                dropped_custom_fields,
            })
        }
        UpsertAttemptResult::TransientFailure { http_status, error } => {
            let queued = GhlQueuedUpsertPayload {
                upsert_payload,
                note_context,
            };
            let queued_json = serde_json::to_string(&queued).unwrap_or_else(|_| "{}".to_string());
            let _ = db.enqueue_crm_sync_job(
                "gohighlevel",
                entry_id,
                form_rec.id,
                "upsert_contact",
                &queued_json,
                None,
                false,
                Some("pending"),
                1,
                http_status,
                Some(&error),
                30,
            );
            let _ = db.update_form_entry_crm_status(entry_id, "queued", None, Some(&error));
            Ok(GhlSyncOutcome {
                crm_status: "queued".to_string(),
                contact_id: None,
                error: Some(error),
                dry_run_upsert_payload: None,
                dry_run_note_payload: None,
                used_minimal_fallback: false,
                dropped_custom_fields: Vec::new(),
            })
        }
        UpsertAttemptResult::PermanentFailure { error, .. } => {
            let _ = db.update_form_entry_crm_status(entry_id, "failed", None, Some(&error));
            Ok(GhlSyncOutcome {
                crm_status: "failed".to_string(),
                contact_id: None,
                error: Some(error),
                dry_run_upsert_payload: None,
                dry_run_note_payload: None,
                used_minimal_fallback: false,
                dropped_custom_fields: Vec::new(),
            })
        }
    }
}

/// Executes a single queued CRM sync job from `daypress_crm_sync_queue`.
pub async fn execute_queued_ghl_job(db: &Database, job: &CrmSyncJob, opts: GhlClientOptions) {
    let form_rec_opt = db.get_form(job.form_id).ok().flatten();
    let form_settings: FormSettings = form_rec_opt
        .as_ref()
        .and_then(|f| serde_json::from_str(&f.settings_json).ok())
        .unwrap_or_default();

    let api_token_opt = db
        .get_secret_or_form_override("ghl_api_token", job.form_id)
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let Some(api_token) = api_token_opt else {
        let err = "GHL api token missing during retry execution.";
        let _ = db.mark_crm_sync_job_failed_or_retry(job.id, None, err, true);
        let _ = db.update_form_entry_crm_status(job.entry_id, "failed", None, Some(err));
        return;
    };

    let base_url = match resolve_ghl_base_url(&form_settings, opts) {
        Ok(u) => u,
        Err(e) => {
            let err = e.to_string();
            let _ = db.mark_crm_sync_job_failed_or_retry(job.id, None, &err, true);
            let _ = db.update_form_entry_crm_status(job.entry_id, "failed", None, Some(&err));
            return;
        }
    };
    let client = match build_ghl_http_client(opts) {
        Ok(c) => c,
        Err(e) => {
            let err = e.to_string();
            let new_st = db
                .mark_crm_sync_job_failed_or_retry(job.id, None, &err, false)
                .unwrap_or_else(|_| "pending".to_string());
            let entry_st = if new_st == "dead_letter" {
                "failed"
            } else {
                "queued"
            };
            let _ = db.update_form_entry_crm_status(job.entry_id, entry_st, None, Some(&err));
            return;
        }
    };
    let api_version = if form_settings.ghl_api_version.trim().is_empty() {
        DEFAULT_GHL_API_VERSION
    } else {
        form_settings.ghl_api_version.trim()
    };

    match job.action.as_str() {
        "create_note" => {
            let Some(ref cid) = job.contact_id else {
                let err = "Missing contact_id for create_note job";
                let _ = db.mark_crm_sync_job_failed_or_retry(job.id, None, err, true);
                let _ = db.update_form_entry_crm_status(job.entry_id, "failed", None, Some(err));
                return;
            };
            let payload: Value = serde_json::from_str(&job.payload_json)
                .unwrap_or_else(|_| serde_json::json!({ "body": job.payload_json }));
            let note_url = format!("{base_url}/contacts/{cid}/notes");
            match post_ghl_json(&client, &note_url, &api_token, api_version, &payload).await {
                HttpPostOutcome::Success { status, .. } => {
                    let _ = db.mark_crm_sync_job_succeeded(job.id, Some(cid), Some(status as i64));
                    let _ =
                        db.update_form_entry_crm_status(job.entry_id, "synced", Some(cid), None);
                }
                HttpPostOutcome::HttpError { status, body } => {
                    let err = format!("GHL note HTTP {status}: {body}");
                    let non_retry = !is_transient_http_status(status);
                    let new_st = db
                        .mark_crm_sync_job_failed_or_retry(
                            job.id,
                            Some(status as i64),
                            &err,
                            non_retry,
                        )
                        .unwrap_or_else(|_| "dead_letter".to_string());
                    let entry_st = if new_st == "dead_letter" {
                        "failed"
                    } else {
                        "queued"
                    };
                    let _ = db.update_form_entry_crm_status(
                        job.entry_id,
                        entry_st,
                        Some(cid),
                        Some(&err),
                    );
                }
                HttpPostOutcome::NetworkError(e) => {
                    let err = format!("GHL note network error: {e}");
                    let new_st = db
                        .mark_crm_sync_job_failed_or_retry(job.id, None, &err, false)
                        .unwrap_or_else(|_| "pending".to_string());
                    let entry_st = if new_st == "dead_letter" {
                        "failed"
                    } else {
                        "queued"
                    };
                    let _ = db.update_form_entry_crm_status(
                        job.entry_id,
                        entry_st,
                        Some(cid),
                        Some(&err),
                    );
                }
            }
        }
        _ => {
            let queued: GhlQueuedUpsertPayload = match serde_json::from_str(&job.payload_json) {
                Ok(q) => q,
                Err(e) => {
                    let err = format!("Invalid queued GHL upsert payload: {e}");
                    let _ = db.mark_crm_sync_job_failed_or_retry(job.id, None, &err, true);
                    let _ =
                        db.update_form_entry_crm_status(job.entry_id, "failed", None, Some(&err));
                    return;
                }
            };

            // Refresh locationId if it was configured later
            let mut upsert_payload = queued.upsert_payload;
            if let Ok(Some(loc)) = db.get_secret_or_form_override("ghl_location_id", job.form_id) {
                if !loc.trim().is_empty() {
                    if let Some(obj) = upsert_payload.as_object_mut() {
                        obj.insert(
                            "locationId".to_string(),
                            Value::String(loc.trim().to_string()),
                        );
                    }
                }
            }

            match send_upsert_with_fallback(
                &client,
                &base_url,
                &api_token,
                api_version,
                &upsert_payload,
            )
            .await
            {
                UpsertAttemptResult::Succeeded {
                    status,
                    contact_id,
                    dropped_custom_fields,
                    ..
                } => {
                    let _ = db.mark_crm_sync_job_succeeded(
                        job.id,
                        contact_id.as_deref(),
                        Some(status as i64),
                    );
                    if let Some(ref cid) = contact_id {
                        let note_body =
                            build_ghl_note_body(&queued.note_context, &dropped_custom_fields);
                        let note_payload = serde_json::json!({ "body": note_body });
                        let note_url = format!("{base_url}/contacts/{cid}/notes");
                        match post_ghl_json(
                            &client,
                            &note_url,
                            &api_token,
                            api_version,
                            &note_payload,
                        )
                        .await
                        {
                            HttpPostOutcome::Success { .. } => {
                                let _ = db.update_form_entry_crm_status(
                                    job.entry_id,
                                    "synced",
                                    Some(cid),
                                    None,
                                );
                            }
                            HttpPostOutcome::HttpError { status, body }
                                if is_transient_http_status(status) =>
                            {
                                let err = format!("GHL note HTTP {status}: {body}");
                                let note_str = serde_json::to_string(&note_payload)
                                    .unwrap_or_else(|_| "{}".to_string());
                                let _ = db.enqueue_crm_sync_job(
                                    "gohighlevel",
                                    job.entry_id,
                                    job.form_id,
                                    "create_note",
                                    &note_str,
                                    Some(cid),
                                    false,
                                    Some("pending"),
                                    0,
                                    Some(status as i64),
                                    Some(&err),
                                    30,
                                );
                                let _ = db.update_form_entry_crm_status(
                                    job.entry_id,
                                    "queued",
                                    Some(cid),
                                    Some(&err),
                                );
                            }
                            HttpPostOutcome::NetworkError(e) => {
                                let err = format!("GHL note network error: {e}");
                                let note_str = serde_json::to_string(&note_payload)
                                    .unwrap_or_else(|_| "{}".to_string());
                                let _ = db.enqueue_crm_sync_job(
                                    "gohighlevel",
                                    job.entry_id,
                                    job.form_id,
                                    "create_note",
                                    &note_str,
                                    Some(cid),
                                    false,
                                    Some("pending"),
                                    0,
                                    None,
                                    Some(&err),
                                    30,
                                );
                                let _ = db.update_form_entry_crm_status(
                                    job.entry_id,
                                    "queued",
                                    Some(cid),
                                    Some(&err),
                                );
                            }
                            HttpPostOutcome::HttpError { status, body } => {
                                let err = format!("GHL note HTTP {status}: {body}");
                                let _ = db.update_form_entry_crm_status(
                                    job.entry_id,
                                    "synced",
                                    Some(cid),
                                    Some(&err),
                                );
                            }
                        }
                    } else {
                        let _ = db.update_form_entry_crm_status(job.entry_id, "synced", None, None);
                    }
                }
                UpsertAttemptResult::TransientFailure { http_status, error } => {
                    let new_st = db
                        .mark_crm_sync_job_failed_or_retry(job.id, http_status, &error, false)
                        .unwrap_or_else(|_| "pending".to_string());
                    let entry_st = if new_st == "dead_letter" {
                        "failed"
                    } else {
                        "queued"
                    };
                    let _ =
                        db.update_form_entry_crm_status(job.entry_id, entry_st, None, Some(&error));
                }
                UpsertAttemptResult::PermanentFailure { http_status, error } => {
                    let _ = db.mark_crm_sync_job_failed_or_retry(job.id, http_status, &error, true);
                    let _ =
                        db.update_form_entry_crm_status(job.entry_id, "failed", None, Some(&error));
                }
            }
        }
    }
}

/// Canonical CRM provider identifier for GoHighLevel jobs.
pub const GHL_PROVIDER_NAME: &str = "ghl";

/// Canonical AEAD secret keys managed for GoHighLevel (sitewide or per-form `:form:{id}`).
pub const GHL_SECRET_KEYS: &[&str] = &[
    "ghl_location_id",
    "ghl_api_token",
    "ghl_webhook_signing_secret",
];

fn ghl_secret_key_for_scope(base_key: &str, form_id: Option<i64>) -> String {
    match form_id {
        Some(fid) if fid > 0 => format!("{base_key}:form:{fid}"),
        _ => base_key.to_string(),
    }
}

/// Normalizes a user-supplied GHL secret name (accepts `ghl_api_key` as alias for `ghl_api_token`).
pub fn canonicalize_ghl_secret_key(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ghl_location_id" | "location_id" => Some("ghl_location_id"),
        "ghl_api_token" | "ghl_api_key" | "api_token" | "api_key" => Some("ghl_api_token"),
        "ghl_webhook_signing_secret" | "webhook_signing_secret" => {
            Some("ghl_webhook_signing_secret")
        }
        _ => None,
    }
}

/// Returns strictly masked metadata for GoHighLevel credentials (never plaintext or ciphertext).
pub fn read_ghl_masked_status(db: &Database, form_id: Option<i64>) -> Result<Value, AppError> {
    let all_meta = db.list_secret_metadata()?;
    let mut secrets_obj = Map::new();

    for &base_key in GHL_SECRET_KEYS {
        let global_meta = all_meta.iter().find(|m| m.key == base_key);
        let form_key = form_id
            .filter(|&id| id > 0)
            .map(|id| format!("{base_key}:form:{id}"));
        let form_meta = form_key
            .as_deref()
            .and_then(|fk| all_meta.iter().find(|m| m.key == fk));

        let (configured, masked_preview, effective_scope, updated_at) = match form_meta {
            Some(fm) if fm.configured => (
                true,
                fm.masked_preview.clone(),
                format!("form:{}", form_id.unwrap_or(0)),
                fm.updated_at.clone(),
            ),
            _ => match global_meta {
                Some(gm) if gm.configured => (
                    true,
                    gm.masked_preview.clone(),
                    "sitewide".to_string(),
                    gm.updated_at.clone(),
                ),
                _ => (false, String::new(), "unconfigured".to_string(), None),
            },
        };

        let mut entry = serde_json::json!({
            "configured": configured,
            "masked_preview": masked_preview,
            "effective_scope": effective_scope,
            "updated_at": updated_at,
        });
        if form_id.is_some_and(|id| id > 0) {
            if let Some(obj) = entry.as_object_mut() {
                obj.insert(
                    "has_form_override".to_string(),
                    Value::Bool(form_meta.is_some_and(|m| m.configured)),
                );
                obj.insert(
                    "sitewide_configured".to_string(),
                    Value::Bool(global_meta.is_some_and(|m| m.configured)),
                );
            }
        }
        secrets_obj.insert(base_key.to_string(), entry);
    }

    Ok(Value::Object(secrets_obj))
}

/// Read-only MCP handler for `daypress_get_ghl_status`.
/// Returns masked GHL credential status, GHL-enabled forms, and CRM sync queue summary/jobs.
pub fn handle_ghl_status_mcp(db: &Database, args: &Value) -> Result<Value, AppError> {
    let form_id = args
        .get("form_id")
        .and_then(Value::as_i64)
        .filter(|&i| i > 0);
    let queue_limit = args
        .get("queue_limit")
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .min(100) as usize;
    let entry_id = args.get("entry_id").and_then(Value::as_i64);
    let status_filter = args.get("status").and_then(Value::as_str);

    let secrets = read_ghl_masked_status(db, form_id)?;
    let summary = db.get_crm_sync_queue_summary()?;
    let jobs: Vec<_> = if queue_limit > 0 {
        db.list_crm_sync_jobs(entry_id, status_filter, queue_limit)?
            .into_iter()
            .filter(|j| j.provider != crate::integrations::monday::MONDAY_PROVIDER_NAME)
            .collect()
    } else {
        Vec::new()
    };

    let enabled_forms: Vec<Value> = db
        .list_forms()?
        .into_iter()
        .filter_map(|(f, entries)| {
            let s: FormSettings = serde_json::from_str(&f.settings_json).ok()?;
            if !s.ghl_enabled {
                return None;
            }
            Some(serde_json::json!({
                "id": f.id,
                "title": f.title,
                "entries": entries,
                "ghl_dry_run": s.ghl_dry_run,
                "ghl_static_tags": s.ghl_static_tags,
                "ghl_tag_rules_count": s.ghl_tag_rules.len(),
                "has_note_template": !s.ghl_note_template.trim().is_empty(),
            }))
        })
        .collect();

    let scope = match form_id {
        Some(fid) => format!("form:{fid}"),
        None => "sitewide".to_string(),
    };

    let ready = secrets
        .get("ghl_location_id")
        .and_then(|v| v.get("configured"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && secrets
            .get("ghl_api_token")
            .and_then(|v| v.get("configured"))
            .and_then(Value::as_bool)
            .unwrap_or(false);

    Ok(serde_json::json!({
        "provider": GHL_PROVIDER_NAME,
        "scope": scope,
        "ready": ready,
        "secrets": secrets,
        "enabled_forms": enabled_forms,
        "queue_summary": summary,
        "recent_jobs": jobs,
    }))
}

fn validate_secret_input(name: &str, raw: &str, max_len: usize) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[REDACTED]" {
        return Ok(String::new());
    }
    if trimmed.chars().any(|c| c.is_control()) || trimmed.len() > max_len {
        return Err(AppError::BadRequest(format!(
            "Invalid '{name}' value format."
        )));
    }
    Ok(trimmed.to_string())
}

/// Write-only AEAD-encrypted MCP handler for `daypress_update_ghl_settings`.
///
/// Security guarantees:
/// - Stores `ghl_location_id`, `ghl_api_token` (or alias `ghl_api_key`), and
///   `ghl_webhook_signing_secret` encrypted at rest in `daypress_site_secrets` via
///   ChaCha20-Poly1305 AEAD. NEVER echoes plaintext credentials or ciphertext back.
/// - Optional `test_connection: true` runs an SSRF-safe LeadConnector v2 check locked to
///   the official API base URL (never accepting MCP URL overrides).
pub async fn handle_ghl_update_settings_mcp(
    db: &Database,
    args: &Value,
) -> Result<Value, AppError> {
    let form_id = args
        .get("form_id")
        .and_then(Value::as_i64)
        .filter(|&i| i > 0);
    if let Some(fid) = form_id {
        if db.get_form(fid)?.is_none() {
            return Err(AppError::NotFound(format!("Form #{fid} not found")));
        }
    }

    let mut updated_keys: Vec<String> = Vec::new();
    let mut cleared_keys: Vec<String> = Vec::new();

    if let Some(clear_arr) = args.get("clear_secrets").and_then(Value::as_array) {
        for item in clear_arr {
            if let Some(raw_key) = item.as_str() {
                let Some(canonical) = canonicalize_ghl_secret_key(raw_key) else {
                    return Err(AppError::BadRequest(format!(
                        "Unknown GHL secret key in clear_secrets: '{raw_key}'. Use ghl_location_id, ghl_api_token (or ghl_api_key), or ghl_webhook_signing_secret."
                    )));
                };
                let scoped = ghl_secret_key_for_scope(canonical, form_id);
                if db.delete_secret(&scoped)? {
                    cleared_keys.push(scoped);
                }
            }
        }
    }

    // Resolve ghl_api_token with ghl_api_key alias support
    let raw_token = args.get("ghl_api_token").and_then(Value::as_str);
    let raw_key_alias = args.get("ghl_api_key").and_then(Value::as_str);
    let effective_token = match (raw_token, raw_key_alias) {
        (Some(t), Some(k)) => {
            let t_clean = validate_secret_input("ghl_api_token", t, 4096)?;
            let k_clean = validate_secret_input("ghl_api_key", k, 4096)?;
            if !t_clean.is_empty() && !k_clean.is_empty() && t_clean != k_clean {
                return Err(AppError::BadRequest(
                    "Provide either 'ghl_api_token' or 'ghl_api_key', not two different values."
                        .to_string(),
                ));
            }
            if !t_clean.is_empty() {
                Some(t_clean)
            } else if !k_clean.is_empty() {
                Some(k_clean)
            } else {
                None
            }
        }
        (Some(t), None) => {
            let c = validate_secret_input("ghl_api_token", t, 4096)?;
            (!c.is_empty()).then_some(c)
        }
        (None, Some(k)) => {
            let c = validate_secret_input("ghl_api_key", k, 4096)?;
            (!c.is_empty()).then_some(c)
        }
        (None, None) => None,
    };

    if let Some(raw_loc) = args.get("ghl_location_id").and_then(Value::as_str) {
        let clean = validate_secret_input("ghl_location_id", raw_loc, 512)?;
        if !clean.is_empty() {
            let scoped = ghl_secret_key_for_scope("ghl_location_id", form_id);
            db.set_secret(&scoped, &clean)?;
            updated_keys.push(scoped);
        }
    }

    if let Some(clean_tok) = effective_token {
        let scoped = ghl_secret_key_for_scope("ghl_api_token", form_id);
        db.set_secret(&scoped, &clean_tok)?;
        updated_keys.push(scoped);
    }

    if let Some(raw_wh) = args
        .get("ghl_webhook_signing_secret")
        .and_then(Value::as_str)
    {
        let clean = validate_secret_input("ghl_webhook_signing_secret", raw_wh, 4096)?;
        if !clean.is_empty() {
            let scoped = ghl_secret_key_for_scope("ghl_webhook_signing_secret", form_id);
            db.set_secret(&scoped, &clean)?;
            updated_keys.push(scoped);
        }
    }

    let test_connection = args
        .get("test_connection")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let connection_test = if test_connection {
        let fid = form_id.unwrap_or(0);
        let location_id = db
            .get_secret_or_form_override("ghl_location_id", fid)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let api_token = db
            .get_secret_or_form_override("ghl_api_token", fid)?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        match (location_id, api_token) {
            (Some(loc), Some(tok)) => {
                // Strictly locked to official LeadConnector v2 URL (or operator env); never MCP override.
                let safe_settings = FormSettings::default();
                let base_url = resolve_ghl_base_url(&safe_settings, GhlClientOptions::default())?;
                let client = build_ghl_http_client(GhlClientOptions::default())?;
                let url = format!("{base_url}/locations/{loc}");
                let masked_loc = crate::crypto::secrets::mask_secret_value(&loc);
                match client
                    .get(&url)
                    .header("Authorization", format!("Bearer {tok}"))
                    .header("Version", DEFAULT_GHL_API_VERSION)
                    .header("Accept", "application/json")
                    .send()
                    .await
                {
                    Ok(resp) => {
                        let status = resp.status().as_u16();
                        let body = resp.text().await.unwrap_or_default();
                        let connected = (200..300).contains(&status);
                        let snippet: String = body.chars().take(300).collect();
                        Some(serde_json::json!({
                            "connected": connected,
                            "http_status": status,
                            "location_id_masked": masked_loc,
                            "message": if connected {
                                "GoHighLevel LeadConnector v2 connection verified.".to_string()
                            } else {
                                format!("GHL API returned HTTP {status}: {snippet}")
                            }
                        }))
                    }
                    Err(e) => {
                        let msg: String = e.to_string().chars().take(300).collect();
                        Some(serde_json::json!({
                            "connected": false,
                            "http_status": Value::Null,
                            "location_id_masked": masked_loc,
                            "message": format!("GHL network request failed: {msg}")
                        }))
                    }
                }
            }
            _ => Some(serde_json::json!({
                "connected": false,
                "http_status": Value::Null,
                "message": "Both ghl_location_id and ghl_api_token must be configured before testing connectivity."
            })),
        }
    } else {
        None
    };

    let secrets = read_ghl_masked_status(db, form_id)?;
    let ready = secrets
        .get("ghl_location_id")
        .and_then(|v| v.get("configured"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && secrets
            .get("ghl_api_token")
            .and_then(|v| v.get("configured"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
    let scope = match form_id {
        Some(fid) => format!("form:{fid}"),
        None => "sitewide".to_string(),
    };

    Ok(serde_json::json!({
        "success": true,
        "provider": GHL_PROVIDER_NAME,
        "scope": scope,
        "ready": ready,
        "updated_keys": updated_keys,
        "cleared_keys": cleared_keys,
        "secrets": secrets,
        "connection_test": connection_test,
        "message": "GoHighLevel credentials encrypted and stored in AEAD secret vault (write-only)."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::GhlTagRule;
    use std::collections::HashMap;

    #[test]
    fn test_resolve_ghl_base_url_ssrf_guard() {
        let settings = FormSettings {
            ghl_base_url_override: Some("http://127.0.0.1:9999".to_string()),
            ..Default::default()
        };

        // Loopback disallowed by default
        assert!(resolve_ghl_base_url(&settings, GhlClientOptions::default()).is_err());

        // Explicit loopback test option allows loopback without env var mutation
        let resolved = resolve_ghl_base_url(
            &settings,
            GhlClientOptions {
                allow_loopback: true,
            },
        )
        .expect("ok");
        assert_eq!(resolved, "http://127.0.0.1:9999");
    }

    #[test]
    fn test_build_ghl_upsert_payload_mapping_and_fallback() {
        let form_rec = DaypressForm {
            id: 10,
            title: "Zonnepanelen Scan".to_string(),
            schema_json: "[]".to_string(),
            settings_json: "{}".to_string(),
            created_at: String::new(),
            updated_at: String::new(),
        };
        let fields = vec![
            FormFieldSchema {
                name: "woning_type".to_string(),
                label: "Type woning".to_string(),
                ghl_custom_field_key: "contact.woning_type".to_string(),
                ..Default::default()
            },
            FormFieldSchema {
                name: "dak_oppervlak".to_string(),
                label: "Dakoppervlak".to_string(),
                ghl_custom_field_id: "cf_id_dak_99".to_string(),
                ..Default::default()
            },
        ];
        let mut attr_map = HashMap::new();
        attr_map.insert("_gclid".to_string(), "contact.gclid".to_string());
        attr_map.insert("lead_score".to_string(), "id:cf_lead_score_1".to_string());

        let settings = FormSettings {
            ghl_static_tags: vec!["Website Lead".to_string(), "Website Lead".to_string()],
            ghl_tag_rules: vec![
                GhlTagRule {
                    source_page_slug: Some("zonnepanelen-advies".to_string()),
                    tag: "LP Zonnepanelen".to_string(),
                    rule_type: Some("source_page_slug".to_string()),
                    ..Default::default()
                },
                GhlTagRule {
                    field_name: Some("woning_type".to_string()),
                    field_tag_prefix: Some("Woning: ".to_string()),
                    rule_type: Some("field_tag_prefix".to_string()),
                    ..Default::default()
                },
                GhlTagRule {
                    rule_type: Some("has_gclid".to_string()),
                    ..Default::default()
                },
                GhlTagRule {
                    rule_type: Some("lead_score".to_string()),
                    ..Default::default()
                },
                GhlTagRule {
                    rule_type: Some("attribution_channel".to_string()),
                    ..Default::default()
                },
                GhlTagRule {
                    rule_type: Some("utm_campaign".to_string()),
                    ..Default::default()
                },
            ],
            ghl_attribution_field_map: attr_map,
            ..Default::default()
        };

        let mut data = Map::new();
        data.insert(
            "naam".to_string(),
            Value::String("Sanne de Vries".to_string()),
        );
        data.insert(
            "email".to_string(),
            Value::String("sanne@example.nl".to_string()),
        );
        data.insert(
            "telefoon".to_string(),
            Value::String("0612345678".to_string()),
        );
        data.insert("postcode".to_string(), Value::String("1012 AB".to_string()));
        data.insert("plaats".to_string(), Value::String("Amsterdam".to_string()));
        data.insert(
            "woning_type".to_string(),
            Value::String("Vrijstaand".to_string()),
        );
        data.insert("dak_oppervlak".to_string(), Value::String("65".to_string()));

        let mut attr = Map::new();
        attr.insert("_gclid".to_string(), Value::String("GCLID-XYZ".to_string()));
        attr.insert(
            "_attribution_channel".to_string(),
            Value::String("Google Ads".to_string()),
        );
        attr.insert(
            "_utm_campaign".to_string(),
            Value::String("nl_solar_q4".to_string()),
        );

        let payload = build_ghl_upsert_payload(
            "loc_123",
            &form_rec,
            &fields,
            &settings,
            &data,
            &attr,
            Some(8),
            "https://example.nl/zonnepanelen-advies?gclid=GCLID-XYZ",
        );

        assert_eq!(payload["locationId"], "loc_123");
        assert_eq!(payload["name"], "Sanne de Vries");
        assert_eq!(payload["email"], "sanne@example.nl");
        assert_eq!(payload["phone"], "0612345678");
        assert_eq!(payload["postalCode"], "1012 AB");
        assert_eq!(payload["city"], "Amsterdam");

        let tags: Vec<&str> = payload["tags"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(tags.contains(&"Website Lead"));
        assert!(tags.contains(&"LP Zonnepanelen"));
        assert!(tags.contains(&"Woning: Vrijstaand"));
        assert!(tags.contains(&"GCLID aanwezig"));
        assert!(tags.contains(&"Lead Score: 8"));
        assert!(tags.contains(&"Bron: Google Ads"));
        assert!(tags.contains(&"Campagne: nl_solar_q4"));
        assert_eq!(
            tags.iter().filter(|&&t| t == "Website Lead").count(),
            1,
            "Tags must be deduplicated"
        );

        let cfs = payload["customFields"].as_array().unwrap();
        assert!(cfs
            .iter()
            .any(|c| c["key"] == "contact.woning_type" && c["field_value"] == "Vrijstaand"));
        assert!(cfs
            .iter()
            .any(|c| c["id"] == "cf_id_dak_99" && c["value"] == "65"));
        assert!(cfs
            .iter()
            .any(|c| c["key"] == "contact.gclid" && c["field_value"] == "GCLID-XYZ"));
        assert!(cfs
            .iter()
            .any(|c| c["id"] == "cf_lead_score_1" && c["value"] == "8"));

        // Minimal fallback omits customFields and attributionSource and returns dropped fields for the note
        assert_eq!(
            payload["attributionSource"]["url"],
            "https://example.nl/zonnepanelen-advies?gclid=GCLID-XYZ"
        );
        assert_eq!(payload["attributionSource"]["gclid"], "GCLID-XYZ");
        assert_eq!(payload["attributionSource"]["utmCampaign"], "nl_solar_q4");
        assert_eq!(payload["attributionSource"]["campaign"], "nl_solar_q4");
        assert_eq!(payload["attributionSource"]["sessionSource"], "Google Ads");

        let (minimal, dropped) = build_minimal_fallback_payload(&payload);
        assert!(minimal.get("customFields").is_none());
        assert!(minimal.get("attributionSource").is_none());
        assert_eq!(minimal["email"], "sanne@example.nl");
        assert_eq!(dropped.len(), 4);
    }

    #[test]
    fn test_build_ghl_attribution_source_fields_precedence_and_opt_out() {
        let form_rec = DaypressForm {
            id: 11,
            title: "Offerte".to_string(),
            schema_json: "[]".to_string(),
            settings_json: "{}".to_string(),
            created_at: String::new(),
            updated_at: String::new(),
        };
        let mut data = Map::new();
        data.insert(
            "email".to_string(),
            Value::String("lead@example.nl".to_string()),
        );

        // 1. Empty attribution + empty source_url -> no attributionSource object at all
        let empty_attr = Map::new();
        let p_empty = build_ghl_upsert_payload(
            "loc_1",
            &form_rec,
            &[],
            &FormSettings::default(),
            &data,
            &empty_attr,
            None,
            "",
        );
        assert!(p_empty.get("attributionSource").is_none());

        // 2. Full attribution fields + landing_url precedence over relative _source_url
        let mut attr = Map::new();
        attr.insert(
            "_utm_source".to_string(),
            Value::String("google".to_string()),
        );
        attr.insert("_utm_medium".to_string(), Value::String("cpc".to_string()));
        attr.insert(
            "_utm_campaign".to_string(),
            Value::String("nl_brand_2026".to_string()),
        );
        attr.insert(
            "_utm_content".to_string(),
            Value::String("rsa_variant_a".to_string()),
        );
        attr.insert(
            "_utm_term".to_string(),
            Value::String("thuisbatterij kopen".to_string()),
        );
        attr.insert("_gclid".to_string(), Value::String("GCLID_999".to_string()));
        attr.insert(
            "_fbclid".to_string(),
            Value::String("FBCLID_888".to_string()),
        );
        attr.insert(
            "_msclkid".to_string(),
            Value::String("MSCLK_777".to_string()),
        );
        attr.insert(
            "_landing_url".to_string(),
            Value::String("https://klant.nl/lp?utm_source=google&gclid=GCLID_999".to_string()),
        );
        attr.insert(
            "_source_url".to_string(),
            Value::String("/lp?utm_source=google".to_string()),
        );
        attr.insert(
            "_referrer".to_string(),
            Value::String("https://www.google.com/".to_string()),
        );
        attr.insert(
            "_attribution_channel".to_string(),
            Value::String("Google Ads".to_string()),
        );

        let p_full = build_ghl_upsert_payload(
            "loc_1",
            &form_rec,
            &[],
            &FormSettings::default(),
            &data,
            &attr,
            None,
            "https://klant.nl/offerte",
        );
        let src = p_full["attributionSource"]
            .as_object()
            .expect("attributionSource must be present by default");
        assert_eq!(
            src["url"],
            "https://klant.nl/lp?utm_source=google&gclid=GCLID_999"
        );
        assert_eq!(src["utmSource"], "google");
        assert_eq!(src["utmMedium"], "cpc");
        assert_eq!(src["utmCampaign"], "nl_brand_2026");
        assert_eq!(src["campaign"], "nl_brand_2026");
        assert_eq!(src["utmContent"], "rsa_variant_a");
        assert_eq!(src["utmTerm"], "thuisbatterij kopen");
        assert_eq!(src["gclid"], "GCLID_999");
        assert_eq!(src["fbclid"], "FBCLID_888");
        assert_eq!(src["msclikid"], "MSCLK_777");
        assert_eq!(src["referrer"], "https://www.google.com/");
        assert_eq!(src["sessionSource"], "Google Ads");

        // 3. Without _landing_url, absolute source_url wins over relative _source_url
        let mut attr_rel = Map::new();
        attr_rel.insert(
            "_source_url".to_string(),
            Value::String("/offerte".to_string()),
        );
        let p_abs = build_ghl_upsert_payload(
            "loc_1",
            &form_rec,
            &[],
            &FormSettings::default(),
            &data,
            &attr_rel,
            None,
            "https://klant.nl/offerte",
        );
        assert_eq!(
            p_abs["attributionSource"]["url"],
            "https://klant.nl/offerte"
        );

        // 4. Opt-out flag suppresses attributionSource completely
        let opt_out = FormSettings {
            ghl_send_attribution_source: false,
            ..Default::default()
        };
        let p_off = build_ghl_upsert_payload(
            "loc_1",
            &form_rec,
            &[],
            &opt_out,
            &data,
            &attr,
            None,
            "https://klant.nl/offerte",
        );
        assert!(p_off.get("attributionSource").is_none());
    }

    #[derive(Clone)]
    struct MockGhlState {
        mode: std::sync::Arc<std::sync::Mutex<String>>,
        requests: std::sync::Arc<std::sync::Mutex<Vec<(String, String, String, Value)>>>,
    }

    async fn spawn_mock_ghl_server(
        initial_mode: &str,
    ) -> (String, MockGhlState, tokio::task::JoinHandle<()>) {
        use axum::{
            extract::{Path as AxPath, State as AxState},
            http::{HeaderMap, StatusCode},
            routing::post,
            Json, Router,
        };

        let state = MockGhlState {
            mode: std::sync::Arc::new(std::sync::Mutex::new(initial_mode.to_string())),
            requests: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        };

        async fn handle_upsert(
            AxState(st): AxState<MockGhlState>,
            headers: HeaderMap,
            Json(body): Json<Value>,
        ) -> (StatusCode, Json<Value>) {
            let auth = headers
                .get("Authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let ver = headers
                .get("Version")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            st.requests.lock().unwrap().push((
                "/contacts/upsert".to_string(),
                auth,
                ver,
                body.clone(),
            ));

            let mode = st.mode.lock().unwrap().clone();
            match mode.as_str() {
                "reject_attribution_source_422" => {
                    if body.get("attributionSource").is_some() {
                        (
                            StatusCode::UNPROCESSABLE_ENTITY,
                            Json(serde_json::json!({
                                "statusCode": 422,
                                "message": ["property attributionSource should not exist"]
                            })),
                        )
                    } else {
                        (
                            StatusCode::OK,
                            Json(
                                serde_json::json!({ "contact": { "id": "ghl_contact_no_attr_1" } }),
                            ),
                        )
                    }
                }
                "reject_attr_and_custom_fields_422" => {
                    if body.get("attributionSource").is_some() {
                        (
                            StatusCode::UNPROCESSABLE_ENTITY,
                            Json(serde_json::json!({
                                "statusCode": 422,
                                "message": ["property attributionSource should not exist"]
                            })),
                        )
                    } else if body.get("customFields").is_some() {
                        (
                            StatusCode::UNPROCESSABLE_ENTITY,
                            Json(serde_json::json!({ "message": "Invalid customFields" })),
                        )
                    } else {
                        (
                            StatusCode::OK,
                            Json(
                                serde_json::json!({ "contact": { "id": "ghl_contact_minimal_2" } }),
                            ),
                        )
                    }
                }
                "reject_attr_generic_400" => {
                    if body.get("attributionSource").is_some() || body.get("customFields").is_some()
                    {
                        (
                            StatusCode::BAD_REQUEST,
                            Json(serde_json::json!({ "message": "Bad request payload" })),
                        )
                    } else {
                        (
                            StatusCode::OK,
                            Json(
                                serde_json::json!({ "contact": { "id": "ghl_contact_minimal_400" } }),
                            ),
                        )
                    }
                }
                "reject_custom_fields_422" => {
                    if body.get("customFields").is_some() {
                        (
                            StatusCode::UNPROCESSABLE_ENTITY,
                            Json(serde_json::json!({ "message": "Invalid customFields" })),
                        )
                    } else {
                        (
                            StatusCode::OK,
                            Json(
                                serde_json::json!({ "contact": { "id": "ghl_contact_fallback_1" } }),
                            ),
                        )
                    }
                }
                "fail_503" => (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(serde_json::json!({ "message": "Service temporarily unavailable" })),
                ),
                _ => (
                    StatusCode::OK,
                    Json(serde_json::json!({ "contact": { "id": "ghl_contact_ok_1" } })),
                ),
            }
        }

        async fn handle_note(
            AxState(st): AxState<MockGhlState>,
            AxPath(contact_id): AxPath<String>,
            headers: HeaderMap,
            Json(body): Json<Value>,
        ) -> (StatusCode, Json<Value>) {
            let auth = headers
                .get("Authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let ver = headers
                .get("Version")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            st.requests.lock().unwrap().push((
                format!("/contacts/{contact_id}/notes"),
                auth,
                ver,
                body,
            ));
            (
                StatusCode::CREATED,
                Json(serde_json::json!({ "id": "note_1" })),
            )
        }

        let app = Router::new()
            .route("/contacts/upsert", post(handle_upsert))
            .route("/contacts/{id}/notes", post(handle_note))
            .with_state(state.clone());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        (format!("http://{addr}"), state, handle)
    }

    #[tokio::test]
    async fn test_ghl_dispatch_422_fallback_503_retry_and_dry_run() {
        let db = Database::new_in_memory().expect("in-memory db");
        db.set_secret("ghl_location_id", "loc_test_99").unwrap();
        db.set_secret("ghl_api_token", "pit-test-token-abc")
            .unwrap();

        let (base_url, mock_state, srv) = spawn_mock_ghl_server("ok").await;
        let opts = GhlClientOptions {
            allow_loopback: true,
        };

        let fields = vec![FormFieldSchema {
            name: "woning".to_string(),
            label: "Woning".to_string(),
            ghl_custom_field_key: "contact.woning".to_string(),
            ..Default::default()
        }];
        let settings = FormSettings {
            ghl_enabled: true,
            ghl_base_url_override: Some(base_url.clone()),
            ghl_static_tags: vec!["WebLead".to_string()],
            ..Default::default()
        };
        let form_id = db
            .save_form_record(&crate::models::CreateFormRequest {
                id: None,
                title: "GHL Test Form".to_string(),
                fields: fields.clone(),
                settings: settings.clone(),
            })
            .unwrap();
        let form_rec = db.get_form(form_id).unwrap().unwrap();

        let mut data = Map::new();
        data.insert("name".to_string(), Value::String("Piet Tester".to_string()));
        data.insert(
            "email".to_string(),
            Value::String("piet@example.nl".to_string()),
        );
        data.insert(
            "woning".to_string(),
            Value::String("Hoekwoning".to_string()),
        );
        let attr = Map::new();

        // 1. Happy path: upsert + note with required headers
        let e1 = db
            .submit_form_entry(form_id, r#"{"email":"piet@example.nl"}"#, "h1", "ua")
            .unwrap();
        let res1 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e1,
            &data,
            &attr,
            Some(7),
            "https://example.nl/offerte",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(res1.crm_status, "synced");
        assert_eq!(res1.contact_id.as_deref(), Some("ghl_contact_ok_1"));
        {
            let reqs = mock_state.requests.lock().unwrap();
            assert_eq!(reqs.len(), 2);
            assert_eq!(reqs[0].0, "/contacts/upsert");
            assert_eq!(reqs[0].1, "Bearer pit-test-token-abc");
            assert_eq!(reqs[0].2, "2021-07-28");
            assert_eq!(reqs[1].0, "/contacts/ghl_contact_ok_1/notes");
        }

        // 2. 422 fallback omits customFields and records them in note
        mock_state.requests.lock().unwrap().clear();
        *mock_state.mode.lock().unwrap() = "reject_custom_fields_422".to_string();
        let e2 = db
            .submit_form_entry(form_id, r#"{"email":"piet@example.nl"}"#, "h2", "ua")
            .unwrap();
        let res2 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e2,
            &data,
            &attr,
            Some(7),
            "https://example.nl/offerte",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(res2.crm_status, "synced");
        assert!(res2.used_minimal_fallback);
        assert_eq!(res2.dropped_custom_fields.len(), 1);
        {
            let reqs = mock_state.requests.lock().unwrap();
            assert_eq!(reqs.len(), 3); // full upsert (422) -> minimal upsert (200) -> note (201)
            assert!(reqs[1].3.get("customFields").is_none());
            let note_body = reqs[2].3["body"].as_str().unwrap();
            assert!(note_body.contains("contact.woning"));
            assert!(note_body.contains("Hoekwoning"));
        }

        // 3. 503 enqueues into retry queue, and worker syncs when server recovers
        mock_state.requests.lock().unwrap().clear();
        *mock_state.mode.lock().unwrap() = "fail_503".to_string();
        let e3 = db
            .submit_form_entry(form_id, r#"{"email":"piet@example.nl"}"#, "h3", "ua")
            .unwrap();
        let res3 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e3,
            &data,
            &attr,
            Some(9),
            "https://example.nl/offerte",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(res3.crm_status, "queued");
        assert_eq!(
            db.get_form_entry_crm_info(e3).unwrap().unwrap().crm_status,
            "queued"
        );

        // Recover mock server & advance next_retry_at so job is due immediately
        *mock_state.mode.lock().unwrap() = "ok".to_string();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE daypress_crm_sync_queue SET next_retry_at = datetime('now', '-1 second') WHERE entry_id = ?1",
                rusqlite::params![e3],
            )
            .unwrap();
        }
        let processed =
            crate::adapters::database::crm_sync::process_due_crm_sync_jobs_once(&db, 10, opts)
                .await;
        assert_eq!(processed, 1);
        let info3 = db.get_form_entry_crm_info(e3).unwrap().unwrap();
        assert_eq!(info3.crm_status, "synced");
        assert_eq!(info3.crm_contact_id.as_deref(), Some("ghl_contact_ok_1"));

        // 4. Dry-run mode makes zero HTTP calls and stores dry_run = 1
        mock_state.requests.lock().unwrap().clear();
        let mut dry_settings = settings.clone();
        dry_settings.ghl_dry_run = true;
        let e4 = db
            .submit_form_entry(form_id, r#"{"email":"piet@example.nl"}"#, "h4", "ua")
            .unwrap();
        let res4 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &dry_settings,
            e4,
            &data,
            &attr,
            Some(6),
            "https://example.nl/offerte",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(res4.crm_status, "dry_run");
        assert!(res4.dry_run_upsert_payload.is_some());
        assert!(res4.dry_run_note_payload.is_some());
        assert!(mock_state.requests.lock().unwrap().is_empty());
        let dry_jobs = db.list_crm_sync_jobs(Some(e4), None, 10).unwrap();
        assert_eq!(dry_jobs.len(), 1);
        assert!(dry_jobs[0].dry_run);

        srv.abort();
    }

    #[tokio::test]
    async fn test_ghl_attribution_source_dispatch_and_tiered_400_422_fallback() {
        let db = Database::new_in_memory().expect("in-memory db");
        db.set_secret("ghl_location_id", "loc_attr_1").unwrap();
        db.set_secret("ghl_api_token", "pit-attr-token").unwrap();

        let (base_url, mock_state, srv) = spawn_mock_ghl_server("ok").await;
        let opts = GhlClientOptions {
            allow_loopback: true,
        };

        let fields = vec![FormFieldSchema {
            name: "woning".to_string(),
            label: "Woning".to_string(),
            ghl_custom_field_key: "contact.woning".to_string(),
            ..Default::default()
        }];
        let settings = FormSettings {
            ghl_enabled: true,
            ghl_base_url_override: Some(base_url.clone()),
            ghl_static_tags: vec!["WebLead".to_string()],
            ..Default::default()
        };
        let form_id = db
            .save_form_record(&crate::models::CreateFormRequest {
                id: None,
                title: "Attr Source Form".to_string(),
                fields: fields.clone(),
                settings: settings.clone(),
            })
            .unwrap();
        let form_rec = db.get_form(form_id).unwrap().unwrap();

        let mut data = Map::new();
        data.insert("name".to_string(), Value::String("Eva Klant".to_string()));
        data.insert(
            "email".to_string(),
            Value::String("eva@example.nl".to_string()),
        );
        data.insert("bedrijf".to_string(), Value::String("Zon BV".to_string()));
        data.insert(
            "woning".to_string(),
            Value::String("Vrijstaand".to_string()),
        );

        let mut attr = Map::new();
        attr.insert(
            "_utm_source".to_string(),
            Value::String("google".to_string()),
        );
        attr.insert("_utm_medium".to_string(), Value::String("cpc".to_string()));
        attr.insert(
            "_utm_campaign".to_string(),
            Value::String("zon_q4".to_string()),
        );
        attr.insert(
            "_gclid".to_string(),
            Value::String("GCLID-LIVE-1".to_string()),
        );
        attr.insert(
            "_landing_url".to_string(),
            Value::String("https://zon.nl/advies?utm_source=google&gclid=GCLID-LIVE-1".to_string()),
        );
        attr.insert(
            "_referrer".to_string(),
            Value::String("https://www.google.nl/".to_string()),
        );
        attr.insert(
            "_attribution_channel".to_string(),
            Value::String("Google Ads".to_string()),
        );

        // 1. Happy path: attributionSource sent on first POST /contacts/upsert
        let e1 = db
            .submit_form_entry(form_id, r#"{"email":"eva@example.nl"}"#, "a1", "ua")
            .unwrap();
        let r1 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e1,
            &data,
            &attr,
            Some(8),
            "https://zon.nl/advies",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(r1.crm_status, "synced");
        assert!(!r1.used_minimal_fallback);
        {
            let reqs = mock_state.requests.lock().unwrap();
            assert_eq!(reqs.len(), 2);
            assert_eq!(reqs[0].3["attributionSource"]["utmSource"], "google");
            assert_eq!(reqs[0].3["attributionSource"]["gclid"], "GCLID-LIVE-1");
            assert_eq!(reqs[0].3["attributionSource"]["utmCampaign"], "zon_q4");
            assert_eq!(reqs[0].3["companyName"], "Zon BV");
            assert!(reqs[0].3.get("customFields").is_some());
        }

        // 2. Tier 1 surgical 422 fallback: GHL rejects attributionSource -> retries without
        //    attributionSource while PRESERVING customFields and companyName!
        mock_state.requests.lock().unwrap().clear();
        *mock_state.mode.lock().unwrap() = "reject_attribution_source_422".to_string();
        let e2 = db
            .submit_form_entry(form_id, r#"{"email":"eva@example.nl"}"#, "a2", "ua")
            .unwrap();
        let r2 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e2,
            &data,
            &attr,
            Some(8),
            "https://zon.nl/advies",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(r2.crm_status, "synced");
        assert_eq!(r2.contact_id.as_deref(), Some("ghl_contact_no_attr_1"));
        assert!(!r2.used_minimal_fallback);
        assert!(r2.dropped_custom_fields.is_empty());
        {
            let reqs = mock_state.requests.lock().unwrap();
            assert_eq!(reqs.len(), 3); // full (422) -> without attributionSource (200) -> note (201)
            assert!(reqs[0].3.get("attributionSource").is_some());
            assert!(reqs[1].3.get("attributionSource").is_none());
            assert!(reqs[1].3.get("customFields").is_some());
            assert_eq!(reqs[1].3["companyName"], "Zon BV");
        }

        // 3. Tier 1 -> Tier 2 cascade: GHL rejects attributionSource AND THEN rejects customFields
        mock_state.requests.lock().unwrap().clear();
        *mock_state.mode.lock().unwrap() = "reject_attr_and_custom_fields_422".to_string();
        let e3 = db
            .submit_form_entry(form_id, r#"{"email":"eva@example.nl"}"#, "a3", "ua")
            .unwrap();
        let r3 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e3,
            &data,
            &attr,
            Some(8),
            "https://zon.nl/advies",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(r3.crm_status, "synced");
        assert_eq!(r3.contact_id.as_deref(), Some("ghl_contact_minimal_2"));
        assert!(r3.used_minimal_fallback);
        assert_eq!(r3.dropped_custom_fields.len(), 1);
        {
            let reqs = mock_state.requests.lock().unwrap();
            assert_eq!(reqs.len(), 4); // full (422) -> no attr (422) -> minimal (200) -> note (201)
            assert!(reqs[2].3.get("attributionSource").is_none());
            assert!(reqs[2].3.get("customFields").is_none());
            let note_body = reqs[3].3["body"].as_str().unwrap();
            assert!(note_body.contains("contact.woning: Vrijstaand"));
            assert!(note_body.contains("GCLID-LIVE-1"));
        }

        // 4. Generic 400 fallback: immediately drops attributionSource + customFields to minimal payload
        mock_state.requests.lock().unwrap().clear();
        *mock_state.mode.lock().unwrap() = "reject_attr_generic_400".to_string();
        let e4 = db
            .submit_form_entry(form_id, r#"{"email":"eva@example.nl"}"#, "a4", "ua")
            .unwrap();
        let r4 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &settings,
            e4,
            &data,
            &attr,
            Some(8),
            "https://zon.nl/advies",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(r4.crm_status, "synced");
        assert_eq!(r4.contact_id.as_deref(), Some("ghl_contact_minimal_400"));
        assert!(r4.used_minimal_fallback);
        {
            let reqs = mock_state.requests.lock().unwrap();
            assert_eq!(reqs.len(), 3); // full (400) -> minimal (200) -> note (201)
            assert!(reqs[1].3.get("attributionSource").is_none());
            assert!(reqs[1].3.get("customFields").is_none());
        }

        // 5. Dry-run captures full attributionSource with zero HTTP calls
        mock_state.requests.lock().unwrap().clear();
        let mut dry = settings.clone();
        dry.ghl_dry_run = true;
        let e5 = db
            .submit_form_entry(form_id, r#"{"email":"eva@example.nl"}"#, "a5", "ua")
            .unwrap();
        let r5 = dispatch_ghl_job_with_options(
            &db,
            &form_rec,
            &fields,
            &dry,
            e5,
            &data,
            &attr,
            Some(8),
            "https://zon.nl/advies",
            opts,
        )
        .await
        .unwrap();
        assert_eq!(r5.crm_status, "dry_run");
        let dry_upsert = r5.dry_run_upsert_payload.expect("dry_run upsert payload");
        assert_eq!(dry_upsert["attributionSource"]["utmSource"], "google");
        assert_eq!(dry_upsert["attributionSource"]["gclid"], "GCLID-LIVE-1");
        assert!(mock_state.requests.lock().unwrap().is_empty());

        srv.abort();
    }
}
