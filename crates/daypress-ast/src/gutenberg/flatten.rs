use crate::render::sanitizer::escape_attr;
use crate::render::{render_node_to_html, sanitize_ssr_html};
use crate::schema::{DaypressLayout, DaypressNode, NodeKind};
use crate::url_utils::{sanitize_media_url, sanitize_safe_url};

/// Flattens a DayStudio or Canvas `DaypressLayout` AST into canonical WordPress Gutenberg
/// block markup (`<!-- wp:... -->`) suitable for `/d-admin/post` and `transpile_gutenberg_content`.
pub fn layout_to_gutenberg_blocks(layout: &DaypressLayout) -> String {
    let mut blocks: Vec<String> = Vec::new();
    flatten_node(&layout.root, &mut blocks, false);
    blocks.join("\n\n")
}

fn parse_px(raw: Option<&str>) -> Option<f32> {
    let s = raw?.trim();
    let num = s.strip_suffix("px").unwrap_or(s).trim();
    num.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn canvas_reading_order_indices(children: &[DaypressNode]) -> Vec<usize> {
    let mut indexed: Vec<(usize, u8, f32, f32)> = children
        .iter()
        .enumerate()
        .map(|(idx, child)| {
            let top = parse_px(child.styles.top.as_deref());
            let left = parse_px(child.styles.left.as_deref());
            let unpositioned = if top.is_some() || left.is_some() {
                0u8
            } else {
                1u8
            };
            (idx, unpositioned, top.unwrap_or(0.0), left.unwrap_or(0.0))
        })
        .collect();

    indexed.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| a.2.total_cmp(&b.2))
            .then_with(|| a.3.total_cmp(&b.3))
            .then_with(|| a.0.cmp(&b.0))
    });

    indexed.into_iter().map(|(idx, _, _, _)| idx).collect()
}

fn is_column_child(node: &DaypressNode) -> bool {
    matches!(
        node.kind,
        NodeKind::Column | NodeKind::Flex { basis: Some(_), .. }
    )
}

fn is_multicolumn_container(node: &DaypressNode) -> bool {
    if matches!(node.kind, NodeKind::Column) || node.children.len() <= 1 {
        return false;
    }
    match &node.kind {
        NodeKind::Grid { columns, .. } if *columns > 1 => true,
        NodeKind::Section | NodeKind::Container | NodeKind::Flex { .. } | NodeKind::Grid { .. } => {
            node.children.iter().all(is_column_child)
        }
        _ => false,
    }
}

fn count_html_tag_opens(lower: &str, tag: &str) -> usize {
    let needle = format!("<{tag}");
    let bytes = lower.as_bytes();
    let mut count = 0usize;
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find(&needle) {
        let after = pos + rel + needle.len();
        if after == bytes.len()
            || bytes[after].is_ascii_whitespace()
            || matches!(bytes[after], b'>' | b'/')
        {
            count += 1;
        }
        pos = after;
    }
    count
}

fn strip_html_block_tags_check(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    for tag in [
        "div",
        "section",
        "article",
        "aside",
        "header",
        "footer",
        "nav",
        "main",
        "table",
        "ul",
        "ol",
        "blockquote",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "pre",
        "figure",
        "form",
        "iframe",
        "style",
        "script",
    ] {
        if count_html_tag_opens(&lower, tag) > 0 {
            return true;
        }
    }
    count_html_tag_opens(&lower, "p") > 1
}

fn strip_outer_html_comments(mut s: &str) -> &str {
    loop {
        s = s.trim();
        if let Some(after_open) = s.strip_prefix("<!--") {
            if let Some(end_idx) = after_open.find("-->") {
                s = &after_open[end_idx + 3..];
                continue;
            }
        }
        if let Some(without_close) = s.strip_suffix("-->") {
            if let Some(start_idx) = without_close.rfind("<!--") {
                let candidate = &s[..start_idx];
                if !without_close[start_idx + 4..].contains("<!--") {
                    s = candidate;
                    continue;
                }
            }
        }
        break;
    }
    s.trim()
}

fn is_single_paragraph_element(html: &str) -> bool {
    let trimmed = strip_outer_html_comments(html);
    let lower = trimmed.to_ascii_lowercase();
    let starts_p = lower.starts_with("<p>")
        || lower.starts_with("<p ")
        || lower.starts_with("<p\t")
        || lower.starts_with("<p\n");
    starts_p
        && lower.ends_with("</p>")
        && count_html_tag_opens(&lower, "p") == 1
        && lower.matches("</p>").count() == 1
}

fn flatten_node(node: &DaypressNode, out: &mut Vec<String>, from_canvas: bool) {
    match &node.kind {
        NodeKind::Root => {
            for child in &node.children {
                flatten_node(child, out, false);
            }
        }
        NodeKind::Canvas { .. } => {
            for idx in canvas_reading_order_indices(&node.children) {
                if let Some(child) = node.children.get(idx) {
                    flatten_node(child, out, true);
                }
            }
        }
        NodeKind::Section
        | NodeKind::Container
        | NodeKind::Flex { .. }
        | NodeKind::Grid { .. }
        | NodeKind::Column => {
            if is_multicolumn_container(node) {
                let mut col_blocks = Vec::new();
                for child in &node.children {
                    let mut inner = Vec::new();
                    if matches!(child.kind, NodeKind::Column | NodeKind::Flex { .. }) {
                        for grandchild in &child.children {
                            flatten_node(grandchild, &mut inner, from_canvas);
                        }
                    } else {
                        flatten_node(child, &mut inner, from_canvas);
                    }
                    let inner_joined = inner.join("\n\n");
                    col_blocks.push(format!(
                        "<!-- wp:column -->\n<div class=\"wp-block-column\">{}</div>\n<!-- /wp:column -->",
                        if inner_joined.is_empty() {
                            String::new()
                        } else {
                            format!("\n{}\n", inner_joined)
                        }
                    ));
                }
                if !col_blocks.is_empty() {
                    out.push(format!(
                        "<!-- wp:columns -->\n<div class=\"wp-block-columns\">\n{}\n</div>\n<!-- /wp:columns -->",
                        col_blocks.join("\n")
                    ));
                }
            } else {
                for child in &node.children {
                    flatten_node(child, out, from_canvas);
                }
            }
        }
        NodeKind::Heading { text, level } => {
            let lvl = (*level).clamp(1, 6);
            let clean = sanitize_ssr_html(text);
            let trimmed = clean.trim();
            if !trimmed.is_empty() {
                out.push(format!(
                    "<!-- wp:heading {{\"level\":{lvl}}} -->\n<h{lvl} class=\"wp-block-heading\">{trimmed}</h{lvl}>\n<!-- /wp:heading -->"
                ));
            }
        }
        NodeKind::Text { content_html } => {
            let clean = sanitize_ssr_html(content_html);
            let trimmed = clean.trim();
            if trimmed.is_empty() {
                return;
            }
            if strip_html_block_tags_check(trimmed) {
                out.push(format!(
                    "<!-- wp:html -->\n{trimmed}\n<!-- /wp:html -->"
                ));
            } else {
                let comment_trimmed = strip_outer_html_comments(trimmed);
                if is_single_paragraph_element(comment_trimmed) {
                    out.push(format!(
                        "<!-- wp:paragraph -->\n{comment_trimmed}\n<!-- /wp:paragraph -->"
                    ));
                } else {
                    out.push(format!(
                        "<!-- wp:paragraph -->\n<p>{trimmed}</p>\n<!-- /wp:paragraph -->"
                    ));
                }
            }
        }
        NodeKind::Image {
            src,
            alt,
            width,
            height,
            link,
        } => {
            let safe_src = sanitize_media_url(src);
            if safe_src.trim().is_empty() && alt.trim().is_empty() {
                return;
            }
            let dim_attrs = match (width, height) {
                (Some(w), Some(h)) => format!(" width=\"{}\" height=\"{}\"", w, h),
                (Some(w), None) => format!(" width=\"{}\"", w),
                (None, Some(h)) => format!(" height=\"{}\"", h),
                _ => String::new(),
            };
            let img_tag = format!(
                "<img src=\"{}\" alt=\"{}\"{}/>",
                escape_attr(safe_src.trim()),
                escape_attr(alt),
                dim_attrs
            );
            let inner = match link.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(href) => {
                    let safe_href = sanitize_safe_url(href);
                    format!("<a href=\"{}\">{}</a>", escape_attr(&safe_href), img_tag)
                }
                None => img_tag,
            };
            out.push(format!(
                "<!-- wp:image -->\n<figure class=\"wp-block-image\">{inner}</figure>\n<!-- /wp:image -->"
            ));
        }
        NodeKind::Button { text, url, target } => {
            let clean_text = sanitize_ssr_html(text);
            let trimmed_text = clean_text.trim();
            if trimmed_text.is_empty() {
                return;
            }
            let safe_url = sanitize_safe_url(url);
            let target_attr = if target.trim() == "_blank" {
                " target=\"_blank\" rel=\"noopener noreferrer\""
            } else {
                ""
            };
            out.push(format!(
                "<!-- wp:buttons -->\n<div class=\"wp-block-buttons\"><!-- wp:button --><div class=\"wp-block-button\"><a class=\"wp-block-button__link wp-element-button\" href=\"{}\"{}>{}</a></div><!-- /wp:button --></div>\n<!-- /wp:buttons -->",
                escape_attr(&safe_url),
                target_attr,
                trimmed_text
            ));
        }
        NodeKind::Video { url, .. } => {
            let safe_url = sanitize_safe_url(url);
            if safe_url.trim().is_empty() {
                return;
            }
            let attrs = serde_json::json!({ "url": safe_url })
                .to_string()
                .replace('<', "\\u003c")
                .replace('>', "\\u003e");
            out.push(format!(
                "<!-- wp:embed {attrs} -->\n<figure class=\"wp-block-embed\"><div class=\"wp-block-embed__wrapper\">{}</div></figure>\n<!-- /wp:embed -->",
                escape_attr(&safe_url)
            ));
        }
        NodeKind::Spacer { height } => {
            out.push(format!(
                "<!-- wp:spacer {{\"height\":\"{height}px\"}} -->\n<div style=\"height:{height}px\" aria-hidden=\"true\" class=\"wp-block-spacer\"></div>\n<!-- /wp:spacer -->"
            ));
        }
        NodeKind::Divider { .. } => {
            out.push(
                "<!-- wp:separator -->\n<hr class=\"wp-block-separator has-alpha-channel-opacity\"/>\n<!-- /wp:separator -->"
                    .to_string(),
            );
        }
        _ => {
            let rendered = if from_canvas {
                let mut flow_node = node.clone();
                flow_node.styles.position = None;
                flow_node.styles.top = None;
                flow_node.styles.left = None;
                flow_node.styles.right = None;
                flow_node.styles.bottom = None;
                if let Some(ref mut attrs) = flow_node.styles.data_attributes {
                    attrs.retain(|k, _| !k.starts_with("data-cs-"));
                }
                sanitize_ssr_html(&render_node_to_html(&flow_node))
            } else {
                sanitize_ssr_html(&render_node_to_html(node))
            };
            let trimmed = rendered.trim();
            if !trimmed.is_empty() {
                out.push(format!(
                    "<!-- wp:html -->\n{trimmed}\n<!-- /wp:html -->"
                ));
            }
        }
    }
}
