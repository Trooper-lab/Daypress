//! Public Archive, Search, and 404 Templates (`templates/public/archives.rs`).

use super::shell::{
    plain_text_excerpt, render_base_layout_404, render_base_layout_noindex,
    render_base_layout_with_canonical,
};
use crate::auth::AuthUser;
use crate::models::{DaypressPostResponse, DaypressSettingsResponse};
use crate::templates::utils::escape_html;

pub fn render_archive_page(
    archive_title: &str,
    archive_subtitle: &str,
    posts: &[DaypressPostResponse],
    settings: &DaypressSettingsResponse,
    current_user: Option<&AuthUser>,
    partials: Option<&crate::theme_builder::models::ResolvedThemePartials>,
) -> String {
    render_archive_page_paginated(
        archive_title,
        archive_subtitle,
        posts,
        settings,
        current_user,
        partials,
        "",
    )
}

/// [`render_archive_page`] with a pagination nav (see `pagination::render_pagination`)
/// rendered below the cards.
pub fn render_archive_page_paginated(
    archive_title: &str,
    archive_subtitle: &str,
    posts: &[DaypressPostResponse],
    settings: &DaypressSettingsResponse,
    current_user: Option<&AuthUser>,
    partials: Option<&crate::theme_builder::models::ResolvedThemePartials>,
    pagination_html: &str,
) -> String {
    render_archive_page_paginated_with_canonical(
        archive_title,
        archive_subtitle,
        posts,
        settings,
        current_user,
        partials,
        pagination_html,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_archive_page_paginated_with_canonical(
    archive_title: &str,
    archive_subtitle: &str,
    posts: &[DaypressPostResponse],
    settings: &DaypressSettingsResponse,
    current_user: Option<&AuthUser>,
    partials: Option<&crate::theme_builder::models::ResolvedThemePartials>,
    pagination_html: &str,
    canonical_path: Option<&str>,
) -> String {
    render_archive_page_inner(
        archive_title,
        archive_subtitle,
        posts,
        settings,
        current_user,
        partials,
        pagination_html,
        canonical_path,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_archive_page_inner(
    archive_title: &str,
    archive_subtitle: &str,
    posts: &[DaypressPostResponse],
    settings: &DaypressSettingsResponse,
    current_user: Option<&AuthUser>,
    partials: Option<&crate::theme_builder::models::ResolvedThemePartials>,
    pagination_html: &str,
    canonical_path: Option<&str>,
    force_noindex: bool,
) -> String {
    if let Some(tpl_html) = partials
        .and_then(|p| p.archive_html.as_ref())
        .filter(|s| !s.trim().is_empty())
    {
        let archive_css = partials
            .and_then(|p| p.archive_css.as_deref())
            .unwrap_or("");
        let body = if archive_css.trim().is_empty() {
            tpl_html.clone()
        } else {
            format!(
                "<style id=\"dp-theme-archive-css\">\n{}\n</style>\n{}",
                archive_css.trim(),
                tpl_html
            )
        };
        return if force_noindex {
            render_base_layout_noindex(archive_title, settings, &body, current_user, partials)
        } else {
            render_base_layout_with_canonical(
                archive_title,
                settings,
                &body,
                current_user,
                partials,
                canonical_path,
            )
        };
    }

    let mut cards_html = String::new();
    if posts.is_empty() {
        cards_html.push_str(
            r#"<div style="grid-column: 1 / -1; text-align: center; padding: 60px 24px; background: var(--bg-card); border: 1px solid var(--border); border-radius: 12px; color: var(--text-muted);">No matching articles or pages found.</div>"#,
        );
    } else {
        for post in posts {
            let excerpt = if !post.password.trim().is_empty() {
                "This content is password protected.".to_string()
            } else if !post.excerpt.rendered.trim().is_empty() {
                plain_text_excerpt(&post.excerpt.rendered, 140)
            } else if post.is_content_restricted() {
                if let Some(idx) = post.content.rendered.find("<!--more-->") {
                    plain_text_excerpt(&post.content.rendered[..idx], 140)
                } else {
                    "Subscriber-exclusive article.".to_string()
                }
            } else {
                plain_text_excerpt(&post.content.rendered, 140)
            };
            let date_short: String = post.date.chars().take(10).collect();
            let author_display = if post.author_name.is_empty() {
                "admin".to_string()
            } else {
                escape_html(&post.author_name)
            };

            let card_cls = if post.sticky {
                "dp-card sticky"
            } else {
                "dp-card"
            };

            let card_href = if !post.link.trim().is_empty() {
                post.link.clone()
            } else {
                format!("/{}/", post.slug)
            };

            cards_html.push_str(&format!(
                r##"
                <a href="{card_href}" class="{card_cls}">
                    <div class="dp-card-body">
                        <div class="dp-card-meta">
                            <span class="dp-badge">{post_type}</span>
                            <span>&bull;</span>
                            <span>{date}</span>
                            <span>&bull;</span>
                            <span>{author}</span>
                        </div>
                        <h3 class="dp-card-title">{title}</h3>
                        <p class="dp-card-excerpt">{excerpt}</p>
                        <div class="dp-card-link">Read more &rarr;</div>
                    </div>
                </a>
                "##,
                card_href = escape_html(&card_href),
                card_cls = card_cls,
                post_type = escape_html(&post.post_type),
                date = escape_html(&date_short),
                author = author_display,
                title = post.title.rendered,
                excerpt = excerpt,
            ));
        }
    }

    let body = format!(
        r##"
        <section class="dp-section">
            <div class="dp-container">
                <div style="max-width: 760px; margin-bottom: 40px;">
                    <span class="dp-badge" style="margin-bottom: 12px; display: inline-block;">{subtitle}</span>
                    <h1 class="dp-heading">{title}</h1>
                </div>
                <div class="dp-grid" style="grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));">
                    {cards_html}
                </div>
                {pagination_html}
            </div>
        </section>
        "##,
        subtitle = escape_html(archive_subtitle),
        title = escape_html(archive_title),
        cards_html = cards_html,
        pagination_html = pagination_html,
    );

    if force_noindex {
        render_base_layout_noindex(archive_title, settings, &body, current_user, partials)
    } else {
        render_base_layout_with_canonical(
            archive_title,
            settings,
            &body,
            current_user,
            partials,
            canonical_path,
        )
    }
}

pub fn render_search_page(
    query: &str,
    posts: &[DaypressPostResponse],
    settings: &DaypressSettingsResponse,
    current_user: Option<&AuthUser>,
    partials: Option<&crate::theme_builder::models::ResolvedThemePartials>,
) -> String {
    render_archive_page_inner(
        &format!("Search Results for: {}", query),
        "Search Archive",
        posts,
        settings,
        current_user,
        partials,
        "",
        None,
        true,
    )
}

pub fn render_not_found_page(
    settings: &DaypressSettingsResponse,
    current_user: Option<&AuthUser>,
    partials: Option<&crate::theme_builder::models::ResolvedThemePartials>,
) -> String {
    if let Some(tpl_html) = partials
        .and_then(|p| p.error_404_html.as_ref())
        .filter(|s| !s.trim().is_empty())
    {
        let err_css = partials
            .and_then(|p| p.error_404_css.as_deref())
            .unwrap_or("");
        let body = if err_css.trim().is_empty() {
            tpl_html.clone()
        } else {
            format!(
                "<style id=\"dp-theme-404-css\">\n{}\n</style>\n{}",
                err_css.trim(),
                tpl_html
            )
        };
        return render_base_layout_404("404 Not Found", settings, &body, current_user, partials);
    }

    let body = r##"
        <section class="dp-section">
            <div class="dp-container" style="max-width: 720px; text-align: center;">
                <span class="dp-badge" style="margin-bottom: 14px; display: inline-block;">HTTP 404</span>
                <h1 class="dp-heading">404 — Page Not Found</h1>
                <p class="dp-text" style="margin-bottom: 24px;">The requested resource could not be found.</p>
                <a href="/" class="dp-button">Return Home</a>
            </div>
        </section>
    "##;

    render_base_layout_404("404 Not Found", settings, body, current_user, partials)
}
