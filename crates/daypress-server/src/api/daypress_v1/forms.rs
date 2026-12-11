#![allow(unused_imports)]
use super::*;
use crate::adapters::database::crm_sync::THANKYOU_TOKEN_DEFAULT_TTL_SECS;
use crate::auth::{AuthUser, OptionalAuthUser};
use crate::db::Database;
use crate::errors::AppError;
use crate::integrations::ghl::{dispatch_ghl_job_with_options, GhlClientOptions};
use crate::models::*;
use axum::{
    body::to_bytes,
    extract::{FromRequest, Multipart, Path as AxPath, Query, Request, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;

// --- Native Subsystems: Forms & Webhooks Engine ---

pub(crate) fn interpolate_merge_tags(
    template: &str,
    data: &serde_json::Map<String, Value>,
    form_title: &str,
    entry_id: i64,
    source_url: &str,
) -> String {
    let mut out = template
        .replace("{{form_title}}", form_title)
        .replace("{{entry_id}}", &entry_id.to_string())
        .replace("{{source_url}}", source_url);
    for (k, v) in data {
        let placeholder = format!("{{{{{}}}}}", k);
        let val_str = match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        out = out.replace(&placeholder, &val_str);
    }
    out
}

fn evaluate_condition_match(actual: &str, operator: &str, expected: &str) -> bool {
    let a = actual.trim().to_lowercase();
    let e = expected.trim().to_lowercase();
    match operator.trim() {
        "not_equals" | "!=" => a != e,
        "contains" => a.contains(&e),
        "not_empty" => !a.is_empty(),
        "empty" => a.is_empty(),
        _ => a == e,
    }
}

fn value_as_trimmed_string(v: &Value) -> String {
    match v {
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
            .map(value_as_trimmed_string)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        Value::Null | Value::Object(_) => String::new(),
    }
}

fn lookup_str(map: &serde_json::Map<String, Value>, key: &str) -> String {
    map.get(key)
        .map(value_as_trimmed_string)
        .unwrap_or_default()
}

fn decode_hex_byte(hi: u8, lo: u8) -> Option<u8> {
    let pair = [hi, lo];
    let s = std::str::from_utf8(&pair).ok()?;
    u8::from_str_radix(s, 16).ok()
}

fn decode_form_urlencoded_component(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if let Some(&[hi, lo]) = bytes.get(i + 1..i + 3) {
                    if let Some(decoded) = decode_hex_byte(hi, lo) {
                        out.push(decoded);
                        i += 3;
                        continue;
                    }
                }
                out.push(b'%');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn parse_form_urlencoded_body(bytes: &[u8]) -> serde_json::Map<String, Value> {
    let raw = String::from_utf8_lossy(bytes);
    let mut map = serde_json::Map::new();
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k_raw, v_raw) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = decode_form_urlencoded_component(k_raw);
        let val = decode_form_urlencoded_component(v_raw);
        if key.is_empty() {
            continue;
        }
        if let Some(existing) = map.get_mut(&key) {
            let prev = existing.as_str().unwrap_or("").to_string();
            *existing = Value::String(if prev.is_empty() {
                val
            } else if val.is_empty() {
                prev
            } else {
                format!("{prev}, {val}")
            });
        } else {
            map.insert(key, Value::String(val));
        }
    }
    map
}

fn is_valid_email_str(val: &str) -> bool {
    let trimmed = val.trim();
    if trimmed.is_empty() || trimmed.len() > 254 || trimmed.chars().any(|c| c.is_whitespace()) {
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

fn is_valid_nl_postcode(val: &str) -> bool {
    let compact: String = val.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() != 6 {
        return false;
    }
    let bytes = compact.as_bytes();
    (b'1'..=b'9').contains(&bytes[0])
        && bytes[1..4].iter().all(|b| b.is_ascii_digit())
        && bytes[4..6].iter().all(|b| b.is_ascii_alphabetic())
}

fn is_valid_nl_phone(val: &str) -> bool {
    let compact: String = val
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '(' && *c != ')')
        .collect();
    let rest = if let Some(r) = compact.strip_prefix("+31") {
        r
    } else if let Some(r) = compact.strip_prefix("0031") {
        r
    } else if let Some(r) = compact.strip_prefix('0') {
        r
    } else {
        return false;
    };
    let bytes = rest.as_bytes();
    bytes.len() == 9
        && (b'1'..=b'9').contains(&bytes[0])
        && bytes.iter().all(|b| b.is_ascii_digit())
}

fn is_valid_nl_mobile_06_suffix(val: &str) -> bool {
    let compact: String = val
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    let suffix = if let Some(r) = compact.strip_prefix("+316") {
        r
    } else if let Some(r) = compact.strip_prefix("06") {
        r
    } else {
        compact.as_str()
    };
    suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_digit())
}

fn parse_numeric_input(raw: &str) -> Option<f64> {
    let cleaned: String = raw
        .trim()
        .trim_start_matches(['€', '$', '£'])
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    cleaned.parse::<f64>().ok().filter(|n| n.is_finite())
}

pub(crate) fn validate_form_submission(
    form_fields: &[FormFieldSchema],
    data_map: &serde_json::Map<String, Value>,
) -> BTreeMap<String, String> {
    let mut errors = BTreeMap::new();
    for field in form_fields {
        if field.name.trim().is_empty() {
            continue;
        }
        if let Some(ref cond) = field.condition {
            if !cond.field.trim().is_empty() {
                let actual = lookup_str(data_map, cond.field.trim());
                if !evaluate_condition_match(&actual, &cond.operator, &cond.value) {
                    continue;
                }
            }
        }

        let raw_val = lookup_str(data_map, &field.name);
        let is_checkbox_false = matches!(field.field_type.as_str(), "checkbox" | "consent")
            && matches!(
                raw_val.to_ascii_lowercase().as_str(),
                "false" | "0" | "off" | "no"
            );
        let effective_val = if is_checkbox_false {
            String::new()
        } else {
            raw_val
        };

        if field.required && effective_val.is_empty() {
            errors.insert(field.name.clone(), "This field is required.".to_string());
            continue;
        }

        if field.field_type == "dual_range" {
            if let Some(ref max_name) = field.max_name {
                let max_val_str = lookup_str(data_map, max_name);
                if field.required && max_val_str.is_empty() {
                    errors.insert(max_name.clone(), "This field is required.".to_string());
                    continue;
                }
                if !effective_val.is_empty() && !max_val_str.is_empty() {
                    match (
                        parse_numeric_input(&effective_val),
                        parse_numeric_input(&max_val_str),
                    ) {
                        (Some(min_num), Some(max_num)) => {
                            if let Some(bound_min) = field.min {
                                if min_num < bound_min {
                                    errors.insert(
                                        field.name.clone(),
                                        format!("Value must be at least {bound_min}."),
                                    );
                                    continue;
                                }
                            }
                            if let Some(bound_max) = field.max {
                                if max_num > bound_max {
                                    errors.insert(
                                        max_name.clone(),
                                        format!("Value must be at most {bound_max}."),
                                    );
                                    continue;
                                }
                            }
                            if min_num > max_num {
                                errors.insert(
                                    field.name.clone(),
                                    "Minimum value cannot exceed maximum value.".to_string(),
                                );
                                continue;
                            }
                        }
                        _ => {
                            errors.insert(
                                field.name.clone(),
                                "Please enter valid numeric values.".to_string(),
                            );
                            continue;
                        }
                    }
                }
            }
        }

        if effective_val.is_empty() {
            continue;
        }

        let char_len = effective_val.chars().count();
        if let Some(min_len) = field.min_length {
            if char_len < min_len {
                errors.insert(
                    field.name.clone(),
                    format!("Must be at least {min_len} characters."),
                );
                continue;
            }
        }
        if let Some(max_len) = field.max_length {
            if char_len > max_len {
                errors.insert(
                    field.name.clone(),
                    format!("Must be at most {max_len} characters."),
                );
                continue;
            }
        }

        if field.field_type != "dual_range"
            && (field.min.is_some()
                || field.max.is_some()
                || matches!(field.field_type.as_str(), "number" | "range"))
        {
            match parse_numeric_input(&effective_val) {
                Some(num) => {
                    if let Some(min_v) = field.min {
                        if num < min_v {
                            errors.insert(
                                field.name.clone(),
                                format!("Value must be at least {min_v}."),
                            );
                            continue;
                        }
                    }
                    if let Some(max_v) = field.max {
                        if num > max_v {
                            errors.insert(
                                field.name.clone(),
                                format!("Value must be at most {max_v}."),
                            );
                            continue;
                        }
                    }
                }
                None => {
                    errors.insert(
                        field.name.clone(),
                        "Please enter a valid number.".to_string(),
                    );
                    continue;
                }
            }
        }

        let pat = field.pattern_regex.trim();
        if !pat.is_empty() && pat.len() <= 512 {
            if let Ok(re) = regex::Regex::new(pat) {
                if !re.is_match(&effective_val) {
                    let msg = if field.pattern_error.trim().is_empty() {
                        "Invalid format.".to_string()
                    } else {
                        field.pattern_error.trim().to_string()
                    };
                    errors.insert(field.name.clone(), msg);
                    continue;
                }
            }
        }

        let preset = field.validator_preset.trim().to_ascii_lowercase();
        if preset == "nl_postcode" && !is_valid_nl_postcode(&effective_val) {
            errors.insert(
                field.name.clone(),
                "Voer een geldige Nederlandse postcode in (bijv. 1012 AB).".to_string(),
            );
            continue;
        } else if preset == "nl_phone" && !is_valid_nl_phone(&effective_val) {
            errors.insert(
                field.name.clone(),
                "Voer een geldig Nederlands telefoonnummer in.".to_string(),
            );
            continue;
        } else if preset == "nl_mobile_06_suffix" && !is_valid_nl_mobile_06_suffix(&effective_val) {
            errors.insert(
                field.name.clone(),
                "Voer 8 cijfers in voor het 06-nummer.".to_string(),
            );
            continue;
        } else if (preset == "email" || field.field_type == "email")
            && !is_valid_email_str(&effective_val)
        {
            errors.insert(
                field.name.clone(),
                "Please enter a valid email address.".to_string(),
            );
            continue;
        }

        if let Some(ref tr) = field.threshold_rule {
            if !tr.depends_on_field.trim().is_empty() {
                let dep_val = lookup_str(data_map, tr.depends_on_field.trim());
                let matched_trigger = tr
                    .triggers
                    .iter()
                    .find(|t| t.match_value.trim().eq_ignore_ascii_case(&dep_val))
                    .or_else(|| tr.triggers.iter().find(|t| t.match_value.trim() == "*"));

                if let Some(trig) = matched_trigger {
                    let parsed_num = parse_numeric_input(&effective_val);
                    let mut failed_threshold = false;
                    match parsed_num {
                        Some(num) => {
                            if let Some(min_req) = trig.min {
                                if num < min_req {
                                    failed_threshold = true;
                                }
                            }
                            if let Some(max_req) = trig.max {
                                if num > max_req {
                                    failed_threshold = true;
                                }
                            }
                        }
                        None => {
                            failed_threshold = true;
                        }
                    }
                    if failed_threshold {
                        let msg = if trig.error_message.trim().is_empty() {
                            "Value does not meet the required threshold.".to_string()
                        } else {
                            trig.error_message.trim().to_string()
                        };
                        errors.insert(field.name.clone(), msg);
                    }
                }
            }
        }
    }
    errors
}

pub(crate) fn compute_lead_score(
    form_fields: &[FormFieldSchema],
    form_settings: &FormSettings,
    data_map: &serde_json::Map<String, Value>,
) -> Option<i64> {
    if !form_settings.lead_scoring_enabled {
        return None;
    }
    let mut sum: i32 = 0;
    for field in form_fields {
        if field.option_scores.is_empty() {
            continue;
        }
        let val = lookup_str(data_map, &field.name);
        if val.is_empty() {
            continue;
        }
        if let Some(&score) = field.option_scores.get(&val) {
            sum += score;
            continue;
        }
        if let Some((_, &score)) = field
            .option_scores
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&val))
        {
            sum += score;
            continue;
        }
        // Multi-select (checkbox_group) comma-joined values
        for part in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(&score) = field.option_scores.get(part) {
                sum += score;
            } else if let Some((_, &score)) = field
                .option_scores
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(part))
            {
                sum += score;
            }
        }
    }

    let final_score = match form_settings.lead_score_formula.trim() {
        "raw_sum" => sum,
        "offset_minus_2_1_10" => (sum - 2).clamp(1, 10),
        _ => sum.clamp(1, 10),
    };
    Some(final_score as i64)
}

const ATTRIBUTION_KEYS: &[&str] = &[
    "_utm_source",
    "_utm_medium",
    "_utm_campaign",
    "_utm_term",
    "_utm_content",
    "_gclid",
    "_wbraid",
    "_gbraid",
    "_fbclid",
    "_msclkid",
    "_ttclid",
    "_landing_url",
    "_source_url",
    "_referrer",
    "_attribution_channel",
];

pub(crate) fn extract_attribution_map(
    data_map: &serde_json::Map<String, Value>,
    source_url: &str,
    referer_hdr: &str,
) -> serde_json::Map<String, Value> {
    let mut attr = serde_json::Map::new();
    for &key in ATTRIBUTION_KEYS {
        let bare = key.trim_start_matches('_');
        let val = {
            let v1 = lookup_str(data_map, key);
            if !v1.is_empty() {
                v1
            } else {
                lookup_str(data_map, bare)
            }
        };
        if !val.is_empty() {
            attr.insert(key.to_string(), Value::String(val));
        }
    }
    if !attr.contains_key("_source_url") && !source_url.trim().is_empty() {
        attr.insert(
            "_source_url".to_string(),
            Value::String(source_url.trim().to_string()),
        );
    }
    if !attr.contains_key("_referrer") && !referer_hdr.trim().is_empty() {
        attr.insert(
            "_referrer".to_string(),
            Value::String(referer_hdr.trim().to_string()),
        );
    }
    attr
}

fn is_safe_redirect_target(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['\r', '\n']) {
        return false;
    }
    if trimmed.starts_with("//") || trimmed.starts_with("/\\") {
        return false;
    }
    trimmed.starts_with('/') || trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

fn append_dp_lead_query(redirect_url: &str, dp_lead: Option<&str>) -> String {
    let base = redirect_url.trim();
    let Some(token) = dp_lead.map(str::trim).filter(|t| !t.is_empty()) else {
        return base.to_string();
    };
    let (without_frag, frag) = match base.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (base, None),
    };
    let sep = if without_frag.contains('?') { '&' } else { '?' };
    match frag {
        Some(f) => format!("{without_frag}{sep}dp_lead={token}#{f}"),
        None => format!("{without_frag}{sep}dp_lead={token}"),
    }
}

pub(crate) async fn deliver_form_submission_notifications(
    db: &Database,
    form_rec: &DaypressForm,
    entry_id: i64,
    data_map: &serde_json::Map<String, Value>,
    attachments: &[FormAttachmentMeta],
    source_url: &str,
) -> (String, String, String) {
    let settings: FormSettings = serde_json::from_str(&form_rec.settings_json).unwrap_or_default();

    // 1. Collect target admin recipients (default + matching conditional routes)
    let mut recipients: Vec<String> = Vec::new();
    for part in settings.recipient_email.split(',') {
        let trimmed = part.trim();
        if !trimmed.is_empty() && !recipients.iter().any(|r| r.eq_ignore_ascii_case(trimmed)) {
            recipients.push(trimmed.to_string());
        }
    }
    for route in &settings.conditional_routes {
        let field_val = data_map
            .get(&route.field)
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if evaluate_condition_match(field_val, &route.operator, &route.value) {
            for part in route.recipient_email.split(',') {
                let trimmed = part.trim();
                if !trimmed.is_empty()
                    && !recipients.iter().any(|r| r.eq_ignore_ascii_case(trimmed))
                {
                    recipients.push(trimmed.to_string());
                }
            }
        }
    }

    let mut email_status = "disabled".to_string();
    let mut email_error = String::new();

    if !recipients.is_empty() {
        let subj_tpl = if settings.email_subject_template.trim().is_empty() {
            "[Daypress Form] New submission: {{form_title}}"
        } else {
            settings.email_subject_template.trim()
        };
        let subject =
            interpolate_merge_tags(subj_tpl, data_map, &form_rec.title, entry_id, source_url);

        let mut summary_rows = Vec::new();
        let mut text_lines = Vec::new();
        for (k, v) in data_map {
            if k.starts_with("_np_") || k.starts_with("_dp_") {
                continue;
            }
            let val_str = v
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| v.to_string());
            summary_rows.push(format!(
                "<tr><td style=\"padding:8px 12px;border-bottom:1px solid #e5e7eb;font-weight:600;color:#111827;\">{}</td><td style=\"padding:8px 12px;border-bottom:1px solid #e5e7eb;color:#374151;\">{}</td></tr>",
                crate::templates::utils::escape_html(k),
                crate::templates::utils::escape_html(&val_str)
            ));
            text_lines.push(format!("{}: {}", k, val_str));
        }
        if !attachments.is_empty() {
            let att_names: Vec<String> = attachments
                .iter()
                .map(|a| format!("{} ({} B)", a.filename, a.size_bytes))
                .collect();
            summary_rows.push(format!(
                "<tr><td style=\"padding:8px 12px;border-bottom:1px solid #e5e7eb;font-weight:600;color:#111827;\">Attachments</td><td style=\"padding:8px 12px;border-bottom:1px solid #e5e7eb;color:#374151;\">{}</td></tr>",
                crate::templates::utils::escape_html(&att_names.join(", "))
            ));
        }

        let body_html = format!(
            "<div style=\"font-family:sans-serif;max-width:600px;\"><h3 style=\"margin-bottom:12px;\">New submission for {} (#{})</h3><table style=\"width:100%;border-collapse:collapse;border:1px solid #e5e7eb;\"><tbody>{}</tbody></table></div>",
            crate::templates::utils::escape_html(&form_rec.title),
            entry_id,
            summary_rows.join("")
        );
        let body_text = format!(
            "New submission for {} (#{}):\n{}",
            form_rec.title,
            entry_id,
            text_lines.join("\n")
        );

        email_status = "sent".to_string();
        for rcpt in &recipients {
            let msg = crate::email::EmailMessage {
                to: rcpt.clone(),
                subject: subject.clone(),
                body_html: body_html.clone(),
                body_text: body_text.clone(),
            };
            if let Err(e) = crate::email::send_transactional_email(db, &msg).await {
                email_status = "failed".to_string();
                email_error = e.to_string();
            }
        }
    }

    // 2. Optional User Auto-Responder
    if settings.auto_responder_enabled {
        let email_field_key = if settings.auto_responder_email_field.trim().is_empty() {
            "email"
        } else {
            settings.auto_responder_email_field.trim()
        };
        let user_email = data_map
            .get(email_field_key)
            .or_else(|| data_map.get("email"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if user_email.contains('@') {
            let subj_tpl = if settings.auto_responder_subject.trim().is_empty() {
                "We received your message — {{form_title}}"
            } else {
                settings.auto_responder_subject.trim()
            };
            let body_tpl = if settings.auto_responder_body.trim().is_empty() {
                "Hi,\n\nThank you for contacting us via {{form_title}}. We have received your submission (#{{entry_id}}) and will get back to you shortly."
            } else {
                settings.auto_responder_body.trim()
            };
            let auto_subj =
                interpolate_merge_tags(subj_tpl, data_map, &form_rec.title, entry_id, source_url);
            let auto_text =
                interpolate_merge_tags(body_tpl, data_map, &form_rec.title, entry_id, source_url);
            let auto_html = format!(
                "<div style=\"font-family:sans-serif;line-height:1.6;color:#1f2937;\">{}</div>",
                crate::templates::utils::escape_html(&auto_text).replace('\n', "<br/>")
            );
            let auto_msg = crate::email::EmailMessage {
                to: user_email.to_string(),
                subject: auto_subj,
                body_html: auto_html,
                body_text: auto_text,
            };
            match crate::email::send_transactional_email(db, &auto_msg).await {
                Ok(_) => {
                    if email_status == "disabled" {
                        email_status = "sent".to_string();
                    }
                }
                Err(e) => {
                    email_status = "failed".to_string();
                    if email_error.is_empty() {
                        email_error = format!("Auto-responder failed: {}", e);
                    }
                }
            }
        }
    }

    // 3. Optional Outbound Webhook (validated against SSRF guard before dispatch)
    let mut webhook_status = "none".to_string();
    let wh_url = settings.webhook_url.trim();
    if !wh_url.is_empty() {
        webhook_status = "failed".to_string();
        if Database::validate_webhook_target_url_ssrf(wh_url).is_ok() {
            if let Ok(client) =
                crate::adapters::database::webhooks_shortlinks::build_ssrf_safe_http_client(
                    std::time::Duration::from_secs(6),
                )
            {
                let wh_payload = serde_json::json!({
                    "event": "form.submitted",
                    "form_id": form_rec.id,
                    "form_title": form_rec.title,
                    "entry_id": entry_id,
                    "source_url": source_url,
                    "data": data_map,
                    "attachments": attachments,
                });
                if let Ok(resp) = client.post(wh_url).json(&wh_payload).send().await {
                    if resp.status().is_success() {
                        webhook_status = "sent".to_string();
                    }
                }
            }
        } else {
            webhook_status = "blocked_ssrf".to_string();
        }
    }

    let _ = db.update_form_entry_delivery_status(
        entry_id,
        &email_status,
        &email_error,
        &webhook_status,
    );

    (email_status, email_error, webhook_status)
}

pub(crate) fn extract_country_from_headers(headers: &HeaderMap) -> String {
    for key in ["cf-ipcountry", "x-vercel-ip-country", "x-country-code"] {
        if let Some(val) = headers.get(key).and_then(|v| v.to_str().ok()) {
            let clean = val.trim().to_uppercase();
            if clean.len() == 2 && clean != "XX" {
                return clean;
            }
        }
    }
    if let Some(lang) = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(first_tag) = lang.split(',').next() {
            let tag = first_tag.split(';').next().unwrap_or("").trim();
            if let Some((_, region)) = tag.split_once('-') {
                let r = region.trim().to_uppercase();
                if r.len() == 2 && r.chars().all(|c| c.is_ascii_alphabetic()) {
                    return r;
                }
            }
            let primary = tag.to_uppercase();
            if primary.len() == 2 && primary.chars().all(|c| c.is_ascii_alphabetic()) {
                return primary;
            }
        }
    }
    "XX".to_string()
}

pub(crate) async fn submit_form_handler(
    State(db): State<Database>,
    AxPath(id): AxPath<i64>,
    request: Request,
) -> Result<Response, AppError> {
    let (parts, body) = request.into_parts();
    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let content_type_lower = content_type.to_ascii_lowercase();
    let accept_lower = parts
        .headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    let peer_ip = crate::auth::client_ip(&parts);
    let ip = crate::auth::resolve_client_ip(&parts.headers, peer_ip.as_deref());

    let ua = parts
        .headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown");

    let referer_hdr = parts
        .headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(ip.as_bytes());
    let ip_hash = hex::encode(hasher.finalize());

    let form_rec_opt = db.get_form(id)?;
    let (form_settings, form_fields) = if let Some(ref frec) = form_rec_opt {
        let s: FormSettings = serde_json::from_str(&frec.settings_json).unwrap_or_default();
        let f: Vec<FormFieldSchema> = serde_json::from_str(&frec.schema_json).unwrap_or_default();
        (s, f)
    } else {
        (FormSettings::default(), Vec::new())
    };

    // 1. Per-IP Rate Limiter (HTTP 429 on flood)
    let limit_per_min = if form_settings.rate_limit_per_minute == 0 {
        10
    } else {
        form_settings.rate_limit_per_minute
    };
    if !db
        .form_rate_limiter
        .check_and_record(id, &ip_hash, limit_per_min)
    {
        return Err(AppError::TooManyRequests(
            "Too many form submissions from your IP address. Please wait a minute and try again."
                .to_string(),
        ));
    }

    let bytes = to_bytes(body, 25 * 1024 * 1024)
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    let mut data_map = serde_json::Map::new();
    let mut attachments: Vec<FormAttachmentMeta> = Vec::new();

    if content_type_lower.starts_with("multipart/form-data") {
        let req_with_body = Request::from_parts(parts.clone(), axum::body::Body::from(bytes));
        let mut multipart = Multipart::from_request(req_with_body, &db)
            .await
            .map_err(|e| AppError::BadRequest(format!("Multipart form error: {}", e)))?;

        while let Some(field) = multipart
            .next_field()
            .await
            .map_err(|e| AppError::BadRequest(e.to_string()))?
        {
            let field_name = field.name().unwrap_or("field").to_string();
            if let Some(raw_fname) = field.file_name().map(|s| s.to_string()) {
                let mime_type = field
                    .content_type()
                    .unwrap_or("application/octet-stream")
                    .to_string();
                let file_bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(e.to_string()))?;
                if file_bytes.is_empty() || raw_fname.trim().is_empty() {
                    continue;
                }
                let Some(safe_fname) = crate::media::sanitize_filename(&raw_fname) else {
                    return Err(AppError::BadRequest("Invalid attachment filename.".into()));
                };
                let ext = Path::new(&safe_fname)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();

                // Block executable/script extensions unconditionally
                if matches!(
                    ext.as_str(),
                    "php"
                        | "phtml"
                        | "exe"
                        | "sh"
                        | "bat"
                        | "cmd"
                        | "js"
                        | "mjs"
                        | "html"
                        | "htm"
                        | "svg"
                ) {
                    return Err(AppError::BadRequest(format!(
                        "File extension .{} is not allowed.",
                        ext
                    )));
                }

                // Check field-level extension allowlist & max MB
                let field_schema = form_fields.iter().find(|f| f.name == field_name);
                let max_mb = field_schema
                    .map(|f| f.max_file_size_mb.max(1))
                    .unwrap_or(10) as usize;
                if file_bytes.len() > max_mb * 1024 * 1024 {
                    return Err(AppError::BadRequest(format!(
                        "File '{}' exceeds the {} MB limit.",
                        safe_fname, max_mb
                    )));
                }
                if let Some(fschema) = field_schema {
                    if !fschema.accept_extensions.trim().is_empty() {
                        let allowed: Vec<String> = fschema
                            .accept_extensions
                            .split(',')
                            .map(|s| s.trim().trim_start_matches('.').to_lowercase())
                            .filter(|s| !s.is_empty())
                            .collect();
                        if !allowed.is_empty() && !allowed.iter().any(|a| a == &ext) {
                            return Err(AppError::BadRequest(format!(
                                "File '{}' must be one of: {}",
                                safe_fname, fschema.accept_extensions
                            )));
                        }
                    }
                }

                let dir = Path::new("data")
                    .join("form-submissions")
                    .join(id.to_string());
                let _ = fs::create_dir_all(&dir);
                let unique_name =
                    format!("{}_{}", chrono::Utc::now().timestamp_millis(), safe_fname);
                let stored_path = dir.join(&unique_name);
                fs::write(&stored_path, &file_bytes)
                    .map_err(|e| AppError::Internal(format!("Failed to store upload: {}", e)))?;

                let stored_path_str = stored_path.to_string_lossy().replace('\\', "/");
                attachments.push(FormAttachmentMeta {
                    field_name: field_name.clone(),
                    filename: unique_name.clone(),
                    original_name: safe_fname.clone(),
                    stored_path: stored_path_str,
                    mime_type,
                    size_bytes: file_bytes.len() as u64,
                });
                data_map.insert(field_name, Value::String(unique_name));
            } else {
                let txt = field.text().await.unwrap_or_default();
                if let Some(existing) = data_map.get_mut(&field_name) {
                    let prev = existing.as_str().unwrap_or("").to_string();
                    *existing = Value::String(if prev.is_empty() {
                        txt
                    } else {
                        format!("{}, {}", prev, txt)
                    });
                } else {
                    data_map.insert(field_name, Value::String(txt));
                }
            }
        }
    } else if content_type_lower.starts_with("application/x-www-form-urlencoded") {
        data_map = parse_form_urlencoded_body(&bytes);
    } else {
        let raw_val: Value = serde_json::from_slice(&bytes)
            .map_err(|e| AppError::BadRequest(format!("Invalid form submission: {}", e)))?;
        let payload_data = match raw_val.get("data") {
            Some(d) if d.is_object() => d.clone(),
            _ => raw_val,
        };
        if let Some(obj) = payload_data.as_object() {
            for (k, v) in obj {
                data_map.insert(k.clone(), v.clone());
            }
        }
    }

    // 2. Optional Turnstile / hCaptcha Verification (HTTP 400 on invalid token)
    let provider = form_settings.captcha_provider.trim().to_lowercase();
    let captcha_secret = if !form_settings.captcha_secret_key.trim().is_empty() {
        form_settings.captcha_secret_key.trim().to_string()
    } else {
        db.get_secret_or_form_override("captcha_secret_key", id)
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    if (provider == "turnstile" || provider == "hcaptcha") && !captcha_secret.is_empty() {
        let token = data_map
            .get("cf-turnstile-response")
            .or_else(|| data_map.get("h-captcha-response"))
            .or_else(|| data_map.get("_captcha_token"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        if token.is_empty() {
            return Err(AppError::BadRequest(
                "Captcha verification token is required.".to_string(),
            ));
        }

        let is_test_bypass = captcha_secret.starts_with("test_") && token == "PASS_TEST_TOKEN";
        if !is_test_bypass {
            let verify_url = if provider == "turnstile" {
                "https://challenges.cloudflare.com/turnstile/v0/siteverify"
            } else {
                "https://api.hcaptcha.com/siteverify"
            };
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let resp = client
                .post(verify_url)
                .header(
                    reqwest::header::CONTENT_TYPE,
                    "application/x-www-form-urlencoded",
                )
                .body(format!(
                    "secret={}&response={}",
                    captcha_secret,
                    token.as_str()
                ))
                .send()
                .await
                .map_err(|_| AppError::BadRequest("Captcha verification request failed.".into()))?;
            let body_json: Value = resp.json().await.unwrap_or_default();
            if body_json.get("success").and_then(|v| v.as_bool()) != Some(true) {
                return Err(AppError::BadRequest(
                    "Captcha verification failed.".to_string(),
                ));
            }
        }
    }

    // 3. Anti-Spam Honeypot (`_np_hp`) & Minimum Submit Timestamp Trap (`_dp_ts`)
    // Quarantined into `status = "spam"` in SQLite so false positives are never lost!
    let mut is_spam = false;
    if let Some(hp) = data_map.get("_np_hp").and_then(|v| v.as_str()) {
        if !hp.trim().is_empty() {
            is_spam = true;
        }
    }
    if !is_spam && form_settings.min_submit_seconds > 0 {
        if let Some(ts_val) = data_map.get("_dp_ts") {
            let rendered_ms = ts_val
                .as_i64()
                .or_else(|| ts_val.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
                .unwrap_or(0);
            if rendered_ms > 0 {
                let normalized_ms = if rendered_ms < 10_000_000_000 {
                    rendered_ms * 1000
                } else {
                    rendered_ms
                };
                let now_ms = chrono::Utc::now().timestamp_millis();
                let elapsed_ms = now_ms - normalized_ms;
                if elapsed_ms >= 0 && elapsed_ms < (form_settings.min_submit_seconds as i64 * 1000)
                {
                    is_spam = true;
                }
            }
        }
    }

    let source_url = data_map
        .get("_source_url")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| referer_hdr.clone());

    // Clean internal verification tokens before storing in data_json
    let mut clean_map = data_map.clone();
    clean_map.remove("_np_hp");
    clean_map.remove("_dp_ts");
    clean_map.remove("cf-turnstile-response");
    clean_map.remove("h-captcha-response");
    clean_map.remove("_captcha_token");

    let data_str =
        serde_json::to_string(&Value::Object(clean_map.clone())).unwrap_or_else(|_| "{}".into());
    let attachments_str = serde_json::to_string(&attachments).unwrap_or_else(|_| "[]".to_string());

    if is_spam {
        let _ = db.submit_form_entry_full(
            id,
            &data_str,
            &attachments_str,
            "spam",
            "disabled",
            "none",
            &source_url,
            &ip_hash,
            ua,
        )?;
        return Err(AppError::BadRequest(
            "Spam submission detected and quarantined.".to_string(),
        ));
    }

    // 4. Server-Side Schema Validation (required, numeric bounds, lengths, regex, presets, threshold_rule)
    if !form_fields.is_empty() {
        let field_errors = validate_form_submission(&form_fields, &clean_map);
        if !field_errors.is_empty() {
            let first_msg = field_errors
                .values()
                .next()
                .cloned()
                .unwrap_or_else(|| "Validation failed.".to_string());
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({
                    "status": "error",
                    "message": first_msg,
                    "fields": field_errors,
                })),
            )
                .into_response());
        }
    }

    // 5. Lead Scoring & Universal Attribution Extraction
    let lead_score = compute_lead_score(&form_fields, &form_settings, &clean_map);
    let attribution_map = extract_attribution_map(&clean_map, &source_url, &referer_hdr);
    let attribution_json = serde_json::to_string(&Value::Object(attribution_map.clone()))
        .unwrap_or_else(|_| "{}".to_string());

    let has_email_targets = !form_settings.recipient_email.trim().is_empty()
        || !form_settings.conditional_routes.is_empty()
        || form_settings.auto_responder_enabled;
    let initial_email_status = if has_email_targets {
        "queued"
    } else {
        "disabled"
    };
    let initial_webhook_status = if !form_settings.webhook_url.trim().is_empty() {
        "queued"
    } else {
        "none"
    };

    // 6. Fail-Safe SQLite Vault Commit BEFORE SMTP, Webhook, or CRM Dispatch
    let entry_id = db.submit_form_entry_full(
        id,
        &data_str,
        &attachments_str,
        "unread",
        initial_email_status,
        initial_webhook_status,
        &source_url,
        &ip_hash,
        ua,
    )?;
    let _ = db.update_form_entry_lead_metadata(entry_id, lead_score, &attribution_json);

    // 7. Record Cookieless Analytics Conversion (`form_submit`)
    let visitor_hash = db.compute_daily_visitor_hash_from_parts(&ip, ua);
    let (browser, os, fallback_device) =
        crate::adapters::database::analytics::parse_ua_telemetry(ua);
    let country = extract_country_from_headers(&parts.headers);
    let utm_source = attribution_map.get("_utm_source").and_then(|v| v.as_str());
    let utm_medium = attribution_map.get("_utm_medium").and_then(|v| v.as_str());
    let utm_campaign = attribution_map
        .get("_utm_campaign")
        .and_then(|v| v.as_str());
    let req_host = parts
        .headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok());
    let form_title_for_goal = form_rec_opt
        .as_ref()
        .map(|f| f.title.as_str())
        .unwrap_or("Form");
    let _ = db.record_analytics_beacon(
        &visitor_hash,
        if source_url.is_empty() {
            "/"
        } else {
            &source_url
        },
        "",
        req_host,
        fallback_device,
        browser,
        os,
        &country,
        utm_source,
        utm_medium,
        utm_campaign,
        "form_submit",
        Some(&format!("Form: {}", form_title_for_goal)),
        None,
        None,
    );

    // 8. Dispatch Admin Notifications, User Auto-Responder, Outbound Webhook & GoHighLevel CRM
    let _ = db.dispatch_outbound_webhook_event(
        "form.submitted",
        serde_json::json!({
            "form_id": id,
            "form_title": form_title_for_goal,
            "entry_id": entry_id,
            "source_url": source_url,
            "lead_score": lead_score,
            "attribution": attribution_map,
            "fields": clean_map,
        }),
    );

    let mut email_status = "disabled".to_string();
    let mut webhook_status = "none".to_string();
    let mut crm_status = "none".to_string();

    if let Some(form_rec) = form_rec_opt {
        let (es, _email_error, ws) = deliver_form_submission_notifications(
            &db,
            &form_rec,
            entry_id,
            &clean_map,
            &attachments,
            &source_url,
        )
        .await;
        email_status = es;
        webhook_status = ws;

        if form_settings.ghl_enabled {
            match dispatch_ghl_job_with_options(
                &db,
                &form_rec,
                &form_fields,
                &form_settings,
                entry_id,
                &clean_map,
                &attribution_map,
                lead_score,
                &source_url,
                GhlClientOptions::default(),
            )
            .await
            {
                Ok(outcome) => {
                    crm_status = outcome.crm_status;
                }
                Err(e) => {
                    tracing::warn!("GHL dispatch error for entry {}: {}", entry_id, e);
                    crm_status = "failed".to_string();
                    let _ = db.update_form_entry_crm_status(
                        entry_id,
                        "failed",
                        None,
                        Some(&e.to_string()),
                    );
                }
            }
        }
    }

    // 9. Optional One-Time Thank-You Guard Token (`dp_lead`) & PRG `303 See Other`
    let dp_lead = if form_settings.thankyou_guard_enabled {
        db.create_thankyou_token(id, entry_id, THANKYOU_TOKEN_DEFAULT_TTL_SECS)
            .ok()
    } else {
        None
    };

    let raw_redirect = form_settings.redirect_url.trim();
    let redirect_with_token = if is_safe_redirect_target(raw_redirect) {
        append_dp_lead_query(raw_redirect, dp_lead.as_deref())
    } else {
        raw_redirect.to_string()
    };

    let wants_json = content_type_lower.starts_with("application/json")
        || accept_lower.contains("application/json");
    if form_settings.redirect_mode == "prg_303"
        && !wants_json
        && is_safe_redirect_target(raw_redirect)
    {
        return Ok((
            StatusCode::SEE_OTHER,
            [(header::LOCATION, redirect_with_token)],
            axum::body::Body::empty(),
        )
            .into_response());
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "status": "success",
        "entry_id": entry_id,
        "entry_status": "unread",
        "email_status": email_status,
        "webhook_status": webhook_status,
        "crm_status": crm_status,
        "message": form_settings.success_message,
        "redirect_url": redirect_with_token,
        "dp_lead": dp_lead,
        "lead_score": lead_score,
        "conversion_event": form_settings.conversion_event_name,
        "gtag_send_to": form_settings.gtag_send_to,
        "fbq_event_name": form_settings.fbq_event_name,
        "adflow_lead_label": form_settings.adflow_lead_label,
    }))
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_parse_form_urlencoded_joins_repeated_keys_and_decodes_utf8() {
        let raw =
            b"name=Jan+de+Vries&interests=Zonnepanelen&interests=Warmtepomp&city=%C3%A9%C3%A9n";
        let map = parse_form_urlencoded_body(raw);
        assert_eq!(map["name"], "Jan de Vries");
        assert_eq!(map["interests"], "Zonnepanelen, Warmtepomp");
        assert_eq!(map["city"], "één");
    }

    #[test]
    fn test_decode_form_urlencoded_multibyte_after_percent_never_panics() {
        assert_eq!(decode_form_urlencoded_component("%aé"), "%aé");
        assert_eq!(decode_form_urlencoded_component("%€"), "%€");
        assert_eq!(decode_form_urlencoded_component("%C3%A9"), "é");
        assert_eq!(decode_form_urlencoded_component("100%a"), "100%a");
        assert_eq!(decode_form_urlencoded_component("trailing%"), "trailing%");
    }

    #[test]
    fn test_validate_presets_and_threshold_rule() {
        let fields = vec![
            FormFieldSchema {
                name: "postcode".to_string(),
                label: "Postcode".to_string(),
                required: true,
                validator_preset: "nl_postcode".to_string(),
                ..Default::default()
            },
            FormFieldSchema {
                name: "mobiel".to_string(),
                label: "Mobiel".to_string(),
                validator_preset: "nl_mobile_06_suffix".to_string(),
                ..Default::default()
            },
            FormFieldSchema {
                name: "provincie".to_string(),
                label: "Provincie".to_string(),
                required: true,
                ..Default::default()
            },
            FormFieldSchema {
                name: "inkomen".to_string(),
                label: "Bruto Inkomen".to_string(),
                required: true,
                threshold_rule: Some(FieldThresholdRule {
                    depends_on_field: "provincie".to_string(),
                    triggers: vec![ThresholdTrigger {
                        match_value: "Noord-Holland".to_string(),
                        min: Some(45000.0),
                        max: None,
                        error_message: "Minimum inkomen in Noord-Holland is €45.000".to_string(),
                    }],
                }),
                ..Default::default()
            },
        ];

        let mut bad = serde_json::Map::new();
        bad.insert("postcode".to_string(), Value::String("0123 AB".to_string()));
        bad.insert("mobiel".to_string(), Value::String("1234".to_string()));
        bad.insert(
            "provincie".to_string(),
            Value::String("Noord-Holland".to_string()),
        );
        bad.insert("inkomen".to_string(), Value::String("38000".to_string()));

        let errs = validate_form_submission(&fields, &bad);
        assert!(errs.contains_key("postcode"));
        assert!(errs.contains_key("mobiel"));
        assert_eq!(
            errs.get("inkomen").map(String::as_str),
            Some("Minimum inkomen in Noord-Holland is €45.000")
        );

        let mut good = serde_json::Map::new();
        good.insert("postcode".to_string(), Value::String("1012 AB".to_string()));
        good.insert("mobiel".to_string(), Value::String("12345678".to_string()));
        good.insert(
            "provincie".to_string(),
            Value::String("Noord-Holland".to_string()),
        );
        good.insert("inkomen".to_string(), Value::String("52000".to_string()));
        assert!(validate_form_submission(&fields, &good).is_empty());
    }

    #[test]
    fn test_lead_score_formulas() {
        let mut scores_a = HashMap::new();
        scores_a.insert("Direct".to_string(), 6);
        scores_a.insert("Orientatie".to_string(), 2);

        let mut scores_b = HashMap::new();
        scores_b.insert("Eigenaar".to_string(), 5);

        let fields = vec![
            FormFieldSchema {
                name: "termijn".to_string(),
                option_scores: scores_a,
                ..Default::default()
            },
            FormFieldSchema {
                name: "eigendom".to_string(),
                option_scores: scores_b,
                ..Default::default()
            },
        ];

        let mut data = serde_json::Map::new();
        data.insert("termijn".to_string(), Value::String("Direct".to_string()));
        data.insert(
            "eigendom".to_string(),
            Value::String("Eigenaar".to_string()),
        );

        let settings_clamped = FormSettings {
            lead_scoring_enabled: true,
            lead_score_formula: "sum_clamped_1_10".to_string(),
            ..Default::default()
        };
        assert_eq!(
            compute_lead_score(&fields, &settings_clamped, &data),
            Some(10)
        );

        let settings_raw = FormSettings {
            lead_scoring_enabled: true,
            lead_score_formula: "raw_sum".to_string(),
            ..Default::default()
        };
        assert_eq!(compute_lead_score(&fields, &settings_raw, &data), Some(11));

        let settings_offset = FormSettings {
            lead_scoring_enabled: true,
            lead_score_formula: "offset_minus_2_1_10".to_string(),
            ..Default::default()
        };
        assert_eq!(
            compute_lead_score(&fields, &settings_offset, &data),
            Some(9)
        );
    }

    #[tokio::test]
    async fn test_submit_form_handler_urlencoded_prg_303_fetch_json_validation_and_dry_run() {
        use axum::{body::Body, routing::post};
        use tower::ServiceExt;

        let db = Database::new_in_memory().expect("in-memory db");
        let mut opt_scores = HashMap::new();
        opt_scores.insert("Zakelijk".to_string(), 8);

        let form_id = db
            .save_form_record(&CreateFormRequest {
                id: None,
                title: "Offerte Funnel".to_string(),
                fields: vec![
                    FormFieldSchema {
                        name: "postcode".to_string(),
                        label: "Postcode".to_string(),
                        required: true,
                        validator_preset: "nl_postcode".to_string(),
                        ..Default::default()
                    },
                    FormFieldSchema {
                        name: "segment".to_string(),
                        label: "Segment".to_string(),
                        required: true,
                        option_scores: opt_scores,
                        ..Default::default()
                    },
                ],
                settings: FormSettings {
                    redirect_url: "/bedankt".to_string(),
                    redirect_mode: "prg_303".to_string(),
                    thankyou_guard_enabled: true,
                    lead_scoring_enabled: true,
                    lead_score_formula: "sum_clamped_1_10".to_string(),
                    conversion_event_name: "generate_lead".to_string(),
                    gtag_send_to: "AW-123/abc".to_string(),
                    fbq_event_name: "Lead".to_string(),
                    adflow_lead_label: "offerte".to_string(),
                    ghl_enabled: true,
                    ghl_dry_run: true,
                    ..Default::default()
                },
            })
            .unwrap();

        let app = Router::new()
            .route(
                "/wp-json/daypress/v1/forms/{id}/submit",
                post(submit_form_handler),
            )
            .with_state(db.clone());

        // 1. Invalid postcode returns 422 JSON with fields map
        let invalid_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/wp-json/daypress/v1/forms/{form_id}/submit"))
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .header("Accept", "application/json")
                    .body(Body::from("postcode=BAD&segment=Zakelijk"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(invalid_res.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let invalid_body = to_bytes(invalid_res.into_body(), usize::MAX).await.unwrap();
        let invalid_json: Value = serde_json::from_slice(&invalid_body).unwrap();
        assert_eq!(invalid_json["status"], "error");
        assert!(invalid_json["fields"]["postcode"].is_string());

        // 2. Native non-AJAX form POST returns 303 See Other with dp_lead token
        let prg_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/wp-json/daypress/v1/forms/{form_id}/submit"))
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .header("Accept", "text/html,application/xhtml+xml")
                    .body(Body::from(
                        "postcode=1012+AB&segment=Zakelijk&_gclid=GCLID_PRG&_attribution_channel=Google+Ads",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(prg_res.status(), StatusCode::SEE_OTHER);
        let loc = prg_res
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(loc.starts_with("/bedankt?dp_lead="), "loc={loc}");
        let token = loc.split("dp_lead=").nth(1).unwrap();
        let consumed = db.consume_thankyou_token(token).unwrap();
        assert!(consumed.is_some());
        assert_eq!(db.consume_thankyou_token(token).unwrap(), None);

        // 3. fetch() caller with Accept: application/json gets 200 OK JSON even when prg_303 is configured
        let fetch_res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/wp-json/daypress/v1/forms/{form_id}/submit"))
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .header("Accept", "application/json")
                    .body(Body::from(
                        "postcode=1012+AB&segment=Zakelijk&_utm_source=google&_gclid=GCLID_FETCH",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(fetch_res.status(), StatusCode::OK);
        let fetch_body = to_bytes(fetch_res.into_body(), usize::MAX).await.unwrap();
        let fetch_json: Value = serde_json::from_slice(&fetch_body).unwrap();
        assert_eq!(fetch_json["status"], "success");
        assert_eq!(fetch_json["success"], true);
        assert_eq!(fetch_json["lead_score"], 8);
        assert_eq!(fetch_json["crm_status"], "dry_run");
        assert_eq!(fetch_json["conversion_event"], "generate_lead");
        assert_eq!(fetch_json["gtag_send_to"], "AW-123/abc");
        assert_eq!(fetch_json["fbq_event_name"], "Lead");
        assert_eq!(fetch_json["adflow_lead_label"], "offerte");
        assert!(fetch_json["dp_lead"].as_str().unwrap().len() > 10);
        assert!(fetch_json["redirect_url"]
            .as_str()
            .unwrap()
            .starts_with("/bedankt?dp_lead="));

        let eid = fetch_json["entry_id"].as_i64().unwrap();
        let crm_info = db.get_form_entry_crm_info(eid).unwrap().unwrap();
        assert_eq!(crm_info.lead_score, Some(8));
        assert_eq!(crm_info.crm_status, "dry_run");
        assert!(crm_info.attribution_json.contains("GCLID_FETCH"));
    }
}
