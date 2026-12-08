//! Visual builder lock card and top toolbar builder CTA (`markup/lock_card.rs`).

use crate::templates::utils::escape_html;

pub(super) fn render_top_builder_btn(initial_id: &str, editor_mode: &str) -> String {
    if !initial_id.is_empty() {
        if editor_mode == "canvas" {
            format!(
                r#"<a id="topBuilderBtn" href="/d-admin/canvas?post={}" class="page-title-action">Edit in DayCanvas</a>"#,
                initial_id
            )
        } else if editor_mode == "daystudio" {
            format!(
                r#"<a id="topBuilderBtn" href="/d-admin/builder?post={}" class="page-title-action">Edit with DayStudio</a>"#,
                initial_id
            )
        } else {
            format!(
                r#"<a id="topBuilderBtn" href="/d-admin/builder?post={id}" class="page-title-action">Edit with DayStudio</a><button type="button" id="topCanvasBtn" class="page-title-action" onclick="switchToVisualBuilder('canvas')">Edit with DayCanvas</button>"#,
                id = initial_id
            )
        }
    } else {
        r#"<button type="button" class="page-title-action" id="btnEditVisualBuilder" onclick="switchToVisualBuilder('daystudio')">Edit with DayStudio</button><button type="button" class="page-title-action" id="btnEditCanvasBuilder" onclick="switchToVisualBuilder('canvas')">Edit with DayCanvas</button>"#.to_string()
    }
}

pub(super) fn render_builder_lock_card(
    is_builder_locked: bool,
    initial_id: &str,
    editor_mode: &str,
    type_singular: &str,
) -> String {
    if !is_builder_locked || initial_id.is_empty() {
        return String::new();
    }
    let (builder_name, builder_href, open_label, badge_bg, badge_color, badge_border) =
        if editor_mode == "canvas" {
            (
                "Canvas Studio",
                format!("/d-admin/canvas?post={}", initial_id),
                "Open in Canvas Studio",
                "var(--oxide-wash)",
                "var(--oxide)",
                "var(--oxide)",
            )
        } else {
            (
                "DayStudio",
                format!("/d-admin/builder?post={}", initial_id),
                "Open in DayStudio",
                "var(--press-wash)",
                "var(--press)",
                "var(--press)",
            )
        };
    format!(
        r#"<div id="editorBuilderLockCard" class="day-card" data-editor-mode="{editor_mode}" style="padding: 24px 26px; margin-bottom: 16px; border: 1px solid var(--rule-strong); background: var(--paper-raised);">
            <div style="display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; flex-wrap: wrap;">
                <div style="min-width: 0; flex: 1;">
                    <div style="display: flex; align-items: center; gap: 8px; margin-bottom: 8px;">
                        <span class="badge" style="background: {badge_bg}; color: {badge_color}; border: 1px solid {badge_border}; font-size: 11px; font-weight: 600;">{builder_name}</span>
                        <span style="font-size: 12px; color: var(--ink-muted);">Body owned by visual builder</span>
                    </div>
                    <h2 style="font-size: 16px; font-weight: 600; color: var(--ink); margin: 0 0 6px 0;">This {type_lower} is managed in {builder_name}</h2>
                    <p style="font-size: 13px; color: var(--ink-muted); margin: 0; line-height: 1.5;">
                        Edit the visual layout in <strong>{builder_name}</strong>, or use Page Settings (Template, Header &amp; Footer, SEO, Featured Image, Language, and Status) around this panel without overwriting your layout.
                    </p>
                </div>
                <div style="display: flex; align-items: center; gap: 10px; flex-wrap: wrap;">
                    <a href="{builder_href}" class="btn btn-primary">{open_label}</a>
                    <button type="button" id="btnSwitchToBlocks" class="btn btn-secondary" onclick="confirmSwitchToBlocks()">Switch to Block Editor</button>
                </div>
            </div>
        </div>"#,
        editor_mode = escape_html(editor_mode),
        badge_bg = badge_bg,
        badge_color = badge_color,
        badge_border = badge_border,
        builder_name = builder_name,
        type_lower = escape_html(&type_singular.to_lowercase()),
        builder_href = builder_href,
        open_label = open_label,
    )
}

pub(super) const EDITOR_SCREEN_OPTIONS_PANEL: &str = r#"<div id="editorScreenOptionsPanel" class="day-card" style="display: none; padding: 14px 18px; margin-bottom: 16px; border: 1px solid var(--rule-strong); background: var(--paper-raised);">
            <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 10px; padding-bottom: 8px; border-bottom: 1px solid var(--rule);"><strong style="font-size: 13px; color: var(--ink);">Screen Elements</strong><div style="display: flex; gap: 6px; align-items: center;"><button type="button" class="btn btn-secondary" style="min-height: 26px; padding: 2px 10px; font-size: 12px;" onclick="toggleAllEditorMetaBoxes(true)">Collapse All</button><button type="button" class="btn btn-secondary" style="min-height: 26px; padding: 2px 10px; font-size: 12px;" onclick="toggleAllEditorMetaBoxes(false)">Expand All</button><button type="button" class="btn btn-secondary" style="min-height: 26px; padding: 2px 10px; font-size: 12px;" onclick="resetEditorScreenOptions()">Reset Defaults</button></div></div>
            <div style="margin-bottom: 12px;">
                <div id="editorScreenOptionsCheckboxes" style="display: flex; flex-wrap: wrap; gap: 14px; font-size: 13px;">
                    <label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="status_visibility" checked onchange="onEditorScreenOptionToggle('status_visibility', this.checked)" /> Publish</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="i18n" checked onchange="onEditorScreenOptionToggle('i18n', this.checked)" /> Language &amp; Translations</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="editorial_workflow" checked onchange="onEditorScreenOptionToggle('editorial_workflow', this.checked)" /> Editorial Workflow</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="page_attributes" checked onchange="onEditorScreenOptionToggle('page_attributes', this.checked)" /> Page Attributes</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="header_footer" checked onchange="onEditorScreenOptionToggle('header_footer', this.checked)" /> Header &amp; Footer</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="taxonomies" checked onchange="onEditorScreenOptionToggle('taxonomies', this.checked)" /> Categories &amp; Tags</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="discussion" checked onchange="onEditorScreenOptionToggle('discussion', this.checked)" /> Discussion</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="featured_image" checked onchange="onEditorScreenOptionToggle('featured_image', this.checked)" /> Featured Image</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="revisions" checked onchange="onEditorScreenOptionToggle('revisions', this.checked)" /> Revisions</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="excerpt" checked onchange="onEditorScreenOptionToggle('excerpt', this.checked)" /> Excerpt</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="structured_fields" checked onchange="onEditorScreenOptionToggle('structured_fields', this.checked)" /> Structured Fields</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="acf_settings" checked onchange="onEditorScreenOptionToggle('acf_settings', this.checked)" /> ACF Page Settings</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="custom_fields" checked onchange="onEditorScreenOptionToggle('custom_fields', this.checked)" /> Custom Fields</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="checkbox" class="dp-screen-opt-cb" data-box-id="seo_studio" checked onchange="onEditorScreenOptionToggle('seo_studio', this.checked)" /> SEO &amp; Readability</label>
                </div>
            </div>
            <div style="display: flex; align-items: center; gap: 18px; padding-top: 10px; border-top: 1px solid var(--rule); font-size: 13px;"><strong style="font-size: 13px; color: var(--ink);">Layout:</strong><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="radio" name="editorScreenLayoutCols" id="editorCols1" value="1" onchange="setEditorColumnLayout(1)" /> 1 Column</label><label style="display:inline-flex;align-items:center;gap:6px;cursor:pointer;"><input type="radio" name="editorScreenLayoutCols" id="editorCols2" value="2" checked onchange="setEditorColumnLayout(2)" /> 2 Columns</label></div>
        </div>"#;
