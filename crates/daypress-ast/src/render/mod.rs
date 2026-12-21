pub mod canvas;
pub mod css;
pub mod forms;
pub mod html;
pub mod sanitizer;

pub use css::compile_layout_css;
pub use html::render_node_to_html;
pub use sanitizer::{
    clean_empty_class_artifacts, resolve_semantic_tag, sanitize_editor_html, sanitize_ssr_html,
    strip_editor_classes,
};

use crate::kit::DaystudioKit;
use crate::schema::DaypressLayout;

/// Compiles a complete DaypressLayout into pristine semantic HTML5 for public SSR
/// with optional global styles (`#daypress-kit-css`), optional scoped layout CSS
/// (`#daypress-layout-css`), and a 3-tier zero-leak sanitization pass.
pub fn render_layout_fragment_to_html(
    layout: &DaypressLayout,
    include_kit_css: bool,
    include_layout_css: bool,
) -> String {
    let mut output = String::new();

    // 1. Compile Global Styles Kit CSS
    if include_kit_css {
        if let Some(ref gs) = layout.global_styles {
            if gs.is_object() {
                if let Ok(kit) = serde_json::from_value::<DaystudioKit>(gs.clone()) {
                    output.push_str("<style id=\"daypress-kit-css\">\n");
                    output.push_str(&kit.compile_to_css());
                    output.push_str("</style>\n");
                }
            }
        }
    }

    // 2. Compile Scoped Layout CSS (responsive media queries & hover states)
    if include_layout_css {
        let layout_css = compile_layout_css(layout);
        if !layout_css.is_empty() {
            output.push_str("<style id=\"daypress-layout-css\">\n");
            output.push_str(&layout_css);
            output.push_str("</style>\n");
        }
    }

    // 3. Render HTML node tree
    output.push_str(&render_node_to_html(&layout.root));

    // 4. Final 3-tier SSR sanitization firewall (zero DOM leak guarantee)
    sanitize_ssr_html(&output)
}

/// Compiles a complete DaypressLayout into pristine semantic HTML5 for public SSR
/// with global styles, scoped layout CSS (hover/tablet/mobile media queries), and a 3-tier
/// zero-leak sanitization pass.
pub fn render_layout_to_html(layout: &DaypressLayout) -> String {
    render_layout_fragment_to_html(layout, true, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{DaypressNode, NodeKind, StyleProperties};

    #[test]
    fn fragment_renderer_separates_kit_and_layout_css_while_preserving_full_render() {
        let hover = StyleProperties {
            background_color: Some("#112233".to_string()),
            ..Default::default()
        };
        let layout = DaypressLayout {
            version: 1,
            global_styles: Some(serde_json::json!({})),
            root: DaypressNode {
                id: "root".to_string(),
                kind: NodeKind::Root,
                styles: StyleProperties::default(),
                children: vec![DaypressNode {
                    id: "sec_1".to_string(),
                    kind: NodeKind::Section,
                    styles: StyleProperties {
                        hover: Some(Box::new(hover)),
                        ..Default::default()
                    },
                    children: vec![DaypressNode {
                        id: "h_1".to_string(),
                        kind: NodeKind::Heading {
                            text: "Hello".to_string(),
                            level: 1,
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    }],
                }],
            },
        };

        let full = render_layout_to_html(&layout);
        assert!(full.contains("id=\"daypress-kit-css\""));
        assert!(full.contains("id=\"daypress-layout-css\""));
        assert!(full.contains("<h1 id=\"h_1\""));

        let body_only = render_layout_fragment_to_html(&layout, false, false);
        assert!(!body_only.contains("daypress-kit-css"));
        assert!(!body_only.contains("daypress-layout-css"));
        assert!(body_only.contains("<h1 id=\"h_1\""));

        let layout_css_only = render_layout_fragment_to_html(&layout, false, true);
        assert!(!layout_css_only.contains("daypress-kit-css"));
        assert!(layout_css_only.contains("id=\"daypress-layout-css\""));
    }

    #[test]
    fn declarative_motion_compiles_to_safe_data_dp_attributes() {
        use crate::schema::NodeMotion;
        let layout = DaypressLayout {
            version: 1,
            global_styles: None,
            root: DaypressNode {
                id: "root".to_string(),
                kind: NodeKind::Root,
                styles: StyleProperties::default(),
                children: vec![DaypressNode {
                    id: "hero_sec".to_string(),
                    kind: NodeKind::Section,
                    styles: StyleProperties {
                        motion: Some(NodeMotion {
                            enter: Some("word-rise".to_string()),
                            delay_ms: Some(120),
                            duration_ms: Some(900),
                            scroll_slot: Some("dawn".to_string()),
                            scroll_progress: Some(true),
                        }),
                        ..Default::default()
                    },
                    children: vec![],
                }],
            },
        };
        let html = render_layout_fragment_to_html(&layout, false, false);
        assert!(html.contains("data-dp-enter=\"word-rise\""));
        assert!(html.contains("data-dp-delay=\"120\""));
        assert!(html.contains("data-dp-duration=\"900\""));
        assert!(html.contains("data-dp-scroll-slot=\"dawn\""));
        assert!(html.contains("data-dp-scroll-progress=\"1\""));
    }
}
