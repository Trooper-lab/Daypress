use super::background::BackgroundConfig;
use super::border::BorderConfig;
use super::spacing::Spacing;
use super::typography::TypographyConfig;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Comprehensive style specification supporting desktop, tablet, mobile, hover,
/// CSS Grid, Flexbox, Box-Model, transforms, and third-party fallback settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct StyleProperties {
    // -------------------------------------------------------------
    // Nested Canonical AST Style Objects
    // -------------------------------------------------------------
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<Spacing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<Spacing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<TypographyConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<BackgroundConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<BorderConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_css: Option<String>,

    // -------------------------------------------------------------
    // Responsive & Pseudo-State Overrides (R1 / R4)
    // -------------------------------------------------------------
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tablet: Option<Box<StyleProperties>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile: Option<Box<StyleProperties>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover: Option<Box<StyleProperties>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Box<StyleProperties>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<Box<StyleProperties>>,
    /// Viewport width a `tablet` / `mobile` layer starts at when it is not the standard 1024px /
    /// 767px: an imported design's own breakpoint (`"60rem"`, `"900px"`). Only read on layers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breakpoint: Option<String>,

    // -------------------------------------------------------------
    // CSS Grid Layout Controls (R1 / R4)
    // -------------------------------------------------------------
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_template_columns: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_template_rows: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_gap: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_column: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_row: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_auto_flow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify_items: Option<String>,

    // -------------------------------------------------------------
    // Positioning & Box-Model Offsets (R1 / R4)
    // -------------------------------------------------------------
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>, // "static", "relative", "absolute", "fixed", "sticky"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_index: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overflow: Option<String>,

    // -------------------------------------------------------------
    // Sizing & Box Sizing
    // -------------------------------------------------------------
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_height: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_height: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_fit: Option<String>,

    // -------------------------------------------------------------
    // Flexbox Layout Controls
    // -------------------------------------------------------------
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flex_direction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flex_wrap: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify_content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_items: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_self: Option<String>,

    // -------------------------------------------------------------
    // Flat Visual Builder Style Fields
    // -------------------------------------------------------------
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_gradient: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_position: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_repeat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_attachment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_transform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_decoration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_shadow: Option<String>,

    // Flat Spacing & Borders
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding_top: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding_right: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding_bottom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding_left: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_top: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_right: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_bottom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_left: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_radius: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_width: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_top: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_right: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_bottom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_left: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_shadow: Option<String>,

    // Transforms & Visual Effects
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_filter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,

    // Responsive Visibility Toggles
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_desktop: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_tablet: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_mobile: Option<bool>,

    // Utility & Classes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_url: Option<String>,
    #[serde(default, alias = "tag", skip_serializing_if = "Option::is_none")]
    pub html_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub css_classes: Option<String>,
    /// Legacy DayStudio class list key (pre-`css_classes`); merged into `css_classes` at render time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_classes: Option<String>,
    /// `data-*` attributes rendered on the element (hooks for `attr(data-label)` and similar).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_attributes: Option<BTreeMap<String, String>>,
    /// Declarative reveal & scroll-choreography presets compiled to `data-dp-*` attributes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<NodeMotion>,

    // Lossless Raw Settings Fallback (R4)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_settings: Option<HashMap<String, serde_json::Value>>,
}

/// Declarative motion & scroll interaction metadata attached to any `DaypressNode`.
/// Compiled to safe `data-dp-*` HTML attributes and powered by Daypress's conditional `<2 KB` runtime.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct NodeMotion {
    /// Entrance reveal preset: `"fade-up"`, `"word-rise"`, `"letter-rise"`, `"stagger"`, `"draw-svg"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter: Option<String>,
    /// Entrance delay in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u32>,
    /// Entrance duration in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    /// Scroll-driven time/theme slot name (e.g. `"dawn"`, `"morning"`, `"dusk"`, `"night"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_slot: Option<String>,
    /// When `true`, enables continuous `--dp-scroll` (`0..1`) scroll-progress tracking on `:root`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_progress: Option<bool>,
}
