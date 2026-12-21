//! # REST API Router & Submodules (`src/api/`)
//!
//! Modularized into 5 focused domain route groups:
//! * [`posts`]: `/wp/v2/posts` & `/wp/v2/pages` CRUD.
//! * [`taxonomies`]: `/wp/v2/categories`, `/tags`, `/menus`, `/widgets`, `/themes`, `/plugins`, `/search`, `/types`, `/statuses`, `/taxonomies`.
//! * [`users_comments`]: `/wp/v2/users`, `/comments`, Application Passwords, Nonces, and JWT tokens.
//! * [`media_settings`]: `/wp/v2/settings`, `/wp/v2/media` multipart uploads, and SQLite health/vacuum.
//! * [`daypress_v1`]: `/daypress/v1/import`, `/import-wxr`, `/layout/{id}`, `/forms/{id}/submit`, `/analytics/*`, and `/email/send`.

pub mod daypress_v1;
pub mod media_settings;
pub mod posts;
pub mod taxonomies;
pub mod users_comments;

use crate::db::Database;
use axum::{
    extract::State,
    http::{header, HeaderMap},
    response::Json,
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) use daypress_v1::*;
pub(crate) use media_settings::*;
pub(crate) use posts::*;
pub(crate) use taxonomies::*;
pub(crate) use users_comments::*;

#[derive(Debug, Deserialize, Default)]
pub struct PostQueryParams {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub offset: Option<i64>,
    pub slug: Option<String>,
    pub author: Option<i64>,
    pub categories: Option<String>,
    pub tags: Option<String>,
    pub parent: Option<i64>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub orderby: Option<String>,
    pub order: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct DeleteQueryParams {
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
pub struct CommentListQueryParams {
    pub post: Option<i64>,
    pub status: Option<String>,
    pub per_page: Option<i64>,
    pub page: Option<i64>,
}

#[derive(Debug, Deserialize, Default)]
pub struct SearchQueryParams {
    pub search: Option<String>,
    pub per_page: Option<i64>,
    pub page: Option<i64>,
    pub subtype: Option<String>,
}

pub(crate) fn rest_list_response<T: Serialize>(
    items: Vec<T>,
    total: i64,
    per_page: i64,
) -> (HeaderMap, Json<Vec<T>>) {
    let mut headers = HeaderMap::new();
    let per_page_safe = per_page.max(1);
    let total_pages = if total <= 0 {
        0
    } else {
        (total + per_page_safe - 1) / per_page_safe
    };
    if let Ok(v) = total.to_string().parse() {
        headers.insert("X-WP-Total", v);
    }
    if let Ok(v) = total_pages.to_string().parse() {
        headers.insert("X-WP-TotalPages", v);
    }
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        header::HeaderValue::from_static("X-WP-Total, X-WP-TotalPages"),
    );
    (headers, Json(items))
}

pub(crate) fn parse_id_list(raw: Option<&str>) -> Vec<i64> {
    raw.unwrap_or("")
        .split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .collect()
}

pub fn api_routes() -> Router<Database> {
    Router::new()
        // Core WordPress REST API v2
        .route("/wp/v2/posts", get(list_posts).post(create_post))
        .route("/wp/v2/posts/{id}/revisions", get(list_post_revisions))
        .route(
            "/wp/v2/posts/{id}/revisions/{rev_id}",
            get(get_post_revision)
                .post(restore_post_revision_handler)
                .delete(delete_post_revision_handler),
        )
        .route("/wp/v2/pages/{id}/revisions", get(list_post_revisions))
        .route(
            "/wp/v2/pages/{id}/revisions/{rev_id}",
            get(get_post_revision)
                .post(restore_post_revision_handler)
                .delete(delete_post_revision_handler),
        )
        .route(
            "/wp/v2/posts/{id}",
            get(get_post)
                .put(update_post)
                .post(update_post)
                .patch(update_post)
                .delete(delete_post),
        )
        .route("/wp/v2/pages", get(list_pages).post(create_page))
        .route(
            "/wp/v2/pages/{id}",
            get(get_page)
                .put(update_page)
                .post(update_page)
                .patch(update_page)
                .delete(delete_page),
        )
        .route(
            "/wp/v2/media",
            get(list_media)
                .post(upload_media)
                .layer(axum::extract::DefaultBodyLimit::max(100 * 1024 * 1024)),
        )
        .route(
            "/wp/v2/media/{id}",
            get(get_media_item)
                .put(update_media_item)
                .post(update_media_item)
                .patch(update_media_item)
                .delete(delete_media),
        )
        .route(
            "/wp/v2/settings",
            get(get_settings)
                .post(update_settings)
                .put(update_settings)
                .patch(update_settings),
        )
        .route("/wp/v2/users", get(list_users).post(create_user))
        .route(
            "/wp/v2/users/me",
            get(get_current_user)
                .post(update_current_user)
                .put(update_current_user)
                .patch(update_current_user),
        )
        .route(
            "/wp/v2/users/{id}",
            get(get_user_by_id)
                .put(update_user_by_id)
                .post(update_user_by_id)
                .patch(update_user_by_id)
                .delete(delete_user),
        )
        .route(
            "/wp/v2/categories",
            get(list_categories).post(create_category_handler),
        )
        .route(
            "/wp/v2/categories/{id}",
            get(get_category_handler)
                .put(update_category_handler)
                .post(update_category_handler)
                .patch(update_category_handler)
                .delete(delete_category_handler),
        )
        .route(
            "/wp/v2/category",
            get(list_categories).post(create_category_handler),
        )
        .route(
            "/wp/v2/category/{id}",
            get(get_category_handler)
                .put(update_category_handler)
                .post(update_category_handler)
                .patch(update_category_handler)
                .delete(delete_category_handler),
        )
        .route("/wp/v2/tags", get(list_tags).post(create_tag_handler))
        .route(
            "/wp/v2/tags/{id}",
            get(get_tag_handler)
                .put(update_tag_handler)
                .post(update_tag_handler)
                .patch(update_tag_handler)
                .delete(delete_tag_handler),
        )
        .route("/wp/v2/post_tag", get(list_tags).post(create_tag_handler))
        .route(
            "/wp/v2/post_tag/{id}",
            get(get_tag_handler)
                .put(update_tag_handler)
                .post(update_tag_handler)
                .patch(update_tag_handler)
                .delete(delete_tag_handler),
        )
        .route(
            "/wp/v2/taxonomies/{taxonomy}/terms",
            get(list_taxonomy_terms_handler).post(create_taxonomy_term_handler),
        )
        .route(
            "/wp/v2/taxonomies/{taxonomy}/terms/{id}",
            get(get_taxonomy_term_by_id_handler)
                .put(update_taxonomy_term_handler)
                .post(update_taxonomy_term_handler)
                .patch(update_taxonomy_term_handler)
                .delete(delete_taxonomy_term_handler),
        )
        .route(
            "/wp/v2/comments",
            get(list_comments).post(create_comment_handler),
        )
        .route(
            "/wp/v2/comments/{id}",
            get(get_comment)
                .post(update_comment_handler)
                .put(update_comment_handler)
                .patch(update_comment_handler)
                .delete(delete_comment_handler),
        )
        .route(
            "/wp/v2/menus",
            get(get_menus_handler).post(save_menus_handler),
        )
        .route(
            "/wp/v2/widgets",
            get(get_widgets_handler).post(save_widgets_handler),
        )
        .route("/wp/v2/themes", get(get_themes_handler))
        .route("/wp/v2/plugins", get(get_plugins_handler))
        .route("/wp/v2/search", get(search_content_handler))
        .route("/wp/v2/types", get(get_post_types_handler))
        .route("/wp/v2/statuses", get(get_post_statuses_handler))
        .route("/wp/v2/taxonomies", get(get_taxonomies_handler))
        // Dynamic Custom Post Type REST v2 endpoints (/wp-json/wp/v2/{cpt_slug} & /{cpt_slug}/{id})
        .route(
            "/wp/v2/{cpt_slug}",
            get(list_cpt_posts).post(create_cpt_post),
        )
        .route(
            "/wp/v2/{cpt_slug}/{id}",
            get(get_cpt_post)
                .put(update_cpt_post)
                .post(update_cpt_post)
                .patch(update_cpt_post)
                .delete(delete_cpt_post),
        )
        // Application Passwords API (WordPress 5.6+ standard)
        .route(
            "/wp/v2/users/{id}/application-passwords",
            get(list_app_passwords)
                .post(create_app_password)
                .delete(delete_all_app_passwords),
        )
        .route(
            "/wp/v2/users/{id}/application-passwords/{uuid}",
            axum::routing::delete(delete_app_password),
        )
        // JWT Authentication Endpoints (standard WordPress headless ecosystem)
        .route(
            "/jwt-auth/v1/token",
            axum::routing::post(generate_jwt_token),
        )
        .route(
            "/jwt-auth/v1/token/validate",
            axum::routing::post(validate_jwt_token),
        )
        .nest("/daypress/v1", daypress_v1_routes())
        // Migrator plugins and imported forms from Neopress v0.1 still call the old namespace.
        .nest(crate::legacy::REST_NAMESPACE, daypress_v1_routes())
}

/// Daypress v1 High-Performance Extensions (`/wp-json/daypress/v1/*`).
fn daypress_v1_routes() -> Router<Database> {
    Router::new()
        .route(
            "/mcp",
            axum::routing::post(crate::adapters::mcp::handle_http_mcp),
        )
        .route("/auth/nonce", get(get_auth_nonce))
        .route("/auth/token", axum::routing::post(generate_jwt_token))
        .route("/stats", get(get_db_stats))
        .route("/cache/stats", get(get_hot_cache_stats_handler))
        .route("/cache/purge", axum::routing::post(purge_hot_cache_handler))
        .route("/vacuum", get(vacuum_db).post(vacuum_db))
        .route("/integrity-check", get(check_integrity))
        .route(
            "/import",
            axum::routing::post(import_bundle)
                .layer(axum::extract::DefaultBodyLimit::max(500 * 1024 * 1024)),
        )
        .route(
            "/import-wxr",
            axum::routing::post(import_wxr_handler)
                .layer(axum::extract::DefaultBodyLimit::max(500 * 1024 * 1024)),
        )
        .route(
            "/import/analyze",
            axum::routing::post(analyze_import_handler)
                .layer(axum::extract::DefaultBodyLimit::max(200 * 1024 * 1024)),
        )
        // Canvas Studio saved presets
        .route(
            "/canvas-presets",
            get(get_canvas_presets).put(put_canvas_presets),
        )
        // Visual Builder Layout API (Hybrid Wasm / JSON schema)
        .route(
            "/layout/{id}",
            get(get_layout_handler)
                .post(save_layout_handler)
                .delete(delete_layout_handler),
        )
        .route(
            "/layout/{id}/to-blocks",
            axum::routing::post(layout_to_blocks_handler),
        )
        // Always-On Core Utility: 1-Click Duplicate Post / Page
        .route(
            "/revisions/{rev_id}/restore",
            axum::routing::post(restore_revision_v1_handler),
        )
        .route(
            "/revisions/clean",
            axum::routing::post(clean_revisions_v1_handler),
        )
        .route(
            "/users/{id}/sessions/destroy-others",
            axum::routing::post(destroy_other_sessions_handler),
        )
        .route(
            "/users/{id}/avatar",
            axum::routing::post(upload_user_avatar_handler),
        )
        .route("/users/{id}/2fa/status", get(get_user_2fa_status_handler))
        .route(
            "/users/{id}/2fa/setup",
            axum::routing::post(setup_user_2fa_handler),
        )
        .route(
            "/users/{id}/2fa/enable",
            axum::routing::post(enable_user_2fa_handler),
        )
        .route(
            "/users/{id}/2fa/recovery-codes",
            axum::routing::post(regenerate_user_2fa_recovery_codes_handler),
        )
        .route(
            "/users/{id}/2fa/disable",
            axum::routing::post(disable_user_2fa_handler),
        )
        .route(
            "/posts/{id}/duplicate",
            axum::routing::post(duplicate_post_handler),
        )
        // Native Subsystem: Forms & Anti-Spam Submission
        .route(
            "/forms",
            get(list_forms_v1_handler).post(create_form_v1_handler),
        )
        .route(
            "/forms/{id}",
            get(get_form_v1_handler)
                .put(update_form_v1_handler)
                .post(update_form_v1_handler)
                .delete(delete_form_v1_handler),
        )
        .route(
            "/forms/{id}/attach",
            axum::routing::post(attach_form_v1_handler),
        )
        .route("/forms/{id}/entries", get(list_form_entries_v1_handler))
        .route(
            "/forms/entries/{entry_id}",
            axum::routing::delete(delete_form_entry_v1_handler),
        )
        .route(
            "/forms/{id}/submit",
            axum::routing::post(submit_form_handler),
        )
        // Native Subsystem: Cookieless Analytics Ingestion & Reporting
        .route(
            "/analytics/event",
            axum::routing::post(record_analytics_event_handler),
        )
        .route("/analytics/summary", get(get_analytics_summary_handler))
        .route(
            "/analytics/settings",
            get(get_analytics_settings_handler).post(save_analytics_settings_handler),
        )
        .route(
            "/analytics/reset",
            axum::routing::post(reset_analytics_handler),
        )
        // Native Subsystem: Transactional Email Dispatcher, Settings, Retry Queue & Logs
        .route("/email/send", axum::routing::post(send_email_handler))
        .route("/email/status", get(get_email_status_handler))
        .route(
            "/email/settings",
            get(get_email_status_handler).post(save_email_settings_handler),
        )
        .route("/email/test", axum::routing::post(send_test_email_handler))
        .route("/email/queue", get(get_email_queue_handler))
        .route(
            "/email/queue/process",
            axum::routing::post(process_email_queue_handler),
        )
        .route(
            "/email/queue/{id}/retry",
            axum::routing::post(retry_email_queue_job_handler),
        )
        .route(
            "/email/queue/{id}/cancel",
            axum::routing::post(cancel_email_queue_job_handler),
        )
        .route(
            "/email/logs",
            get(get_email_logs_handler).delete(clear_email_logs_handler),
        )
        .route(
            "/email/logs/prune",
            axum::routing::post(prune_email_logs_handler),
        )
        // Native Subsystem: Self-Updater & Release Lifecycle
        .route("/update/status", get(get_update_status_handler))
        .route("/update/check", axum::routing::post(check_update_handler))
        .route(
            "/update/settings",
            axum::routing::post(save_update_settings_handler),
        )
        .route(
            "/update/apply",
            axum::routing::post(apply_github_update_handler),
        )
        .route(
            "/update/upload",
            axum::routing::post(upload_update_archive_handler)
                .layer(axum::extract::DefaultBodyLimit::max(250 * 1024 * 1024)),
        )
        .route(
            "/update/rollback",
            axum::routing::post(rollback_update_handler),
        )
        // Native Subsystem: Static Edge Publisher & Domain Manager
        .route("/publish/status", get(get_publish_status_handler))
        .route(
            "/publish/settings",
            axum::routing::post(save_publish_settings_handler),
        )
        .route("/publish/run", axum::routing::post(run_publish_handler))
        .route(
            "/publish/rollback/{id}",
            axum::routing::post(rollback_publish_handler),
        )
        .route(
            "/publish/deployments/{id}/download",
            get(download_deployment_zip_handler),
        )
        .route(
            "/publish/domain/configure",
            axum::routing::post(configure_publish_domain_handler),
        )
        .route(
            "/publish/domain/verify",
            axum::routing::post(verify_publish_domain_handler),
        )
        // Theme Template Builder REST API
        .merge(crate::theme_builder::routes::theme_builder_routes())
        // Media Library DAM Upgrade (v0.5)
        .merge(media_dam_routes())
        // Cloud Storage (S3/R2) & SQLite Replica Streaming (v0.5)
        .merge(crate::storage_s3::s3_storage_routes())
        // Automatic ACME / Let's Encrypt TLS (v0.5)
        .merge(crate::acme_tls::acme_tls_routes())
        // Custom Post Types, Custom Taxonomies, Structured Field Groups & Collection Grids (v0.6)
        .route(
            "/content-types",
            get(list_content_types_v1_handler).post(save_content_type_v1_handler),
        )
        .route(
            "/content-types/preset",
            axum::routing::post(provision_content_type_preset_v1_handler),
        )
        .route(
            "/content-types/{slug}",
            axum::routing::delete(delete_content_type_v1_handler),
        )
        .route(
            "/custom-taxonomies",
            get(list_custom_taxonomies_v1_handler).post(save_custom_taxonomy_v1_handler),
        )
        .route(
            "/custom-taxonomies/{slug}",
            axum::routing::delete(delete_custom_taxonomy_v1_handler),
        )
        .route(
            "/field-groups",
            get(list_field_groups_v1_handler).post(save_field_group_v1_handler),
        )
        .route(
            "/field-groups/{id}",
            axum::routing::delete(delete_field_group_v1_handler),
        )
        .route("/collection-query", get(collection_query_v1_handler))
        // SQLite FTS5 Instant Search, Auto-OG Social Cards & Live SEO/WCAG Linter (v0.7)
        .route("/search", get(fts_search_v1_handler))
        .route(
            "/search/reindex",
            axum::routing::post(fts_reindex_v1_handler),
        )
        .route(
            "/og-image",
            get(crate::handlers::og_card::handle_api_og_image),
        )
        .route("/seo/audit", axum::routing::post(seo_audit_v1_handler))
        // Multilingual (`i18n`), Editorial Workflows & Visual AST Revision Diffs (v0.8)
        .route(
            "/languages",
            get(list_languages_v1_handler).post(manage_languages_v1_handler),
        )
        .route(
            "/languages/{code}",
            axum::routing::delete(delete_language_v1_handler),
        )
        .route(
            "/translations/link",
            axum::routing::post(link_translations_v1_handler),
        )
        .route(
            "/i18n/link-translations",
            axum::routing::post(link_translations_v1_handler),
        )
        .route(
            "/posts/{id}/translate",
            axum::routing::post(create_translation_draft_v1_handler),
        )
        .route(
            "/posts/{id}/preview-links",
            get(list_preview_links_v1_handler).post(manage_preview_links_v1_handler),
        )
        .route(
            "/posts/{id}/schedule-revision",
            get(get_scheduled_revision_v1_handler)
                .post(schedule_revision_v1_handler)
                .delete(cancel_scheduled_revision_v1_handler),
        )
        .route(
            "/posts/{id}/revisions/diff",
            get(diff_post_revisions_v1_handler),
        )
        .route(
            "/posts/{id}/revisions/{rev_id}/cherry-pick",
            axum::routing::post(cherry_pick_revision_node_v1_handler),
        )
        .route(
            "/user-preferences",
            get(get_user_preferences_v1_handler).post(save_user_preferences_v1_handler),
        )
        .route(
            "/posts/bulk-edit",
            axum::routing::post(bulk_edit_posts_v1_handler),
        )
        .route(
            "/posts/empty-trash",
            axum::routing::post(empty_trash_posts_v1_handler),
        )
        .route(
            "/comments/bulk",
            axum::routing::post(bulk_comments_v1_handler),
        )
        .route(
            "/newsletters/subscribe",
            axum::routing::post(subscribe_newsletter_v1_handler),
        )
        .route(
            "/newsletters/unlock",
            axum::routing::post(unlock_newsletter_gate_v1_handler),
        )
        .route(
            "/newsletters/subscribers",
            get(list_newsletter_subscribers_v1_handler),
        )
        .route(
            "/newsletters/subscribers/{id}",
            axum::routing::patch(update_newsletter_subscriber_v1_handler)
                .post(update_newsletter_subscriber_v1_handler)
                .delete(delete_newsletter_subscriber_v1_handler),
        )
        .route(
            "/newsletters/campaigns",
            get(list_newsletter_campaigns_v1_handler).post(create_newsletter_campaign_v1_handler),
        )
        .route(
            "/newsletters/settings",
            axum::routing::post(save_newsletter_settings_v1_handler),
        )
        .route(
            "/shortlinks",
            get(list_shortlinks_v1_handler).post(save_shortlink_v1_handler),
        )
        .route(
            "/shortlinks/{id}",
            axum::routing::delete(delete_shortlink_v1_handler),
        )
        .route(
            "/webhooks",
            get(list_webhooks_v1_handler).post(save_webhook_v1_handler),
        )
        .route(
            "/webhooks/{id}",
            axum::routing::delete(delete_webhook_v1_handler),
        )
        .route(
            "/webhooks/deliveries",
            get(list_webhook_deliveries_v1_handler),
        )
        .route(
            "/webhooks/deliveries/{id}/replay",
            axum::routing::post(replay_webhook_delivery_v1_handler),
        )
        .route(
            "/webhooks/test",
            axum::routing::post(test_webhook_v1_handler),
        )
        .route(
            "/ab-tests",
            get(list_ab_tests_v1_handler).post(save_ab_test_v1_handler),
        )
        .route(
            "/ab-tests/{id}",
            axum::routing::delete(delete_ab_test_v1_handler),
        )
        .route(
            "/ab-tests/{id}/promote",
            axum::routing::post(promote_ab_test_winner_v1_handler),
        )
        .route(
            "/analytics/vitals",
            get(get_web_vitals_summary_v1_handler).post(record_web_vitals_v1_handler),
        )
        .route(
            "/wasm-extensions",
            get(list_wasm_extensions_v1_handler).post(install_wasm_extension_v1_handler),
        )
        .route(
            "/wasm-extensions/{slug}",
            axum::routing::delete(delete_wasm_extension_v1_handler),
        )
        .route(
            "/wasm-extensions/{slug}/execute",
            axum::routing::post(execute_wasm_extension_v1_handler),
        )
        .route(
            "/security/audit",
            get(security_audit_v1_handler).post(security_audit_v1_handler),
        )
        .route("/schema/contract", get(schema_contract_v1_handler))
        .route("/benchmarks/latest", get(get_latest_benchmark_v1_handler))
        .route(
            "/benchmarks/run",
            get(run_benchmark_suite_v1_handler).post(run_benchmark_suite_v1_handler),
        )
        .route(
            "/migration/signoff",
            get(migration_corpus_signoff_v1_handler).post(migration_corpus_signoff_v1_handler),
        )
        // GoHighLevel (LeadConnector v2) & Monday.com CRM Integration & Retry Queue
        .route(
            "/integrations/ghl/test",
            axum::routing::post(test_ghl_connection_v1_handler),
        )
        .route("/integrations/ghl/queue", get(list_ghl_queue_v1_handler))
        .route(
            "/integrations/ghl/retry/{job_id}",
            axum::routing::post(retry_ghl_job_v1_handler),
        )
        .route(
            "/integrations/monday/test",
            axum::routing::post(test_monday_connection_v1_handler),
        )
        .route(
            "/integrations/monday/boards",
            axum::routing::post(list_monday_boards_v1_handler),
        )
        .route(
            "/integrations/monday/queue",
            get(list_monday_queue_v1_handler),
        )
        .route(
            "/integrations/monday/retry/{job_id}",
            axum::routing::post(retry_ghl_job_v1_handler),
        )
}

pub async fn rest_index_root(State(db): State<Database>) -> Json<Value> {
    let settings = db.get_settings().unwrap_or_default();

    Json(serde_json::json!({
        "name": settings.title,
        "description": settings.description,
        "url": settings.url,
        "home": settings.url,
        "gmt_offset": crate::adapters::database::scheduling::timezone_to_gmt_offset_hours(&settings.timezone),
        "timezone_string": settings.timezone,
        "namespaces": [
            "wp/v2",
            "jwt-auth/v1",
            "daypress/v1"
        ],
        "authentication": {
            "application_passwords": {
                "endpoints": {
                    "authorization": "/wp-json/wp/v2/users/me/application-passwords"
                }
            },
            "jwt": {
                "endpoints": {
                    "token": "/wp-json/jwt-auth/v1/token",
                    "validate": "/wp-json/jwt-auth/v1/token/validate"
                }
            },
            "nonce": {
                "endpoint": "/wp-json/daypress/v1/auth/nonce"
            }
        },
        "routes": {
            "/": { "namespace": "", "methods": ["GET"] },
            "/wp/v2/posts": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/posts/(?P<id>[\\d]+)": { "namespace": "wp/v2", "methods": ["GET", "PUT", "POST", "PATCH", "DELETE"] },
            "/wp/v2/posts/(?P<parent>[\\d]+)/revisions": { "namespace": "wp/v2", "methods": ["GET"] },
            "/wp/v2/posts/(?P<parent>[\\d]+)/revisions/(?P<id>[\\d]+)": { "namespace": "wp/v2", "methods": ["GET", "POST", "DELETE"] },
            "/wp/v2/pages": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/pages/(?P<id>[\\d]+)": { "namespace": "wp/v2", "methods": ["GET", "PUT", "POST", "PATCH", "DELETE"] },
            "/wp/v2/media": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/media/(?P<id>[\\d]+)": { "namespace": "wp/v2", "methods": ["GET", "PUT", "POST", "PATCH", "DELETE"] },
            "/wp/v2/categories": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/categories/(?P<id>[\\d]+)": { "namespace": "wp/v2", "methods": ["GET", "PUT", "POST", "PATCH", "DELETE"] },
            "/wp/v2/tags": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/tags/(?P<id>[\\d]+)": { "namespace": "wp/v2", "methods": ["GET", "PUT", "POST", "PATCH", "DELETE"] },
            "/wp/v2/comments": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/comments/(?P<id>[\\d]+)": { "namespace": "wp/v2", "methods": ["GET", "PUT", "POST", "PATCH", "DELETE"] },
            "/wp/v2/settings": { "namespace": "wp/v2", "methods": ["GET", "POST", "PUT", "PATCH"] },
            "/wp/v2/users": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/users/me": { "namespace": "wp/v2", "methods": ["GET", "POST", "PUT", "PATCH"] },
            "/wp/v2/users/(?P<id>[\\d]+)": { "namespace": "wp/v2", "methods": ["GET", "PUT", "POST", "PATCH", "DELETE"] },
            "/wp/v2/users/(?P<id>[\\d]+)/application-passwords": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/menus": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/widgets": { "namespace": "wp/v2", "methods": ["GET", "POST"] },
            "/wp/v2/themes": { "namespace": "wp/v2", "methods": ["GET"] },
            "/wp/v2/plugins": { "namespace": "wp/v2", "methods": ["GET"] },
            "/wp/v2/search": { "namespace": "wp/v2", "methods": ["GET"] },
            "/wp/v2/types": { "namespace": "wp/v2", "methods": ["GET"] },
            "/wp/v2/statuses": { "namespace": "wp/v2", "methods": ["GET"] },
            "/wp/v2/taxonomies": { "namespace": "wp/v2", "methods": ["GET"] },
            "/jwt-auth/v1/token": { "namespace": "jwt-auth/v1", "methods": ["POST"] },
            "/jwt-auth/v1/token/validate": { "namespace": "jwt-auth/v1", "methods": ["POST"] },
            "/daypress/v1/auth/nonce": { "namespace": "daypress/v1", "methods": ["GET"] },
            "/daypress/v1/stats": { "namespace": "daypress/v1", "methods": ["GET"] },
            "/daypress/v1/vacuum": { "namespace": "daypress/v1", "methods": ["GET", "POST"] },
            "/daypress/v1/integrity-check": { "namespace": "daypress/v1", "methods": ["GET"] },
            "/daypress/v1/import": { "namespace": "daypress/v1", "methods": ["POST"] },
            "/daypress/v1/import-wxr": { "namespace": "daypress/v1", "methods": ["POST"] },
            "/daypress/v1/security/audit": { "namespace": "daypress/v1", "methods": ["GET", "POST"] },
            "/daypress/v1/schema/contract": { "namespace": "daypress/v1", "methods": ["GET"] },
            "/daypress/v1/benchmarks/latest": { "namespace": "daypress/v1", "methods": ["GET"] },
            "/daypress/v1/benchmarks/run": { "namespace": "daypress/v1", "methods": ["GET", "POST"] },
            "/daypress/v1/migration/signoff": { "namespace": "daypress/v1", "methods": ["GET", "POST"] }
        },
        "_links": {
            "help": [{ "href": "https://developer.wordpress.org/rest-api/" }]
        }
    }))
}
