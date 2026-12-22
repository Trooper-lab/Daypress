//! # Model Context Protocol (MCP) Adapter (`adapters/mcp`)
//!
//! Enables Claude Desktop, Claude Code, Cursor, and other AI agents to inspect,
//! author, update, and migrate WordPress sites in Daypress via JSON-RPC 2.0
//! (both over HTTP `POST /mcp` / `POST /wp-json/daypress/v1/mcp` and CLI `--mcp-stdio`).
//!
//! Drives the core [`CmsService`] exclusively through the Hexagonal Input Ports
//! ([`ContentUseCase`], [`MigrationUseCase`], [`SettingsUseCase`]).

mod html_import;

use crate::application::CmsService;
use crate::domain::errors::DomainError;
use crate::domain::models::{CreatePostRequest, ImportBundleRequest, UpdatePostRequest};
use crate::ports::input::{ContentUseCase, MigrationUseCase, SettingsUseCase};
use axum::{extract::State, response::Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
}

pub mod schemas;

/// Returns the canonical MCP tool manifest, augmented with Daypress v1.2 custom font
/// registration and ExternalEmbed schema guidance.
pub fn mcp_tools_manifest() -> Value {
    let mut manifest = schemas::mcp_tools_manifest();
    if let Some(tools) = manifest.get_mut("tools").and_then(Value::as_array_mut) {
        for tool in tools.iter_mut() {
            let name = tool.get("name").and_then(Value::as_str).unwrap_or("");
            if matches!(
                name,
                "daypress_update_post_layout" | "daypress_save_template"
            ) {
                if let Some(desc) = tool.get("description").and_then(Value::as_str) {
                    if !desc.contains("ExternalEmbed") {
                        tool["description"] = Value::String(format!(
                            "{desc} Also supports the ExternalEmbed widget for external iframes, embed scripts, and third-party widgets."
                        ));
                    }
                }
            }
        }
        let has_reg_font = tools
            .iter()
            .any(|t| t.get("name").and_then(Value::as_str) == Some("daypress_register_font"));
        if !has_reg_font {
            tools.push(json!({
                "name": "daypress_register_font",
                "description": "Register or update a custom @font-face font family in daypress_custom_fonts (validating URL via sanitize_media_url).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "family": { "type": "string", "description": "CSS font-family name (e.g. 'Inter', 'Newsreader')." },
                        "weight": { "type": "string", "description": "CSS font-weight (e.g. '400', '700', '300 700')." },
                        "style": { "type": "string", "description": "CSS font-style ('normal' or 'italic')." },
                        "url": { "type": "string", "description": "Safe media URL to .woff2 / .woff / .ttf / .otf font file." },
                        "format": { "type": "string", "description": "Optional font format hint ('woff2', 'woff', 'truetype', 'opentype')." }
                    },
                    "required": ["family", "url"]
                }
            }));
        }
    }
    manifest
}

fn is_protected_secret_option(name: &str) -> bool {
    let lower_opt = name.trim().to_ascii_lowercase();
    matches!(
        lower_opt.as_str(),
        "auth_secret"
            | "daypress_auth_secret"
            | "daypress_session_secret"
            | "session_secret"
            | "jwt_secret"
            | "daypress_instance_secrets_seed"
            | "daypress_site_secrets"
            | "daypress_resend_api_key"
            | "daypress_email_api_key"
            | "daypress_ses_smtp_password"
            | "daypress_smtp_pass"
            | "daypress_smtp_password"
    )
}

/// Executes a single MCP JSON-RPC 2.0 request against the Hexagonal [`CmsService`].
pub fn handle_mcp_rpc(service: &CmsService, req: JsonRpcRequest) -> JsonRpcResponse {
    let id = req.id.unwrap_or(Value::Null);

    match req.method.as_str() {
        "initialize" => JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "daypress-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            })),
            error: None,
        },
        "notifications/initialized" | "notifications/cancelled" | "ping" => JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(json!({})),
            error: None,
        },
        "tools/list" => JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(mcp_tools_manifest()),
            error: None,
        },
        "resources/list" => JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(json!({ "resources": [] })),
            error: None,
        },
        "resources/templates/list" => JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(json!({ "resourceTemplates": [] })),
            error: None,
        },
        "prompts/list" => JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(json!({ "prompts": [] })),
            error: None,
        },
        "tools/call" => {
            let tool_name = req
                .params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let args = req.params.get("arguments").cloned().unwrap_or(json!({}));

            match dispatch_tool_call(service, tool_name, args) {
                Ok(payload) => JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id,
                    result: Some(json!({
                        "content": [
                            {
                                "type": "text",
                                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                            }
                        ],
                        "isError": false
                    })),
                    error: None,
                },
                Err(err) => JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id,
                    result: Some(json!({
                        "content": [
                            {
                                "type": "text",
                                "text": err.to_string()
                            }
                        ],
                        "isError": true
                    })),
                    error: None,
                },
            }
        }
        other => JsonRpcResponse {
            jsonrpc: "2.0".into(),
            id,
            result: None,
            error: Some(JsonRpcError {
                code: -32601,
                message: format!("Method not found: {other}"),
            }),
        },
    }
}

/// `daypress_save_template` layouts must be a `DaypressLayout` with a `root` node object.
///
/// Without this check a layout missing `root` (for example a bare node, or the
/// `{"post_id", "layout_json"}` wrapper `daypress_get_post_layout` returns) deserializes to an
/// empty default layout and the template silently renders nothing.
fn validate_template_layout_args(args: &Value) -> Result<(), DomainError> {
    for key in ["layout", "layout_json"] {
        let Some(raw) = args.get(key).filter(|v| !v.is_null()) else {
            continue;
        };
        let parsed;
        let value = match raw {
            Value::String(s) => {
                parsed = serde_json::from_str::<Value>(s).map_err(|e| {
                    DomainError::Validation(format!("'{key}' is not valid JSON: {e}"))
                })?;
                &parsed
            }
            other => other,
        };
        let root = value.get("root").filter(|r| r.is_object()).ok_or_else(|| {
            let hint = if value.get("layout_json").is_some() {
                " (pass the inner `layout_json` value from daypress_get_post_layout, not the whole response)"
            } else {
                ""
            };
            DomainError::Validation(format!(
                "'{key}' must be a DaypressLayout object with a `root` node, e.g. {{\"version\": 1, \"root\": {{\"id\": \"root\", \"type\": \"Root\", \"children\": [...]}}}}{hint}"
            ))
        })?;
        if root
            .get("type")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return Err(DomainError::Validation(format!(
                "'{key}.root' must have a `type` (usually \"Root\")"
            )));
        }
        serde_json::from_value::<daypress_ast::DaypressLayout>(value.clone()).map_err(|e| {
            DomainError::Validation(format!("'{key}' is not a valid DaypressLayout: {e}"))
        })?;
    }
    Ok(())
}

fn redact_form_settings_json(raw: &str) -> String {
    let Ok(mut val) = serde_json::from_str::<Value>(raw) else {
        return raw.to_string();
    };
    if let Some(obj) = val.as_object_mut() {
        let has_secret = obj
            .get("captcha_secret_key")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if has_secret {
            obj.insert(
                "captcha_secret_key".to_string(),
                Value::String("[REDACTED]".to_string()),
            );
        }
        for key in [
            "ghl_location_id",
            "ghl_api_token",
            "ghl_api_key",
            "ghl_webhook_signing_secret",
        ] {
            obj.remove(key);
        }
    }
    serde_json::to_string(&val).unwrap_or_else(|_| raw.to_string())
}

#[derive(Default)]
struct ExtractedFormGhlSecrets {
    location_id: Option<String>,
    api_token: Option<String>,
    webhook_signing_secret: Option<String>,
    clear_keys: Vec<&'static str>,
}

impl ExtractedFormGhlSecrets {
    fn is_empty(&self) -> bool {
        self.location_id.is_none()
            && self.api_token.is_none()
            && self.webhook_signing_secret.is_none()
            && self.clear_keys.is_empty()
    }
}

/// Extracts write-only GHL credentials from top-level args or `settings` (stripping them from
/// a sanitized copy of `settings` so plaintext secrets are NEVER serialized into `settings_json`).
fn extract_form_ghl_secrets(
    args: &Value,
) -> Result<(Option<Value>, ExtractedFormGhlSecrets), DomainError> {
    let mut extracted = ExtractedFormGhlSecrets::default();
    let settings_obj = args.get("settings").and_then(Value::as_object);

    let read_str = |key: &str| -> Option<String> {
        args.get(key)
            .and_then(Value::as_str)
            .or_else(|| {
                settings_obj
                    .and_then(|o| o.get(key))
                    .and_then(Value::as_str)
            })
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "[REDACTED]")
            .map(str::to_string)
    };

    let validate = |name: &str, v: String, max_len: usize| -> Result<String, DomainError> {
        if v.chars().any(|c| c.is_control()) || v.len() > max_len {
            return Err(DomainError::Validation(format!(
                "Invalid '{name}' value format."
            )));
        }
        Ok(v)
    };

    if let Some(loc) = read_str("ghl_location_id") {
        extracted.location_id = Some(validate("ghl_location_id", loc, 512)?);
    }
    let tok = read_str("ghl_api_token");
    let key_alias = read_str("ghl_api_key");
    match (tok, key_alias) {
        (Some(t), Some(k)) if t != k => {
            return Err(DomainError::Validation(
                "Provide either 'ghl_api_token' or 'ghl_api_key', not two different values."
                    .to_string(),
            ));
        }
        (Some(t), _) => {
            extracted.api_token = Some(validate("ghl_api_token", t, 4096)?);
        }
        (None, Some(k)) => {
            extracted.api_token = Some(validate("ghl_api_key", k, 4096)?);
        }
        (None, None) => {}
    }
    if let Some(wh) = read_str("ghl_webhook_signing_secret") {
        extracted.webhook_signing_secret = Some(validate("ghl_webhook_signing_secret", wh, 4096)?);
    }

    if let Some(arr) = args.get("clear_ghl_secrets").and_then(Value::as_array) {
        for item in arr {
            if let Some(raw) = item.as_str() {
                let Some(canonical) = crate::integrations::ghl::canonicalize_ghl_secret_key(raw)
                else {
                    return Err(DomainError::Validation(format!(
                        "Unknown GHL secret key in clear_ghl_secrets: '{raw}'."
                    )));
                };
                if !extracted.clear_keys.contains(&canonical) {
                    extracted.clear_keys.push(canonical);
                }
            }
        }
    }

    let sanitized_settings = args.get("settings").filter(|v| !v.is_null()).map(|s| {
        let mut cloned = s.clone();
        if let Some(obj) = cloned.as_object_mut() {
            for k in [
                "ghl_location_id",
                "ghl_api_token",
                "ghl_api_key",
                "ghl_webhook_signing_secret",
                "clear_ghl_secrets",
            ] {
                obj.remove(k);
            }
        }
        cloned
    });

    Ok((sanitized_settings, extracted))
}

fn persist_form_scoped_ghl_secrets(
    service: &CmsService,
    form_id: i64,
    secrets: &ExtractedFormGhlSecrets,
) -> Result<Option<Value>, DomainError> {
    if secrets.is_empty() {
        return Ok(None);
    }
    for &key in &secrets.clear_keys {
        service
            .options_repo()
            .delete_site_secret(&format!("{key}:form:{form_id}"))?;
    }
    if let Some(ref loc) = secrets.location_id {
        service
            .options_repo()
            .set_site_secret(&format!("ghl_location_id:form:{form_id}"), loc)?;
    }
    if let Some(ref tok) = secrets.api_token {
        service
            .options_repo()
            .set_site_secret(&format!("ghl_api_token:form:{form_id}"), tok)?;
    }
    if let Some(ref wh) = secrets.webhook_signing_secret {
        service
            .options_repo()
            .set_site_secret(&format!("ghl_webhook_signing_secret:form:{form_id}"), wh)?;
    }
    let status = service
        .options_repo()
        .get_ghl_status_json(&json!({ "form_id": form_id, "queue_limit": 0 }))?;
    Ok(status.get("secrets").cloned())
}

fn validate_optional_attach_target(
    service: &CmsService,
    args: &Value,
) -> Result<Option<i64>, DomainError> {
    let Some(raw) = args.get("attach_to_post_id").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let post_id = raw
        .as_i64()
        .ok_or_else(|| DomainError::Validation("'attach_to_post_id' must be an integer".into()))?;
    let target = service.get_content_by_id(post_id)?;
    if target.status == "trash"
        || matches!(
            target.post_type.as_str(),
            "revision" | "attachment" | "nav_menu_item"
        )
    {
        return Err(DomainError::Validation(format!(
            "Cannot attach form to {} #{} (status: {})",
            target.post_type, post_id, target.status
        )));
    }
    Ok(Some(post_id))
}

fn dispatch_tool_call(
    service: &CmsService,
    tool_name: &str,
    args: Value,
) -> Result<Value, DomainError> {
    match tool_name {
        "daypress_list_posts" => {
            let post_type = args
                .get("post_type")
                .and_then(Value::as_str)
                .unwrap_or("post");
            let status = args.get("status").and_then(Value::as_str);
            let search = args.get("search").and_then(Value::as_str);
            let limit = args.get("limit").and_then(Value::as_i64).unwrap_or(20);
            let posts = service.list_content(post_type, status, search, limit)?;
            Ok(serde_json::to_value(posts).unwrap_or(Value::Null))
        }
        "daypress_get_post" => {
            if let Some(id) = args.get("id").and_then(Value::as_i64) {
                let post = service.get_content_by_id(id)?;
                Ok(serde_json::to_value(post).unwrap_or(Value::Null))
            } else if let Some(slug) = args.get("slug").and_then(Value::as_str) {
                let post = service.get_content_by_slug(slug)?;
                Ok(serde_json::to_value(post).unwrap_or(Value::Null))
            } else {
                Err(DomainError::Validation(
                    "Either 'id' or 'slug' must be provided".into(),
                ))
            }
        }
        "daypress_create_post" => {
            let req: CreatePostRequest = serde_json::from_value(args)
                .map_err(|e| DomainError::Validation(format!("Invalid create_post args: {e}")))?;
            let created = service.publish_content(req)?;
            Ok(serde_json::to_value(created).unwrap_or(Value::Null))
        }
        "daypress_update_post" => {
            let id = args
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'id' is required".into()))?;
            let page_css = args
                .get("page_css")
                .and_then(Value::as_str)
                .map(String::from);
            let page_scripts = args
                .get("page_scripts")
                .and_then(Value::as_str)
                .map(String::from);
            let mut req: UpdatePostRequest = serde_json::from_value(args)
                .map_err(|e| DomainError::Validation(format!("Invalid update_post args: {e}")))?;
            if page_css.is_some() || page_scripts.is_some() {
                let mut meta_obj = match req.meta.take() {
                    Some(Value::Object(m)) => m,
                    _ => serde_json::Map::new(),
                };
                if let Some(css) = page_css {
                    meta_obj.insert("_daypress_page_css".to_string(), Value::String(css));
                }
                if let Some(scripts) = page_scripts {
                    meta_obj.insert("_daypress_page_scripts".to_string(), Value::String(scripts));
                }
                req.meta = Some(Value::Object(meta_obj));
            }
            let updated = service.edit_content(id, req)?;
            Ok(serde_json::to_value(updated).unwrap_or(Value::Null))
        }
        "daypress_get_post_layout" | "daypress_get_layout_ast" => {
            let post_id = args
                .get("post_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'post_id' is required".into()))?;
            let layout = service.get_layout_ast(post_id)?;
            Ok(json!({ "post_id": post_id, "layout_json": layout }))
        }
        "daypress_update_post_layout" | "daypress_save_layout_ast" => {
            let post_id = args
                .get("post_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'post_id' is required".into()))?;
            let layout_json = args
                .get("layout_json")
                .and_then(Value::as_str)
                .ok_or_else(|| DomainError::Validation("'layout_json' is required".into()))?;
            service.update_layout_ast(post_id, layout_json)?;
            Ok(json!({ "success": true, "post_id": post_id }))
        }
        "daypress_import_html_design" => html_import::import_html_design(service, &args),
        "daypress_update_global_styles" => {
            let gs_val = args
                .get("global_styles")
                .cloned()
                .ok_or_else(|| DomainError::Validation("'global_styles' is required".into()))?;
            let kit: daypress_ast::DaystudioKit = serde_json::from_value(gs_val).map_err(|e| {
                DomainError::Validation(format!("Invalid DaystudioKit global_styles: {e}"))
            })?;
            let kit_css = kit.compile_to_css();
            service.update_site_option("daypress_elementor_kit_css", &kit_css)?;
            service.update_site_option("elementor_kit_css", &kit_css)?;
            if let Ok(kit_json) = serde_json::to_string(&kit) {
                service.update_site_option("daypress_elementor_kit_json", &kit_json)?;
            }
            if let Some(primary) = kit
                .system_colors
                .iter()
                .find(|c| {
                    c.id.eq_ignore_ascii_case("primary") || c.title.eq_ignore_ascii_case("primary")
                })
                .or_else(|| kit.system_colors.first())
            {
                let color_trim = primary.color.trim();
                if !color_trim.is_empty() {
                    service.update_site_option("daypress_brand_color", color_trim)?;
                }
            }

            let mut cleared_templates = 0usize;
            for tpl_type in ["header", "footer"] {
                if let Ok(templates) = service.options_repo().list_theme_templates(Some(tpl_type)) {
                    for tpl in templates {
                        let is_active = tpl
                            .get("is_active")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let tpl_id = tpl.get("id").and_then(Value::as_i64).unwrap_or(0);
                        if !(is_active && tpl_id > 0) {
                            continue;
                        }
                        let parsed_layout = tpl
                            .get("layout")
                            .cloned()
                            .and_then(|v| {
                                serde_json::from_value::<daypress_ast::DaypressLayout>(v).ok()
                            })
                            .or_else(|| {
                                tpl.get("layout_json")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.trim().is_empty())
                                    .and_then(|s| {
                                        serde_json::from_str::<daypress_ast::DaypressLayout>(s).ok()
                                    })
                            });
                        if let Some(mut tpl_layout) = parsed_layout {
                            if tpl_layout.global_styles.is_some() {
                                tpl_layout.global_styles = None;
                                if let Ok(layout_val) = serde_json::to_value(&tpl_layout) {
                                    if service
                                        .options_repo()
                                        .save_theme_template_from_json(&json!({
                                            "id": tpl_id,
                                            "layout": layout_val,
                                        }))
                                        .is_ok()
                                    {
                                        cleared_templates += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let post_id = args.get("post_id").and_then(Value::as_i64);
            if let Some(pid) = post_id {
                let mut layout = match service.get_layout_ast(pid)? {
                    Some(raw) if !raw.trim().is_empty() => {
                        serde_json::from_str::<daypress_ast::DaypressLayout>(&raw)
                            .unwrap_or_default()
                    }
                    _ => daypress_ast::DaypressLayout::default(),
                };
                layout.global_styles = serde_json::to_value(&kit).ok();
                let layout_json = serde_json::to_string(&layout).map_err(|e| {
                    DomainError::Internal(format!("Failed to serialize layout: {e}"))
                })?;
                service.update_layout_ast(pid, &layout_json)?;
            }

            Ok(json!({
                "status": "updated",
                "post_id": post_id,
                "compiled_css_bytes": kit_css.len(),
                "cleared_template_snapshots": cleared_templates,
                "system_colors": kit.system_colors.len(),
                "custom_colors": kit.custom_colors.len(),
                "system_typography": kit.system_typography.len()
            }))
        }
        "daypress_list_terms" => {
            let taxonomy = args
                .get("taxonomy")
                .and_then(Value::as_str)
                .unwrap_or("category");
            let terms = service.list_taxonomies(taxonomy)?;
            Ok(serde_json::to_value(terms).unwrap_or(Value::Null))
        }
        "daypress_get_settings" => {
            let settings = service.get_site_settings()?;
            Ok(serde_json::to_value(settings).unwrap_or(Value::Null))
        }
        "daypress_get_option" => {
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| DomainError::Validation("'name' is required".into()))?;
            if is_protected_secret_option(name) {
                return Err(DomainError::Validation(format!(
                    "Option '{}' is a protected cryptographic secret and cannot be read via MCP.",
                    name
                )));
            }
            let value = service.options_repo().get_option(name)?;
            Ok(json!({ "option_name": name, "option_value": value }))
        }
        "daypress_update_option" => {
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| DomainError::Validation("'name' is required".into()))?;
            if is_protected_secret_option(name) {
                return Err(DomainError::Validation(format!(
                    "Option '{}' is a protected cryptographic secret and cannot be modified via MCP.",
                    name
                )));
            }
            let value = args
                .get("value")
                .and_then(Value::as_str)
                .ok_or_else(|| DomainError::Validation("'value' is required".into()))?;
            service.update_site_option(name, value)?;
            Ok(json!({ "success": true, "option_name": name, "option_value": value }))
        }
        "daypress_update_privacy_settings" => {
            service.options_repo().update_privacy_settings_json(&args)
        }
        "daypress_register_font" => {
            use crate::api::daypress_v1::integrations_v1::{
                validate_and_sanitize_custom_font, CUSTOM_FONTS_OPTION_KEY,
            };
            use crate::domain::models::CustomFontFace;
            let raw_font = CustomFontFace {
                family: args
                    .get("family")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                weight: args
                    .get("weight")
                    .and_then(Value::as_str)
                    .unwrap_or("400")
                    .to_string(),
                style: args
                    .get("style")
                    .and_then(Value::as_str)
                    .unwrap_or("normal")
                    .to_string(),
                url: args
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                format: args
                    .get("format")
                    .and_then(Value::as_str)
                    .unwrap_or("woff2")
                    .to_string(),
            };
            let clean = validate_and_sanitize_custom_font(&raw_font).map_err(|e| match e {
                crate::errors::AppError::BadRequest(msg) => DomainError::Validation(msg),
                other => DomainError::Validation(format!("{other:?}")),
            })?;
            let existing_raw = service
                .options_repo()
                .get_option(CUSTOM_FONTS_OPTION_KEY)?
                .unwrap_or_default();
            let mut list: Vec<CustomFontFace> =
                serde_json::from_str(&existing_raw).unwrap_or_default();
            list.retain(|f| {
                !(f.family.eq_ignore_ascii_case(&clean.family)
                    && f.weight == clean.weight
                    && f.style == clean.style
                    && f.url == clean.url)
            });
            list.push(clean.clone());
            let encoded = serde_json::to_string(&list).map_err(|e| {
                DomainError::Internal(format!("Failed to serialize custom fonts: {e}"))
            })?;
            service.update_site_option(CUSTOM_FONTS_OPTION_KEY, &encoded)?;
            Ok(json!({
                "success": true,
                "font": clean,
                "fonts": list
            }))
        }
        "daypress_import_wp_bundle" => {
            let bundle_val = args.get("bundle").cloned().unwrap_or(args);
            let bundle: ImportBundleRequest = serde_json::from_value(bundle_val)
                .map_err(|e| DomainError::Validation(format!("Invalid WP bundle payload: {e}")))?;
            let res = service.migrate_wordpress_bundle(bundle)?;
            Ok(serde_json::to_value(res).unwrap_or(Value::Null))
        }
        "daypress_get_publish_status" => {
            let provider = service
                .options_repo()
                .get_option("daypress_publish_provider")?
                .unwrap_or_else(|| "zip".to_string());
            let production_url = service
                .options_repo()
                .get_option("daypress_publish_production_url")?
                .unwrap_or_default();
            let local_export_dir = service
                .options_repo()
                .get_option("daypress_publish_export_dir")?
                .unwrap_or_else(|| "data/static-export".to_string());
            let published_posts = service.list_content("any", Some("publish"), None, 500)?;
            Ok(json!({
                "provider": provider,
                "production_url": production_url,
                "local_export_dir": local_export_dir,
                "published_routes_count": published_posts.len(),
                "publish_portal_url": "/d-admin/publish",
                "publish_api_endpoint": "/wp-json/daypress/v1/publish/run"
            }))
        }
        "daypress_publish_site" => {
            if let Some(p) = args.get("provider").and_then(Value::as_str) {
                service.update_site_option("daypress_publish_provider", p.trim())?;
            }
            if let Some(u) = args.get("production_url").and_then(Value::as_str) {
                service.update_site_option("daypress_publish_production_url", u.trim())?;
            }
            if let Some(d) = args.get("local_export_dir").and_then(Value::as_str) {
                service.update_site_option("daypress_publish_export_dir", d.trim())?;
            }
            let provider = service
                .options_repo()
                .get_option("daypress_publish_provider")?
                .unwrap_or_else(|| "zip".to_string());
            let production_url = service
                .options_repo()
                .get_option("daypress_publish_production_url")?
                .unwrap_or_default();
            let local_export_dir = service
                .options_repo()
                .get_option("daypress_publish_export_dir")?
                .unwrap_or_else(|| "data/static-export".to_string());
            let published_posts = service.list_content("any", Some("publish"), None, 500)?;
            Ok(json!({
                "status": "configured",
                "provider": provider,
                "production_url": production_url,
                "local_export_dir": local_export_dir,
                "published_routes_ready": published_posts.len(),
                "trigger_endpoint": "POST /wp-json/daypress/v1/publish/run",
                "admin_ui": "/d-admin/publish"
            }))
        }
        "daypress_list_forms" => {
            let forms = service.options_repo().list_forms()?;
            let placements = service
                .options_repo()
                .list_form_placements()
                .unwrap_or_default();
            let items: Vec<Value> = forms
                .into_iter()
                .map(|(f, entry_count)| {
                    let safe_settings = redact_form_settings_json(&f.settings_json);
                    let fields_parsed: Vec<crate::domain::models::FormFieldSchema> =
                        serde_json::from_str(&f.schema_json).unwrap_or_default();
                    let form_places = placements.get(&f.id).cloned().unwrap_or_default();
                    json!({
                        "id": f.id,
                        "title": f.title,
                        "shortcode": format!("[daypress_form id=\"{}\"]", f.id),
                        "admin_edit_url": format!("/d-admin/forms/edit?id={}", f.id),
                        "field_count": fields_parsed.len(),
                        "schema_json": f.schema_json,
                        "settings_json": safe_settings,
                        "entry_count": entry_count,
                        "placements": form_places,
                        "created_at": f.created_at,
                        "updated_at": f.updated_at
                    })
                })
                .collect();
            Ok(Value::Array(items))
        }
        "daypress_get_form" => {
            let id = args
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'id' is required".into()))?;
            let mut form = service
                .options_repo()
                .get_form_by_id(id)?
                .ok_or_else(|| DomainError::NotFound(format!("Form #{id} not found")))?;
            form.settings_json = redact_form_settings_json(&form.settings_json);
            let fields_parsed: Vec<crate::domain::models::FormFieldSchema> =
                serde_json::from_str(&form.schema_json).unwrap_or_default();
            let settings_parsed: crate::domain::models::FormSettings =
                serde_json::from_str(&form.settings_json).unwrap_or_default();
            let placements = service
                .options_repo()
                .list_form_placements()
                .ok()
                .and_then(|mut m| m.remove(&id))
                .unwrap_or_default();
            Ok(json!({
                "id": form.id,
                "title": form.title,
                "shortcode": format!("[daypress_form id=\"{}\"]", form.id),
                "admin_edit_url": format!("/d-admin/forms/edit?id={}", form.id),
                "fields": fields_parsed,
                "settings": settings_parsed,
                "schema_json": form.schema_json,
                "settings_json": form.settings_json,
                "placements": placements,
                "created_at": form.created_at,
                "updated_at": form.updated_at
            }))
        }
        "daypress_create_form" => {
            let preset_opt = args
                .get("preset")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let (preset_title, preset_fields, preset_settings) = match preset_opt {
                Some(p) => crate::adapters::database::plugins_seo::starter_form_preset(p),
                None => (
                    String::new(),
                    Vec::new(),
                    crate::domain::models::FormSettings::default(),
                ),
            };
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| (!preset_title.is_empty()).then_some(preset_title))
                .ok_or_else(|| DomainError::Validation("'title' is required".into()))?;
            let fields: Vec<crate::domain::models::FormFieldSchema> = if let Some(f) =
                args.get("fields").filter(|v| !v.is_null())
            {
                serde_json::from_value(f.clone())
                    .map_err(|e| DomainError::Validation(format!("Invalid 'fields' array: {e}")))?
            } else {
                preset_fields
            };
            let attach_post_id = validate_optional_attach_target(service, &args)?;
            let (sanitized_settings, ghl_secrets) = extract_form_ghl_secrets(&args)?;
            let mut settings = if let Some(ref s) = sanitized_settings {
                crate::api::daypress_v1::forms::merge_form_settings_json(&preset_settings, s)
                    .map_err(DomainError::Validation)?
            } else {
                preset_settings
            };
            settings.captcha_secret_key.clear();
            // Never allow MCP to redirect Monday.com or GoHighLevel API traffic to an arbitrary host.
            settings.monday_api_url_override = None;
            settings.ghl_base_url_override = None;
            let req = crate::domain::models::CreateFormRequest {
                id: args.get("id").and_then(Value::as_i64),
                title,
                fields,
                settings,
            };
            let id = service.options_repo().save_form_record(&req)?;
            let ghl_secrets_status = persist_form_scoped_ghl_secrets(service, id, &ghl_secrets)?;
            let attached_to = if let Some(post_id) = attach_post_id {
                let pos = args
                    .get("attach_position")
                    .and_then(Value::as_str)
                    .unwrap_or("append");
                let heading = args.get("attach_heading").and_then(Value::as_str);
                Some(
                    service
                        .options_repo()
                        .attach_form_to_post(id, post_id, pos, heading)?,
                )
            } else {
                None
            };
            let mut created = service.options_repo().get_form_by_id(id)?;
            if let Some(ref mut form) = created {
                form.settings_json = redact_form_settings_json(&form.settings_json);
            }
            Ok(json!({
                "status": "created",
                "id": id,
                "shortcode": format!("[daypress_form id=\"{id}\"]"),
                "admin_edit_url": format!("/d-admin/forms/edit?id={id}"),
                "attached_to": attached_to,
                "ghl_secrets": ghl_secrets_status,
                "form": created
            }))
        }
        "daypress_update_form" => {
            let id = args
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'id' is required".into()))?;
            let existing = service
                .options_repo()
                .get_form_by_id(id)?
                .ok_or_else(|| DomainError::NotFound(format!("Form #{id} not found")))?;
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&existing.title)
                .to_string();
            let fields: Vec<crate::domain::models::FormFieldSchema> = if let Some(f) =
                args.get("fields").filter(|v| !v.is_null())
            {
                serde_json::from_value(f.clone())
                    .map_err(|e| DomainError::Validation(format!("Invalid 'fields' array: {e}")))?
            } else {
                serde_json::from_str(&existing.schema_json).unwrap_or_default()
            };
            let attach_post_id = validate_optional_attach_target(service, &args)?;
            let prev_settings: crate::domain::models::FormSettings =
                serde_json::from_str(&existing.settings_json).unwrap_or_default();
            let prev_monday_api_url = prev_settings.monday_api_url_override.clone();
            let prev_ghl_base_url = prev_settings.ghl_base_url_override.clone();
            let (sanitized_settings, ghl_secrets) = extract_form_ghl_secrets(&args)?;
            let mut settings = if let Some(ref s) = sanitized_settings {
                crate::api::daypress_v1::forms::merge_form_settings_json(&prev_settings, s)
                    .map_err(DomainError::Validation)?
            } else {
                prev_settings
            };
            settings.captcha_secret_key.clear();
            // Preserve existing operator overrides; never allow MCP to redirect Monday.com or GHL API traffic.
            settings.monday_api_url_override = prev_monday_api_url;
            settings.ghl_base_url_override = prev_ghl_base_url;
            let saved_id = service.options_repo().save_form_record(
                &crate::domain::models::CreateFormRequest {
                    id: Some(id),
                    title,
                    fields,
                    settings,
                },
            )?;
            let ghl_secrets_status =
                persist_form_scoped_ghl_secrets(service, saved_id, &ghl_secrets)?;
            let attached_to = if let Some(post_id) = attach_post_id {
                let pos = args
                    .get("attach_position")
                    .and_then(Value::as_str)
                    .unwrap_or("append");
                let heading = args.get("attach_heading").and_then(Value::as_str);
                Some(
                    service
                        .options_repo()
                        .attach_form_to_post(saved_id, post_id, pos, heading)?,
                )
            } else {
                None
            };
            let mut updated = service.options_repo().get_form_by_id(saved_id)?;
            if let Some(ref mut form) = updated {
                form.settings_json = redact_form_settings_json(&form.settings_json);
            }
            Ok(json!({
                "status": "updated",
                "id": saved_id,
                "shortcode": format!("[daypress_form id=\"{saved_id}\"]"),
                "admin_edit_url": format!("/d-admin/forms/edit?id={saved_id}"),
                "attached_to": attached_to,
                "ghl_secrets": ghl_secrets_status,
                "form": updated
            }))
        }
        "daypress_attach_form" => {
            let form_id = args
                .get("form_id")
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'form_id' is required".into()))?;
            let post_id = args
                .get("post_id")
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'post_id' is required".into()))?;
            let position = args
                .get("position")
                .and_then(Value::as_str)
                .unwrap_or("append");
            let heading = args.get("heading").and_then(Value::as_str);
            let placement = service
                .options_repo()
                .attach_form_to_post(form_id, post_id, position, heading)?;
            Ok(json!({
                "status": "attached",
                "form_id": form_id,
                "post_id": post_id,
                "shortcode": format!("[daypress_form id=\"{form_id}\"]"),
                "placement": placement
            }))
        }
        "daypress_delete_form" => {
            let id = args
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'id' is required".into()))?;
            let deleted = service.options_repo().delete_form(id)?;
            if !deleted {
                return Err(DomainError::NotFound(format!("Form #{id} not found")));
            }
            Ok(json!({ "status": "deleted", "id": id }))
        }
        "daypress_list_form_submissions" => {
            let form_id = args.get("form_id").and_then(Value::as_i64);
            let mut status = args.get("status").and_then(Value::as_str);
            let starred_only = args
                .get("starred_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if starred_only {
                status = Some("starred");
            }
            let search = args.get("search").and_then(Value::as_str);
            let limit = args
                .get("limit")
                .and_then(Value::as_i64)
                .unwrap_or(50)
                .clamp(1, 500);
            let entries = service
                .options_repo()
                .list_form_entries_filtered(form_id, status, search, limit)?;
            Ok(serde_json::to_value(entries).unwrap_or(Value::Null))
        }
        "daypress_get_analytics" => {
            let range = args.get("range").and_then(Value::as_str).unwrap_or("30d");
            let str_arg = |k: &str| -> Option<String> {
                args.get(k)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
            };
            let filter = crate::models::AnalyticsFilter {
                page: str_arg("page"),
                referrer: str_arg("referrer"),
                channel: str_arg("channel"),
                utm_source: str_arg("utm_source"),
                utm_medium: str_arg("utm_medium"),
                utm_campaign: str_arg("utm_campaign"),
                device: str_arg("device"),
                browser: str_arg("browser"),
                os: str_arg("os"),
                country: str_arg("country"),
                goal: str_arg("goal"),
            };
            let summary = service
                .options_repo()
                .get_analytics_dashboard_filtered(range, &filter)?;
            Ok(serde_json::to_value(summary).unwrap_or(Value::Null))
        }
        "daypress_list_templates" => {
            let template_type = args.get("template_type").and_then(Value::as_str);
            let templates = service.options_repo().list_theme_templates(template_type)?;
            Ok(Value::Array(templates))
        }
        "daypress_save_template" => {
            validate_template_layout_args(&args)?;
            let saved = service
                .options_repo()
                .save_theme_template_from_json(&args)?;
            Ok(saved)
        }
        "daypress_list_media_folders" => {
            if let Some(name) = args
                .get("create_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let parent_id = args.get("parent_id").and_then(Value::as_i64).unwrap_or(0);
                let _ = service
                    .options_repo()
                    .create_media_folder(name, parent_id)?;
            }
            let folders = service.options_repo().list_media_folders()?;
            Ok(serde_json::to_value(folders).unwrap_or(Value::Null))
        }
        "daypress_scan_unused_media" => {
            let unused = service.options_repo().scan_unused_media()?;
            Ok(json!({
                "unused_count": unused.len(),
                "items": unused
            }))
        }
        "daypress_get_storage_s3_status" => {
            let raw = service
                .options_repo()
                .get_option(crate::storage_s3::S3_CONFIG_OPTION_KEY)?
                .unwrap_or_default();
            let mut cfg: crate::storage_s3::S3StorageConfig =
                serde_json::from_str(&raw).unwrap_or_default();
            if !cfg.secret_access_key.is_empty() {
                cfg.secret_access_key = crate::storage_s3::MASKED_SECRET_PLACEHOLDER.to_string();
            }
            Ok(serde_json::to_value(cfg).unwrap_or(Value::Null))
        }
        "daypress_list_post_types" => {
            let defs = service.options_repo().list_post_type_definitions()?;
            Ok(serde_json::to_value(defs).unwrap_or(Value::Null))
        }
        "daypress_save_post_type" => {
            let def: crate::domain::models::CustomPostTypeDefinition = serde_json::from_value(args)
                .map_err(|e| {
                    DomainError::Validation(format!("Invalid save_post_type args: {e}"))
                })?;
            let saved = service.options_repo().save_post_type_definition(&def)?;
            Ok(serde_json::to_value(saved).unwrap_or(Value::Null))
        }
        "daypress_provision_cpt_preset" => {
            let preset = args
                .get("preset")
                .or_else(|| args.get("preset_key"))
                .and_then(Value::as_str)
                .ok_or_else(|| DomainError::Validation("'preset' is required".into()))?;
            let res = service
                .options_repo()
                .provision_content_type_preset(preset)?;
            Ok(serde_json::to_value(res).unwrap_or(Value::Null))
        }
        "daypress_list_field_groups" => {
            let post_type_filter = args
                .get("post_type")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let mut groups = service.options_repo().list_field_group_definitions()?;
            if let Some(pt) = post_type_filter {
                groups.retain(|g| {
                    g.location_rules.is_empty()
                        || g.location_rules
                            .iter()
                            .any(|r| r.param == "post_type" && r.value.eq_ignore_ascii_case(pt))
                });
            }
            Ok(serde_json::to_value(groups).unwrap_or(Value::Null))
        }
        "daypress_save_field_group" => {
            let group: crate::domain::models::FieldGroupDefinition = serde_json::from_value(args)
                .map_err(|e| {
                DomainError::Validation(format!("Invalid save_field_group args: {e}"))
            })?;
            let saved = service.options_repo().save_field_group_definition(&group)?;
            Ok(serde_json::to_value(saved).unwrap_or(Value::Null))
        }
        "daypress_search" => {
            let query = args
                .get("query")
                .or_else(|| args.get("q"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let post_type = args
                .get("post_type")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(12)
                .clamp(1, 50) as usize;
            service
                .options_repo()
                .search_fts_json(query, post_type, limit)
        }
        "daypress_audit_post" => service.options_repo().audit_post_json(&args),
        "daypress_list_languages" => service.options_repo().list_languages_json(),
        "daypress_link_translations" => service.options_repo().link_translations_json(&args),
        "daypress_duplicate_post" => {
            let post_id = args
                .get("post_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'post_id' is required".into()))?;
            service.options_repo().duplicate_post_json(post_id)
        }
        "daypress_create_preview_link" => {
            let post_id = args
                .get("post_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'post_id' is required".into()))?;
            let hours = args
                .get("expires_in_hours")
                .and_then(Value::as_i64)
                .unwrap_or(48)
                .clamp(1, 24 * 365);
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Stakeholder Preview");
            service
                .options_repo()
                .create_preview_link_json(post_id, hours, label)
        }
        "daypress_schedule_revision" => {
            let post_id = args
                .get("post_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'post_id' is required".into()))?;
            service
                .options_repo()
                .schedule_revision_json(post_id, &args)
        }
        "daypress_diff_revisions" => {
            let post_id = args
                .get("post_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_i64)
                .ok_or_else(|| DomainError::Validation("'post_id' is required".into()))?;
            let from_rev = args.get("from_revision_id").and_then(Value::as_i64);
            let to_rev = args.get("to_revision_id").and_then(Value::as_i64);
            service
                .options_repo()
                .diff_revisions_json(post_id, from_rev, to_rev)
        }
        "daypress_list_subscribers" => {
            let status = args.get("status").and_then(Value::as_str);
            let list = args.get("list").and_then(Value::as_str);
            service.options_repo().list_subscribers_json(status, list)
        }
        "daypress_create_newsletter_campaign" => service
            .options_repo()
            .create_newsletter_campaign_json(&args),
        "daypress_manage_shortlinks" => service.options_repo().manage_shortlinks_json(&args),
        "daypress_manage_webhooks" => service.options_repo().manage_webhooks_json(&args),
        "daypress_manage_ab_tests" => service.options_repo().manage_ab_tests_json(&args),
        "daypress_get_web_vitals" => service.options_repo().get_web_vitals_json(),
        "daypress_manage_wasm_extensions" => {
            service.options_repo().manage_wasm_extensions_json(&args)
        }
        "daypress_security_audit" => service.options_repo().security_audit_json(),
        "daypress_run_benchmark" => {
            let iterations = args
                .get("iterations")
                .and_then(Value::as_u64)
                .unwrap_or(25)
                .clamp(5, 500) as usize;
            service.options_repo().run_benchmark_json(iterations)
        }
        "daypress_get_email_status" => {
            let logs_limit = args.get("logs_limit").and_then(Value::as_i64).unwrap_or(20);
            let queue_limit = args
                .get("queue_limit")
                .and_then(Value::as_i64)
                .unwrap_or(20);
            service
                .options_repo()
                .get_email_status_json(logs_limit, queue_limit)
        }
        "daypress_update_email_settings" => {
            service.options_repo().update_email_settings_json(&args)
        }
        "daypress_send_test_email" => {
            let to = args.get("to").and_then(Value::as_str);
            let subject = args.get("subject").and_then(Value::as_str);
            service.options_repo().send_test_email_json(to, subject)
        }
        "daypress_manage_monday_integration" => {
            service.options_repo().manage_monday_integration_json(&args)
        }
        "daypress_get_ghl_status" => service.options_repo().get_ghl_status_json(&args),
        "daypress_update_ghl_settings" => service.options_repo().update_ghl_settings_json(&args),
        unknown => Err(DomainError::NotFound(format!(
            "Unknown MCP tool: {unknown}"
        ))),
    }
}

/// Axum HTTP handler for `POST /mcp` and `POST /wp-json/daypress/v1/mcp`.
pub async fn handle_http_mcp(
    _auth: crate::auth::AdminUser,
    State(db): State<crate::db::Database>,
    Json(req): Json<JsonRpcRequest>,
) -> Json<JsonRpcResponse> {
    // Handle async test email tool directly on the Tokio runtime without spawning a helper thread.
    if req.method == "tools/call"
        && req.params.get("name").and_then(Value::as_str) == Some("daypress_send_test_email")
    {
        let id = req.id.unwrap_or(Value::Null);
        let args = req
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let to = args.get("to").and_then(Value::as_str);
        let subject = args.get("subject").and_then(Value::as_str);
        let resp = match crate::email::send_test_email_sync(&db, to, subject).await {
            Ok(outcome) => {
                let text = serde_json::to_string_pretty(&outcome).unwrap_or_default();
                JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id,
                    result: Some(json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": !outcome.success,
                    })),
                    error: None,
                }
            }
            Err(e) => JsonRpcResponse {
                jsonrpc: "2.0".into(),
                id,
                result: Some(json!({
                    "content": [{ "type": "text", "text": e.to_string() }],
                    "isError": true,
                })),
                error: None,
            },
        };
        return Json(resp);
    }

    // Handle async Monday.com MCP tool directly on the Tokio runtime without spawning a helper thread.
    if req.method == "tools/call"
        && req.params.get("name").and_then(Value::as_str)
            == Some("daypress_manage_monday_integration")
    {
        let id = req.id.unwrap_or(Value::Null);
        let args = req
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let resp = match crate::integrations::monday::handle_monday_mcp_action(&db, &args).await {
            Ok(outcome) => {
                let text = serde_json::to_string_pretty(&outcome).unwrap_or_default();
                let is_err = outcome.get("success").and_then(Value::as_bool) == Some(false);
                JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id,
                    result: Some(json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": is_err,
                    })),
                    error: None,
                }
            }
            Err(e) => JsonRpcResponse {
                jsonrpc: "2.0".into(),
                id,
                result: Some(json!({
                    "content": [{ "type": "text", "text": e.to_string() }],
                    "isError": true,
                })),
                error: None,
            },
        };
        return Json(resp);
    }

    // Handle async GoHighLevel update/test tool directly on the Tokio runtime without spawning a helper thread.
    if req.method == "tools/call"
        && req.params.get("name").and_then(Value::as_str) == Some("daypress_update_ghl_settings")
    {
        let id = req.id.unwrap_or(Value::Null);
        let args = req
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let resp = match crate::integrations::ghl::handle_ghl_update_settings_mcp(&db, &args).await
        {
            Ok(outcome) => {
                let text = serde_json::to_string_pretty(&outcome).unwrap_or_default();
                let is_err = outcome.get("success").and_then(Value::as_bool) == Some(false);
                JsonRpcResponse {
                    jsonrpc: "2.0".into(),
                    id,
                    result: Some(json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": is_err,
                    })),
                    error: None,
                }
            }
            Err(e) => JsonRpcResponse {
                jsonrpc: "2.0".into(),
                id,
                result: Some(json!({
                    "content": [{ "type": "text", "text": e.to_string() }],
                    "isError": true,
                })),
                error: None,
            },
        };
        return Json(resp);
    }

    let pending_form_secret = if req.method == "tools/call" {
        let tool_name = req.params.get("name").and_then(Value::as_str).unwrap_or("");
        if matches!(tool_name, "daypress_create_form" | "daypress_update_form") {
            let args = req.params.get("arguments");
            let clear = args
                .and_then(|a| a.get("clear_captcha_secret"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let cap_secret = args
                .and_then(|a| a.get("settings"))
                .and_then(|s| s.get("captcha_secret_key"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "[REDACTED]")
                .map(str::to_string);
            Some((clear, cap_secret))
        } else {
            None
        }
    } else {
        None
    };

    let service = CmsService::from_adapter(db.clone());
    let resp = handle_mcp_rpc(&service, req);

    if let Some((clear, cap_secret)) = pending_form_secret {
        let is_err = resp
            .result
            .as_ref()
            .and_then(|r| r.get("isError"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if !is_err {
            if let Some(payload_text) = resp
                .result
                .as_ref()
                .and_then(|r| r.get("content"))
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("text"))
                .and_then(Value::as_str)
            {
                if let Ok(parsed) = serde_json::from_str::<Value>(payload_text) {
                    if let Some(form_id) =
                        parsed.get("id").and_then(Value::as_i64).filter(|&i| i > 0)
                    {
                        let scoped_key = format!("captcha_secret_key:form:{form_id}");
                        if clear {
                            let _ = db.delete_secret(&scoped_key);
                        } else if let Some(secret_val) = cap_secret {
                            let _ = db.set_secret(&scoped_key, &secret_val);
                        }
                    }
                }
            }
        }
    }

    Json(resp)
}

/// Runs the MCP server over `stdin`/`stdout` (`daypress --mcp-stdio`) for Claude Desktop & Claude Code.
pub fn run_stdio_mcp_loop(service: &CmsService) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<JsonRpcRequest>(trimmed) {
            Ok(req) => {
                // Per JSON-RPC 2.0 & MCP stdio specification, notifications (no `id` or `notifications/*`)
                // must not emit a response frame on stdout.
                if req.id.is_none() || req.method.starts_with("notifications/") {
                    let _ = handle_mcp_rpc(service, req);
                    continue;
                }
                handle_mcp_rpc(service, req)
            }
            Err(e) => JsonRpcResponse {
                jsonrpc: "2.0".into(),
                id: Value::Null,
                result: None,
                error: Some(JsonRpcError {
                    code: -32700,
                    message: format!("Parse error: {e}"),
                }),
            },
        };
        if let Ok(serialized) = serde_json::to_string(&response) {
            writeln!(stdout, "{serialized}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn count_custom_html(node: &daypress_ast::DaypressNode) -> usize {
        let own = usize::from(matches!(
            node.kind,
            daypress_ast::NodeKind::CustomHtml { .. }
        ));
        own + node.children.iter().map(count_custom_html).sum::<usize>()
    }

    #[test]
    fn test_mcp_jsonrpc_initialize_tools_and_content_workflow() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db);

        // 1. initialize
        let init_resp = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(1)),
                method: "initialize".into(),
                params: json!({}),
            },
        );
        assert!(init_resp.error.is_none());
        assert_eq!(
            init_resp.result.unwrap()["serverInfo"]["name"],
            "daypress-mcp"
        );

        // 2. tools/list
        let list_resp = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(2)),
                method: "tools/list".into(),
                params: json!({}),
            },
        );
        let tools = list_resp.result.unwrap()["tools"]
            .as_array()
            .unwrap()
            .clone();
        assert!(tools.len() >= 14);

        // 3. tools/call -> daypress_create_post
        let create_resp = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(3)),
                method: "tools/call".into(),
                params: json!({
                    "name": "daypress_create_post",
                    "arguments": {
                        "title": "Authored via Claude MCP",
                        "content": "<p>Updated seamlessly by AI over MCP.</p>",
                        "status": "publish",
                        "post_type": "post"
                    }
                }),
            },
        );
        let result_obj = create_resp.result.unwrap();
        assert_eq!(result_obj["isError"], false);
        let text = result_obj["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("authored-via-claude-mcp"));
    }

    #[test]
    fn test_mcp_v05_templates_symbols_and_media_dam_tools() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db);

        // 1. Save a Symbol via MCP
        let save_tpl = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(10)),
                method: "tools/call".into(),
                params: json!({
                    "name": "daypress_save_template",
                    "arguments": {
                        "title": "MCP Synced CTA",
                        "template_type": "symbol",
                        "status": "publish",
                        "is_active": true,
                        "priority": 10
                    }
                }),
            },
        );
        let tpl_res = save_tpl.result.unwrap();
        assert_eq!(tpl_res["isError"], false);
        let tpl_text = tpl_res["content"][0]["text"].as_str().unwrap();
        assert!(tpl_text.contains("MCP Synced CTA"));

        // 2. List templates filtered by 'symbol'
        let list_tpl = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(11)),
                method: "tools/call".into(),
                params: json!({
                    "name": "daypress_list_templates",
                    "arguments": {
                        "template_type": "symbol"
                    }
                }),
            },
        );
        let list_res = list_tpl.result.unwrap();
        assert_eq!(list_res["isError"], false);
        assert!(list_res["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("MCP Synced CTA"));

        // 3. Create & list Media DAM folder via MCP
        let folder_resp = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(12)),
                method: "tools/call".into(),
                params: json!({
                    "name": "daypress_list_media_folders",
                    "arguments": {
                        "create_name": "Hero Assets"
                    }
                }),
            },
        );
        let folder_res = folder_resp.result.unwrap();
        assert_eq!(folder_res["isError"], false);
        assert!(folder_res["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Hero Assets"));

        // 4. Scan unused media & check S3 status via MCP
        let unused_resp = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(13)),
                method: "tools/call".into(),
                params: json!({
                    "name": "daypress_scan_unused_media",
                    "arguments": {}
                }),
            },
        );
        assert_eq!(unused_resp.result.unwrap()["isError"], false);

        let s3_resp = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(14)),
                method: "tools/call".into(),
                params: json!({
                    "name": "daypress_get_storage_s3_status",
                    "arguments": {}
                }),
            },
        );
        assert_eq!(s3_resp.result.unwrap()["isError"], false);
    }

    #[test]
    fn test_mcp_import_html_design_end_to_end_broadsheet_and_design_system() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db);

        // The sample designs are not in the repository. Point DAYPRESS_HTML_SAMPLES_DIR at a
        // folder holding them to run this test; without it, the test is skipped.
        let Ok(samples_dir) = std::env::var("DAYPRESS_HTML_SAMPLES_DIR") else {
            eprintln!("skipped: set DAYPRESS_HTML_SAMPLES_DIR to run the HTML design import test");
            return;
        };
        let samples_dir = std::path::PathBuf::from(samples_dir);
        let paths = [
            samples_dir.join("Daypress.html"),
            samples_dir.join("daypress-design-system.html"),
        ];

        for (idx, path) in paths.iter().enumerate() {
            let html = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("cannot read sample {}: {e}", path.display()));
            let slug = if idx == 0 { "home" } else { "design-system" };
            let resp = handle_mcp_rpc(
                &service,
                JsonRpcRequest {
                    jsonrpc: Some("2.0".into()),
                    id: Some(json!(100 + idx)),
                    method: "tools/call".into(),
                    params: json!({
                        "name": "daypress_import_html_design",
                        "arguments": {
                            "html": html,
                            "slug": slug,
                            "set_as_front_page": idx == 0,
                            "extract_header_footer": true
                        }
                    }),
                },
            );
            let res_obj = resp.result.expect("MCP result");
            assert_eq!(res_obj["isError"], false);
            let payload: Value =
                serde_json::from_str(res_obj["content"][0]["text"].as_str().unwrap()).unwrap();

            assert_eq!(payload["status"], "imported");
            assert_eq!(payload["custom_html_nodes"], 0);
            assert!(payload["node_count"].as_u64().unwrap() > 50);
            assert!(payload["token_count"].as_u64().unwrap() >= 8);
            assert_eq!(payload["header_extracted"], true);
            assert_eq!(payload["footer_extracted"], true);

            let post_id = payload["post_id"].as_i64().unwrap();
            let layout_raw = service
                .get_layout_ast(post_id)
                .unwrap()
                .expect("saved layout AST");
            let layout: daypress_ast::DaypressLayout =
                serde_json::from_str(&layout_raw).expect("valid DaypressLayout");
            assert_eq!(
                count_custom_html(&layout.root),
                0,
                "Imported design {} must have 0 CustomHtml nodes",
                slug
            );
            assert!(layout.global_styles.is_some());

            let post = service.get_content_by_id(post_id).unwrap();
            assert!(!post.content.rendered.is_empty());
            assert!(!post.content.rendered.contains("contenteditable"));
        }
    }

    #[test]
    fn test_mcp_all_47_tools_manifest_and_protocol_compliance() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db);

        // 1. Verify initialize version matches CARGO_PKG_VERSION (1.0.0-beta.1)
        let init_resp = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(1)),
                method: "initialize".into(),
                params: json!({}),
            },
        );
        let init_res = init_resp.result.expect("init result");
        assert_eq!(init_res["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));

        // 2. Verify resources/list and prompts/list return clean empty arrays
        for (method, key) in [
            ("resources/list", "resources"),
            ("resources/templates/list", "resourceTemplates"),
            ("prompts/list", "prompts"),
        ] {
            let resp = handle_mcp_rpc(
                &service,
                JsonRpcRequest {
                    jsonrpc: Some("2.0".into()),
                    id: Some(json!(2)),
                    method: method.into(),
                    params: json!({}),
                },
            );
            assert!(resp.error.is_none(), "{method} should not error");
            assert!(resp.result.unwrap()[key].is_array());
        }

        // 3. Verify all 57 tools in manifest are valid and wired in dispatch_tool_call
        let manifest = mcp_tools_manifest();
        let tools = manifest["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 57, "Expected exactly 57 MCP tools in manifest");
        assert!(tools.iter().any(|t| t["name"] == "daypress_attach_form"));
        assert!(tools.iter().any(|t| t["name"] == "daypress_delete_form"));
        assert!(tools
            .iter()
            .any(|t| t["name"] == "daypress_update_privacy_settings"));
        assert!(tools
            .iter()
            .any(|t| t["name"] == "daypress_get_email_status"));
        assert!(tools
            .iter()
            .any(|t| t["name"] == "daypress_update_email_settings"));
        assert!(tools
            .iter()
            .any(|t| t["name"] == "daypress_send_test_email"));
        assert!(tools
            .iter()
            .any(|t| t["name"] == "daypress_manage_monday_integration"));
        assert!(tools.iter().any(|t| t["name"] == "daypress_get_ghl_status"));
        assert!(tools
            .iter()
            .any(|t| t["name"] == "daypress_update_ghl_settings"));

        for tool in tools {
            let name = tool["name"].as_str().expect("tool name");
            let desc = tool["description"].as_str().expect("tool description");
            assert!(!name.is_empty() && !desc.is_empty());
            assert_eq!(tool["inputSchema"]["type"], "object");

            // Dispatch with empty args: even if a tool requires parameters (Validation error),
            // it must NEVER fail with "Unknown MCP tool".
            let res = dispatch_tool_call(&service, name, json!({}));
            if let Err(err) = res {
                let msg = err.to_string();
                assert!(
                    !msg.contains("Unknown MCP tool"),
                    "Tool {name} is in schemas.rs but missing in dispatch_tool_call: {msg}"
                );
            }
        }

        // 4. Verify daypress_session_secret is blocked from modification via daypress_update_option
        let blocked = dispatch_tool_call(
            &service,
            "daypress_update_option",
            json!({
                "name": "daypress_session_secret",
                "value": "attacker_controlled"
            }),
        );
        assert!(
            blocked.is_err(),
            "daypress_session_secret must be protected"
        );
    }

    fn call_tool(service: &CmsService, name: &str, arguments: Value) -> (bool, String) {
        let resp = handle_mcp_rpc(
            service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(1)),
                method: "tools/call".into(),
                params: json!({ "name": name, "arguments": arguments }),
            },
        );
        let res = resp.result.expect("MCP result");
        (
            res["isError"].as_bool().unwrap_or(true),
            res["content"][0]["text"].as_str().unwrap_or("").to_string(),
        )
    }

    const AGENCY_DESIGN: &str = r##"<!doctype html><html><head><title>Werkwijze | Studio Noord</title>
<style>
:root { --ink: #111; }
.site-header { position: absolute; inset: 0 0 auto 0; }
.nav { display: flex; gap: 24px; }
@media (max-width: 60rem) { .nav { display: none; } .nav-open .nav { display: block; } }
.field { display: flex; flex-direction: column; }
</style></head><body>
<header class="site-header"><a class="brand" href="/">Studio Noord</a><nav class="nav" id="menu"><a href="/">Home</a></nav></header>
<main>
<section class="hero"><h1>Werkwijze</h1></section>
<section class="contact"><form action="https://formspree.io/f/x" method="POST">
<input type="hidden" name="_subject" value="Nieuwe aanvraag">
<div class="field"><label for="n">Naam</label><input id="n" name="naam" required></div>
<fieldset><legend>Interesse</legend><label><input type="checkbox" name="interesse[]" value="Keuken"> Keuken</label><label><input type="checkbox" name="interesse[]" value="Deur"> Deur</label></fieldset>
<div class="field"><label for="f">Bijlage</label><input type="file" id="f" name="bijlage" accept=".pdf"></div>
<button type="submit">Verstuur</button>
<div class="ok" role="status" hidden>Bedankt!</div>
</form></section>
</main>
<footer class="site-footer"><p>Studio Noord</p></footer>
</body></html>"##;

    fn form_ids_in(node: &daypress_ast::DaypressNode, out: &mut Vec<i64>) {
        if let daypress_ast::NodeKind::Form { form_id, .. } = node.kind {
            out.push(form_id);
        }
        for c in &node.children {
            form_ids_in(c, out);
        }
    }

    #[test]
    fn import_html_design_creates_templates_and_forms_and_updates_them_on_reimport() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db);

        let (err, text) = call_tool(
            &service,
            "daypress_import_html_design",
            json!({ "html": AGENCY_DESIGN, "set_as_front_page": true }),
        );
        assert!(!err, "{text}");
        let first: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(first["site_name"], "Studio Noord");
        assert_eq!(first["header_template"]["title"], "Studio Noord header");
        assert_eq!(first["header_template"]["status"], "created");
        assert_eq!(first["footer_template"]["title"], "Studio Noord footer");
        assert_eq!(first["forms"][0]["title"], "Studio Noord: Verstuur");
        assert_eq!(first["forms"][0]["status"], "created");
        let form_id = first["forms"][0]["id"].as_i64().unwrap();
        assert!(form_id > 0);

        // Templates: active, shown on the entire site, native blocks (no raw HTML).
        let templates = service.options_repo().list_theme_templates(None).unwrap();
        assert_eq!(templates.len(), 2);
        for t in &templates {
            assert_eq!(t["is_active"], true);
            assert_eq!(t["conditions"][0]["rule_target"], "entire_site");
            let layout: daypress_ast::DaypressLayout =
                serde_json::from_value(t["layout"].clone()).unwrap();
            assert_eq!(count_custom_html(&layout.root), 0);
        }
        let header = templates
            .iter()
            .find(|t| t["template_type"] == "header")
            .unwrap();
        let header_html = header["rendered_html"].as_str().unwrap();
        assert!(
            header_html.contains("site-header dp-design"),
            "{header_html}"
        );
        assert!(
            header_html.contains("daypress-kit-css"),
            "the header carries the design CSS"
        );
        // Nothing goes to the never-rendered legacy chrome options any more.
        assert!(service
            .get_site_option("elementor_header_html")
            .unwrap()
            .is_none());

        // FormStudio form built from the markup.
        let form = service
            .options_repo()
            .get_form_by_id(form_id)
            .unwrap()
            .unwrap();
        let fields: Vec<Value> = serde_json::from_str(&form.schema_json).unwrap();
        let kinds: Vec<(String, String)> = fields
            .iter()
            .map(|f| {
                (
                    f["name"].as_str().unwrap().into(),
                    f["field_type"].as_str().unwrap().into(),
                )
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("naam".to_string(), "text".to_string()),
                ("interesse".to_string(), "checkbox_group".to_string()),
                ("bijlage".to_string(), "file".to_string()),
            ]
        );
        assert_eq!(fields[0]["required"], true);
        assert_eq!(fields[1]["options"], json!(["Keuken", "Deur"]));
        assert_eq!(fields[2]["accept_extensions"], "pdf");
        let settings: Value = serde_json::from_str(&form.settings_json).unwrap();
        assert_eq!(settings["submit_label"], "Verstuur");
        assert_eq!(settings["success_message"], "Bedankt!");
        assert_eq!(settings["email_subject_template"], "Nieuwe aanvraag");

        // The page's Form node points at the saved form.
        let post_id = first["post_id"].as_i64().unwrap();
        let layout: daypress_ast::DaypressLayout =
            serde_json::from_str(&service.get_layout_ast(post_id).unwrap().unwrap()).unwrap();
        let mut ids = Vec::new();
        form_ids_in(&layout.root, &mut ids);
        assert_eq!(ids, vec![form_id]);
        let rendered = daypress_ast::render_node_to_html(&layout.root);
        assert!(rendered.contains(&format!("/wp-json/daypress/v1/forms/{form_id}/submit")));
        assert!(!rendered.contains("site-header"));

        let forms_after_first = service.options_repo().list_forms().unwrap().len();

        // Someone sets a recipient; a re-import updates in place and keeps it.
        let mut s: crate::domain::models::FormSettings =
            serde_json::from_str(&form.settings_json).unwrap();
        s.recipient_email = "info@example.test".into();
        service
            .options_repo()
            .save_form_record(&crate::domain::models::CreateFormRequest {
                id: Some(form_id),
                title: form.title.clone(),
                fields: serde_json::from_str(&form.schema_json).unwrap(),
                settings: s,
            })
            .unwrap();

        let (err, text) = call_tool(
            &service,
            "daypress_import_html_design",
            json!({ "html": AGENCY_DESIGN, "set_as_front_page": true }),
        );
        assert!(!err, "{text}");
        let second: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(second["post_id"], first["post_id"]);
        assert_eq!(second["header_template"]["status"], "updated");
        assert_eq!(
            second["header_template"]["id"],
            first["header_template"]["id"]
        );
        assert_eq!(second["footer_template"]["status"], "updated");
        assert_eq!(second["forms"][0]["status"], "updated");
        assert_eq!(second["forms"][0]["id"].as_i64(), Some(form_id));
        assert_eq!(
            service
                .options_repo()
                .list_theme_templates(None)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            service.options_repo().list_forms().unwrap().len(),
            forms_after_first
        );
        let kept = service
            .options_repo()
            .get_form_by_id(form_id)
            .unwrap()
            .unwrap();
        assert!(kept.settings_json.contains("info@example.test"));
    }

    #[test]
    fn save_template_rejects_a_layout_without_root() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db);

        // A bare node instead of a layout.
        let (err, text) = call_tool(
            &service,
            "daypress_save_template",
            json!({ "title": "Broken", "template_type": "header",
                    "layout": { "id": "x", "type": "Section", "children": [] } }),
        );
        assert!(err);
        assert!(text.contains("`root`"), "{text}");

        // The whole daypress_get_post_layout response instead of its `layout_json`.
        let (err, text) = call_tool(
            &service,
            "daypress_save_template",
            json!({ "title": "Broken", "template_type": "header",
                    "layout": { "post_id": 4, "layout_json": "{}" } }),
        );
        assert!(err);
        assert!(text.contains("layout_json"), "{text}");

        // `layout_json` given as a string is checked too.
        let (err, _) = call_tool(
            &service,
            "daypress_save_template",
            json!({ "title": "Broken", "template_type": "footer", "layout_json": "{\"version\":1}" }),
        );
        assert!(err);
        assert!(service
            .options_repo()
            .list_theme_templates(None)
            .unwrap()
            .is_empty());

        let (err, text) = call_tool(
            &service,
            "daypress_save_template",
            json!({ "title": "Good", "template_type": "footer",
                    "layout": { "version": 1, "root": { "id": "root", "type": "Root", "children": [
                        { "id": "t", "type": "Text", "data": { "content_html": "Hi" }, "styles": {} } ] } } }),
        );
        assert!(!err, "{text}");
    }

    #[test]
    fn mcp_blocks_encrypted_secret_options_registers_font_and_updates_global_styles() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db);

        for secret_key in ["daypress_instance_secrets_seed", "daypress_site_secrets"] {
            assert!(dispatch_tool_call(
                &service,
                "daypress_update_option",
                json!({ "name": secret_key, "value": "tampered" })
            )
            .is_err());
            assert!(dispatch_tool_call(
                &service,
                "daypress_get_option",
                json!({ "name": secret_key })
            )
            .is_err());
        }

        // Register a valid custom font
        let (err, font_text) = call_tool(
            &service,
            "daypress_register_font",
            json!({
                "family": "Newsreader",
                "weight": "400",
                "style": "normal",
                "url": "/uploads/newsreader.woff2",
                "format": "woff2"
            }),
        );
        assert!(!err, "{font_text}");
        assert!(font_text.contains("Newsreader"));

        // Reject unsafe font URL
        let (err_bad, _) = call_tool(
            &service,
            "daypress_register_font",
            json!({
                "family": "Evil",
                "url": "javascript:alert(1)"
            }),
        );
        assert!(err_bad);

        // Save an active header template with a stale global_styles snapshot
        let (err_tpl, _) = call_tool(
            &service,
            "daypress_save_template",
            json!({
                "title": "Header",
                "template_type": "header",
                "is_active": true,
                "layout": {
                    "version": 1,
                    "global_styles": { "system_colors": [] },
                    "root": { "id": "root", "type": "Root", "children": [] }
                }
            }),
        );
        assert!(!err_tpl);

        // Updating global styles writes daypress_elementor_kit_css and clears header snapshot
        let (err_gs, gs_text) = call_tool(
            &service,
            "daypress_update_global_styles",
            json!({
                "global_styles": {
                    "system_colors": [{ "id": "primary", "title": "Primary", "color": "#a8401b" }]
                }
            }),
        );
        assert!(!err_gs, "{gs_text}");
        let gs_val: Value = serde_json::from_str(&gs_text).unwrap();
        assert_eq!(gs_val["cleared_template_snapshots"], 1);
        let kit_css = service
            .options_repo()
            .get_option("daypress_elementor_kit_css")
            .unwrap()
            .unwrap_or_default();
        assert!(kit_css.contains("#a8401b"));
    }

    #[test]
    fn test_mcp_update_privacy_settings_partial_patch_and_validation() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db.clone());

        let (err, text) = call_tool(
            &service,
            "daypress_update_privacy_settings",
            json!({
                "google_ads_id": " AW-123456789 ",
                "meta_pixel_id": "9876543210",
                "gtm_id": "GTM-ABCD123",
                "ga4_id": "G-XYZ987654",
                "google_ads_enhanced_conversions": true,
                "adflow_tracker_enabled": true,
                "cookie_banner_enabled": true,
                "cookie_banner_position": "floating-right",
                "cookie_banner_title": "Cookies & Privacy",
                "consent_mode": "consent_mode_default_denied",
                "track_tel_clicks": true,
                "tel_conversion_label": "AbCdEf123",
                "track_mailto_clicks": true,
                "mailto_conversion_label": "MailLabel9",
                "track_whatsapp_clicks": true,
                "whatsapp_conversion_label": "WaLabel7"
            }),
        );
        assert!(!err, "{text}");
        let res: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(res["success"], true);
        assert_eq!(res["privacy_settings"]["google_ads_id"], "AW-123456789");
        assert_eq!(res["privacy_settings"]["meta_pixel_id"], "9876543210");
        assert_eq!(res["privacy_settings"]["gtm_id"], "GTM-ABCD123");
        assert_eq!(res["privacy_settings"]["ga4_id"], "G-XYZ987654");
        assert_eq!(
            res["privacy_settings"]["google_ads_enhanced_conversions"],
            true
        );
        assert_eq!(res["privacy_settings"]["adflow_tracker_enabled"], true);
        assert_eq!(res["privacy_settings"]["cookie_banner_enabled"], true);
        assert_eq!(
            res["privacy_settings"]["cookie_banner_position"],
            "floating-right"
        );
        assert_eq!(
            res["privacy_settings"]["consent_mode"],
            "consent_mode_default_denied"
        );
        assert_eq!(res["privacy_settings"]["tel_conversion_label"], "AbCdEf123");
        assert_eq!(
            res["privacy_settings"]["mailto_conversion_label"],
            "MailLabel9"
        );
        assert_eq!(
            res["privacy_settings"]["whatsapp_conversion_label"],
            "WaLabel7"
        );

        // Partial second patch preserves untouched fields and reflects in daypress_get_settings
        let (err2, text2) = call_tool(
            &service,
            "daypress_update_privacy_settings",
            json!({
                "cookie_accept_all_label": "Alles accepteren"
            }),
        );
        assert!(!err2, "{text2}");
        let (_, settings_text) = call_tool(&service, "daypress_get_settings", json!({}));
        let settings_val: Value = serde_json::from_str(&settings_text).unwrap();
        assert_eq!(
            settings_val["privacy_settings"]["google_ads_id"],
            "AW-123456789"
        );
        assert_eq!(
            settings_val["privacy_settings"]["cookie_accept_all_label"],
            "Alles accepteren"
        );

        // Invalid consent_mode is rejected cleanly
        let (bad_err, _) = call_tool(
            &service,
            "daypress_update_privacy_settings",
            json!({ "consent_mode": "totally_invalid_mode" }),
        );
        assert!(bad_err);
    }

    #[test]
    fn test_mcp_ghl_settings_and_form_credentials_are_write_only_aead_encrypted() {
        let db = Database::new_in_memory().expect("in-memory db");
        let service = CmsService::from_adapter(db.clone());

        let secret_loc = "loc_ClientSecretLocation9988";
        let secret_tok = "pit-super-secret-ghl-token-7766";
        let secret_wh = "whsec_ghl_signing_secret_5544";

        // 1. Sitewide write via daypress_update_ghl_settings (using ghl_api_key alias)
        let (err, text) = call_tool(
            &service,
            "daypress_update_ghl_settings",
            json!({
                "ghl_location_id": secret_loc,
                "ghl_api_key": secret_tok,
                "ghl_webhook_signing_secret": secret_wh
            }),
        );
        assert!(!err, "{text}");
        assert!(!text.contains(secret_loc), "location_id plaintext leaked");
        assert!(!text.contains(secret_tok), "api_token plaintext leaked");
        assert!(!text.contains(secret_wh), "webhook secret plaintext leaked");
        assert!(!text.contains("dpsec:v1:"), "ciphertext envelope leaked");

        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["ready"], true);
        assert_eq!(parsed["secrets"]["ghl_location_id"]["configured"], true);
        assert_eq!(parsed["secrets"]["ghl_api_token"]["configured"], true);
        assert_eq!(
            parsed["secrets"]["ghl_webhook_signing_secret"]["configured"],
            true
        );

        // Verify stored encrypted in AEAD vault and decrypts accurately on server
        assert_eq!(
            db.get_secret("ghl_location_id").unwrap().as_deref(),
            Some(secret_loc)
        );
        assert_eq!(
            db.get_secret("ghl_api_token").unwrap().as_deref(),
            Some(secret_tok)
        );
        assert_eq!(
            db.get_secret("ghl_webhook_signing_secret")
                .unwrap()
                .as_deref(),
            Some(secret_wh)
        );

        // 2. Read-only status check never leaks plaintext
        let (st_err, st_text) = call_tool(&service, "daypress_get_ghl_status", json!({}));
        assert!(!st_err, "{st_text}");
        assert!(!st_text.contains(secret_loc));
        assert!(!st_text.contains(secret_tok));
        let st_val: Value = serde_json::from_str(&st_text).unwrap();
        assert_eq!(st_val["ready"], true);

        // 3. Per-form override via daypress_create_form and daypress_update_form
        let form_loc = "loc_PerFormOverride4321";
        let form_tok = "pit-per-form-token-8765";
        let (cf_err, cf_text) = call_tool(
            &service,
            "daypress_create_form",
            json!({
                "title": "Lead Funnel",
                "preset": "contact",
                "settings": {
                    "ghl_enabled": true,
                    "ghl_base_url_override": "https://evil.example.com"
                },
                "ghl_location_id": form_loc,
                "ghl_api_key": form_tok
            }),
        );
        assert!(!cf_err, "{cf_text}");
        assert!(!cf_text.contains(form_loc), "form location_id leaked");
        assert!(!cf_text.contains(form_tok), "form api_token leaked");
        let cf_val: Value = serde_json::from_str(&cf_text).unwrap();
        let form_id = cf_val["id"].as_i64().unwrap();

        // Confirm ghl_base_url_override was stripped and secrets are NOT inside settings_json
        let form_rec = db.get_form(form_id).unwrap().unwrap();
        assert!(!form_rec.settings_json.contains(form_loc));
        assert!(!form_rec.settings_json.contains(form_tok));
        assert!(!form_rec.settings_json.contains("evil.example.com"));

        // Confirm per-form secret overrides work via get_secret_or_form_override
        assert_eq!(
            db.get_secret_or_form_override("ghl_location_id", form_id)
                .unwrap()
                .as_deref(),
            Some(form_loc)
        );
        assert_eq!(
            db.get_secret_or_form_override("ghl_api_token", form_id)
                .unwrap()
                .as_deref(),
            Some(form_tok)
        );

        // Clear per-form override via daypress_update_form -> falls back to sitewide
        let (uf_err, uf_text) = call_tool(
            &service,
            "daypress_update_form",
            json!({
                "id": form_id,
                "clear_ghl_secrets": ["ghl_location_id", "ghl_api_key"]
            }),
        );
        assert!(!uf_err, "{uf_text}");
        assert_eq!(
            db.get_secret_or_form_override("ghl_location_id", form_id)
                .unwrap()
                .as_deref(),
            Some(secret_loc)
        );
        assert_eq!(
            db.get_secret_or_form_override("ghl_api_token", form_id)
                .unwrap()
                .as_deref(),
            Some(secret_tok)
        );

        // Clear sitewide token via daypress_update_ghl_settings
        let (clr_err, clr_text) = call_tool(
            &service,
            "daypress_update_ghl_settings",
            json!({
                "clear_secrets": ["ghl_api_key"]
            }),
        );
        assert!(!clr_err, "{clr_text}");
        let clr_val: Value = serde_json::from_str(&clr_text).unwrap();
        assert_eq!(clr_val["ready"], false);
        assert_eq!(db.get_secret("ghl_api_token").unwrap(), None);
    }
}
