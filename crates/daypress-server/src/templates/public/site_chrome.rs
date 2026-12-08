//! Global site header, footer and page-level theme CSS (`templates/public/site_chrome.rs`).
//!
//! Shared by the public SSR shell and the DayStudio builder canvas, so the header, footer and
//! theme stylesheet an editor sees around the artboard are the ones visitors get.

use crate::auth::AuthUser;
use crate::models::{DaypressPostResponse, DaypressSettingsResponse};
use crate::templates::utils::escape_html;
use crate::theme_builder::models::ResolvedThemePartials;
use daypress_ast::{DaypressLayout, DaystudioKit};

/// Site name shown in the header and footer brand.
pub fn site_name(settings: &DaypressSettingsResponse) -> &str {
    if settings.title.trim().is_empty() {
        "Daypress"
    } else {
        settings.title.trim()
    }
}

/// Site tagline, falling back to the site name.
pub fn site_description(settings: &DaypressSettingsResponse) -> &str {
    if settings.description.trim().is_empty() {
        site_name(settings)
    } else {
        settings.description.trim()
    }
}

/// Customizer brand color, falling back to the Daypress oxide accent.
pub fn brand_color(settings: &DaypressSettingsResponse) -> &str {
    if settings.brand_color.trim().is_empty() {
        "#a8401b"
    } else {
        settings.brand_color.trim()
    }
}

/// Returns true when the template name represents a blank / frameless canvas template.
pub fn is_blank_template_name(tpl: &str) -> bool {
    matches!(
        tpl.trim(),
        "page-template-blank.php"
            | "canvas"
            | "elementor_canvas"
            | "leeg.php"
            | "page_templates/leeg.php"
    )
}

/// Resolves the effective page template for SSR, honoring `post.template` (`_wp_page_template`)
/// first and falling back to legacy `v1.0.6` `layout_json.root.data.page_template` when empty.
pub fn effective_template(
    post: Option<&DaypressPostResponse>,
    raw_layout: Option<&str>,
) -> String {
    if let Some(p) = post {
        let trimmed = p.template.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    daypress_ast::extract_legacy_root_page_template(raw_layout).unwrap_or_default()
}

/// Whether the post uses a blank/canvas template that renders without site header and footer.
pub fn is_blank_template(post: Option<&DaypressPostResponse>) -> bool {
    post.map(|p| is_blank_template_name(&p.template))
        .unwrap_or(false)
}

/// Class the public shell puts on `<html>`: `daystudio-theme-active` for imported Elementor/Divi
/// sites and blank templates, or the active Daypress theme class (`daypress-daylight`,
/// `daypress-modern`, or `dark`).
pub fn html_theme_class(
    settings: &DaypressSettingsResponse,
    content: &str,
    is_blank_template: bool,
) -> &'static str {
    let has_daystudio_theme = !settings.daystudio_kit_css.trim().is_empty()
        || !settings.daystudio_header_html.trim().is_empty()
        || !settings.daystudio_footer_html.trim().is_empty()
        || is_blank_template
        || content.contains("divi_section_");
    if has_daystudio_theme {
        return "daystudio-theme-active";
    }
    let active = settings.active_theme.trim().to_ascii_lowercase();
    if active.contains("night") || active == "dark" {
        "dark"
    } else if active.contains("modern") {
        "daypress-modern"
    } else {
        "daypress-daylight"
    }
}

/// Customizer → Typography: CSS that swaps the site font stack (empty for the default stack).
pub fn typography_css(settings: &DaypressSettingsResponse) -> &'static str {
    match settings.typography_scale.as_str() {
        "serif" => ":root { --font-sans: \"Newsreader\", Georgia, \"Times New Roman\", serif; }",
        "mono" => ":root { --font-sans: \"JetBrains Mono\", ui-monospace, SFMono-Regular, Menlo, monospace; }",
        _ => "",
    }
}

/// Page-level Elementor kit CSS (global colors, fonts, heading/button defaults): emitted when
/// the layout carries an explicit `global_styles` kit. Native Daypress pages without an imported
/// Elementor kit inherit the Daypress Editorial Design System tokens from `base.rs`.
pub fn page_kit_css(
    settings: &DaypressSettingsResponse,
    layout: Option<&DaypressLayout>,
) -> String {
    let fallback_kit_css = if !settings.daystudio_kit_css.trim().is_empty() {
        String::new()
    } else {
        DaystudioKit::default().compile_to_css()
    };
    match layout.and_then(|l| l.global_styles.as_ref()) {
        Some(gs) if !gs.is_null() => serde_json::from_value::<DaystudioKit>(gs.clone())
            .map(|kit| kit.compile_to_css())
            .unwrap_or(fallback_kit_css),
        _ => fallback_kit_css,
    }
}

/// Resolves the global site header: Theme Builder template, imported Elementor header, or the
/// native Daypress header.
pub fn render_site_header(
    settings: &DaypressSettingsResponse,
    current_user: Option<&AuthUser>,
    partials: Option<&ResolvedThemePartials>,
    is_blank_template: bool,
) -> String {
    let has_tb_header = partials
        .map(|p| p.has_theme_builder_header)
        .unwrap_or(false);
    let header_hidden = partials.map(|p| p.header_hidden).unwrap_or(false);
    let header_force_fallback = partials.map(|p| p.header_force_fallback).unwrap_or(false);
    if is_blank_template || header_hidden {
        return String::new();
    }
    if !header_force_fallback {
        if let Some(h_html) = partials.and_then(|p| p.header_html.as_ref()) {
            let sticky_cls = if partials.map(|p| p.header_sticky).unwrap_or(false) {
                " dp-sticky"
            } else {
                ""
            };
            let trans_cls = if partials.map(|p| p.header_transparent).unwrap_or(false) {
                " dp-transparent"
            } else {
                ""
            };
            return format!(
                r#"<header class="dp-theme-header{}{}">{}</header>"#,
                sticky_cls, trans_cls, h_html
            );
        }
    }
    if !header_force_fallback && !has_tb_header && !settings.daystudio_header_html.trim().is_empty()
    {
        return format!(
            r#"<header class="dp-daystudio-header">{}</header>"#,
            settings.daystudio_header_html
        );
    }

    let header_login_btn = if current_user.is_some() {
        r##"<a href="/d-admin/" class="dp-button dp-btn-sm"><i class="fa-solid fa-gauge-high"></i> Dashboard</a>"##
    } else {
        r##"<a href="/login" class="btn-login">Log In</a>"##
    };
    let nav_links_html = if !settings.nav_menu_items.is_empty() {
        let tree = super::menus::build_nav_menu_tree(&settings.nav_menu_items);
        super::menus::render_hierarchical_nav_menu(&tree, false)
    } else {
        r#"<ul class="menu dp-primary-menu"><li class="menu-item dp-nav-item"><a href="/" class="nav-link">Home</a></li><li class="menu-item dp-nav-item"><a href="/#posts" class="nav-link">Articles</a></li></ul>"#.to_string()
    };
    format!(
        r##"<header class="day-header">
		<div class="header-container">
			<a href="/" class="logo-brand">
				<span class="badge-day">CMS</span>
				<span>{brand_display}</span>
			</a>
			<button type="button" class="dp-menu-toggle day-header-hamburger" aria-label="Toggle Menu" onclick="this.closest('.header-container').classList.toggle('is-mobile-open')"><span></span><span></span><span></span></button>
			<nav class="day-nav">
				{nav_links_html}
			</nav>
			<div class="header-actions">
				<button type="button" id="dp-header-search-trigger" class="dp-search-trigger" data-dp-search-open="true" title="Instant Search (Cmd+K / Ctrl+K)" aria-label="Open Instant Search">
					<i class="fa-solid fa-magnifying-glass" aria-hidden="true"></i>
					<span>Search</span>
					<kbd class="dp-search-kbd">⌘K</kbd>
				</button>
				<form action="/" method="GET" class="header-search" style="display:none;">
					<input type="text" name="s" placeholder="Search site..." aria-label="Search" onfocus="if(window.daypressOpenSearch){{window.daypressOpenSearch(this.value);this.blur();}}" />
				</form>
				{header_login_btn}
			</div>
		</div>
	</header>"##,
        brand_display = escape_html(site_name(settings)),
        nav_links_html = nav_links_html,
        header_login_btn = header_login_btn
    )
}

/// Resolves the global site footer: Theme Builder template, imported Elementor footer, or the
/// native Daypress footer.
pub fn render_site_footer(
    settings: &DaypressSettingsResponse,
    partials: Option<&ResolvedThemePartials>,
    is_blank_template: bool,
) -> String {
    let has_tb_footer = partials
        .map(|p| p.has_theme_builder_footer)
        .unwrap_or(false);
    let footer_hidden = partials.map(|p| p.footer_hidden).unwrap_or(false);
    let footer_force_fallback = partials.map(|p| p.footer_force_fallback).unwrap_or(false);
    if is_blank_template || footer_hidden {
        return String::new();
    }
    if !footer_force_fallback {
        if let Some(f_html) = partials.and_then(|p| p.footer_html.as_ref()) {
            return format!(r#"<footer class="dp-theme-footer">{}</footer>"#, f_html);
        }
    }
    if !footer_force_fallback && !has_tb_footer && !settings.daystudio_footer_html.trim().is_empty()
    {
        return format!(
            r#"<footer class="dp-daystudio-footer">{}</footer>"#,
            settings.daystudio_footer_html
        );
    }

    let brand_display = escape_html(site_name(settings));
    let mut privacy_link_html = if settings.privacy_policy_page_id > 0 {
        format!(
            r#" &bull; <a href="/?page_id={}">Privacy Policy</a>"#,
            settings.privacy_policy_page_id
        )
    } else {
        String::new()
    };
    if settings.privacy_settings.cookie_banner_enabled {
        privacy_link_html.push_str(
            r##" &bull; <a href="#cookie-preferences" onclick="if(window.daypressOpenCookiePreferences){window.daypressOpenCookiePreferences();return false;}">Cookie Preferences</a>"##,
        );
    }
    let footer_nav_html = if !settings.nav_menu_items.is_empty() {
        super::menus::render_footer_nav_links(&settings.nav_menu_items)
    } else {
        r#"<a href="/">Home</a><a href="/#posts">Articles</a>"#.to_string()
    };
    format!(
        r##"<footer class="day-footer">
		<div class="footer-grid">
			<div class="footer-brand">
				<div class="logo-brand">
					<span class="badge-day">CMS</span>
					<span>{brand_display}</span>
				</div>
				<p>{site_desc}</p>
			</div>
			<div>
				<div class="footer-col-title">Navigation</div>
				<div class="footer-links">
					{footer_nav_html}
				</div>
			</div>
			<div>
				<div class="footer-col-title">Feeds &amp; Endpoints</div>
				<div class="footer-links">
					<a href="/sitemap.xml">XML Sitemap</a>
					<a href="/wp-json/wp/v2/posts">REST API v2</a>
					<a href="/d-admin/">Admin Portal</a>
				</div>
			</div>
		</div>
		<div class="footer-bottom">
			<div>
				&copy; 2026 {brand_display}. Powered by Daypress Native Rust CMS.{privacy_link_html}
			</div>
			<div class="engine-chip">
				<span style="display:inline-block;width:6px;height:6px;border-radius:999px;background:#e8744a;" aria-hidden="true"></span> Daypress AST &bull; Embedded SQLite WAL
			</div>
		</div>
	</footer>"##,
        brand_display = brand_display,
        privacy_link_html = privacy_link_html,
        site_desc = escape_html(site_description(settings)),
        footer_nav_html = footer_nav_html
    )
}
