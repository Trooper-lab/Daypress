//! Core WordPress Admin SSR Screen & Authentication Handlers.

#![allow(unused_imports)]
pub use super::admin_onboarding::*;
use super::*;
use crate::auth::OptionalAuthUser;
use crate::db::Database;
use crate::models;
use crate::templates;
use axum::{
    extract::{Form, Path as AxPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde::Deserialize;

// Admin Handlers
pub async fn handle_admin_dashboard(State(db): State<Database>) -> impl IntoResponse {
    if db.should_redirect_to_getting_started() {
        return axum::response::Redirect::to("/d-admin/getting-started").into_response();
    }
    let settings = db.get_settings().unwrap_or_default();
    let mut posts: Vec<models::DaypressPostResponse> = db
        .get_posts("any", Some("publish"), None, 120)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            !matches!(
                p.post_type.as_str(),
                "attachment"
                    | "nav_menu_item"
                    | "revision"
                    | "elementor_library"
                    | "wpcf7_contact_form"
                    | "acf-field"
                    | "acf-field-group"
            )
        })
        .collect();
    if posts.is_empty() {
        posts = db
            .get_posts("post", Some("any"), None, 50)
            .unwrap_or_default();
    }
    let stats = db.get_stats().unwrap_or_default();

    Html(templates::render_dashboard_view(&posts, &settings, &stats)).into_response()
}

pub async fn handle_admin_posts(
    State(db): State<Database>,
    Query(params): Query<AdminEditQueryParams>,
    OptionalAuthUser(auth_user): OptionalAuthUser,
) -> impl IntoResponse {
    let settings = db.get_settings().unwrap_or_default();
    let ptype = params
        .post_type
        .as_deref()
        .map(sanitize_key)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "post".to_string());
    let ptype = ptype.as_str();
    if ptype == "page" && auth_user.as_ref().is_some_and(|u| !u.can_edit_pages()) {
        return axum::response::Redirect::to("/d-admin/edit").into_response();
    }
    let mut posts = db
        .get_posts(ptype, Some("any"), None, 200)
        .unwrap_or_default();
    if let Some(lang_filter) = params
        .lang
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
    {
        posts.retain(|p| p.lang_code.eq_ignore_ascii_case(lang_filter));
    }

    let matrix = if ptype == "page" {
        Some(crate::theme_builder::build_header_footer_matrix(&db))
    } else {
        None
    };

    Html(templates::render_posts_view_with_matrix(
        &posts,
        &settings,
        ptype,
        matrix.as_ref(),
    ))
    .into_response()
}

pub async fn handle_admin_post_new(
    State(db): State<Database>,
    Query(params): Query<AdminEditQueryParams>,
    OptionalAuthUser(auth_user): OptionalAuthUser,
) -> impl IntoResponse {
    let settings = db.get_settings().unwrap_or_default();
    let target_id = params.id.or(params.post);
    let existing_post = if let Some(id) = target_id {
        db.get_post_by_id(id).unwrap_or(None)
    } else {
        None
    };

    let ptype: String = existing_post
        .as_ref()
        .map(|p| p.post_type.clone())
        .or_else(|| params.post_type.as_deref().map(sanitize_key))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "post".to_string());

    if let Some(ref u) = auth_user {
        if ptype == "page" && !u.can_edit_pages() {
            return axum::response::Redirect::to("/d-admin/edit").into_response();
        }
        if let Some(ref existing) = existing_post {
            if !u.can_edit_post(existing.author, &existing.status, &existing.post_type) {
                return axum::response::Redirect::to("/d-admin/edit").into_response();
            }
        }
    }

    let pages = db
        .get_posts("page", Some("any"), None, 100)
        .unwrap_or_default();
    let categories = db.get_terms("category").unwrap_or_default();
    let tags = db.get_terms("post_tag").unwrap_or_default();
    let media = db.get_media_attachments().unwrap_or_default();
    let has_visual_layout = existing_post
        .as_ref()
        .is_some_and(|p| matches!(p.editor_mode.as_str(), "daystudio" | "canvas"));
    let taxonomies = db
        .get_taxonomies_for_post_type(&ptype, target_id)
        .unwrap_or_default();
    let field_groups = db.list_field_groups(Some(&ptype)).unwrap_or_default();

    Html(templates::render_post_new_view_with_fields(
        &settings,
        &ptype,
        existing_post.as_ref(),
        &pages,
        &categories,
        &tags,
        &media,
        has_visual_layout,
        &taxonomies,
        &field_groups,
    ))
    .into_response()
}

pub async fn handle_admin_builder(
    State(db): State<Database>,
    Query(params): Query<AdminEditQueryParams>,
    OptionalAuthUser(auth_user): OptionalAuthUser,
) -> impl IntoResponse {
    let settings = db.get_settings().unwrap_or_default();

    if let Some(tpl_id) = params.template_id {
        if !auth_user.as_ref().is_some_and(|u| u.is_admin()) {
            let html = templates::render_brand_forbidden_page(
                &settings,
                "Administrator privileges are required to edit theme templates.",
            );
            return (StatusCode::FORBIDDEN, Html(html)).into_response();
        }
        let repo = crate::theme_builder::ThemeTemplateRepository::from_database(&db);
        if let Ok(Some(tpl)) = repo.get_by_id(tpl_id) {
            let layout_str =
                serde_json::to_string(&tpl.layout).unwrap_or_else(|_| "{}".to_string());
            let mut synth_post = super::admin_extra::template_to_builder_post(&tpl);
            if synth_post.editor_mode.trim().is_empty() {
                synth_post.editor_mode = "daystudio".to_string();
            }
            return Html(templates::render_builder_view(
                &settings,
                &synth_post,
                Some(&layout_str),
            ))
            .into_response();
        }
    }

    let target_id = params.id.or(params.post).or(params.post_id);
    let post = if let Some(id) = target_id {
        let found = db.get_post_by_id(id).unwrap_or(None);
        if let Some(ref existing) = found {
            if !auth_user.as_ref().is_some_and(|u| {
                u.can_edit_post(existing.author, &existing.status, &existing.post_type)
            }) {
                let html = templates::render_brand_forbidden_page(
                    &settings,
                    "You don&rsquo;t have permission to edit this content in the builder.",
                );
                return (StatusCode::FORBIDDEN, Html(html)).into_response();
            }
        }
        found
    } else if auth_user.as_ref().is_some_and(|u| u.can_edit_pages()) && settings.page_on_front > 0 {
        db.get_post_by_id(settings.page_on_front)
            .unwrap_or(None)
            .or_else(|| {
                db.get_posts("page", Some("publish"), None, 1)
                    .ok()
                    .and_then(|v| v.into_iter().next())
            })
    } else if let Some(ref u) = auth_user {
        db.get_posts("post", Some("any"), None, 50)
            .ok()
            .and_then(|v| {
                v.into_iter()
                    .find(|p| u.can_edit_post(p.author, &p.status, &p.post_type))
            })
    } else {
        None
    };

    let mut post = post.unwrap_or_else(super::admin_extra::placeholder_builder_post);
    if post.editor_mode.trim().is_empty() {
        post.editor_mode = "daystudio".to_string();
    }

    let layout_opt = db.get_post_layout(post.id).unwrap_or(None);
    let partials = super::admin_extra::builder_theme_partials(&db, &settings, &post);

    Html(templates::render_builder_view_with_partials(
        &settings,
        &post,
        layout_opt.as_deref(),
        Some(&partials),
    ))
    .into_response()
}

pub async fn handle_admin_media(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let media = db.get_media_attachments().unwrap_or_default();
    Html(templates::render_media_view(&settings, &media))
}

pub async fn handle_admin_profile(
    State(db): State<Database>,
    Query(params): Query<ProfileQueryParams>,
    OptionalAuthUser(auth_user): OptionalAuthUser,
) -> impl IntoResponse {
    let Some(auth) = auth_user else {
        return axum::response::Redirect::to("/login").into_response();
    };
    let settings = db.get_settings().unwrap_or_default();
    // Only administrators may open another user's profile via `?user_id=`.
    let target_id = if auth.is_admin() {
        params.user_id.unwrap_or(auth.user_id)
    } else {
        auth.user_id
    };
    let Some(user) = db.get_user_detail(target_id).ok().flatten() else {
        return (
            StatusCode::NOT_FOUND,
            Html("<h1>404 Not Found</h1><p>User account not found.</p>".to_string()),
        )
            .into_response();
    };
    Html(templates::render_profile_view(&settings, &user)).into_response()
}

pub async fn handle_admin_themes(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    Html(templates::render_themes_view(&settings))
}

pub async fn handle_admin_plugins(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let installed = db.get_all_installed_plugins().unwrap_or_default();
    Html(templates::render_plugins_view(&settings, &installed))
}

pub async fn handle_admin_users(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let users = db.get_all_users().unwrap_or_default();
    Html(templates::render_users_view(&settings, &users))
}

pub async fn handle_admin_user_new(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    Html(templates::render_user_new_view(&settings))
}

pub async fn handle_admin_user_new_submit(
    State(db): State<Database>,
    Form(req): Form<models::CreateUserRequest>,
) -> impl IntoResponse {
    let settings = db.get_settings().unwrap_or_default();
    match db.create_user(&req) {
        Ok(created) => {
            crate::email::spawn_user_welcome_email(
                &db,
                &created.username,
                &created.email,
                &created.role,
            );
            let mut headers = HeaderMap::new();
            headers.insert(header::LOCATION, "/d-admin/users".parse().unwrap());
            (StatusCode::SEE_OTHER, headers, Html(String::new())).into_response()
        }
        Err(_) => Html(templates::render_user_new_view(&settings)).into_response(),
    }
}

pub async fn handle_admin_tools(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let stats = db.get_stats().unwrap_or_default();
    Html(templates::render_tools_view(&settings, &stats))
}

pub async fn handle_admin_tags(
    State(db): State<Database>,
    Query(params): Query<AdminEditQueryParams>,
) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let taxonomy = params
        .taxonomy
        .as_deref()
        .map(sanitize_key)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "category".to_string());
    let terms = db.get_terms(&taxonomy).unwrap_or_default();
    Html(templates::render_tags_view(&settings, &taxonomy, &terms))
}

pub async fn handle_admin_settings(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    Html(templates::render_settings_view(&settings))
}

pub async fn handle_admin_engine(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let stats = db.get_stats().unwrap_or_default();
    let cache_stats = db.hot_cache_stats();
    let cf_zone_id = db
        .get_option("daypress_cf_zone_id")
        .ok()
        .flatten()
        .unwrap_or_default();
    let has_cf_token = !db
        .get_option("daypress_cf_api_token")
        .ok()
        .flatten()
        .unwrap_or_default()
        .trim()
        .is_empty();
    Html(templates::render_engine_view_with_cache(
        &settings,
        &stats,
        &cache_stats,
        &cf_zone_id,
        has_cf_token,
    ))
}

pub async fn handle_admin_publish(State(db): State<Database>) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let status = db.compute_publish_status();
    Html(templates::render_publish_view(&settings, &status))
}

#[derive(serde::Deserialize, Default)]
pub struct ContentModelQueryParams {
    pub tab: Option<String>,
}

pub async fn handle_admin_content_types(
    State(db): State<Database>,
    Query(params): Query<ContentModelQueryParams>,
) -> Html<String> {
    let settings = db.get_settings().unwrap_or_default();
    let post_types = db.list_post_type_definitions().unwrap_or_default();
    let taxonomies = db.list_custom_taxonomy_definitions().unwrap_or_default();
    let field_groups = db.list_field_groups(None).unwrap_or_default();
    let active_tab = params.tab.as_deref().unwrap_or("post_types");
    Html(templates::render_content_model_page(
        &post_types,
        &taxonomies,
        &field_groups,
        active_tab,
        &settings,
    ))
}
