#![allow(unused_imports)]
use super::*;
use crate::auth::OptionalAuthUser;
use crate::db::Database;
use crate::models;
use crate::templates;
use axum::{
    extract::{Form, Path as AxPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::{Deserialize, Deserializer};

fn deserialize_empty_as_none_i64<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<String>::deserialize(deserializer)?;
    match opt {
        None => Ok(None),
        Some(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                trimmed
                    .parse::<i64>()
                    .map(Some)
                    .map_err(serde::de::Error::custom)
            }
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct FormsQueryParams {
    #[serde(default, deserialize_with = "deserialize_empty_as_none_i64")]
    pub id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_empty_as_none_i64")]
    pub form_id: Option<i64>,
    pub status: Option<String>,
    pub s: Option<String>,
    pub template: Option<String>,
    pub view: Option<String>,
}

pub async fn handle_admin_forms(
    State(db): State<Database>,
    Query(params): Query<FormsQueryParams>,
) -> Response {
    if params.view.as_deref() == Some("entries") {
        return handle_admin_form_entries(State(db), Query(params))
            .await
            .into_response();
    }
    if params.form_id.or(params.id).is_some() {
        return handle_admin_form_edit(State(db), Query(params)).await;
    }
    let settings = db.get_settings().unwrap_or_default();
    let forms = db.list_forms().unwrap_or_default();
    let unread_counts = db.list_form_unread_counts().unwrap_or_default();
    let placements = db.list_form_placements().unwrap_or_default();
    let attach_targets = db.list_form_attach_targets().unwrap_or_default();
    let failed_emails = db.count_failed_form_emails().unwrap_or(0);
    Html(templates::render_forms_overview(
        &settings,
        &forms,
        &unread_counts,
        &placements,
        &attach_targets,
        failed_emails,
    ))
    .into_response()
}

pub async fn handle_admin_form_new(
    State(db): State<Database>,
    Query(params): Query<FormsQueryParams>,
) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let preset_key = params.template.as_deref().unwrap_or("contact");
    let (preset_title, preset_fields, preset_settings) =
        crate::adapters::database::plugins_seo::starter_form_preset(preset_key);
    let attach_targets = db.list_form_attach_targets().unwrap_or_default();
    let crm_summary = db.get_crm_sync_queue_summary().unwrap_or_default();
    let crm_jobs = db.list_crm_sync_jobs(None, None, 100).unwrap_or_default();
    let secret_meta = db.list_secret_metadata().unwrap_or_default();
    let email_status = crate::email::get_email_status(&db);
    Html(templates::render_form_builder(
        &settings,
        None,
        Some(&preset_title),
        Some(&preset_fields),
        Some(&preset_settings),
        0,
        &[],
        &attach_targets,
        &crm_jobs,
        &crm_summary,
        &secret_meta,
        Some(&email_status),
        true,
    ))
}

pub async fn handle_admin_form_edit(
    State(db): State<Database>,
    Query(params): Query<FormsQueryParams>,
) -> Response {
    let settings = db.get_settings().unwrap_or_default();
    let forms = db.list_forms().unwrap_or_default();
    let target_id = params.id.or(params.form_id);
    let matched = match target_id {
        Some(fid) => {
            let found = forms.iter().find(|(f, _)| f.id == fid);
            if found.is_none() {
                return Redirect::to("/d-admin/forms").into_response();
            }
            found
        }
        None => forms.first(),
    };
    let (form_ref, entry_count) = match matched {
        Some((f, c)) => (Some(f), *c),
        None => (None, 0),
    };
    let all_placements = db.list_form_placements().unwrap_or_default();
    let form_placements = form_ref
        .and_then(|f| all_placements.get(&f.id))
        .cloned()
        .unwrap_or_default();
    let attach_targets = db.list_form_attach_targets().unwrap_or_default();
    let crm_summary = db.get_crm_sync_queue_summary().unwrap_or_default();
    let crm_jobs = db.list_crm_sync_jobs(None, None, 100).unwrap_or_default();
    let secret_meta = db.list_secret_metadata().unwrap_or_default();
    let email_status = crate::email::get_email_status(&db);
    Html(templates::render_form_builder(
        &settings,
        form_ref,
        None,
        None,
        None,
        entry_count,
        &form_placements,
        &attach_targets,
        &crm_jobs,
        &crm_summary,
        &secret_meta,
        Some(&email_status),
        form_ref.is_none(),
    ))
    .into_response()
}

pub async fn handle_admin_form_entries(
    State(db): State<Database>,
    Query(params): Query<FormsQueryParams>,
) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let forms = db.list_forms().unwrap_or_default();
    let target_form_id = params.form_id.or(params.id);
    let entries = db
        .list_form_entries_filtered(
            target_form_id,
            params.status.as_deref(),
            params.s.as_deref(),
            300,
        )
        .unwrap_or_default();
    let crm_summary = db.get_crm_sync_queue_summary().unwrap_or_default();
    let crm_jobs = db.list_crm_sync_jobs(None, None, 200).unwrap_or_default();
    let mut entry_crm_map = std::collections::HashMap::new();
    for e in &entries {
        if let Ok(Some(info)) = db.get_form_entry_crm_info(e.id) {
            entry_crm_map.insert(e.id, info);
        }
    }
    Html(templates::render_form_entries_view(
        &settings,
        &forms,
        &entries,
        target_form_id,
        params.status.as_deref().unwrap_or("all"),
        params.s.as_deref().unwrap_or(""),
        &entry_crm_map,
        &crm_jobs,
        &crm_summary,
    ))
}

pub async fn handle_api_forms_list(State(db): State<Database>) -> impl IntoResponse {
    let forms = db.list_forms().unwrap_or_default();
    let placements = db.list_form_placements().unwrap_or_default();
    let items: Vec<serde_json::Value> = forms
        .into_iter()
        .map(|(f, entry_count)| {
            let fields: Vec<models::FormFieldSchema> =
                serde_json::from_str(&f.schema_json).unwrap_or_default();
            let fsettings: models::FormSettings =
                serde_json::from_str(&f.settings_json).unwrap_or_default();
            let form_places = placements.get(&f.id).cloned().unwrap_or_default();
            serde_json::json!({
                "id": f.id,
                "title": f.title,
                "field_count": fields.len(),
                "entry_count": entry_count,
                "submit_label": fsettings.submit_label,
                "shortcode": format!("[daypress_form id=\"{}\"]", f.id),
                "edit_url": format!("/d-admin/forms/edit?id={}", f.id),
                "placements": form_places
            })
        })
        .collect();
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({ "forms": items })),
    )
}

#[derive(Debug, Deserialize, Default)]
pub struct FormsActionPayload {
    pub action: Option<String>,
    pub id: Option<i64>,
    pub ids: Option<Vec<i64>>,
    pub post_id: Option<i64>,
    pub position: Option<String>,
    pub status: Option<String>,
    pub is_starred: Option<bool>,
    pub title: Option<String>,
    pub fields: Option<Vec<models::FormFieldSchema>>,
    pub settings: Option<models::FormSettings>,
    pub clear_captcha_secret: Option<bool>,
}

pub async fn handle_api_forms(
    State(db): State<Database>,
    axum::Json(payload): axum::Json<FormsActionPayload>,
) -> impl IntoResponse {
    let action = payload.action.as_deref().unwrap_or("save_form");
    match action {
        "duplicate_form" => {
            let Some(id) = payload.id else {
                return (
                    StatusCode::BAD_REQUEST,
                    axum::Json(serde_json::json!({ "error": "Missing form id" })),
                )
                    .into_response();
            };
            match db.duplicate_form_record(id) {
                Ok(Some(new_id)) => (
                    StatusCode::OK,
                    axum::Json(serde_json::json!({ "success": true, "form": new_id })),
                )
                    .into_response(),
                Ok(None) => (
                    StatusCode::NOT_FOUND,
                    axum::Json(serde_json::json!({ "error": "Form not found" })),
                )
                    .into_response(),
                Err(e) => crate::adapters::web::internal_json_error("Duplicate form failed", e),
            }
        }
        "bulk_forms" => {
            let ids = payload.ids.unwrap_or_default();
            let op = payload.status.as_deref().unwrap_or("");
            for fid in ids {
                match op {
                    "delete" => {
                        let _ = db.delete_form(fid);
                    }
                    "duplicate" => {
                        let _ = db.duplicate_form_record(fid);
                    }
                    _ => {}
                }
            }
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "success": true })),
            )
                .into_response()
        }
        "attach_to_post" => {
            let (Some(form_id), Some(post_id)) = (payload.id, payload.post_id) else {
                return (
                    StatusCode::BAD_REQUEST,
                    axum::Json(
                        serde_json::json!({ "error": "Both form id and post_id are required" }),
                    ),
                )
                    .into_response();
            };
            let pos = payload.position.as_deref().unwrap_or("append");
            match db.attach_form_to_post(form_id, post_id, pos, payload.title.as_deref()) {
                Ok(placement) => (
                    StatusCode::OK,
                    axum::Json(serde_json::json!({ "success": true, "placement": placement })),
                )
                    .into_response(),
                Err(rusqlite::Error::QueryReturnedNoRows) => (
                    StatusCode::NOT_FOUND,
                    axum::Json(serde_json::json!({ "error": "Form or target page not found" })),
                )
                    .into_response(),
                Err(e) => crate::adapters::web::internal_json_error("Attach form failed", e),
            }
        }
        "create_page_with_form" => {
            let Some(form_id) = payload.id else {
                return (
                    StatusCode::BAD_REQUEST,
                    axum::Json(serde_json::json!({ "error": "Missing form id" })),
                )
                    .into_response();
            };
            let Some(form) = db.get_form(form_id).ok().flatten() else {
                return (
                    StatusCode::NOT_FOUND,
                    axum::Json(serde_json::json!({ "error": "Form not found" })),
                )
                    .into_response();
            };
            let page_title = payload
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&form.title)
                .to_string();
            let page_status = match payload.status.as_deref().unwrap_or("publish") {
                "draft" => "draft",
                _ => "publish",
            };
            let content = format!(
                "<!-- wp:shortcode -->\n[daypress_form id=\"{form_id}\"]\n<!-- /wp:shortcode -->"
            );
            let req = models::CreatePostRequest {
                title: page_title,
                content,
                status: page_status.to_string(),
                post_type: "page".to_string(),
                ..Default::default()
            };
            match db.create_post(&req) {
                Ok(created) => {
                    let _ = db.toggle_plugin_status("daypress-forms", Some(true));
                    let placement = models::FormPlacement {
                        target_type: "page".to_string(),
                        target_id: created.id,
                        title: created.title.rendered.clone(),
                        slug: created.slug.clone(),
                        status: created.status.clone(),
                        editor_mode: "blocks".to_string(),
                        placement_kind: "shortcode".to_string(),
                        edit_url: format!(
                            "/d-admin/post?post={}&action=edit&post_type=page",
                            created.id
                        ),
                        view_url: format!("/{}/", created.slug),
                    };
                    (
                        StatusCode::OK,
                        axum::Json(serde_json::json!({
                            "success": true,
                            "post_id": created.id,
                            "placement": placement
                        })),
                    )
                        .into_response()
                }
                Err(e) => {
                    crate::adapters::web::internal_json_error("Create page with form failed", e)
                }
            }
        }
        "delete_form" => {
            if let Some(id) = payload.id {
                let _ = db.delete_form(id);
            }
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "success": true })),
            )
                .into_response()
        }
        "delete_entry" => {
            if let Some(id) = payload.id {
                let _ = db.delete_form_entry(id);
            }
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "success": true })),
            )
                .into_response()
        }
        "update_entry_status" => {
            if let Some(id) = payload.id {
                let _ = db.update_form_entry_workflow(
                    id,
                    payload.status.as_deref(),
                    payload.is_starred,
                );
            }
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "success": true })),
            )
                .into_response()
        }
        "toggle_entry_star" => {
            if let Some(id) = payload.id {
                let next_star = match payload.is_starred {
                    Some(v) => v,
                    None => db
                        .get_form_entry_by_id(id)
                        .ok()
                        .flatten()
                        .map(|e| !e.is_starred)
                        .unwrap_or(true),
                };
                let _ = db.update_form_entry_workflow(id, None, Some(next_star));
                return (
                    StatusCode::OK,
                    axum::Json(serde_json::json!({ "success": true, "is_starred": next_star })),
                )
                    .into_response();
            }
            (
                StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({ "error": "Missing entry id" })),
            )
                .into_response()
        }
        "bulk_entries" => {
            let ids = payload.ids.unwrap_or_default();
            let target_status = payload.status.as_deref().unwrap_or("read");
            for eid in ids {
                if target_status == "delete" {
                    let _ = db.delete_form_entry(eid);
                } else {
                    let _ = db.update_form_entry_workflow(eid, Some(target_status), None);
                }
            }
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "success": true })),
            )
                .into_response()
        }
        "retry_email" => {
            let Some(entry_id) = payload.id else {
                return (
                    StatusCode::BAD_REQUEST,
                    axum::Json(serde_json::json!({ "error": "Missing entry id" })),
                )
                    .into_response();
            };
            let Some(entry) = db.get_form_entry_by_id(entry_id).ok().flatten() else {
                return (
                    StatusCode::NOT_FOUND,
                    axum::Json(serde_json::json!({ "error": "Form entry not found" })),
                )
                    .into_response();
            };
            let form_rec =
                db.get_form(entry.form_id)
                    .ok()
                    .flatten()
                    .unwrap_or(models::DaypressForm {
                        id: entry.form_id,
                        title: entry.form_title.clone(),
                        schema_json: "[]".to_string(),
                        settings_json: "{}".to_string(),
                        created_at: entry.created_at.clone(),
                        updated_at: entry.created_at.clone(),
                    });
            let data_map: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&entry.data_json).unwrap_or_default();
            let (email_status, email_error, webhook_status) =
                crate::api::daypress_v1::deliver_form_submission_notifications(
                    &db,
                    &form_rec,
                    entry_id,
                    &data_map,
                    &entry.attachments,
                    &entry.source_url,
                )
                .await;
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({
                    "success": matches!(email_status.as_str(), "sent" | "intercepted" | "logged_only" | "queued"),
                    "entry_id": entry_id,
                    "email_status": email_status,
                    "email_error": email_error,
                    "webhook_status": webhook_status
                })),
            )
                .into_response()
        }
        "save_form" => {
            let mut form_settings = payload.settings.unwrap_or_default();
            let submitted_cap_secret = form_settings.captcha_secret_key.trim().to_string();
            form_settings.captcha_secret_key.clear();

            // Migrate any legacy plaintext captcha_secret_key on existing form if left blank
            let mut legacy_cap_secret: Option<String> = None;
            if submitted_cap_secret.is_empty() && payload.clear_captcha_secret != Some(true) {
                if let Some(existing_id) = payload.id.filter(|&fid| fid > 0) {
                    if let Ok(Some(existing_form)) = db.get_form(existing_id) {
                        if let Ok(prev_settings) = serde_json::from_str::<models::FormSettings>(
                            &existing_form.settings_json,
                        ) {
                            let prev = prev_settings.captcha_secret_key.trim().to_string();
                            if !prev.is_empty() {
                                legacy_cap_secret = Some(prev);
                            }
                        }
                    }
                }
            }

            let req = models::CreateFormRequest {
                id: payload.id,
                title: payload.title.unwrap_or_else(|| "Contact Form".to_string()),
                fields: payload.fields.unwrap_or_default(),
                settings: form_settings,
            };
            match db.save_form_record(&req) {
                Ok(saved_id) => {
                    let scoped_key = format!("captcha_secret_key:form:{saved_id}");
                    if payload.clear_captcha_secret == Some(true) {
                        let _ = db.delete_secret(&scoped_key);
                    } else if !submitted_cap_secret.is_empty() {
                        let _ = db.set_secret(&scoped_key, &submitted_cap_secret);
                    } else if let Some(prev) = legacy_cap_secret {
                        let _ = db.set_secret(&scoped_key, &prev);
                    }
                    (
                        StatusCode::OK,
                        axum::Json(serde_json::json!({ "success": true, "form": saved_id })),
                    )
                        .into_response()
                }
                Err(e) => crate::adapters::web::internal_json_error("Save form failed", e),
            }
        }
        other => (
            StatusCode::BAD_REQUEST,
            axum::Json(
                serde_json::json!({ "error": format!("Unsupported forms action: {other}") }),
            ),
        )
            .into_response(),
    }
}

pub async fn handle_admin_forms_export_csv(
    State(db): State<Database>,
    Query(params): Query<FormsQueryParams>,
) -> impl IntoResponse {
    let entries = db
        .list_form_entries_filtered(
            params.form_id,
            params.status.as_deref(),
            params.s.as_deref(),
            5000,
        )
        .unwrap_or_default();
    let mut csv = String::from(
        "Entry ID,Form ID,Form Title,Status,Starred,Email Status,Webhook Status,Source URL,Created At,IP Hash,Payload JSON\n",
    );
    for e in entries {
        let escaped_title = crate::templates::utils::csv_safe_raw(&e.form_title);
        let escaped_status = crate::templates::utils::csv_safe_raw(&e.status);
        let escaped_email_status = crate::templates::utils::csv_safe_raw(&e.email_status);
        let escaped_webhook_status =
            crate::templates::utils::csv_safe_raw(e.webhook_status.as_deref().unwrap_or("none"));
        let escaped_source = crate::templates::utils::csv_safe_raw(&e.source_url);
        let escaped_created_at = crate::templates::utils::csv_safe_raw(&e.created_at);
        let escaped_ip_hash = crate::templates::utils::csv_safe_raw(&e.ip_hash);
        let escaped_json = crate::templates::utils::csv_safe_raw(&e.data_json);
        csv.push_str(&format!(
            "{},{},\"{}\",\"{}\",{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"\n",
            e.id,
            e.form_id,
            escaped_title,
            escaped_status,
            if e.is_starred { "yes" } else { "no" },
            escaped_email_status,
            escaped_webhook_status,
            escaped_source,
            escaped_created_at,
            escaped_ip_hash,
            escaped_json
        ));
    }
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_static("attachment; filename=\"daypress-form-entries.csv\""),
    );
    (StatusCode::OK, headers, csv)
}

pub async fn handle_admin_forms_export_json(
    State(db): State<Database>,
    Query(params): Query<FormsQueryParams>,
) -> impl IntoResponse {
    let entries = db
        .list_form_entries_filtered(
            params.form_id,
            params.status.as_deref(),
            params.s.as_deref(),
            5000,
        )
        .unwrap_or_default();
    let body = serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".to_string());
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/json; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_static("attachment; filename=\"daypress-form-entries.json\""),
    );
    (StatusCode::OK, headers, body)
}

pub async fn handle_admin_form_attachment_download(
    State(db): State<Database>,
    AxPath((entry_id, filename)): AxPath<(i64, String)>,
) -> impl IntoResponse {
    let Some(safe_name) = crate::media::sanitize_filename(&filename) else {
        return (StatusCode::BAD_REQUEST, "Invalid attachment filename").into_response();
    };
    let Some(entry) = db.get_form_entry_by_id(entry_id).ok().flatten() else {
        return (StatusCode::NOT_FOUND, "Form submission not found").into_response();
    };
    let Some(att) = entry.attachments.iter().find(|a| a.filename == safe_name) else {
        return (StatusCode::NOT_FOUND, "Attachment not found on entry").into_response();
    };
    let path = std::path::Path::new(&att.stored_path);
    let has_traversal = path.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    });
    let in_allowed_dir =
        path.starts_with("data/form-submissions") || path.starts_with("uploads/form-submissions");
    if has_traversal || !in_allowed_dir || !path.exists() {
        return (StatusCode::NOT_FOUND, "Attachment file missing from disk").into_response();
    }
    match std::fs::read(path) {
        Ok(bytes) => {
            let mut headers = HeaderMap::new();
            headers.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                header::HeaderValue::from_static("nosniff"),
            );
            if let Ok(ct) = att.mime_type.parse() {
                headers.insert(header::CONTENT_TYPE, ct);
            } else {
                headers.insert(
                    header::CONTENT_TYPE,
                    header::HeaderValue::from_static("application/octet-stream"),
                );
            }
            if let Ok(disp) = format!("attachment; filename=\"{}\"", safe_name).parse() {
                headers.insert(header::CONTENT_DISPOSITION, disp);
            }
            (StatusCode::OK, headers, bytes).into_response()
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to read attachment",
        )
            .into_response(),
    }
}

pub async fn handle_admin_backups(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let snapshots = db.list_backup_snapshots().unwrap_or_default();
    Html(templates::render_backups_view(&settings, &snapshots))
}

#[derive(Debug, Deserialize)]
pub struct BackupActionPayload {
    pub action: String,
    pub label: Option<String>,
    pub filename: Option<String>,
}

pub async fn handle_api_backups(
    State(db): State<Database>,
    axum::Json(payload): axum::Json<BackupActionPayload>,
) -> impl IntoResponse {
    match payload.action.as_str() {
        "create" => match db.create_sqlite_snapshot(payload.label.as_deref()) {
            Ok(snap) => (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "success": true, "snapshot": snap })),
            )
                .into_response(),
            Err(e) => crate::adapters::web::internal_json_error("Admin module operation failed", e),
        },
        "delete" => {
            let fname = payload.filename.unwrap_or_default();
            match db.delete_backup_snapshot(&fname) {
                Ok(deleted) => (
                    StatusCode::OK,
                    axum::Json(serde_json::json!({ "success": deleted })),
                )
                    .into_response(),
                Err(e) => crate::adapters::web::internal_json_error("Save form failed", e),
            }
        }
        "restore" => {
            let fname = payload.filename.unwrap_or_default();
            match db.restore_sqlite_snapshot(&fname) {
                Ok(_) => (
                    StatusCode::OK,
                    axum::Json(serde_json::json!({
                        "success": true,
                        "message": format!("Snapshot {} restored into live SQLite database.", fname)
                    })),
                )
                    .into_response(),
                Err(e) => crate::adapters::web::internal_json_error("Save form failed", e),
            }
        }
        _ => (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({ "error": "Unknown backup action" })),
        )
            .into_response(),
    }
}

pub async fn handle_admin_backup_download(AxPath(filename): AxPath<String>) -> impl IntoResponse {
    let safe_name: String = filename
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
        .collect();
    let path = std::path::Path::new("backups").join(&safe_name);
    if !path.exists() {
        return (StatusCode::NOT_FOUND, "Snapshot not found").into_response();
    }
    match std::fs::read(&path) {
        Ok(bytes) => {
            let mut headers = HeaderMap::new();
            headers.insert(
                header::CONTENT_TYPE,
                "application/octet-stream".parse().unwrap(),
            );
            if let Ok(disp) = format!("attachment; filename=\"{}\"", safe_name).parse() {
                headers.insert(header::CONTENT_DISPOSITION, disp);
            }
            (StatusCode::OK, headers, bytes).into_response()
        }
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "Failed to read snapshot").into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct PluginSettingsQuery {
    pub plugin: Option<String>,
}

pub async fn handle_admin_plugin_settings(
    State(db): State<Database>,
    Query(params): Query<PluginSettingsQuery>,
) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let slug = params.plugin.unwrap_or_else(|| "whatsapp-chat".to_string());
    let plugin = db.get_installed_plugin(&slug).ok().flatten();
    Html(templates::render_plugin_settings_view(
        &settings,
        plugin.as_ref(),
    ))
}

#[derive(Debug, Deserialize)]
pub struct SavePluginConfigPayload {
    pub slug: String,
    pub config: std::collections::HashMap<String, String>,
}

pub async fn handle_api_plugin_settings_save(
    State(db): State<Database>,
    axum::Json(payload): axum::Json<SavePluginConfigPayload>,
) -> impl IntoResponse {
    match db.save_plugin_config(&payload.slug, &payload.config) {
        Ok(_) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "success": true })),
        )
            .into_response(),
        Err(e) => crate::adapters::web::internal_json_error("Plugin settings save failed", e),
    }
}

#[derive(Debug, Deserialize)]
pub struct CustomPluginActionPayload {
    pub action: Option<String>,
    pub slug: Option<String>,
    pub manifest: Option<models::PluginManifest>,
}

pub async fn handle_api_plugin_install_custom(
    State(db): State<Database>,
    axum::Json(payload): axum::Json<CustomPluginActionPayload>,
) -> impl IntoResponse {
    if payload.action.as_deref() == Some("uninstall") {
        let slug = payload.slug.unwrap_or_default();
        match db.uninstall_custom_plugin(&slug) {
            Ok(removed) => {
                return (
                    StatusCode::OK,
                    axum::Json(serde_json::json!({ "success": removed })),
                )
                    .into_response()
            }
            Err(e) => {
                return crate::adapters::web::internal_json_error(
                    "Custom plugin uninstall failed",
                    e,
                )
            }
        }
    }

    if let Some(manifest) = payload.manifest {
        match db.install_custom_plugin(&manifest, None) {
            Ok(_) => (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "success": true, "slug": manifest.slug })),
            )
                .into_response(),
            Err(e) => crate::adapters::web::internal_json_error("Admin module operation failed", e),
        }
    } else {
        (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({ "error": "Missing plugin manifest" })),
        )
            .into_response()
    }
}

pub async fn handle_api_plugin_sdk_template() -> impl IntoResponse {
    let tpl = crate::plugins::starter_plugin_sdk_template();
    let json = serde_json::to_string_pretty(&tpl).unwrap_or_else(|_| "{}".to_string());
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        "application/json; charset=utf-8".parse().unwrap(),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"daypress-plugin-starter.json\""
            .parse()
            .unwrap(),
    );
    (StatusCode::OK, headers, json)
}

pub async fn handle_api_download_migrator_plugin() -> impl IntoResponse {
    let zip_bytes = match std::fs::read("daypress-migrator.zip") {
        Ok(b) => b,
        Err(_) => include_bytes!("../../../../../daypress-migrator.zip").to_vec(),
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, "application/zip".parse().unwrap());
    headers.insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"daypress-migrator.zip\""
            .parse()
            .unwrap(),
    );
    (StatusCode::OK, headers, zip_bytes)
}
