//! DayStudio 2026 Visual Builder Client Scripts (`scripts/mod.rs`).
//!
//! Subdivided into focused single-responsibility JavaScript modules strictly <= 400 lines,
//! concatenated once into a static string via `OnceLock`.

pub mod api_client;
pub mod audit_linter;
pub mod canvas_drag;
pub mod canvas_overlays;
pub mod canvas_pro_collection_inspector;
pub mod canvas_pro_commercial;
pub mod canvas_pro_dynamic;
pub mod canvas_pro_dynamic_render;
pub mod canvas_pro_interactive;
pub mod canvas_pro_megamenu_inspector;
pub mod canvas_pro_symbols_actions;
pub mod canvas_pro_symbols_drawer;
pub mod canvas_pro_widgets;
pub mod canvas_render;
pub mod canvas_selection;
pub mod command_palette;
pub mod core_state;
pub mod css_drawer;
pub mod drawers;
pub mod form_picker;
pub mod icon_picker;
pub mod inspector_box_model;
pub mod inspector_content;
pub mod inspector_controls;
pub mod inspector_core;
pub mod inspector_effects;
pub mod inspector_layout;
pub mod inspector_page_settings;
pub mod inspector_page_slots;
pub mod inspector_styles;
pub mod media_picker;
pub mod modals;
pub mod navigator;
pub mod navigator_context_menu;
pub mod palette_defaults;
pub mod style_engine;
pub mod theme_drawer;
pub mod tokens_drawer;
pub mod topbar;
pub mod topbar_switcher;

use std::sync::OnceLock;

/// Returns the complete DayStudio 2026 Visual Builder client JavaScript bundle.
pub fn get_scripts() -> &'static str {
    static BUNDLE: OnceLock<String> = OnceLock::new();
    BUNDLE.get_or_init(|| {
        [
            style_engine::JS_STYLE_ENGINE,
            core_state::JS_CORE_STATE,
            api_client::JS_API_CLIENT,
            icon_picker::JS_ICON_PICKER,
            form_picker::JS_FORM_PICKER,
            media_picker::JS_MEDIA_PICKER,
            topbar::JS_TOPBAR,
            topbar_switcher::JS_TOPBAR_SWITCHER,
            canvas_render::JS_CANVAS_RENDER,
            canvas_pro_commercial::JS_CANVAS_PRO_COMMERCIAL,
            canvas_pro_interactive::JS_CANVAS_PRO_INTERACTIVE,
            canvas_pro_dynamic_render::JS_CANVAS_PRO_DYNAMIC_RENDER,
            canvas_pro_symbols_actions::JS_CANVAS_PRO_SYMBOLS_ACTIONS,
            canvas_pro_symbols_drawer::JS_CANVAS_PRO_SYMBOLS_DRAWER,
            canvas_pro_megamenu_inspector::JS_CANVAS_PRO_MEGAMENU_INSPECTOR,
            canvas_pro_collection_inspector::JS_CANVAS_PRO_COLLECTION_INSPECTOR,
            canvas_pro_dynamic::JS_CANVAS_PRO_DYNAMIC,
            canvas_pro_widgets::JS_CANVAS_PRO_WIDGETS,
            canvas_selection::JS_CANVAS_SELECTION,
            canvas_overlays::JS_CANVAS_OVERLAYS,
            canvas_drag::JS_CANVAS_DRAG,
            navigator::JS_NAVIGATOR,
            navigator_context_menu::JS_NAVIGATOR_CONTEXT_MENU,
            palette_defaults::JS_PALETTE_DEFAULTS,
            tokens_drawer::JS_TOKENS_DRAWER,
            css_drawer::JS_CSS_DRAWER,
            drawers::JS_DRAWERS,
            audit_linter::JS_AUDIT_LINTER,
            theme_drawer::JS_THEME_DRAWER,
            command_palette::JS_COMMAND_PALETTE,
            inspector_core::JS_INSPECTOR_CORE,
            inspector_page_settings::JS_INSPECTOR_PAGE_SETTINGS,
            inspector_page_slots::JS_INSPECTOR_PAGE_SLOTS,
            inspector_controls::JS_INSPECTOR_CONTROLS,
            inspector_box_model::JS_INSPECTOR_BOX_MODEL,
            inspector_layout::JS_INSPECTOR_LAYOUT,
            inspector_styles::JS_INSPECTOR_STYLES,
            inspector_effects::JS_INSPECTOR_EFFECTS,
            inspector_content::JS_INSPECTOR_CONTENT,
            modals::JS_MODALS,
        ]
        .concat()
    })
}
