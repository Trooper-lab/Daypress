use daypress_ast::schema::items::PriceFeatureItem;
use daypress_ast::{
    compile_layout_css, extract_legacy_root_page_template, layout_to_gutenberg_blocks,
    render_layout_to_html, transpile_gutenberg_content, DaypressLayout, DaypressNode, NodeKind,
    StyleProperties,
};
use std::collections::BTreeMap;

#[test]
fn test_layout_to_gutenberg_blocks_flattens_daystudio_flow_tree_without_leaks() {
    let mut dirty_attrs = BTreeMap::new();
    dirty_attrs.insert("contenteditable".to_string(), "true".to_string());
    dirty_attrs.insert("draggable".to_string(), "true".to_string());

    let layout = DaypressLayout {
        version: 1,
        root: DaypressNode {
            id: "root".to_string(),
            kind: NodeKind::Root,
            styles: StyleProperties::default(),
            children: vec![DaypressNode {
                id: "sec_hero".to_string(),
                kind: NodeKind::Section,
                styles: StyleProperties {
                    css_classes: Some("daystudio-section elementor-grid-handle".to_string()),
                    ..Default::default()
                },
                children: vec![
                    DaypressNode {
                        id: "h1_main".to_string(),
                        kind: NodeKind::Heading {
                            text: "Modern Rust CMS".to_string(),
                            level: 2,
                        },
                        styles: StyleProperties {
                            data_attributes: Some(dirty_attrs.clone()),
                            ..Default::default()
                        },
                        children: vec![],
                    },
                    DaypressNode {
                        id: "txt_intro".to_string(),
                        kind: NodeKind::Text {
                            content_html: r#"<p contenteditable="true" class="daystudio-editable">Sub-millisecond SSR rendering.</p>"#.to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "img_banner".to_string(),
                        kind: NodeKind::Image {
                            src: "/uploads/hero.webp".to_string(),
                            alt: "Hero Banner".to_string(),
                            width: Some(1200),
                            height: Some(630),
                            link: Some("https://example.com/details".to_string()),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "btn_cta".to_string(),
                        kind: NodeKind::Button {
                            text: "Get Started".to_string(),
                            url: "/signup/".to_string(),
                            target: "_blank".to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "grid_cols".to_string(),
                        kind: NodeKind::Grid {
                            columns: 2,
                            gap: 24,
                        },
                        styles: StyleProperties::default(),
                        children: vec![
                            DaypressNode {
                                id: "col_left".to_string(),
                                kind: NodeKind::Column,
                                styles: StyleProperties::default(),
                                children: vec![DaypressNode {
                                    id: "col_left_txt".to_string(),
                                    kind: NodeKind::Text {
                                        content_html: "Left column copy".to_string(),
                                    },
                                    styles: StyleProperties::default(),
                                    children: vec![],
                                }],
                            },
                            DaypressNode {
                                id: "col_right".to_string(),
                                kind: NodeKind::Column,
                                styles: StyleProperties::default(),
                                children: vec![DaypressNode {
                                    id: "col_right_txt".to_string(),
                                    kind: NodeKind::Text {
                                        content_html: "Right column copy".to_string(),
                                    },
                                    styles: StyleProperties::default(),
                                    children: vec![],
                                }],
                            },
                        ],
                    },
                    DaypressNode {
                        id: "sp_1".to_string(),
                        kind: NodeKind::Spacer { height: 48 },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "div_1".to_string(),
                        kind: NodeKind::Divider {
                            style: "solid".to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "vid_1".to_string(),
                        kind: NodeKind::Video {
                            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
                            autoplay: false,
                            muted: false,
                            loop_video: false,
                            aspect_ratio: "16:9".to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "vid_evil".to_string(),
                        kind: NodeKind::Video {
                            url: "https://example.com/watch?v=1--><!--bad".to_string(),
                            autoplay: false,
                            muted: false,
                            loop_video: false,
                            aspect_ratio: "16:9".to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "txt_picture".to_string(),
                        kind: NodeKind::Text {
                            content_html: "<p><picture><img src=\"/uploads/pic.webp\" alt=\"Pic\"/></picture></p>".to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "txt_pre".to_string(),
                        kind: NodeKind::Text {
                            content_html: "<pre>fn main() {}</pre>".to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "price_1".to_string(),
                        kind: NodeKind::PriceCard {
                            title: "Pro Plan".to_string(),
                            subtitle: None,
                            currency: Some("$".to_string()),
                            price: "49".to_string(),
                            original_price: None,
                            period: Some("/mo".to_string()),
                            badge: None,
                            featured: true,
                            features: vec![PriceFeatureItem {
                                text: "Unlimited sites".to_string(),
                                included: true,
                                icon: None,
                            }],
                            button_text: "Choose Pro".to_string(),
                            button_url: "/pro/".to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                ],
            }],
        },
        global_styles: None,
    };

    let blocks = layout_to_gutenberg_blocks(&layout);
    assert!(!blocks.trim().is_empty());

    // Canonical Gutenberg block wrappers
    assert!(blocks.contains(r#"<!-- wp:heading {"level":2} -->"#));
    assert!(blocks.contains("<h2 class=\"wp-block-heading\">Modern Rust CMS</h2>"));
    assert!(blocks.contains("<!-- wp:paragraph -->"));
    assert!(blocks.contains("Sub-millisecond SSR rendering."));
    assert!(blocks.contains("<!-- wp:image -->"));
    assert!(blocks.contains(r#"src="/uploads/hero.webp""#));
    assert!(blocks.contains(r#"alt="Hero Banner""#));
    assert!(blocks.contains(r#"width="1200" height="630""#));
    assert!(blocks.contains("<!-- wp:buttons -->"));
    assert!(blocks.contains("<!-- wp:button -->"));
    assert!(blocks.contains(r#"href="/signup/""#));
    assert!(blocks.contains("Get Started"));
    assert!(blocks.contains("<!-- wp:columns -->"));
    assert!(blocks.contains("<!-- wp:column -->"));
    assert!(blocks.contains("Left column copy"));
    assert!(blocks.contains("Right column copy"));
    assert!(blocks.contains(r#"<!-- wp:spacer {"height":"48px"} -->"#));
    assert!(blocks.contains("<!-- wp:separator -->"));
    assert!(blocks.contains("<!-- wp:embed"));
    assert!(blocks.contains("\\u003e"));
    assert!(!blocks.contains("{\"url\":\"https://example.com/watch?v=1-->"));
    assert!(blocks.contains("<picture><img src=\"/uploads/pic.webp\" alt=\"Pic\"/></picture>"));
    assert!(blocks.contains("<!-- wp:html -->\n<pre>fn main() {}</pre>\n<!-- /wp:html -->"));
    assert!(blocks.contains("<!-- wp:html -->"));
    assert!(blocks.contains("Pro Plan"));

    // Zero editor chrome leaks
    assert!(!blocks.contains("contenteditable"));
    assert!(!blocks.contains("draggable"));
    assert!(!blocks.contains("daystudio-"));
    assert!(!blocks.contains("elementor-grid-handle"));

    // Round-trip back through Gutenberg parser without losing content
    let reparsed = transpile_gutenberg_content(&blocks).expect("transpile flattened blocks");
    assert_eq!(reparsed.root.id, "gutenberg_root");
    let rerendered = render_layout_to_html(&reparsed);
    assert!(rerendered.contains("Modern Rust CMS"));
    assert!(rerendered.contains("Sub-millisecond SSR rendering."));
    assert!(rerendered.contains("/uploads/hero.webp"));
    assert!(rerendered.contains("Get Started"));
}

#[test]
fn test_layout_to_gutenberg_blocks_sorts_canvas_children_by_reading_order_and_strips_pins() {
    let mut canvas_attrs = BTreeMap::new();
    canvas_attrs.insert("data-cs-node".to_string(), "badge_9".to_string());
    canvas_attrs.insert("data-keep".to_string(), "yes".to_string());

    let layout = DaypressLayout {
        version: 1,
        root: DaypressNode {
            id: "root".to_string(),
            kind: NodeKind::Root,
            styles: StyleProperties::default(),
            children: vec![DaypressNode {
                id: "canvas_1".to_string(),
                kind: NodeKind::Canvas {
                    design_width: 1200,
                    mobile_stack: true,
                    transition: "fade".to_string(),
                },
                styles: StyleProperties {
                    height: Some("720px".to_string()),
                    background_color: Some("#faf8f5".to_string()),
                    ..Default::default()
                },
                children: vec![
                    DaypressNode {
                        id: "c_bottom".to_string(),
                        kind: NodeKind::Text {
                            content_html: "<p>Fourth visually (row 3)</p>".to_string(),
                        },
                        styles: StyleProperties {
                            position: Some("absolute".to_string()),
                            top: Some("320px".to_string()),
                            left: Some("40px".to_string()),
                            ..Default::default()
                        },
                        children: vec![],
                    },
                    DaypressNode {
                        id: "c_unpositioned".to_string(),
                        kind: NodeKind::Text {
                            content_html: "<p>Fifth visually (unpositioned fallback)</p>"
                                .to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "c_top".to_string(),
                        kind: NodeKind::Heading {
                            text: "First visually (top header)".to_string(),
                            level: 1,
                        },
                        styles: StyleProperties {
                            position: Some("absolute".to_string()),
                            top: Some("40px".to_string()),
                            left: Some("80px".to_string()),
                            ..Default::default()
                        },
                        children: vec![],
                    },
                    DaypressNode {
                        id: "c_mid_right".to_string(),
                        kind: NodeKind::Button {
                            text: "Third visually (mid-right)".to_string(),
                            url: "/mid-right/".to_string(),
                            target: "_self".to_string(),
                        },
                        styles: StyleProperties {
                            position: Some("absolute".to_string()),
                            top: Some("160px".to_string()),
                            left: Some("420px".to_string()),
                            ..Default::default()
                        },
                        children: vec![],
                    },
                    DaypressNode {
                        id: "c_mid_left".to_string(),
                        kind: NodeKind::Text {
                            content_html: "<p>Second visually (mid-left)</p>".to_string(),
                        },
                        styles: StyleProperties {
                            position: Some("absolute".to_string()),
                            top: Some("160px".to_string()),
                            left: Some("40px".to_string()),
                            ..Default::default()
                        },
                        children: vec![],
                    },
                    DaypressNode {
                        id: "c_nested_box".to_string(),
                        kind: NodeKind::Container,
                        styles: StyleProperties {
                            position: Some("absolute".to_string()),
                            top: Some("520px".to_string()),
                            left: Some("60px".to_string()),
                            ..Default::default()
                        },
                        children: vec![DaypressNode {
                            id: "c_nested_widget".to_string(),
                            kind: NodeKind::CustomHtml {
                                raw: r#"<div class="nested-card">Nested Canvas Container</div>"#.to_string(),
                            },
                            styles: StyleProperties {
                                position: Some("absolute".to_string()),
                                top: Some("10px".to_string()),
                                left: Some("10px".to_string()),
                                data_attributes: Some(canvas_attrs.clone()),
                                ..Default::default()
                            },
                            children: vec![],
                        }],
                    },
                    DaypressNode {
                        id: "c_badge_widget".to_string(),
                        kind: NodeKind::CustomHtml {
                            raw: r#"<span contenteditable="true" class="daystudio-badge">Canvas Custom Chip</span>"#.to_string(),
                        },
                        styles: StyleProperties {
                            position: Some("absolute".to_string()),
                            top: Some("460px".to_string()),
                            left: Some("60px".to_string()),
                            data_attributes: Some(canvas_attrs),
                            ..Default::default()
                        },
                        children: vec![],
                    },
                ],
            }],
        },
        global_styles: None,
    };

    let blocks = layout_to_gutenberg_blocks(&layout);

    let p1 = blocks.find("First visually (top header)").expect("item 1");
    let p2 = blocks.find("Second visually (mid-left)").expect("item 2");
    let p3 = blocks.find("Third visually (mid-right)").expect("item 3");
    let p4 = blocks.find("Fourth visually (row 3)").expect("item 4");
    let p5 = blocks.find("Canvas Custom Chip").expect("item 5");
    let p_nested = blocks
        .find("Nested Canvas Container")
        .expect("nested container item");
    let p6 = blocks
        .find("Fifth visually (unpositioned fallback)")
        .expect("item 6");

    assert!(p1 < p2 && p2 < p3 && p3 < p4 && p4 < p5 && p5 < p_nested && p_nested < p6);
    assert!(!blocks.contains("data-cs-node"));
    assert!(!blocks.contains("position: absolute"));
    assert!(!blocks.contains("contenteditable"));
    assert!(!blocks.contains("daystudio-badge"));

    // Verify Canvas node still renders & compiles CSS natively in Daypress AST
    let canvas_html = render_layout_to_html(&layout);
    let canvas_css = compile_layout_css(&layout);
    assert!(canvas_html.contains("First visually (top header)"));
    assert!(canvas_html.contains("cqw"));
    assert!(canvas_css.contains("@media (max-width: 767px)"));
}

#[test]
fn test_extract_legacy_root_page_template_preserves_layout_deserialization() {
    assert_eq!(extract_legacy_root_page_template(None), None);
    assert_eq!(extract_legacy_root_page_template(Some("")), None);
    assert_eq!(extract_legacy_root_page_template(Some("   ")), None);
    assert_eq!(extract_legacy_root_page_template(Some("{not json")), None);

    let no_data_json = r#"{
        "version": 1,
        "root": {
            "id": "root",
            "type": "Root",
            "styles": {},
            "children": []
        }
    }"#;
    assert_eq!(extract_legacy_root_page_template(Some(no_data_json)), None);

    let empty_tpl_json = r#"{
        "version": 1,
        "root": {
            "id": "root",
            "type": "Root",
            "data": { "page_template": "   " },
            "styles": {},
            "children": []
        }
    }"#;
    assert_eq!(
        extract_legacy_root_page_template(Some(empty_tpl_json)),
        None
    );

    for (raw_tpl, expected) in [
        ("canvas", "canvas"),
        ("boxed", "boxed"),
        ("  editorial  ", "editorial"),
    ] {
        let legacy_json = format!(
            r#"{{
                "version": 1,
                "root": {{
                    "id": "root",
                    "type": "Root",
                    "data": {{
                        "page_template": "{raw_tpl}",
                        "seo_title": "Legacy SEO Title"
                    }},
                    "styles": {{}},
                    "children": [
                        {{
                            "id": "sec_1",
                            "type": "Section",
                            "styles": {{ "padding_top": "32px" }},
                            "children": [
                                {{
                                    "id": "h_1",
                                    "type": "Heading",
                                    "data": {{ "text": "Legacy Heading", "level": 1 }},
                                    "styles": {{}}
                                }}
                            ]
                        }}
                    ]
                }}
            }}"#
        );

        assert_eq!(
            extract_legacy_root_page_template(Some(&legacy_json)).as_deref(),
            Some(expected)
        );

        // Must deserialize cleanly into DaypressLayout without breaking DaypressNode
        let parsed: DaypressLayout = serde_json::from_str(&legacy_json)
            .expect("DaypressLayout should deserialize legacy root.data JSON");
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.root.kind, NodeKind::Root);
        assert_eq!(parsed.root.children.len(), 1);
        let html = render_layout_to_html(&parsed);
        assert!(html.contains("Legacy Heading"));
    }
}
