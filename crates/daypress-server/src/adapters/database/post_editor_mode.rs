//! Per-page editor ownership inference, persistence, and `to-blocks` conversion
//! (`adapters/database/post_editor_mode.rs`).

use super::Database;
use chrono::Utc;
use rusqlite::{params, Connection, Result};

/// Recursively checks whether a parsed layout JSON value contains any `Canvas` node.
pub fn layout_json_contains_canvas(val: &serde_json::Value) -> bool {
    fn visit(node: &serde_json::Value) -> bool {
        if node.get("type").and_then(|v| v.as_str()) == Some("Canvas") {
            return true;
        }
        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
            for child in children {
                if visit(child) {
                    return true;
                }
            }
        }
        false
    }

    if let Some(root) = val.get("root") {
        visit(root)
    } else {
        visit(val)
    }
}

/// Auto-infers the owning editor mode (`"blocks" | "daystudio" | "canvas"`) when
/// `_daypress_editor_mode` postmeta is absent (`v1.0.6` and legacy imported rows).
pub fn infer_editor_mode(
    layout_json: Option<&str>,
    post_content: &str,
    has_legacy_builder_meta: bool,
) -> &'static str {
    let parsed = layout_json
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());

    let Some(val) = parsed else {
        return "blocks";
    };

    if layout_json_contains_canvas(&val) {
        return "canvas";
    }

    let Some(root) = val.get("root").and_then(|v| v.as_object()) else {
        return "blocks";
    };

    let root_id = root.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let root_type = root.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let children = root
        .get("children")
        .and_then(|v| v.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[]);

    let is_empty_container =
        children.is_empty() && matches!(root_type, "" | "Root" | "Section" | "Container");

    if is_empty_container {
        return "blocks";
    }

    if root_id == "gutenberg_root"
        || (post_content.contains("<!-- wp:") && !has_legacy_builder_meta)
    {
        return "blocks";
    }

    let all_custom_html = if children.is_empty() {
        root_type == "CustomHtml"
    } else if root_type == "Root" {
        children
            .iter()
            .all(|c| c.get("type").and_then(|v| v.as_str()) == Some("CustomHtml"))
    } else {
        children.iter().all(|c| {
            c.get("type").and_then(|v| v.as_str()) == Some("CustomHtml")
                && c.get("id")
                    .and_then(|v| v.as_str())
                    .is_some_and(|id| id.starts_with("acf_sec_"))
        })
    };

    if all_custom_html && !has_legacy_builder_meta {
        return "blocks";
    }

    "daystudio"
}

impl Database {
    pub(crate) fn upsert_editor_mode_with_conn(
        conn: &Connection,
        post_id: i64,
        mode: &str,
    ) -> Result<()> {
        let norm = crate::models::normalize_editor_mode(mode).unwrap_or("blocks");
        conn.execute(
            "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = '_daypress_editor_mode'",
            params![post_id],
        )?;
        conn.execute(
            "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_daypress_editor_mode', ?2)",
            params![post_id, norm],
        )?;
        Ok(())
    }

    pub(crate) fn has_legacy_builder_meta_with_conn(conn: &Connection, post_id: i64) -> bool {
        conn.query_row(
            r#"SELECT COUNT(*) FROM postmeta
               WHERE post_id = ?1 AND (
                   (meta_key = '_elementor_data' AND TRIM(COALESCE(meta_value, '')) NOT IN ('', '[]'))
                   OR (meta_key = '_elementor_edit_mode' AND LOWER(TRIM(COALESCE(meta_value, ''))) = 'builder')
                   OR (meta_key = '_et_pb_use_builder' AND LOWER(TRIM(COALESCE(meta_value, ''))) = 'on')
               )"#,
            params![post_id],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
            > 0
    }

    pub(crate) fn read_raw_layout_with_conn(conn: &Connection, post_id: i64) -> Option<String> {
        let direct: Option<String> = conn
            .query_row(
                "SELECT layout_json FROM posts WHERE ID = ?1",
                params![post_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        if let Some(ref l) = direct {
            if !l.trim().is_empty() {
                return direct;
            }
        }
        let meta: Option<String> = conn
            .query_row(
                "SELECT meta_value FROM postmeta WHERE post_id = ?1 AND meta_key = '_daypress_layout'",
                params![post_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        if let Some(ref ml) = meta {
            if !ml.trim().is_empty() {
                return meta;
            }
        }
        None
    }

    pub(crate) fn resolve_editor_mode_with_conn(
        conn: &Connection,
        post_id: i64,
        raw_layout: Option<&str>,
        post_content: &str,
    ) -> &'static str {
        if let Ok(explicit) = conn.query_row(
            "SELECT meta_value FROM postmeta WHERE post_id = ?1 AND meta_key = '_daypress_editor_mode' LIMIT 1",
            params![post_id],
            |r| r.get::<_, String>(0),
        ) {
            if let Some(norm) = crate::models::normalize_editor_mode(&explicit) {
                return norm;
            }
        }
        let has_legacy = Self::has_legacy_builder_meta_with_conn(conn, post_id);
        infer_editor_mode(raw_layout, post_content, has_legacy)
    }

    /// Converts an existing DayStudio or Canvas layout into Gutenberg blocks, clears
    /// `layout_json` and `_daypress_layout`, and sets `_daypress_editor_mode = "blocks"`.
    pub fn convert_post_layout_to_blocks(&self, post_id: i64) -> Result<Option<String>> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let row: Option<(String, Option<String>)> = tx
            .query_row(
                "SELECT COALESCE(post_content, ''), layout_json FROM posts WHERE ID = ?1",
                params![post_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        let Some((existing_content, direct_layout)) = row else {
            return Ok(None);
        };

        let raw_layout = direct_layout
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Self::read_raw_layout_with_conn(&tx, post_id));

        let parsed_layout = raw_layout
            .as_deref()
            .and_then(|raw| serde_json::from_str::<daypress_ast::DaypressLayout>(raw).ok());

        let blocks_html = match parsed_layout {
            Some(layout) => daypress_ast::layout_to_gutenberg_blocks(&layout),
            None => {
                let trimmed = existing_content.trim();
                if trimmed.is_empty() {
                    String::new()
                } else if trimmed.contains("<!-- wp:") {
                    trimmed.to_string()
                } else {
                    format!("<!-- wp:html -->\n{trimmed}\n<!-- /wp:html -->")
                }
            }
        };

        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let site_offset_secs = super::scheduling::read_site_timezone_offset(&tx, None);
        let now_local = (Utc::now().naive_utc()
            + chrono::Duration::seconds(site_offset_secs as i64))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();

        let _ = Self::snapshot_post_revision_with_conn(&tx, post_id, &now_local, &now);

        tx.execute(
            "UPDATE posts SET post_content = ?1, layout_json = NULL, post_modified = ?2, post_modified_gmt = ?3 WHERE ID = ?4",
            params![blocks_html, now_local, now, post_id],
        )?;
        tx.execute(
            "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = '_daypress_layout'",
            params![post_id],
        )?;
        Self::upsert_editor_mode_with_conn(&tx, post_id, "blocks")?;

        let _ = Self::snapshot_post_revision_with_conn(&tx, post_id, &now_local, &now);
        Self::sync_post_fts_row(&tx, post_id);

        tx.commit()?;
        drop(conn);
        self.invalidate_hot_cache("post_layout_to_blocks");
        Ok(Some(blocks_html))
    }
}
