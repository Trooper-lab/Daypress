//! Category, Tag, Author, and Universal CPT Archive SSR Handlers (`src/handlers/archives_ssr.rs`).

use super::cpt_archive_render::render_cpt_archive_with_query;
use super::public_ssr::hydrate_post_terms;
use super::{PagedQuery, QueryPostParams};
use crate::auth::OptionalAuthUser;
use crate::db::Database;
use crate::models;
use crate::templates;
use crate::theme_builder::models::RequestContext;
use crate::theme_builder::ssr_injector::SsrInjector;
use axum::{
    extract::{OriginalUri, Path as AxPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
};

fn make_cpt_redirect_response(target_url: &str, status_code: u16) -> Response {
    super::public_ssr::make_redirect_response(target_url, status_code)
}

/// Which term archive a request is for.
#[derive(Clone, Copy)]
enum TermArchive {
    Category,
    Tag,
    Author,
}

/// Renders one page of a category, tag, or author archive (`/category/x/page/2/` or
/// `?paged=2`). Out-of-range pages and unknown terms are 404s.
fn term_archive_response(
    db: &Database,
    kind: TermArchive,
    slug: &str,
    page: usize,
    headers: &HeaderMap,
    user: Option<&crate::auth::AuthUser>,
) -> Response {
    let base_prefix = match kind {
        TermArchive::Category => "category",
        TermArchive::Tag => "tag",
        TermArchive::Author => "author",
    };
    let cache_key = if page <= 1 {
        format!("/{}/{}/", base_prefix, slug.trim_matches('/'))
    } else {
        format!("/{}/{}/page/{}/", base_prefix, slug.trim_matches('/'), page)
    };
    if user.is_none() && page >= 1 {
        if let Some(hit) = db.hot_cache.try_serve(&cache_key, headers) {
            return hit;
        }
    }
    let settings = db.get_settings().unwrap_or_default();
    let (base, found) = match kind {
        TermArchive::Category => {
            let (cat, posts) = db.get_posts_by_category_slug(slug).unwrap_or_default();
            (
                "category",
                cat.map(|c| {
                    let ctx = RequestContext::for_archive("category", c.id, &c.slug);
                    (
                        format!("Category: {}", c.name),
                        "Category Archive".to_string(),
                        ctx,
                        posts,
                    )
                }),
            )
        }
        TermArchive::Tag => {
            let (tag, posts) = db.get_posts_by_tag_slug(slug).unwrap_or_default();
            (
                "tag",
                tag.map(|t| {
                    let ctx = RequestContext::for_archive("post_tag", t.id, &t.slug);
                    (
                        format!("Tag: {}", t.name),
                        "Tag Archive".to_string(),
                        ctx,
                        posts,
                    )
                }),
            )
        }
        TermArchive::Author => {
            let (author, posts) = db.get_posts_by_author_slug(slug).unwrap_or_default();
            (
                "author",
                author.map(|a| {
                    let ctx = RequestContext {
                        is_archive: true,
                        author_id: Some(a.id),
                        ..Default::default()
                    };
                    (
                        format!("Author: {}", a.display_name),
                        if a.description.trim().is_empty() {
                            "Author Archive".to_string()
                        } else {
                            a.description.clone()
                        },
                        ctx,
                        posts,
                    )
                }),
            )
        }
    };
    let base_path = format!("/{}/{}/", base, slug.trim_matches('/'));

    let per_page = settings.posts_per_page.clamp(1, 100) as usize;
    if let Some((title, subtitle, req_ctx, posts)) = found {
        let (page_posts, total_pages) = templates::pagination::paginate(&posts, page, per_page);
        if (1..=total_pages).contains(&page) {
            let nav = templates::pagination::render_pagination(&base_path, page, total_pages);
            let partials = SsrInjector::resolve_and_hydrate_archive_partials(
                db, &req_ctx, &settings, &title, &subtitle, page_posts, &nav,
            );
            let canonical_path = if page <= 1 {
                base_path.clone()
            } else {
                format!("{base_path}page/{page}/")
            };
            let html = templates::render_archive_page_paginated_with_canonical(
                &title,
                &subtitle,
                page_posts,
                &settings,
                user,
                Some(&partials),
                &nav,
                Some(&canonical_path),
            );
            let final_html =
                crate::plugins::inject_plugin_hooks_into_html(db, &settings, None, html);
            return db
                .hot_cache
                .store_and_serve(&cache_key, headers, user.is_some(), final_html);
        }
    }
    let req_ctx = RequestContext::for_404(&base_path);
    let partials = SsrInjector::resolve_and_hydrate_partials(db, &req_ctx, &settings);
    crate::handlers::public_ssr::not_found_html_response(templates::render_not_found_page(
        &settings,
        user,
        Some(&partials),
    ))
}

pub async fn handle_category_archive(
    State(db): State<Database>,
    AxPath(slug): AxPath<String>,
    Query(q): Query<PagedQuery>,
    headers: HeaderMap,
    OptionalAuthUser(user): OptionalAuthUser,
) -> Response {
    term_archive_response(
        &db,
        TermArchive::Category,
        &slug,
        q.page(),
        &headers,
        user.as_ref(),
    )
}

pub async fn handle_category_archive_paged(
    State(db): State<Database>,
    AxPath((slug, raw_page)): AxPath<(String, String)>,
    headers: HeaderMap,
    OptionalAuthUser(user): OptionalAuthUser,
) -> Response {
    // Non-numeric pages fall through to page 0, which renders the 404.
    let page = super::parse_page_segment(&raw_page).unwrap_or(0);
    term_archive_response(
        &db,
        TermArchive::Category,
        &slug,
        page,
        &headers,
        user.as_ref(),
    )
}

pub async fn handle_tag_archive(
    State(db): State<Database>,
    AxPath(slug): AxPath<String>,
    Query(q): Query<PagedQuery>,
    headers: HeaderMap,
    OptionalAuthUser(user): OptionalAuthUser,
) -> Response {
    term_archive_response(
        &db,
        TermArchive::Tag,
        &slug,
        q.page(),
        &headers,
        user.as_ref(),
    )
}

pub async fn handle_tag_archive_paged(
    State(db): State<Database>,
    AxPath((slug, raw_page)): AxPath<(String, String)>,
    headers: HeaderMap,
    OptionalAuthUser(user): OptionalAuthUser,
) -> Response {
    // Non-numeric pages fall through to page 0, which renders the 404.
    let page = super::parse_page_segment(&raw_page).unwrap_or(0);
    term_archive_response(&db, TermArchive::Tag, &slug, page, &headers, user.as_ref())
}

pub async fn handle_author_archive(
    State(db): State<Database>,
    AxPath(slug): AxPath<String>,
    Query(q): Query<PagedQuery>,
    headers: HeaderMap,
    OptionalAuthUser(user): OptionalAuthUser,
) -> Response {
    term_archive_response(
        &db,
        TermArchive::Author,
        &slug,
        q.page(),
        &headers,
        user.as_ref(),
    )
}

pub async fn handle_author_archive_paged(
    State(db): State<Database>,
    AxPath((slug, raw_page)): AxPath<(String, String)>,
    headers: HeaderMap,
    OptionalAuthUser(user): OptionalAuthUser,
) -> Response {
    // Non-numeric pages fall through to page 0, which renders the 404.
    let page = super::parse_page_segment(&raw_page).unwrap_or(0);
    term_archive_response(
        &db,
        TermArchive::Author,
        &slug,
        page,
        &headers,
        user.as_ref(),
    )
}

pub async fn handle_search_page(
    State(db): State<Database>,
    Query(params): Query<QueryPostParams>,
    OptionalAuthUser(user): OptionalAuthUser,
) -> Response {
    let settings = db.get_settings().unwrap_or_default();
    let q = params
        .s
        .as_deref()
        .or(params.q.as_deref())
        .unwrap_or("")
        .trim();
    let posts = if q.is_empty() {
        Vec::new()
    } else {
        db.get_posts("any", Some("publish"), Some(q), 50)
            .unwrap_or_default()
    };
    let req_ctx = RequestContext {
        is_search: true,
        ..Default::default()
    };
    let partials = SsrInjector::resolve_and_hydrate_partials(&db, &req_ctx, &settings);
    let html = templates::render_search_page(q, &posts, &settings, user.as_ref(), Some(&partials));
    crate::handlers::public_ssr::noindex_html_response(
        crate::plugins::inject_plugin_hooks_into_html(&db, &settings, None, html),
    )
}

pub fn try_handle_cpt_archive(
    db: &Database,
    cpt_slug: &str,
    settings: &models::DaypressSettingsResponse,
    user: Option<&crate::auth::AuthUser>,
) -> Option<Response> {
    try_handle_cpt_archive_with_query(db, cpt_slug, settings, user, &PagedQuery::default())
}

pub fn try_handle_cpt_archive_with_query(
    db: &Database,
    cpt_slug: &str,
    settings: &models::DaypressSettingsResponse,
    user: Option<&crate::auth::AuthUser>,
    query: &PagedQuery,
) -> Option<Response> {
    let archive_html = render_cpt_archive_with_query(db, cpt_slug, settings, user, query)?;
    let final_html =
        crate::plugins::inject_plugin_hooks_into_html(db, settings, None, archive_html);
    Some((StatusCode::OK, Html(final_html)).into_response())
}

pub async fn handle_cpt_single(
    State(db): State<Database>,
    AxPath((post_type, slug)): AxPath<(String, String)>,
    OriginalUri(orig_uri): OriginalUri,
    Query(paged): Query<PagedQuery>,
    headers: HeaderMap,
    OptionalAuthUser(user): OptionalAuthUser,
) -> impl IntoResponse {
    let pt = post_type.trim_matches('/');
    let clean_slug = slug.trim_matches('/');
    if clean_slug == "feed"
        && !matches!(
            pt,
            "wp-content"
                | "wp-includes"
                | "wp-json"
                | "d-admin"
                | "static"
                | "uploads"
                | "category"
                | "tag"
                | "author"
                | "comments"
        )
    {
        if let Ok(resp) =
            crate::handlers::rss_feed::single_post_comments_feed_response(&db, pt, false)
        {
            return resp;
        }
    }
    if matches!(
        pt,
        "wp-content"
            | "wp-includes"
            | "wp-json"
            | "d-admin"
            | "static"
            | "uploads"
            | "category"
            | "tag"
            | "author"
    ) {
        let settings = db.get_settings().unwrap_or_default();
        return crate::handlers::public_ssr::not_found_html_response(
            templates::render_not_found_page(&settings, user.as_ref(), None),
        );
    }

    let req_path = format!("/{}/{}/", pt, clean_slug);
    let raw_query = orig_uri.query().unwrap_or("");
    if let Some(matched) = db.match_redirect_and_increment_with_query(&req_path, raw_query) {
        if matched.action_type == "rewrite_200" {
            return super::public_ssr::render_rewrite_200_target(
                &db,
                &matched.target_url,
                &headers,
                user.as_ref(),
                paged.dp_lead.as_deref(),
            );
        }
        return make_cpt_redirect_response(&matched.target_url, matched.status_code);
    }

    let has_dp_filter = paged.dp_tax.is_some()
        || paged.dp_term.is_some()
        || paged.dp_sort.is_some()
        || paged.dp_q.is_some()
        || paged.dp_page.is_some()
        || paged.subscriber_token.is_some()
        || paged.dp_lead.is_some();
    let cache_key = super::public_ssr::normalize_worker_cache_key(&req_path, raw_query);

    if user.is_none()
        && !has_dp_filter
        && crate::handlers::public_ssr::extract_subscriber_token(
            &headers,
            paged.subscriber_token.as_deref(),
        )
        .is_none()
    {
        if let Some(hit) = db.hot_cache.try_serve(&cache_key, &headers) {
            return hit;
        }
    }

    let settings = db.get_settings().unwrap_or_default();
    let is_lang_prefix = db.is_registered_language_code(pt);
    let matched_post = if is_lang_prefix {
        db.get_post_by_lang_and_slug(pt, clean_slug).ok().flatten()
    } else {
        db.get_post_by_slug(clean_slug).ok().flatten()
    };
    if let Some(mut post) = matched_post.filter(|p| crate::auth::can_view_post(p, user.as_ref())) {
        let is_guarded = match super::public_ssr::check_thankyou_guard(
            &db,
            &post,
            &req_path,
            paged.dp_lead.as_deref(),
        ) {
            Ok(g) => g,
            Err(redir_resp) => return *redir_resp,
        };
        let (is_restricted, is_locked) = crate::handlers::public_ssr::apply_content_access_guards(
            &db,
            &mut post,
            user.as_ref(),
            &headers,
        );
        let force_bypass = has_dp_filter || is_guarded || user.is_some() || is_restricted;
        if !is_locked
            && (post.template == "page_templates/leeg.php"
                || post
                    .content
                    .rendered
                    .trim_start()
                    .starts_with("<!DOCTYPE html"))
        {
            let resp = db.hot_cache.store_and_serve(
                &cache_key,
                &headers,
                force_bypass,
                post.content.rendered,
            );
            return super::public_ssr::apply_no_store_if_guarded(resp, is_guarded);
        }
        let raw_layout = db.get_post_layout(post.id).unwrap_or(None);
        let hooks = crate::plugins::render_active_plugin_hooks(&db, &settings, Some(&post));
        let expanded = if raw_layout.is_none() || is_locked {
            crate::plugins::expand_shortcodes_in_content_for_post(
                &post.content.rendered,
                &db,
                &settings,
                Some(&post),
            )
        } else {
            post.content.rendered.clone()
        };
        post.content.rendered = format!(
            "{}{}{}",
            hooks.content_before_html, expanded, hooks.content_after_html
        );
        let terms = hydrate_post_terms(&db, &post);
        let req_ctx = RequestContext::for_post(post.id, &post.post_type, false, terms);
        let layout_json = if is_locked {
            None
        } else {
            SsrInjector::hydrate_post_layout_json_with_query(
                &db,
                &req_ctx,
                &settings,
                Some(&post),
                raw_layout.as_deref(),
                paged.dp_tax.clone(),
                paged.dp_term.clone(),
                paged.dp_sort.clone(),
                paged.dp_q.clone(),
                paged.dp_page,
            )
            .or(raw_layout)
        };
        let partials = SsrInjector::resolve_and_hydrate_partials_with_post(
            &db,
            &req_ctx,
            &settings,
            Some(&post),
        );
        let html = templates::render_single_post(
            &post,
            &settings,
            user.as_ref(),
            layout_json.as_deref(),
            Some(&partials),
        );
        let route_lang = if is_lang_prefix { Some(pt) } else { None };
        let final_html = crate::plugins::inject_plugin_hooks_into_html_with_lang(
            &db,
            &settings,
            Some(&post),
            route_lang,
            html,
        );
        let resp = db
            .hot_cache
            .store_and_serve(&cache_key, &headers, force_bypass, final_html);
        return super::public_ssr::apply_no_store_if_guarded(resp, is_guarded);
    }

    if db.is_registered_language_code(pt) {
        if let Some(archive_resp) =
            try_handle_cpt_archive(&db, clean_slug, &settings, user.as_ref())
        {
            return archive_resp;
        }
    }

    if let Some(resp) = super::taxonomy_archive_render::try_handle_taxonomy_archive(
        &db,
        pt,
        clean_slug,
        &settings,
        user.as_ref(),
    ) {
        return resp;
    }

    let referrer = headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    db.record_404_hit(&req_path, referrer, ua);

    let req_ctx = RequestContext::for_404(&req_path);
    let partials = SsrInjector::resolve_and_hydrate_partials(&db, &req_ctx, &settings);

    crate::handlers::public_ssr::not_found_html_response(
        crate::plugins::inject_plugin_hooks_into_html(
            &db,
            &settings,
            None,
            templates::render_not_found_page(&settings, user.as_ref(), Some(&partials)),
        ),
    )
}

pub async fn handle_localized_cpt_single(
    State(db): State<Database>,
    AxPath((lang, post_type, slug)): AxPath<(String, String, String)>,
    OriginalUri(orig_uri): OriginalUri,
    Query(paged): Query<PagedQuery>,
    headers: HeaderMap,
    OptionalAuthUser(user): OptionalAuthUser,
) -> Response {
    let clean_lang = lang.trim_matches('/');
    let clean_pt = post_type.trim_matches('/');
    let clean_slug = slug.trim_matches('/');
    let req_path = format!("/{}/{}/{}/", clean_lang, clean_pt, clean_slug);
    let raw_query = orig_uri.query().unwrap_or("");
    if let Some(matched) = db.match_redirect_and_increment_with_query(&req_path, raw_query) {
        if matched.action_type == "rewrite_200" {
            return super::public_ssr::render_rewrite_200_target(
                &db,
                &matched.target_url,
                &headers,
                user.as_ref(),
                paged.dp_lead.as_deref(),
            );
        }
        return make_cpt_redirect_response(&matched.target_url, matched.status_code);
    }

    let has_dp_filter = paged.dp_tax.is_some()
        || paged.dp_term.is_some()
        || paged.dp_sort.is_some()
        || paged.dp_q.is_some()
        || paged.dp_page.is_some()
        || paged.subscriber_token.is_some()
        || paged.dp_lead.is_some();
    let cache_key = super::public_ssr::normalize_worker_cache_key(&req_path, raw_query);

    if user.is_none()
        && !has_dp_filter
        && crate::handlers::public_ssr::extract_subscriber_token(
            &headers,
            paged.subscriber_token.as_deref(),
        )
        .is_none()
    {
        if let Some(hit) = db.hot_cache.try_serve(&cache_key, &headers) {
            return hit;
        }
    }

    let settings = db.get_settings().unwrap_or_default();
    let is_lang_prefix = db.is_registered_language_code(clean_lang);
    if is_lang_prefix {
        match clean_pt {
            "page" => {
                if let Some(page_num) = super::parse_page_segment(clean_slug) {
                    let per_page = settings.posts_per_page.clamp(1, 100) as usize;
                    let all_posts = db
                        .get_posts("post", Some("publish"), None, 10_000)
                        .unwrap_or_default();
                    let lang_lower = clean_lang.to_ascii_lowercase();
                    let filtered: Vec<_> = all_posts
                        .into_iter()
                        .filter(|p| p.lang_code.eq_ignore_ascii_case(&lang_lower))
                        .collect();
                    let (page_posts, total_pages) =
                        templates::pagination::paginate(&filtered, page_num, per_page);
                    if page_num <= total_pages {
                        let base_path = format!("/{}/", clean_lang);
                        let nav = templates::pagination::render_pagination(
                            &base_path,
                            page_num,
                            total_pages,
                        );
                        let req_ctx = RequestContext::for_front_page();
                        let partials =
                            SsrInjector::resolve_and_hydrate_partials(&db, &req_ctx, &settings);
                        let canonical_path = if page_num <= 1 {
                            base_path.clone()
                        } else {
                            format!("{base_path}page/{page_num}/")
                        };
                        let html = templates::render_home_page_paginated_with_canonical(
                            page_posts,
                            &settings,
                            user.as_ref(),
                            Some(&partials),
                            &nav,
                            Some(&canonical_path),
                        );
                        let final_html = crate::plugins::inject_plugin_hooks_into_html_with_lang(
                            &db,
                            &settings,
                            None,
                            Some(clean_lang),
                            html,
                        );
                        return db.hot_cache.store_and_serve(
                            &cache_key,
                            &headers,
                            has_dp_filter || user.is_some(),
                            final_html,
                        );
                    }
                }
            }
            "category" => {
                return term_archive_response(
                    &db,
                    TermArchive::Category,
                    clean_slug,
                    1,
                    &headers,
                    user.as_ref(),
                );
            }
            "tag" => {
                return term_archive_response(
                    &db,
                    TermArchive::Tag,
                    clean_slug,
                    1,
                    &headers,
                    user.as_ref(),
                );
            }
            "author" => {
                return term_archive_response(
                    &db,
                    TermArchive::Author,
                    clean_slug,
                    1,
                    &headers,
                    user.as_ref(),
                );
            }
            _ => {}
        }
    }

    let matched_post = if is_lang_prefix {
        db.get_post_by_lang_and_slug(clean_lang, clean_slug)
            .ok()
            .flatten()
    } else {
        db.get_post_by_slug(clean_slug).ok().flatten()
    };

    if let Some(mut post) = matched_post.filter(|p| crate::auth::can_view_post(p, user.as_ref())) {
        let is_guarded = match super::public_ssr::check_thankyou_guard(
            &db,
            &post,
            &req_path,
            paged.dp_lead.as_deref(),
        ) {
            Ok(g) => g,
            Err(redir_resp) => return *redir_resp,
        };
        let (is_restricted, is_locked) = crate::handlers::public_ssr::apply_content_access_guards(
            &db,
            &mut post,
            user.as_ref(),
            &headers,
        );
        let force_bypass = has_dp_filter || is_guarded || user.is_some() || is_restricted;
        if !is_locked
            && (post.template == "page_templates/leeg.php"
                || post
                    .content
                    .rendered
                    .trim_start()
                    .starts_with("<!DOCTYPE html"))
        {
            let resp = db.hot_cache.store_and_serve(
                &cache_key,
                &headers,
                force_bypass,
                post.content.rendered,
            );
            return super::public_ssr::apply_no_store_if_guarded(resp, is_guarded);
        }
        let raw_layout = db.get_post_layout(post.id).unwrap_or(None);
        let hooks = crate::plugins::render_active_plugin_hooks(&db, &settings, Some(&post));
        let expanded = if raw_layout.is_none() || is_locked {
            crate::plugins::expand_shortcodes_in_content_for_post(
                &post.content.rendered,
                &db,
                &settings,
                Some(&post),
            )
        } else {
            post.content.rendered.clone()
        };
        post.content.rendered = format!(
            "{}{}{}",
            hooks.content_before_html, expanded, hooks.content_after_html
        );
        let terms = hydrate_post_terms(&db, &post);
        let req_ctx = RequestContext::for_post(post.id, &post.post_type, false, terms);
        let layout_json = if is_locked {
            None
        } else {
            SsrInjector::hydrate_post_layout_json_with_query(
                &db,
                &req_ctx,
                &settings,
                Some(&post),
                raw_layout.as_deref(),
                paged.dp_tax.clone(),
                paged.dp_term.clone(),
                paged.dp_sort.clone(),
                paged.dp_q.clone(),
                paged.dp_page,
            )
            .or(raw_layout)
        };
        let partials = SsrInjector::resolve_and_hydrate_partials_with_post(
            &db,
            &req_ctx,
            &settings,
            Some(&post),
        );
        let html = templates::render_single_post(
            &post,
            &settings,
            user.as_ref(),
            layout_json.as_deref(),
            Some(&partials),
        );
        let route_lang = if is_lang_prefix {
            Some(clean_lang)
        } else {
            None
        };
        let final_html = crate::plugins::inject_plugin_hooks_into_html_with_lang(
            &db,
            &settings,
            Some(&post),
            route_lang,
            html,
        );
        let resp = db
            .hot_cache
            .store_and_serve(&cache_key, &headers, force_bypass, final_html);
        return super::public_ssr::apply_no_store_if_guarded(resp, is_guarded);
    }

    if let Some(resp) = super::taxonomy_archive_render::try_handle_taxonomy_archive(
        &db,
        clean_pt,
        clean_slug,
        &settings,
        user.as_ref(),
    ) {
        return resp;
    }

    let req_ctx = RequestContext::for_404(&req_path);
    let partials = SsrInjector::resolve_and_hydrate_partials(&db, &req_ctx, &settings);
    let route_lang = if is_lang_prefix {
        Some(clean_lang)
    } else {
        None
    };
    crate::handlers::public_ssr::not_found_html_response(
        crate::plugins::inject_plugin_hooks_into_html_with_lang(
            &db,
            &settings,
            None,
            route_lang,
            templates::render_not_found_page(&settings, user.as_ref(), Some(&partials)),
        ),
    )
}
