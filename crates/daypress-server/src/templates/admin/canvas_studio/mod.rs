//! Canvas Studio: a standalone, Readymag-style freeform page editor (`/d-admin/canvas`).
//!
//! It is a separate editor from DayStudio. A page is one artboard (a `Canvas` node): widgets are
//! placed by hand, and desktop, tablet and mobile each get their own arrangement. The editor
//! works on the same layout JSON DayStudio saves, through `/wp-json/daypress/v1/layout/{id}`,
//! and `daypress-ast` `render/canvas.rs` turns it into the public page.

mod markup;
mod markup_panels;
mod script_blocks;
mod script_core;
mod script_dock;
mod script_extras;
mod script_guides;
mod script_help;
mod script_inspector;
mod script_interact;
mod script_interactions;
mod script_keys;
mod script_layers;
mod script_motion;
mod script_notes;
mod script_pages;
mod script_preset_lib;
mod script_presets;
mod script_preview;
mod script_project;
mod script_render;
mod script_toolbar;
mod script_tools;
mod start;
mod styles;
mod styles_extras;
mod styles_light;
mod styles_more;
mod styles_panels;
mod styles_preview;
mod styles_toolbar;

use crate::models::{DaypressPostResponse, DaypressSettingsResponse};
use crate::templates::utils::escape_html;

pub use start::render_canvas_studio_start;

/// The current admin's REST nonce, for `X-WP-Nonce` on editor requests.
pub(crate) fn rest_nonce() -> String {
    crate::auth::current_admin()
        .map(|a| a.nonce)
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Up to two initials of the signed-in admin, for the page menu button.
fn admin_initials() -> String {
    let name = crate::auth::current_admin()
        .map(|a| {
            if a.display_name.trim().is_empty() {
                a.username
            } else {
                a.display_name
            }
        })
        .unwrap_or_default();
    let initials: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    if initials.is_empty() {
        "D".to_string()
    } else {
        initials
    }
}

/// JSON that is safe to embed inside a `<script>` element.
pub(crate) fn script_json(value: &serde_json::Value) -> String {
    value
        .to_string()
        .replace("</", "<\\/")
        .replace("<!--", "<\\!--")
}

fn default_rest_base(post_type: &str) -> &str {
    match post_type {
        "post" => "posts",
        "" | "page" => "pages",
        other => other,
    }
}

pub(crate) fn has_meaningful_block_content(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    for tag in [
        "<img", "<iframe", "<video", "<audio", "<svg", "<hr", "<embed", "<object", "<canvas",
        "<form",
    ] {
        if lower.contains(tag) {
            return true;
        }
    }
    let mut text = String::new();
    let mut in_tag = false;
    let mut chars = trimmed.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            if chars.peek() == Some(&'!') {
                let rest: String = chars.clone().take(3).collect();
                if rest.starts_with("!--") {
                    let mut prev2 = ('\0', '\0');
                    for cc in chars.by_ref() {
                        if prev2.0 == '-' && prev2.1 == '-' && cc == '>' {
                            break;
                        }
                        prev2 = (prev2.1, cc);
                    }
                    continue;
                }
            }
            in_tag = true;
        } else if c == '>' && in_tag {
            in_tag = false;
        } else if !in_tag {
            text.push(c);
        }
    }
    let cleaned = text.replace("&nbsp;", " ").replace('\u{a0}', " ");
    !cleaned.trim().is_empty()
}

fn node_contains_canvas(v: &serde_json::Value) -> bool {
    if v.get("type").and_then(|t| t.as_str()) == Some("Canvas") {
        return true;
    }
    v.get("children")
        .and_then(|c| c.as_array())
        .is_some_and(|arr| arr.iter().any(node_contains_canvas))
}

fn layout_has_canvas(v: &serde_json::Value) -> bool {
    v.get("root").is_some_and(node_contains_canvas)
}

fn layout_has_other(v: &serde_json::Value) -> bool {
    v.get("root")
        .and_then(|r| r.get("children"))
        .and_then(|c| c.as_array())
        .is_some_and(|arr| {
            arr.iter()
                .any(|n| n.get("type").and_then(|t| t.as_str()) != Some("Canvas"))
        })
}

/// Renders the editor for `post`. `layout_json` is the stored layout, if the page has one.
pub fn render_canvas_studio(
    settings: &DaypressSettingsResponse,
    post: &DaypressPostResponse,
    layout_json: Option<&str>,
    pages: serde_json::Value,
    forms: serde_json::Value,
) -> String {
    render_canvas_studio_for_post(
        settings,
        post,
        layout_json,
        pages,
        forms,
        default_rest_base(&post.post_type),
    )
}

/// Renders the editor for `post` with explicit CPT REST base resolution.
pub fn render_canvas_studio_for_post(
    settings: &DaypressSettingsResponse,
    post: &DaypressPostResponse,
    layout_json: Option<&str>,
    pages: serde_json::Value,
    forms: serde_json::Value,
    rest_base: &str,
) -> String {
    let layout = layout_json
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .unwrap_or(serde_json::Value::Null);
    let eff_template =
        crate::templates::public::site_chrome::effective_template(Some(post), layout_json);
    let prev_template = post
        .meta
        .get("_daypress_prev_template")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && *s != "canvas"
                && !crate::templates::public::site_chrome::is_blank_template_name(s)
        })
        .unwrap_or("");
    let editor_mode = if post.editor_mode.trim().is_empty() {
        "blocks"
    } else {
        post.editor_mode.trim()
    };
    let has_block_content = has_meaningful_block_content(&post.content.rendered);
    let has_canvas = layout_has_canvas(&layout);
    let had_other = layout_has_other(&layout);
    let is_daystudio_handoff =
        editor_mode.eq_ignore_ascii_case("daystudio") || (had_other && !has_canvas);
    let is_blocks_handoff =
        !is_daystudio_handoff && editor_mode.eq_ignore_ascii_case("blocks") && has_block_content;
    let is_mixed_legacy = !is_daystudio_handoff && !is_blocks_handoff && has_canvas && had_other;

    let pt_escaped = escape_html(if post.post_type.trim().is_empty() {
        "page"
    } else {
        post.post_type.trim()
    });
    let settings_href = format!(
        "/d-admin/post?post={}&amp;action=edit&amp;post_type={}",
        post.id, pt_escaped
    );
    let banner_html = if is_daystudio_handoff {
        format!(
            r#"<div id="cs-handoff-banner" class="cs-handoff" role="region" aria-label="Editor handoff">
  <div class="cs-ho-card">
    <span class="cs-ho-badge">DayStudio Flow</span>
    <h2>This page is built with DayStudio</h2>
    <p>It uses responsive DayStudio sections. Open it in DayStudio to edit its layout without overwriting existing sections.</p>
    <div class="cs-ho-actions">
      <a class="cs-ho-btn primary" href="/d-admin/builder?post={id}">Open in DayStudio</a>
      <a class="cs-ho-btn" href="{settings_href}">Page Settings</a>
    </div>
    <a class="cs-ho-link" href="/d-admin/canvas">All canvas pages</a>
  </div>
</div>"#,
            id = post.id,
        )
    } else if is_blocks_handoff {
        format!(
            r#"<div id="cs-handoff-banner" class="cs-handoff" role="region" aria-label="Editor handoff">
  <div class="cs-ho-card">
    <span class="cs-ho-badge">Block Editor</span>
    <h2>This page is edited in the Block Editor</h2>
    <p>It already contains Block Editor content. Open it in the Block Editor to edit its content or manage Page Settings.</p>
    <div class="cs-ho-actions">
      <a class="cs-ho-btn primary" href="{settings_href}">Open in Block Editor</a>
      <a class="cs-ho-btn" href="{settings_href}">Page Settings</a>
    </div>
    <a class="cs-ho-link" href="/d-admin/canvas">All canvas pages</a>
  </div>
</div>"#
        )
    } else if is_mixed_legacy {
        format!(
            r#"<div id="cs-mixed-notice" class="cs-mixed-notice" role="status">
  <span>This page also has DayStudio Flow sections above the artboard.</span>
  <a href="/d-admin/builder?post={id}">Open Flow sections in DayStudio</a>
  <button type="button" class="cs-mixed-close" data-dismiss-mixed aria-label="Dismiss notice">&times;</button>
</div>"#,
            id = post.id,
        )
    } else {
        String::new()
    };

    let boot = serde_json::json!({
        "postId": post.id,
        "postType": post.post_type,
        "restBase": rest_base,
        "editorMode": editor_mode,
        "hasBlockContent": has_block_content,
        "title": post.title.rendered,
        "slug": post.slug,
        "status": post.status,
        "link": post.link,
        "nonce": rest_nonce(),
        "initials": admin_initials(),
        "author": crate::auth::current_admin().map(|a| if a.display_name.trim().is_empty() { a.username } else { a.display_name }).unwrap_or_default(),
        "description": post.seo_description,
        "password": post.password,
        "template": eff_template,
        "prevTemplate": prev_template,
        "siteUrl": settings.url,
        "layout": layout,
        "pages": pages,
        "forms": forms,
        "googleFonts": daypress_ast::render::css::GOOGLE_FONT_FAMILIES,
        "transitions": daypress_ast::render::canvas::CANVAS_TRANSITIONS,
    });
    let scripts = [
        script_core::JS_CORE,
        script_render::JS_RENDER,
        script_interact::JS_INTERACT,
        script_inspector::JS_INSPECTOR,
        script_tools::JS_TOOLS,
        script_extras::JS_EXTRAS,
        script_motion::JS_MOTION,
        script_interactions::JS_INTERACTIONS,
        script_dock::JS_DOCK,
        script_toolbar::JS_TOOLBAR,
        script_project::JS_PROJECT,
        script_layers::JS_LAYERS,
        script_pages::JS_PAGES,
        script_guides::JS_GUIDES,
        script_preset_lib::JS_PRESET_LIB,
        script_presets::JS_PRESETS,
        script_notes::JS_NOTES,
        script_preview::JS_PREVIEW,
        script_blocks::JS_BLOCKS,
        script_help::JS_HELP,
        script_keys::JS_KEYS,
    ]
    .concat();
    let title = escape_html(&post.title.rendered);
    let site = escape_html(&settings.title);
    let markup = markup::MARKUP.replace("<!--CS_BANNER_SLOT-->", &banner_html);
    let panels = markup_panels::MARKUP_PANELS.replace("__CS_FULL_SETTINGS_HREF__", &settings_href);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Canvas Studio · {site}</title>
<style>{css}{css_panels}{css_light}{css_more}{css_preview}{css_toolbar}{css_extras}{css_skins}</style>
</head>
<body>
{markup}{panels}
<script>window.__CS_BOOT__ = {boot};</script>
<script>{scripts}</script>
</body>
</html>"#,
        css = styles::CSS,
        css_panels = styles_panels::CSS_PANELS,
        css_light = styles_light::CSS_LIGHT,
        css_more = styles_more::CSS_MORE,
        css_preview = styles_preview::CSS_PREVIEW,
        css_toolbar = styles_toolbar::CSS_TOOLBAR,
        css_extras = styles_extras::CSS_EXTRAS,
        css_skins = daypress_ast::render::canvas::FORM_SKIN_CSS,
        markup = markup,
        panels = panels,
        boot = script_json(&boot),
    )
}
