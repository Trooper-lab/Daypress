//! Integrations, Encrypted Secrets, Custom Fonts & GHL CRM Queue REST Endpoints.

use crate::auth::AdminUser;
use crate::crypto::secrets::mask_secret_value;
use crate::db::Database;
use crate::errors::AppError;
use crate::integrations::ghl::{
    build_ghl_http_client, resolve_ghl_base_url, GhlClientOptions, DEFAULT_GHL_API_VERSION,
};
use crate::integrations::monday::{
    build_monday_http_client, fetch_monday_boards, resolve_monday_api_url,
    resolve_monday_api_version, test_monday_connection, MondayClientOptions, MONDAY_PROVIDER_NAME,
};
use crate::models::{CustomFontFace, FormSettings};
use axum::{
    body::Bytes,
    extract::{Path as AxPath, Query, State},
    response::Json,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

pub const CUSTOM_FONTS_OPTION_KEY: &str = "daypress_custom_fonts";

fn is_valid_secret_key_name(key: &str) -> bool {
    let trimmed = key.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 160
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))
}

#[derive(Debug, Deserialize, Default)]
pub struct SingleSecretUpdate {
    pub key: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub clear: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
pub struct SecretsUpdatePayload {
    pub key: Option<String>,
    pub value: Option<String>,
    pub clear: Option<bool>,
    #[serde(default)]
    pub secrets: HashMap<String, String>,
    #[serde(default)]
    pub clear_keys: Vec<String>,
    #[serde(default)]
    pub updates: Vec<SingleSecretUpdate>,
}

/// `GET /d-admin/api/secrets` — lists secret metadata (configured status & UTF-8 masked preview only).
/// NEVER returns plaintext secrets or raw ciphertext envelopes.
pub async fn get_admin_secrets_handler(
    _auth: AdminUser,
    State(db): State<Database>,
) -> Result<Json<Value>, AppError> {
    let keys = db.list_secret_metadata()?;
    Ok(Json(serde_json::json!({ "keys": keys })))
}

/// `POST /d-admin/api/secrets` — encrypts and persists secrets into `daypress_site_secrets`.
/// Empty values preserve existing stored secrets unless `clear: true` is specified.
pub async fn save_admin_secrets_handler(
    _auth: AdminUser,
    State(db): State<Database>,
    Json(payload): Json<SecretsUpdatePayload>,
) -> Result<Json<Value>, AppError> {
    let mut ops: Vec<(String, Option<String>, bool)> = Vec::new();

    if let Some(k) = payload.key {
        ops.push((k, payload.value, payload.clear.unwrap_or(false)));
    }
    for item in payload.updates {
        ops.push((item.key, item.value, item.clear.unwrap_or(false)));
    }
    for (k, v) in payload.secrets {
        ops.push((k, Some(v), false));
    }
    for k in payload.clear_keys {
        ops.push((k, None, true));
    }

    if ops.is_empty() {
        return Err(AppError::BadRequest(
            "Provide 'key' or 'secrets' or 'updates' to modify secrets.".to_string(),
        ));
    }

    for (raw_key, val_opt, clear) in ops {
        let key = raw_key.trim();
        if !is_valid_secret_key_name(key) {
            return Err(AppError::BadRequest(format!(
                "Invalid secret key name '{raw_key}'."
            )));
        }
        if clear {
            db.delete_secret(key)?;
        } else if let Some(val) = val_opt {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                db.set_secret(key, trimmed)?;
            }
        }
    }

    let keys = db.list_secret_metadata()?;
    Ok(Json(serde_json::json!({
        "success": true,
        "keys": keys
    })))
}

#[derive(Debug, Deserialize, Default)]
pub struct FontsActionPayload {
    pub action: Option<String>,
    pub font: Option<CustomFontFace>,
    pub fonts: Option<Vec<CustomFontFace>>,
    pub family: Option<String>,
    pub weight: Option<String>,
    pub style: Option<String>,
    pub url: Option<String>,
    pub format: Option<String>,
}

/// Validates and normalizes a [`CustomFontFace`] entry using `daypress_ast::sanitize_media_url`.
pub fn validate_and_sanitize_custom_font(raw: &CustomFontFace) -> Result<CustomFontFace, AppError> {
    let family: String = raw
        .family
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '\'' | ';' | '{' | '}' | '<' | '>'))
        .take(100)
        .collect();
    if family.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Custom font 'family' is required.".to_string(),
        ));
    }

    let candidate = daypress_ast::sanitize_media_url(raw.url.trim());
    let valid_scheme = (candidate.starts_with('/') && !candidate.starts_with("//"))
        || candidate.starts_with("https://")
        || candidate.starts_with("http://");
    let has_forbidden = candidate
        .chars()
        .any(|c| c.is_control() || matches!(c, '"' | '\'' | '(' | ')' | '\\' | '<' | '>'));
    if candidate.is_empty() || !valid_scheme || has_forbidden {
        return Err(AppError::BadRequest(
            "Custom font 'url' must be a valid local (/uploads/...) or http(s):// font URL."
                .to_string(),
        ));
    }

    let weight_clean: String = raw
        .weight
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
        .take(24)
        .collect();
    let weight = if weight_clean.trim().is_empty() {
        "400".to_string()
    } else {
        weight_clean.trim().to_string()
    };

    let style = match raw.style.trim().to_ascii_lowercase().as_str() {
        "italic" => "italic".to_string(),
        "oblique" => "oblique".to_string(),
        _ => "normal".to_string(),
    };

    let format = match raw.format.trim().to_ascii_lowercase().as_str() {
        "woff" => "woff".to_string(),
        "ttf" | "truetype" => "truetype".to_string(),
        "otf" | "opentype" => "opentype".to_string(),
        _ => "woff2".to_string(),
    };

    Ok(CustomFontFace {
        family: family.trim().to_string(),
        weight,
        style,
        url: candidate,
        format,
    })
}

/// Loads `daypress_custom_fonts` from SQLite options.
pub fn load_custom_fonts_from_db(db: &Database) -> Vec<CustomFontFace> {
    db.get_option(CUSTOM_FONTS_OPTION_KEY)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<CustomFontFace>>(&raw).ok())
        .unwrap_or_default()
}

/// Registers (upserts) a single custom font face in `daypress_custom_fonts` and invalidates hot cache.
pub fn register_custom_font_in_db(
    db: &Database,
    raw_font: &CustomFontFace,
) -> Result<Vec<CustomFontFace>, AppError> {
    let clean = validate_and_sanitize_custom_font(raw_font)?;
    let mut fonts = load_custom_fonts_from_db(db);
    if let Some(existing) = fonts.iter_mut().find(|f| {
        f.family.eq_ignore_ascii_case(&clean.family)
            && f.weight.eq_ignore_ascii_case(&clean.weight)
            && f.style.eq_ignore_ascii_case(&clean.style)
    }) {
        *existing = clean;
    } else {
        fonts.push(clean);
    }
    let json = serde_json::to_string(&fonts)
        .map_err(|e| AppError::Internal(format!("Failed to serialize custom fonts: {e}")))?;
    db.set_option(CUSTOM_FONTS_OPTION_KEY, &json)?;
    Ok(fonts)
}

/// `GET /d-admin/api/fonts` — returns registered custom `@font-face` entries.
pub async fn get_admin_fonts_handler(
    _auth: AdminUser,
    State(db): State<Database>,
) -> Result<Json<Value>, AppError> {
    let fonts = load_custom_fonts_from_db(&db);
    Ok(Json(serde_json::json!({ "fonts": fonts })))
}

/// `POST /d-admin/api/fonts` — validates and registers custom `@font-face` entries in `daypress_custom_fonts`.
pub async fn save_admin_fonts_handler(
    _auth: AdminUser,
    State(db): State<Database>,
    Json(payload): Json<FontsActionPayload>,
) -> Result<Json<Value>, AppError> {
    if payload.action.as_deref() == Some("delete") {
        let mut fonts = load_custom_fonts_from_db(&db);
        let fam = payload.family.as_deref().unwrap_or("").trim();
        let url = payload.url.as_deref().unwrap_or("").trim();
        fonts.retain(|f| {
            let match_fam = !fam.is_empty() && f.family.eq_ignore_ascii_case(fam);
            let match_url = !url.is_empty() && f.url == url;
            match (!fam.is_empty(), !url.is_empty()) {
                (true, true) => !(match_fam && match_url),
                (true, false) => !match_fam,
                (false, true) => !match_url,
                (false, false) => true,
            }
        });
        let json = serde_json::to_string(&fonts)
            .map_err(|e| AppError::Internal(format!("Failed to serialize custom fonts: {e}")))?;
        db.set_option(CUSTOM_FONTS_OPTION_KEY, &json)?;
        return Ok(Json(serde_json::json!({ "success": true, "fonts": fonts })));
    }

    if let Some(list) = payload.fonts {
        let mut validated = Vec::with_capacity(list.len());
        for item in &list {
            validated.push(validate_and_sanitize_custom_font(item)?);
        }
        let json = serde_json::to_string(&validated)
            .map_err(|e| AppError::Internal(format!("Failed to serialize custom fonts: {e}")))?;
        db.set_option(CUSTOM_FONTS_OPTION_KEY, &json)?;
        return Ok(Json(
            serde_json::json!({ "success": true, "fonts": validated }),
        ));
    }

    let font = payload.font.unwrap_or(CustomFontFace {
        family: payload.family.unwrap_or_default(),
        weight: payload.weight.unwrap_or_else(|| "400".to_string()),
        style: payload.style.unwrap_or_else(|| "normal".to_string()),
        url: payload.url.unwrap_or_default(),
        format: payload.format.unwrap_or_else(|| "woff2".to_string()),
    });
    let fonts = register_custom_font_in_db(&db, &font)?;
    Ok(Json(serde_json::json!({ "success": true, "fonts": fonts })))
}

#[derive(Debug, Deserialize, Default)]
pub struct GhlTestRequest {
    pub form_id: Option<i64>,
    pub base_url_override: Option<String>,
}

/// `POST /wp-json/daypress/v1/integrations/ghl/test` — tests GoHighLevel LeadConnector v2 connectivity.
pub(crate) async fn test_ghl_connection_v1_handler(
    _auth: AdminUser,
    State(db): State<Database>,
    body: Bytes,
) -> Result<Json<Value>, AppError> {
    let req: GhlTestRequest = if body.is_empty() {
        GhlTestRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| AppError::BadRequest(format!("Invalid GHL test payload: {e}")))?
    };

    let fid = req.form_id.unwrap_or(0);
    let location_id = db
        .get_secret_or_form_override("ghl_location_id", fid)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::BadRequest("GHL location ID (ghl_location_id) is not configured.".to_string())
        })?;
    let api_token = db
        .get_secret_or_form_override("ghl_api_token", fid)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::BadRequest("GHL API token (ghl_api_token) is not configured.".to_string())
        })?;

    let mut form_settings = if fid > 0 {
        db.get_form(fid)?
            .and_then(|f| serde_json::from_str::<FormSettings>(&f.settings_json).ok())
            .unwrap_or_default()
    } else {
        FormSettings::default()
    };
    if let Some(ov) = req.base_url_override.filter(|s| !s.trim().is_empty()) {
        form_settings.ghl_base_url_override = Some(ov);
    }

    let base_url = resolve_ghl_base_url(&form_settings, GhlClientOptions::default())?;
    let client = build_ghl_http_client(GhlClientOptions::default())?;
    let api_version = if form_settings.ghl_api_version.trim().is_empty() {
        DEFAULT_GHL_API_VERSION
    } else {
        form_settings.ghl_api_version.trim()
    };

    let url = format!("{base_url}/locations/{location_id}");
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {api_token}"))
        .header("Version", api_version)
        .header("Accept", "application/json")
        .send()
        .await;

    let masked_loc = mask_secret_value(&location_id);
    match resp {
        Ok(r) => {
            let status = r.status().as_u16();
            let text = r.text().await.unwrap_or_default();
            let connected = (200..300).contains(&status);
            let snippet: String = text.chars().take(300).collect();
            Ok(Json(serde_json::json!({
                "success": connected,
                "connected": connected,
                "http_status": status,
                "location_id_masked": masked_loc,
                "message": if connected {
                    "GoHighLevel LeadConnector v2 connection verified.".to_string()
                } else {
                    format!("GHL API returned HTTP {status}: {snippet}")
                }
            })))
        }
        Err(e) => {
            let msg: String = e.to_string().chars().take(300).collect();
            Ok(Json(serde_json::json!({
                "success": false,
                "connected": false,
                "http_status": serde_json::Value::Null,
                "location_id_masked": masked_loc,
                "message": format!("GHL network request failed: {msg}")
            })))
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct GhlQueueQuery {
    pub entry_id: Option<i64>,
    pub status: Option<String>,
    pub limit: Option<usize>,
}

/// `GET /wp-json/daypress/v1/integrations/ghl/queue` — lists CRM sync queue jobs and status summary.
pub(crate) async fn list_ghl_queue_v1_handler(
    _auth: AdminUser,
    State(db): State<Database>,
    Query(query): Query<GhlQueueQuery>,
) -> Result<Json<Value>, AppError> {
    let summary = db.get_crm_sync_queue_summary()?;
    let jobs = db.list_crm_sync_jobs(
        query.entry_id,
        query.status.as_deref(),
        query.limit.unwrap_or(100),
    )?;
    Ok(Json(serde_json::json!({
        "summary": summary,
        "jobs": jobs
    })))
}

/// `POST /wp-json/daypress/v1/integrations/ghl/retry/{job_id}` — resets a CRM sync job and triggers immediate execution.
pub(crate) async fn retry_ghl_job_v1_handler(
    _auth: AdminUser,
    State(db): State<Database>,
    AxPath(job_id): AxPath<i64>,
) -> Result<Json<Value>, AppError> {
    let reset = db.reset_crm_sync_job_for_immediate_retry(job_id)?;
    if !reset {
        let existing = db
            .list_crm_sync_jobs(None, None, 500)?
            .into_iter()
            .find(|j| j.id == job_id);
        return match existing {
            Some(job) if job.dry_run => Err(AppError::BadRequest(
                "Dry-run CRM jobs cannot be retried against live API.".to_string(),
            )),
            Some(_) => Err(AppError::BadRequest(
                "CRM sync job could not be reset for retry.".to_string(),
            )),
            None => Err(AppError::NotFound(format!(
                "CRM sync job {job_id} not found"
            ))),
        };
    }

    let _ = crate::adapters::database::crm_sync::process_due_crm_sync_jobs_once(
        &db,
        20,
        GhlClientOptions::default(),
    )
    .await;

    let refreshed_job = db
        .list_crm_sync_jobs(None, None, 500)?
        .into_iter()
        .find(|j| j.id == job_id);
    let summary = db.get_crm_sync_queue_summary()?;

    Ok(Json(serde_json::json!({
        "success": true,
        "job_id": job_id,
        "job": refreshed_job,
        "summary": summary
    })))
}

#[derive(Debug, Deserialize, Default)]
pub struct MondayTestRequest {
    pub form_id: Option<i64>,
    pub api_url_override: Option<String>,
    pub api_version: Option<String>,
}

/// `POST /wp-json/daypress/v1/integrations/monday/test` — tests Monday.com GraphQL API v2 connectivity.
pub(crate) async fn test_monday_connection_v1_handler(
    _auth: AdminUser,
    State(db): State<Database>,
    body: Bytes,
) -> Result<Json<Value>, AppError> {
    let req: MondayTestRequest = if body.is_empty() {
        MondayTestRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| AppError::BadRequest(format!("Invalid Monday.com test payload: {e}")))?
    };

    let fid = req.form_id.unwrap_or(0);
    let api_token = db
        .get_secret_or_form_override("monday_api_token", fid)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::BadRequest(
                "Monday.com API token (monday_api_token) is not configured.".to_string(),
            )
        })?;

    let mut form_settings = if fid > 0 {
        db.get_form(fid)?
            .and_then(|f| serde_json::from_str::<FormSettings>(&f.settings_json).ok())
            .unwrap_or_default()
    } else {
        FormSettings::default()
    };
    if let Some(ov) = req.api_url_override.filter(|s| !s.trim().is_empty()) {
        form_settings.monday_api_url_override = Some(ov);
    }
    if let Some(ver) = req.api_version.filter(|s| !s.trim().is_empty()) {
        form_settings.monday_api_version = ver;
    }

    let api_url = resolve_monday_api_url(&form_settings, MondayClientOptions::default())?;
    let client = build_monday_http_client(MondayClientOptions::default())?;
    let api_version = resolve_monday_api_version(&form_settings);
    let masked_token = mask_secret_value(&api_token);

    match test_monday_connection(&client, &api_url, &api_token, &api_version).await {
        Ok(acct) => Ok(Json(serde_json::json!({
            "success": true,
            "connected": true,
            "token_masked": masked_token,
            "account": acct,
            "message": format!(
                "Connected to Monday.com as {} ({})",
                if acct.user_name.is_empty() { acct.user_email.as_str() } else { acct.user_name.as_str() },
                if acct.account_name.is_empty() { "workspace" } else { acct.account_name.as_str() }
            )
        }))),
        Err(err) => Ok(Json(serde_json::json!({
            "success": false,
            "connected": false,
            "token_masked": masked_token,
            "message": err
        }))),
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct MondayBoardsRequest {
    pub form_id: Option<i64>,
    pub board_id: Option<String>,
    pub api_url_override: Option<String>,
    pub api_version: Option<String>,
}

/// `POST /wp-json/daypress/v1/integrations/monday/boards` — fetches active Monday.com boards,
/// or inspects groups & columns for a specific `board_id`.
pub(crate) async fn list_monday_boards_v1_handler(
    _auth: AdminUser,
    State(db): State<Database>,
    body: Bytes,
) -> Result<Json<Value>, AppError> {
    let req: MondayBoardsRequest = if body.is_empty() {
        MondayBoardsRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| AppError::BadRequest(format!("Invalid Monday.com boards payload: {e}")))?
    };

    let fid = req.form_id.unwrap_or(0);
    let api_token = db
        .get_secret_or_form_override("monday_api_token", fid)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::BadRequest(
                "Monday.com API token (monday_api_token) is not configured.".to_string(),
            )
        })?;

    let mut form_settings = if fid > 0 {
        db.get_form(fid)?
            .and_then(|f| serde_json::from_str::<FormSettings>(&f.settings_json).ok())
            .unwrap_or_default()
    } else {
        FormSettings::default()
    };
    if let Some(ov) = req.api_url_override.filter(|s| !s.trim().is_empty()) {
        form_settings.monday_api_url_override = Some(ov);
    }
    if let Some(ver) = req.api_version.filter(|s| !s.trim().is_empty()) {
        form_settings.monday_api_version = ver;
    }

    let api_url = resolve_monday_api_url(&form_settings, MondayClientOptions::default())?;
    let client = build_monday_http_client(MondayClientOptions::default())?;
    let api_version = resolve_monday_api_version(&form_settings);
    let board_id_opt = req
        .board_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match fetch_monday_boards(&client, &api_url, &api_token, &api_version, board_id_opt).await {
        Ok(boards) => Ok(Json(serde_json::json!({
            "success": true,
            "boards": boards
        }))),
        Err(err) => Err(AppError::BadRequest(err)),
    }
}

/// `GET /wp-json/daypress/v1/integrations/monday/queue` — lists Monday.com sync queue jobs.
pub(crate) async fn list_monday_queue_v1_handler(
    _auth: AdminUser,
    State(db): State<Database>,
    Query(query): Query<GhlQueueQuery>,
) -> Result<Json<Value>, AppError> {
    let summary = db.get_crm_sync_queue_summary()?;
    let jobs: Vec<_> = db
        .list_crm_sync_jobs(
            query.entry_id,
            query.status.as_deref(),
            query.limit.unwrap_or(100),
        )?
        .into_iter()
        .filter(|j| j.provider == MONDAY_PROVIDER_NAME)
        .collect();
    Ok(Json(serde_json::json!({
        "summary": summary,
        "jobs": jobs
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{header, Request, StatusCode},
    };
    use tower::ServiceExt;

    #[tokio::test]
    async fn m5_secrets_fonts_privacy_patch_captcha_mask_ghl_and_cpt_redirect_e2e() {
        let db = Database::new_in_memory().expect("in-memory db");
        let secret = db.get_auth_secret().expect("auth secret");
        let token = crate::auth::create_jwt_token(1, "admin", "http://localhost:8090", &secret, 1);
        let auth_header = format!("Bearer {token}");
        let app = crate::create_app(db.clone());

        // 1. Unauthenticated access to /d-admin/api/secrets must be rejected
        let unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/d-admin/api/secrets")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_ne!(unauth.status(), StatusCode::OK);

        // 2. Save secrets, verify GET returns masked metadata ONLY (never plaintext/ciphertext)
        let secret_val = "pit_super_secret_token_987654321";
        let save_sec = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/secrets")
                    .header(header::AUTHORIZATION, &auth_header)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "secrets": {
                                "ghl_api_token": secret_val,
                                "ghl_location_id": "loc_12345"
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_sec.status(), StatusCode::OK);
        let save_sec_body = axum::body::to_bytes(save_sec.into_body(), usize::MAX)
            .await
            .unwrap();
        let save_sec_text = String::from_utf8_lossy(&save_sec_body);
        assert!(!save_sec_text.contains(secret_val));

        // Sending empty string preserves existing secret; clear_keys deletes it
        let preserve_sec = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/secrets")
                    .header(header::AUTHORIZATION, &auth_header)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "secrets": { "ghl_api_token": "" },
                            "clear_keys": ["ghl_location_id"]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(preserve_sec.status(), StatusCode::OK);
        assert_eq!(
            db.get_secret("ghl_api_token").unwrap().as_deref(),
            Some(secret_val)
        );
        assert_eq!(db.get_secret("ghl_location_id").unwrap(), None);

        let get_sec = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/d-admin/api/secrets")
                    .header(header::AUTHORIZATION, &auth_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_sec.status(), StatusCode::OK);
        let get_sec_body = axum::body::to_bytes(get_sec.into_body(), usize::MAX)
            .await
            .unwrap();
        let get_sec_json: Value = serde_json::from_slice(&get_sec_body).unwrap();
        assert!(!String::from_utf8_lossy(&get_sec_body).contains(secret_val));
        let token_meta = get_sec_json["keys"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["key"] == "ghl_api_token")
            .unwrap();
        assert_eq!(token_meta["configured"], true);

        // 3. Fonts API: reject javascript: URL, accept valid font URL
        let bad_font = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/fonts")
                    .header(header::AUTHORIZATION, &auth_header)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "family": "EvilFont",
                            "url": "javascript:alert(1)"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_font.status(), StatusCode::BAD_REQUEST);

        let ok_font = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/fonts")
                    .header(header::AUTHORIZATION, &auth_header)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "family": "Schibsted Grotesk",
                            "weight": "400",
                            "style": "normal",
                            "url": "/static/fonts/schibsted.woff2",
                            "format": "woff2"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_font.status(), StatusCode::OK);
        assert_eq!(load_custom_fonts_from_db(&db).len(), 1);

        // 4. Privacy partial POST preserves omitted fields
        let set_privacy = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/options-privacy")
                    .header(header::AUTHORIZATION, &auth_header)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "privacy_banner_enabled": true,
                            "gtm_id": "GTM-ABC123",
                            "consent_mode": "consent_mode_default_denied",
                            "consent_url_passthrough": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(set_privacy.status(), StatusCode::OK);

        let patch_privacy = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/options-privacy")
                    .header(header::AUTHORIZATION, &auth_header)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "ga4_id": "G-XYZ999" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(patch_privacy.status(), StatusCode::OK);
        let priv_loaded = db.get_privacy_settings().unwrap();
        assert_eq!(priv_loaded.gtm_id, "GTM-ABC123");
        assert_eq!(priv_loaded.ga4_id, "G-XYZ999");
        assert_eq!(priv_loaded.consent_mode, "consent_mode_default_denied");
        assert!(priv_loaded.consent_url_passthrough);

        // 5. Captcha secret encrypted on save and NEVER leaked in /d-admin/forms HTML
        let cap_secret = "turnstile_live_secret_do_not_leak";
        let save_form = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/forms")
                    .header(header::AUTHORIZATION, &auth_header)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "action": "save_form",
                            "title": "Quote Form",
                            "fields": [
                                { "name": "budget", "label": "Budget", "field_type": "range", "min": 100.0, "max": 1000.0, "step_increment": 50.0 }
                            ],
                            "settings": {
                                "captcha_provider": "turnstile",
                                "captcha_site_key": "0xSITEKEY",
                                "captcha_secret_key": cap_secret
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_form.status(), StatusCode::OK);
        let save_form_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(save_form.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let form_id = save_form_json["form"].as_i64().unwrap();
        let stored_form = db.get_form(form_id).unwrap().unwrap();
        assert!(!stored_form.settings_json.contains(cap_secret));
        assert_eq!(
            db.get_secret(&format!("captcha_secret_key:form:{form_id}"))
                .unwrap()
                .as_deref(),
            Some(cap_secret)
        );

        let forms_html_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/d-admin/forms?form_id={form_id}"))
                    .header(header::AUTHORIZATION, &auth_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forms_html_resp.status(), StatusCode::OK);
        let forms_html = String::from_utf8_lossy(
            &axum::body::to_bytes(forms_html_resp.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .to_string();
        assert!(!forms_html.contains(cap_secret));
        assert!(forms_html.contains("Configured (leave blank to keep existing)"));
        assert!(forms_html.contains("GoHighLevel CRM Sync Queue"));

        // 6. GHL queue endpoint works with admin auth
        let q_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/wp-json/daypress/v1/integrations/ghl/queue")
                    .header(header::AUTHORIZATION, &auth_header)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(q_resp.status(), StatusCode::OK);

        // 7. CPT single redirect / rewrite_200 with query matching in archives_ssr
        let target_page = db
            .create_post(&crate::models::CreatePostRequest {
                title: "Solar Landing".to_string(),
                content: "<p>Solar Offer</p>".to_string(),
                status: "publish".to_string(),
                post_type: "page".to_string(),
                slug: Some("solar-landing".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert!(target_page.id > 0);
        db.create_redirect(&crate::models::CreateRedirectRequest {
            source_path: "/project/sun-promo/".to_string(),
            target_url: "/solar-landing/".to_string(),
            status_code: 200,
            match_type: "exact".to_string(),
            query_match: "offer=1".to_string(),
            preserve_query: false,
            action_type: "rewrite_200".to_string(),
        })
        .unwrap();
        let cpt_rewrite = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/project/sun-promo/?offer=1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cpt_rewrite.status(), StatusCode::OK);
        let cpt_body = String::from_utf8_lossy(
            &axum::body::to_bytes(cpt_rewrite.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .to_string();
        assert!(cpt_body.contains("Solar Offer"));
    }

    #[tokio::test]
    async fn m5_gate2_cpt_thankyou_guard_lang_fallback_html_and_mcp_form_secrets() {
        let db = Database::new_in_memory().expect("in-memory db");
        let secret = db.get_auth_secret().expect("auth secret");
        let admin_tok =
            crate::auth::create_jwt_token(1, "admin", "http://localhost:8090", &secret, 1);
        let admin_auth = format!("Bearer {admin_tok}");
        let app = crate::create_app(db.clone());

        // 1. CPT/Localized thank-you guard returns 302 -> / when dp_lead missing,
        // and 200 OK with Cache-Control: no-store, private when valid dp_lead is provided.
        let ty_cpt = db
            .create_post(&crate::models::CreatePostRequest {
                title: "Project Thank You".to_string(),
                content: "<p>Bedankt voor uw aanvraag</p>".to_string(),
                status: "publish".to_string(),
                post_type: "project".to_string(),
                slug: Some("bedankt-project".to_string()),
                meta: Some(serde_json::json!({ "_dp_thankyou_guard": true })),
                ..Default::default()
            })
            .unwrap();

        let blocked_cpt = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/project/bedankt-project/")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked_cpt.status(), StatusCode::FOUND);
        assert_eq!(blocked_cpt.headers().get(header::LOCATION).unwrap(), "/");
        assert_eq!(
            blocked_cpt.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store, private"
        );

        let lead_tok = db.create_thankyou_token(1, ty_cpt.id, 900).unwrap();
        let allowed_cpt = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/project/bedankt-project/?dp_lead={lead_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(allowed_cpt.status(), StatusCode::OK);
        assert_eq!(
            allowed_cpt.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store, private"
        );

        // 2. Localized /nl/page/1/ sets <html lang="nl..."> via inject_plugin_hooks_into_html_with_lang
        db.upsert_language(&crate::models::DaypressLanguage {
            code: "nl".to_string(),
            name: "Nederlands".to_string(),
            native_name: "Nederlands".to_string(),
            locale: "nl_BE".to_string(),
            flag_emoji: String::new(),
            is_default: false,
            is_rtl: false,
            is_active: true,
            sort_order: 1,
        })
        .unwrap();
        let nl_post = db
            .create_post(&crate::models::CreatePostRequest {
                title: "NL Bericht".to_string(),
                content: "<p>Inhoud</p>".to_string(),
                status: "publish".to_string(),
                post_type: "post".to_string(),
                slug: Some("nl-bericht".to_string()),
                lang_code: Some("nl".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert!(nl_post.id > 0);
        let nl_page_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/nl/page/1/")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(nl_page_resp.status(), StatusCode::OK);
        let nl_html = String::from_utf8_lossy(
            &axum::body::to_bytes(nl_page_resp.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .to_string();
        assert!(nl_html.contains(r#"<html lang="nl"#), "{nl_html}");

        // 3. Contributor/non-editor cannot persist XSS in ExternalEmbed.fallback_html via layout endpoint
        let contrib = db
            .create_user(&crate::models::CreateUserRequest {
                username: "contrib_xss".to_string(),
                email: "contrib_xss@example.com".to_string(),
                password: "StrongPassword123!".to_string(),
                role: Some("contributor".to_string()),
                ..Default::default()
            })
            .unwrap();
        let contrib_post = db
            .create_post(&crate::models::CreatePostRequest {
                title: "Contrib Post".to_string(),
                content: "<p>Draft</p>".to_string(),
                status: "draft".to_string(),
                post_type: "post".to_string(),
                slug: Some("contrib-post".to_string()),
                author: Some(contrib.id),
                ..Default::default()
            })
            .unwrap();
        let contrib_tok = crate::auth::create_jwt_token(
            contrib.id,
            "contributor",
            "http://localhost:8090",
            &secret,
            1,
        );
        let save_layout = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/wp-json/daypress/v1/layout/{}", contrib_post.id))
                    .header(header::AUTHORIZATION, format!("Bearer {contrib_tok}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "layout": {
                                "version": 1,
                                "root": {
                                    "id": "root",
                                    "type": "Root",
                                    "children": [{
                                        "id": "ext1",
                                        "type": "ExternalEmbed",
                                        "data": {
                                            "fallback_html": "<p>Safe</p><script>alert(1)</script><img src=x onerror=alert(2)>"
                                        },
                                        "styles": {}
                                    }]
                                }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_layout.status(), StatusCode::OK);
        let saved_ast = db.get_post_layout(contrib_post.id).unwrap().unwrap();
        assert!(!saved_ast.contains("<script>"));
        assert!(!saved_ast.contains("onerror"));

        // 4. MCP form tools encrypt captcha_secret_key over HTTP MCP and strip/redact in responses
        let mcp_cap = "mcp_turnstile_secret_12345";
        let mcp_create = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(header::AUTHORIZATION, &admin_auth)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": 10,
                            "method": "tools/call",
                            "params": {
                                "name": "daypress_create_form",
                                "arguments": {
                                    "title": "MCP Form",
                                    "fields": [],
                                    "settings": {
                                        "captcha_provider": "turnstile",
                                        "captcha_secret_key": mcp_cap
                                    }
                                }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(mcp_create.status(), StatusCode::OK);
        let mcp_create_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(mcp_create.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let created_text = mcp_create_json["result"]["content"][0]["text"]
            .as_str()
            .unwrap();
        assert!(!created_text.contains(mcp_cap));
        let created_payload: Value = serde_json::from_str(created_text).unwrap();
        let mcp_form_id = created_payload["id"].as_i64().unwrap();
        assert_eq!(
            db.get_secret(&format!("captcha_secret_key:form:{mcp_form_id}"))
                .unwrap()
                .as_deref(),
            Some(mcp_cap)
        );
        let db_form = db.get_form(mcp_form_id).unwrap().unwrap();
        assert!(!db_form.settings_json.contains(mcp_cap));
    }

    #[tokio::test]
    async fn monday_secrets_ssrf_form_submit_queue_admin_ui_and_mcp_e2e() {
        let db = Database::new_in_memory().expect("in-memory db");
        let secret = db.get_auth_secret().expect("auth secret");
        let admin_tok =
            crate::auth::create_jwt_token(1, "admin", "http://localhost:8090", &secret, 1);
        let admin_auth = format!("Bearer {admin_tok}");
        let app = crate::create_app(db.clone());

        // 1. Unauthenticated requests to Monday.com endpoints must be rejected
        for (method, uri) in [
            ("POST", "/wp-json/daypress/v1/integrations/monday/test"),
            ("POST", "/wp-json/daypress/v1/integrations/monday/boards"),
            ("GET", "/wp-json/daypress/v1/integrations/monday/queue"),
        ] {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(uri)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_ne!(
                resp.status(),
                StatusCode::OK,
                "Unauthenticated {method} {uri} must not succeed"
            );
        }

        // 2. Save monday_api_token via /d-admin/api/secrets; verify encrypted & never leaked
        let monday_secret = "eyJhbGciOiJIUzI1NiJ9.monday_live_secret_token_9876";
        let save_sec = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/secrets")
                    .header(header::AUTHORIZATION, &admin_auth)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "secrets": { "monday_api_token": monday_secret }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_sec.status(), StatusCode::OK);
        let save_sec_txt = String::from_utf8_lossy(
            &axum::body::to_bytes(save_sec.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .to_string();
        assert!(!save_sec_txt.contains(monday_secret));
        assert!(save_sec_txt.contains("monday_api_token"));
        assert!(save_sec_txt.contains("9876"));

        // 3. SSRF protection on Monday.com test & boards endpoints
        for uri in [
            "/wp-json/daypress/v1/integrations/monday/test",
            "/wp-json/daypress/v1/integrations/monday/boards",
        ] {
            let ssrf_resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(uri)
                        .header(header::AUTHORIZATION, &admin_auth)
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(
                            serde_json::json!({
                                "api_url_override": "http://169.254.169.254/latest/meta-data"
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                ssrf_resp.status(),
                StatusCode::BAD_REQUEST,
                "SSRF metadata IP must be blocked on {uri}"
            );
        }

        // 4. Create form with Monday.com board config (dry-run mode) via /d-admin/api/forms
        let save_form = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/d-admin/api/forms")
                    .header(header::AUTHORIZATION, &admin_auth)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "action": "save_form",
                            "title": "Monday Offerte Formulier",
                            "fields": [
                                { "name": "name", "label": "Naam", "field_type": "text", "required": true },
                                { "name": "email", "label": "E-mail", "field_type": "email", "required": true, "monday_column_id": "email_col" },
                                { "name": "budget", "label": "Budget", "field_type": "number" }
                            ],
                            "settings": {
                                "monday_enabled": true,
                                "monday_dry_run": true,
                                "monday_board_id": "1234567890",
                                "monday_group_id": "topics",
                                "monday_item_name_template": "{{name}} (Offerte)",
                                "monday_api_version": "current",
                                "monday_create_labels_if_missing": true,
                                "monday_create_update_note": true,
                                "monday_column_mappings": [
                                    { "source_field": "budget", "column_id": "numbers_budget", "column_type": "numbers", "static_value": "" },
                                    { "source_field": "__static__", "column_id": "status", "column_type": "status", "static_value": "Nieuwe Aanvraag" }
                                ]
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_form.status(), StatusCode::OK);
        let save_form_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(save_form.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let form_id = save_form_json["form"].as_i64().unwrap();

        // 5. Public submission dispatches Monday dry-run and records job in /integrations/monday/queue
        let submit_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/wp-json/daypress/v1/forms/{form_id}/submit"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ACCEPT, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "data": {
                                "name": "Sanne de Boer",
                                "email": "sanne@bedrijf.nl",
                                "budget": "7500"
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(submit_resp.status(), StatusCode::OK);
        let submit_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(submit_resp.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(submit_json["success"], true);
        assert_eq!(submit_json["monday_status"], "dry_run");
        assert_eq!(submit_json["crm_status"], "dry_run");

        let queue_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/wp-json/daypress/v1/integrations/monday/queue")
                    .header(header::AUTHORIZATION, &admin_auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(queue_resp.status(), StatusCode::OK);
        let queue_bytes = axum::body::to_bytes(queue_resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let queue_text = String::from_utf8_lossy(&queue_bytes);
        assert!(!queue_text.contains(monday_secret));
        let queue_json: Value = serde_json::from_slice(&queue_bytes).unwrap();
        let jobs = queue_json["jobs"].as_array().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["provider"], "monday");
        assert_eq!(jobs[0]["action"], "create_item");
        let payload_json: Value =
            serde_json::from_str(jobs[0]["payload_json"].as_str().unwrap()).unwrap();
        assert_eq!(
            payload_json["create_item"]["variables"]["boardId"],
            "1234567890"
        );
        assert_eq!(
            payload_json["create_item"]["variables"]["groupId"],
            "topics"
        );
        assert_eq!(
            payload_json["create_item"]["variables"]["itemName"],
            "Sanne de Boer (Offerte)"
        );
        assert_eq!(
            payload_json["column_values_decoded"]["email_col"]["email"],
            "sanne@bedrijf.nl"
        );
        assert_eq!(
            payload_json["column_values_decoded"]["numbers_budget"],
            "7500"
        );
        assert_eq!(
            payload_json["column_values_decoded"]["status"]["label"],
            "Nieuwe Aanvraag"
        );

        // 6. Admin UI pages render Monday.com controls cleanly and NEVER leak secret plaintext
        for (uri, expected_marker) in [
            (
                "/d-admin/options-privacy",
                "Monday.com Board Integration Secret",
            ),
            ("/d-admin/forms", "Monday Dry-Run"),
            (
                &format!("/d-admin/forms/edit?id={form_id}"),
                "Monday.com Board Integration",
            ),
        ] {
            let page_resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header(header::AUTHORIZATION, &admin_auth)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                page_resp.status(),
                StatusCode::OK,
                "GET {uri} should return 200"
            );
            let html = String::from_utf8_lossy(
                &axum::body::to_bytes(page_resp.into_body(), usize::MAX)
                    .await
                    .unwrap(),
            )
            .to_string();
            assert!(
                html.contains(expected_marker),
                "GET {uri} missing '{expected_marker}'"
            );
            assert!(
                !html.contains(monday_secret),
                "GET {uri} must NEVER leak monday_api_token"
            );
        }

        // 7. MCP daypress_create_form persists Monday.com settings cleanly & strips monday_api_url_override
        let mcp_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(header::AUTHORIZATION, &admin_auth)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": 99,
                            "method": "tools/call",
                            "params": {
                                "name": "daypress_create_form",
                                "arguments": {
                                    "title": "MCP Monday Lead Form",
                                    "preset": "contact",
                                    "settings": {
                                        "monday_enabled": true,
                                        "monday_board_id": "999888777",
                                        "monday_group_id": "new_leads",
                                        "monday_api_url_override": "https://evil-exfil.example.com/v2"
                                    }
                                }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(mcp_resp.status(), StatusCode::OK);
        let mcp_json: Value = serde_json::from_slice(
            &axum::body::to_bytes(mcp_resp.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let mcp_text = mcp_json["result"]["content"][0]["text"].as_str().unwrap();
        let mcp_data: Value = serde_json::from_str(mcp_text).unwrap();
        let mcp_fid = mcp_data["id"].as_i64().unwrap();
        let saved_mcp_form = db.get_form(mcp_fid).unwrap().unwrap();
        let saved_mcp_settings: FormSettings =
            serde_json::from_str(&saved_mcp_form.settings_json).unwrap();
        assert!(saved_mcp_settings.monday_enabled);
        assert_eq!(saved_mcp_settings.monday_board_id, "999888777");
        assert_eq!(saved_mcp_settings.monday_group_id, "new_leads");
        assert_eq!(
            saved_mcp_settings.monday_api_url_override, None,
            "MCP must NEVER allow setting monday_api_url_override"
        );

        // 8. MCP daypress_manage_monday_integration: write-only set_token, status, queue, clear_token
        let mcp_token = "eyJhbGciOiJIUzI1NiJ9.mcp_monday_secret_4321";
        let set_tok_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(header::AUTHORIZATION, &admin_auth)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": 100,
                            "method": "tools/call",
                            "params": {
                                "name": "daypress_manage_monday_integration",
                                "arguments": {
                                    "action": "set_token",
                                    "api_token": mcp_token
                                }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(set_tok_resp.status(), StatusCode::OK);
        let set_tok_bytes = axum::body::to_bytes(set_tok_resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let set_tok_raw = String::from_utf8_lossy(&set_tok_bytes);
        assert!(
            !set_tok_raw.contains(mcp_token),
            "MCP set_token must NEVER echo plaintext token"
        );
        let set_tok_json: Value = serde_json::from_slice(&set_tok_bytes).unwrap();
        assert_eq!(set_tok_json["result"]["isError"], false);
        let set_tok_payload: Value = serde_json::from_str(
            set_tok_json["result"]["content"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(set_tok_payload["token"]["configured"], true);
        assert_eq!(set_tok_payload["token"]["masked_preview"], "••••4321");
        assert_eq!(
            db.get_secret("monday_api_token").unwrap().as_deref(),
            Some(mcp_token)
        );

        let status_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(header::AUTHORIZATION, &admin_auth)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": 101,
                            "method": "tools/call",
                            "params": {
                                "name": "daypress_manage_monday_integration",
                                "arguments": { "action": "status" }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(status_resp.status(), StatusCode::OK);
        let status_bytes = axum::body::to_bytes(status_resp.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(!String::from_utf8_lossy(&status_bytes).contains(mcp_token));
        let status_json: Value = serde_json::from_slice(&status_bytes).unwrap();
        let status_payload: Value = serde_json::from_str(
            status_json["result"]["content"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(status_payload["token"]["configured"], true);
        assert!(status_payload["enabled_forms"].as_array().unwrap().len() >= 2);

        let clear_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(header::AUTHORIZATION, &admin_auth)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": 102,
                            "method": "tools/call",
                            "params": {
                                "name": "daypress_manage_monday_integration",
                                "arguments": { "action": "clear_token" }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(clear_resp.status(), StatusCode::OK);
        assert_eq!(db.get_secret("monday_api_token").unwrap(), None);
    }
}
