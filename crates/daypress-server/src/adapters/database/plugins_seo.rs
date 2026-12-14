#![allow(unused_imports)]
use super::Database;
use crate::auth::AuthUser;
use crate::domain::errors::{DomainError, DomainResult};
use crate::errors::AppError;
use crate::models::*;
use base64::Engine;
use chrono::Utc;
use rusqlite::{params, Connection, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedRedirect {
    pub id: i64,
    pub target_url: String,
    pub status_code: u16,
    pub action_type: String,
    pub preserve_query: bool,
    pub has_query_match: bool,
}

fn decode_query_component(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if let Some(b) = bytes
                    .get(i + 1..i + 3)
                    .and_then(|pair| std::str::from_utf8(pair).ok())
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                {
                    out.push(b);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn parse_raw_query_pairs(raw_query: &str) -> Vec<(String, String)> {
    let q = raw_query.trim().trim_start_matches('?');
    if q.is_empty() {
        return Vec::new();
    }
    let mut pairs = Vec::new();
    for part in q.split('&') {
        if part.is_empty() {
            continue;
        }
        let (k, v) = match part.split_once('=') {
            Some((k_raw, v_raw)) => (decode_query_component(k_raw), decode_query_component(v_raw)),
            None => (decode_query_component(part), String::new()),
        };
        if !k.is_empty() {
            pairs.push((k, v));
        }
    }
    pairs
}

fn evaluate_query_match(
    spec: &str,
    req_pairs: &[(String, String)],
) -> Option<(usize, Vec<String>)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Some((0, Vec::new()));
    }
    let mut conditions: Vec<(String, Option<String>)> = Vec::new();
    if trimmed.starts_with('{') {
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(trimmed)
        else {
            return None;
        };
        if map.is_empty() {
            return Some((0, Vec::new()));
        }
        for (k, v) in map {
            let val_opt = match v {
                serde_json::Value::Null => None,
                serde_json::Value::String(s) if s == "*" => None,
                serde_json::Value::String(s) => Some(s),
                serde_json::Value::Number(n) => Some(n.to_string()),
                serde_json::Value::Bool(b) => Some(if b { "true" } else { "false" }.to_string()),
                _ => return None,
            };
            conditions.push((k, val_opt));
        }
    } else {
        for part in trimmed.split(['&', ',']) {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            if let Some((k, v)) = p.split_once('=') {
                let key = decode_query_component(k.trim());
                let val = decode_query_component(v.trim());
                if !key.is_empty() {
                    if val == "*" {
                        conditions.push((key, None));
                    } else {
                        conditions.push((key, Some(val)));
                    }
                }
            } else {
                let key = decode_query_component(p);
                if !key.is_empty() {
                    conditions.push((key, None));
                }
            }
        }
    }

    if conditions.is_empty() {
        return Some((0, Vec::new()));
    }

    let mut matched_keys = Vec::with_capacity(conditions.len());
    for (cond_k, cond_v) in &conditions {
        let found = req_pairs.iter().any(|(rk, rv)| {
            if rk != cond_k {
                return false;
            }
            match cond_v {
                Some(expected) => rv == expected,
                None => true,
            }
        });
        if !found {
            return None;
        }
        matched_keys.push(cond_k.clone());
    }
    Some((conditions.len(), matched_keys))
}

pub(crate) fn is_safe_redirect_target(target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() {
        return false;
    }
    if t.chars().any(|c| c.is_control() || c == '\\') {
        return false;
    }
    if t.starts_with("//") || t.starts_with("/\\") {
        return false;
    }
    let low = t.to_ascii_lowercase();
    if low.starts_with("javascript:") || low.starts_with("data:") || low.starts_with("vbscript:") {
        return false;
    }
    if t.starts_with('/') || t.starts_with('?') || t.starts_with('#') {
        return true;
    }
    if let Some(rest) = low
        .strip_prefix("https://")
        .or_else(|| low.strip_prefix("http://"))
    {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        return !authority.is_empty() && !authority.chars().any(|c| c.is_whitespace());
    }
    false
}

fn is_safe_redirect_capture(capture: &str) -> bool {
    if capture.chars().any(|c| c.is_control() || c == '\\') {
        return false;
    }
    if capture.contains("://") {
        return false;
    }
    let low = capture.to_ascii_lowercase();
    !(low.contains("javascript:") || low.contains("data:") || low.contains("vbscript:"))
}

fn finalize_expanded_redirect_target(raw_template: &str, expanded: &str) -> Option<String> {
    let tpl = raw_template.trim();
    let mut out = expanded.trim().to_string();
    if tpl.starts_with('/') && !tpl.starts_with("//") {
        if out.starts_with("//") {
            out = format!("/{}", out.trim_start_matches('/'));
        }
        if !out.starts_with('/') || out.starts_with("//") || out.starts_with("/\\") {
            return None;
        }
    }
    if is_safe_redirect_target(&out) {
        Some(out)
    } else {
        None
    }
}

fn expand_regex_captures(template: &str, caps: &regex::Captures) -> Option<String> {
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let idx = (bytes[i + 1] - b'0') as usize;
            if let Some(m) = caps.get(idx) {
                let val = m.as_str();
                if !is_safe_redirect_capture(val) {
                    return None;
                }
                if out.ends_with('/') && val.starts_with('/') {
                    out.push_str(val.trim_start_matches('/'));
                } else {
                    out.push_str(val);
                }
            }
            i += 2;
        } else {
            let ch = template[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    finalize_expanded_redirect_target(template, &out)
}

fn append_unmatched_query_params(
    target_url: &str,
    req_pairs: &[(String, String)],
    consumed_keys: &[String],
) -> String {
    if req_pairs.is_empty() {
        return target_url.to_string();
    }
    let (base_and_q, frag) = match target_url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (target_url, None),
    };
    let existing_keys: Vec<String> = base_and_q
        .split_once('?')
        .map(|(_, q)| {
            parse_raw_query_pairs(q)
                .into_iter()
                .map(|(k, _)| k)
                .collect()
        })
        .unwrap_or_default();

    let extra: Vec<String> = req_pairs
        .iter()
        .filter(|(k, _)| !consumed_keys.contains(k) && !existing_keys.contains(k))
        .map(|(k, v)| {
            if v.is_empty() {
                encode_query_component(k)
            } else {
                format!(
                    "{}={}",
                    encode_query_component(k),
                    encode_query_component(v)
                )
            }
        })
        .collect();

    if extra.is_empty() {
        return target_url.to_string();
    }
    let sep = if base_and_q.contains('?') { '&' } else { '?' };
    let mut out = format!("{base_and_q}{sep}{}", extra.join("&"));
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

impl Database {
    // =========================================================================
    // NATIVE SUBSYSTEMS: DECLARATIVE FORMS & WEBHOOKS
    // =========================================================================

    pub fn create_form(&self, title: &str, schema_json: &str, settings_json: &str) -> Result<i64> {
        let id = {
            let conn = self.conn.lock().unwrap();
            let now = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT INTO daypress_forms (title, schema_json, settings_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                params![title, schema_json, settings_json, now],
            )?;
            Self::activate_builtin_plugin_with_conn(&conn, "daypress-forms");
            conn.last_insert_rowid()
        };
        self.invalidate_hot_cache("form_created");
        Ok(id)
    }

    pub fn get_form(&self, id: i64) -> Result<Option<DaypressForm>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, schema_json, settings_json, created_at, updated_at FROM daypress_forms WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |r| {
            Ok(DaypressForm {
                id: r.get(0)?,
                title: r.get(1)?,
                schema_json: r.get(2)?,
                settings_json: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?;
        match rows.next() {
            Some(res) => Ok(Some(res?)),
            None => Ok(None),
        }
    }

    pub fn submit_form_entry(
        &self,
        form_id: i64,
        data_json: &str,
        ip_hash: &str,
        user_agent: &str,
    ) -> Result<i64> {
        self.submit_form_entry_full(
            form_id, data_json, "[]", "unread", "queued", "none", "", ip_hash, user_agent,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn submit_form_entry_full(
        &self,
        form_id: i64,
        data_json: &str,
        attachments_json: &str,
        status: &str,
        email_status: &str,
        webhook_status: &str,
        source_url: &str,
        ip_hash: &str,
        user_agent: &str,
    ) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        conn.execute(
            r#"INSERT INTO daypress_form_entries
               (form_id, data_json, attachments_json, status, is_starred, email_status, email_error, webhook_status, source_url, ip_hash, user_agent, created_at)
               VALUES (?1, ?2, ?3, ?4, 0, ?5, '', ?6, ?7, ?8, ?9, ?10)"#,
            params![
                form_id,
                data_json,
                attachments_json,
                status,
                email_status,
                webhook_status,
                source_url,
                ip_hash,
                user_agent,
                now
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update_form_entry_delivery_status(
        &self,
        entry_id: i64,
        email_status: &str,
        email_error: &str,
        webhook_status: &str,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE daypress_form_entries SET email_status = ?1, email_error = ?2, webhook_status = ?3 WHERE id = ?4",
            params![email_status, email_error, webhook_status, entry_id],
        )?;
        Ok(rows > 0)
    }

    pub fn update_form_entry_workflow(
        &self,
        entry_id: i64,
        status: Option<&str>,
        is_starred: Option<bool>,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let mut changed = 0usize;
        if let Some(st) = status {
            let clean = match st {
                "unread" | "read" | "spam" | "trash" => st,
                _ => "read",
            };
            changed += conn.execute(
                "UPDATE daypress_form_entries SET status = ?1 WHERE id = ?2",
                params![clean, entry_id],
            )?;
        }
        if let Some(star) = is_starred {
            changed += conn.execute(
                "UPDATE daypress_form_entries SET is_starred = ?1 WHERE id = ?2",
                params![if star { 1 } else { 0 }, entry_id],
            )?;
        }
        Ok(changed > 0)
    }

    pub fn list_forms(&self) -> Result<Vec<(DaypressForm, i64)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"SELECT f.id, f.title, f.schema_json, f.settings_json, f.created_at, f.updated_at,
                      (SELECT COUNT(*) FROM daypress_form_entries e WHERE e.form_id = f.id AND COALESCE(e.status, 'unread') NOT IN ('spam', 'trash'))
               FROM daypress_forms f
               ORDER BY f.id ASC"#,
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                DaypressForm {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    schema_json: r.get(2)?,
                    settings_json: r.get(3)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                },
                r.get::<_, i64>(6)?,
            ))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn save_form_record(&self, req: &CreateFormRequest) -> Result<i64> {
        let wh_url = req.settings.webhook_url.trim();
        if !wh_url.is_empty() {
            Self::validate_webhook_target_url_ssrf(wh_url).map_err(|e| {
                rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    e.to_string(),
                )))
            })?;
        }
        let saved_id = {
            let conn = self.conn.lock().unwrap();
            let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let schema_json =
                serde_json::to_string(&req.fields).unwrap_or_else(|_| "[]".to_string());
            let settings_json =
                serde_json::to_string(&req.settings).unwrap_or_else(|_| "{}".to_string());
            let title = if req.title.trim().is_empty() {
                "Untitled Form"
            } else {
                req.title.trim()
            };

            let id = if let Some(id) = req.id.filter(|&id| id > 0) {
                let updated = conn.execute(
                    "UPDATE daypress_forms SET title = ?1, schema_json = ?2, settings_json = ?3, updated_at = ?4 WHERE id = ?5",
                    params![title, schema_json, settings_json, now, id],
                )?;
                if updated > 0 {
                    id
                } else {
                    conn.execute(
                        "INSERT INTO daypress_forms (id, title, schema_json, settings_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                        params![id, title, schema_json, settings_json, now],
                    )?;
                    id
                }
            } else {
                conn.execute(
                    "INSERT INTO daypress_forms (title, schema_json, settings_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                    params![title, schema_json, settings_json, now],
                )?;
                conn.last_insert_rowid()
            };
            Self::activate_builtin_plugin_with_conn(&conn, "daypress-forms");
            id
        };
        self.invalidate_hot_cache("form_saved");
        Ok(saved_id)
    }

    pub fn delete_form(&self, id: i64) -> Result<bool> {
        let rows = {
            let conn = self.conn.lock().unwrap();
            let _ = conn.execute(
                "DELETE FROM daypress_crm_sync_queue WHERE form_id = ?1",
                params![id],
            );
            let _ = conn.execute(
                "DELETE FROM daypress_form_entries WHERE form_id = ?1",
                params![id],
            );
            conn.execute("DELETE FROM daypress_forms WHERE id = ?1", params![id])?
        };
        let _ = self.delete_secret(&format!("captcha_secret_key:form:{id}"));
        for root_dir in ["data", "uploads"] {
            let upload_dir = Path::new(root_dir)
                .join("form-submissions")
                .join(id.to_string());
            if upload_dir.exists() {
                let _ = fs::remove_dir_all(upload_dir);
            }
        }
        self.invalidate_hot_cache("form_deleted");
        Ok(rows > 0)
    }

    pub fn duplicate_form_record(&self, id: i64) -> Result<Option<i64>> {
        let Some(existing) = self.get_form(id)? else {
            return Ok(None);
        };
        let fields: Vec<FormFieldSchema> =
            serde_json::from_str(&existing.schema_json).unwrap_or_default();
        let mut settings: FormSettings =
            serde_json::from_str(&existing.settings_json).unwrap_or_default();
        settings.captcha_secret_key.clear();
        let copy_title = format!("{} (Copy)", existing.title.trim());
        let new_id = self.save_form_record(&CreateFormRequest {
            id: None,
            title: copy_title,
            fields,
            settings,
        })?;
        Ok(Some(new_id))
    }

    pub fn list_form_unread_counts(&self) -> Result<std::collections::HashMap<i64, i64>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT form_id, COUNT(*) FROM daypress_form_entries WHERE COALESCE(status, 'unread') = 'unread' GROUP BY form_id",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        let mut map = std::collections::HashMap::new();
        for (fid, cnt) in rows.flatten() {
            map.insert(fid, cnt);
        }
        Ok(map)
    }

    pub fn count_failed_form_emails(&self) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM daypress_form_entries WHERE COALESCE(email_status, '') = 'failed' AND COALESCE(status, 'unread') NOT IN ('spam', 'trash')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        Ok(count)
    }

    /// Scans published/draft pages, posts, CPTs, and theme templates to find every location
    /// where each FormStudio form is embedded (via shortcode, AST Form node, or submit action).
    pub fn list_form_placements(
        &self,
    ) -> Result<std::collections::HashMap<i64, Vec<FormPlacement>>> {
        let forms = self.list_forms().unwrap_or_default();
        let default_form_id = forms.first().map(|(f, _)| f.id);
        let page_on_front: i64 = self
            .get_option("page_on_front")
            .ok()
            .flatten()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);

        let mut placements: std::collections::HashMap<i64, Vec<FormPlacement>> =
            std::collections::HashMap::new();
        let mut seen: std::collections::HashSet<(i64, String, i64)> =
            std::collections::HashSet::new();

        let conn = self.conn.lock().unwrap();

        // 1. Scan posts/pages/CPTs (both post_content and layout_json/_daypress_layout)
        let mut post_stmt = conn.prepare(
            r#"SELECT p.ID, p.post_title, p.post_name, p.post_type, p.post_status, p.post_content,
                      COALESCE(NULLIF(TRIM(p.layout_json), ''),
                               (SELECT pm.meta_value FROM postmeta pm WHERE pm.post_id = p.ID AND pm.meta_key = '_daypress_layout' LIMIT 1),
                               '')
               FROM posts p
               WHERE p.post_status != 'trash'
                 AND p.post_type NOT IN ('revision', 'attachment', 'nav_menu_item')
               ORDER BY p.ID ASC"#,
        )?;
        let post_rows: Vec<(i64, String, String, String, String, String, String)> = post_stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                ))
            })?
            .flatten()
            .collect();

        for (pid, title, slug, post_type, status, content, layout_json) in post_rows {
            let layout_opt = (!layout_json.trim().is_empty()).then_some(layout_json.as_str());
            let editor_mode =
                Self::resolve_editor_mode_with_conn(&conn, pid, layout_opt, &content).to_string();

            let mut found_ids: Vec<(i64, &'static str)> = Vec::new();
            if (editor_mode == "daystudio" || editor_mode == "canvas") && layout_opt.is_some() {
                for fid in extract_form_ids_from_layout_str(&layout_json, default_form_id) {
                    found_ids.push((fid, "ast_form"));
                }
            }
            for fid in extract_form_ids_from_text(&content, default_form_id) {
                if !found_ids.iter().any(|(existing, _)| *existing == fid) {
                    found_ids.push((fid, "shortcode"));
                }
            }
            if found_ids.is_empty() {
                continue;
            }
            let edit_url = match editor_mode.as_str() {
                "daystudio" => format!("/d-admin/builder?post={pid}"),
                "canvas" => format!("/d-admin/canvas?post={pid}"),
                _ => format!("/d-admin/post?post={pid}&action=edit&post_type={post_type}"),
            };
            let view_url = if pid == page_on_front {
                "/".to_string()
            } else if slug.trim().is_empty() {
                format!("/?p={pid}")
            } else if matches!(post_type.as_str(), "post" | "page") {
                format!("/{slug}/")
            } else {
                format!("/{post_type}/{slug}/")
            };
            let display_title = if title.trim().is_empty() {
                format!("(Untitled #{pid})")
            } else {
                title
            };
            for (fid, kind) in found_ids {
                if seen.insert((fid, post_type.clone(), pid)) {
                    placements.entry(fid).or_default().push(FormPlacement {
                        target_type: post_type.clone(),
                        target_id: pid,
                        title: display_title.clone(),
                        slug: slug.clone(),
                        status: status.clone(),
                        editor_mode: editor_mode.clone(),
                        placement_kind: kind.to_string(),
                        edit_url: edit_url.clone(),
                        view_url: view_url.clone(),
                    });
                }
            }
        }

        // 2. Scan dynamic theme templates, headers, footers, symbols, and popups
        if let Ok(mut tpl_stmt) = conn.prepare(
            "SELECT id, title, template_type, status, COALESCE(layout_json, ''), COALESCE(rendered_html, '') FROM daypress_templates WHERE COALESCE(status, 'publish') != 'trash' ORDER BY id ASC",
        ) {
            if let Ok(tpl_rows) = tpl_stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            }) {
                for row in tpl_rows.flatten() {
                    let (tid, title, tpl_type, status, layout_json, rendered_html) = row;
                    let mut found_ids =
                        extract_form_ids_from_layout_str(&layout_json, default_form_id);
                    for fid in extract_form_ids_from_text(&rendered_html, default_form_id) {
                        if !found_ids.contains(&fid) {
                            found_ids.push(fid);
                        }
                    }
                    let kind = if tpl_type == "popup" {
                        "popup"
                    } else {
                        "template"
                    };
                    let edit_url = format!("/d-admin/builder?template_id={tid}");
                    let display_title = if title.trim().is_empty() {
                        format!("Template #{tid}")
                    } else {
                        title
                    };
                    for fid in found_ids {
                        let key_type = format!("template:{tpl_type}");
                        if seen.insert((fid, key_type.clone(), tid)) {
                            placements.entry(fid).or_default().push(FormPlacement {
                                target_type: key_type,
                                target_id: tid,
                                title: display_title.clone(),
                                slug: tpl_type.clone(),
                                status: status.clone(),
                                editor_mode: "template".to_string(),
                                placement_kind: kind.to_string(),
                                edit_url: edit_url.clone(),
                                view_url: String::new(),
                            });
                        }
                    }
                }
            }
        }

        Ok(placements)
    }

    pub fn list_form_attach_targets(&self) -> Result<Vec<FormAttachTarget>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"SELECT p.ID, p.post_title, p.post_name, p.post_type, p.post_status, p.post_content,
                      COALESCE(NULLIF(TRIM(p.layout_json), ''),
                               (SELECT pm.meta_value FROM postmeta pm WHERE pm.post_id = p.ID AND pm.meta_key = '_daypress_layout' LIMIT 1),
                               '')
               FROM posts p
               WHERE p.post_status != 'trash'
                 AND p.post_type NOT IN ('revision', 'attachment', 'nav_menu_item')
               ORDER BY CASE WHEN p.post_type = 'page' THEN 0 WHEN p.post_type = 'post' THEN 1 ELSE 2 END,
                        CASE WHEN p.post_status = 'publish' THEN 0 ELSE 1 END,
                        p.post_title ASC
               LIMIT 250"#,
        )?;
        let rows: Vec<(i64, String, String, String, String, String, String)> = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                ))
            })?
            .flatten()
            .collect();
        Ok(rows
            .into_iter()
            .map(
                |(id, raw_title, slug, post_type, status, content, layout_json)| {
                    let layout_opt =
                        (!layout_json.trim().is_empty()).then_some(layout_json.as_str());
                    let editor_mode =
                        Self::resolve_editor_mode_with_conn(&conn, id, layout_opt, &content)
                            .to_string();
                    FormAttachTarget {
                        id,
                        title: if raw_title.trim().is_empty() {
                            format!("(Untitled #{id})")
                        } else {
                            raw_title
                        },
                        slug,
                        post_type,
                        status,
                        editor_mode,
                    }
                },
            )
            .collect())
    }

    /// Attaches an existing FormStudio form to a post or page, adapting automatically to
    /// Block/Classic content (`[daypress_form id="X"]`), DayStudio Flow AST, or DayCanvas AST.
    /// Idempotent: if `form_id` is already embedded on `post_id`, returns the existing placement
    /// without inserting a duplicate.
    pub fn attach_form_to_post(
        &self,
        form_id: i64,
        post_id: i64,
        position: &str,
        heading: Option<&str>,
    ) -> Result<FormPlacement> {
        let Some(form) = self.get_form(form_id)? else {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        };
        let form_settings: FormSettings =
            serde_json::from_str(&form.settings_json).unwrap_or_default();

        let (
            post_title,
            post_slug,
            post_type,
            post_status,
            post_content,
            existing_layout_str,
            resolved_mode,
        ) = {
            let conn = self.conn.lock().unwrap();
            let row = conn.query_row(
                r#"SELECT p.post_title, p.post_name, p.post_type, p.post_status, p.post_content,
                          COALESCE(NULLIF(TRIM(p.layout_json), ''),
                                   (SELECT pm.meta_value FROM postmeta pm WHERE pm.post_id = p.ID AND pm.meta_key = '_daypress_layout' LIMIT 1),
                                   '')
                   FROM posts p
                   WHERE p.ID = ?1
                     AND p.post_status != 'trash'
                     AND p.post_type NOT IN ('revision', 'attachment', 'nav_menu_item')"#,
                params![post_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                },
            )?;
            let layout_opt = (!row.5.trim().is_empty()).then_some(row.5.as_str());
            let mode =
                Self::resolve_editor_mode_with_conn(&conn, post_id, layout_opt, &row.4).to_string();
            (row.0, row.1, row.2, row.3, row.4, row.5, mode)
        };

        let heading_opt = heading
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let prepend =
            position.eq_ignore_ascii_case("prepend") || position.eq_ignore_ascii_case("top");

        let mut placement_kind = "shortcode".to_string();
        let mut final_editor_mode = resolved_mode;

        if (final_editor_mode == "daystudio" || final_editor_mode == "canvas")
            && !existing_layout_str.trim().is_empty()
        {
            if let Ok(mut layout) =
                serde_json::from_str::<daypress_ast::DaypressLayout>(&existing_layout_str)
            {
                let already_present =
                    extract_form_ids_from_layout_str(&existing_layout_str, None).contains(&form_id);
                if already_present {
                    let conn = self.conn.lock().unwrap();
                    Self::activate_builtin_plugin_with_conn(&conn, "daypress-forms");
                    placement_kind = "ast_form".to_string();
                } else {
                    let ts_ms = Utc::now().timestamp_millis();
                    let form_node = daypress_ast::DaypressNode {
                        id: format!("dp-form-embed-{form_id}-{ts_ms}"),
                        kind: daypress_ast::NodeKind::Form {
                            form_id,
                            title: heading_opt.clone(),
                            button_text: Some(form_settings.submit_label.clone()),
                            endpoint: None,
                        },
                        styles: daypress_ast::StyleProperties::default(),
                        children: Vec::new(),
                    };

                    if let Some(canvas_node) = layout
                        .root
                        .children
                        .iter_mut()
                        .find(|n| matches!(n.kind, daypress_ast::NodeKind::Canvas { .. }))
                    {
                        let design_width = match canvas_node.kind {
                            daypress_ast::NodeKind::Canvas { design_width, .. } => {
                                design_width.max(600) as f64
                            }
                            _ => 1200.0,
                        };
                        let form_w = 520.0_f64.min((design_width - 80.0).max(320.0));
                        let form_h = 460.0_f64;
                        let form_left = ((design_width - form_w) / 2.0).round().max(40.0);
                        let max_bottom = canvas_node
                            .children
                            .iter()
                            .map(|c| {
                                let t = parse_px_val(c.styles.top.as_deref()).unwrap_or(0.0);
                                let h = parse_px_val(c.styles.height.as_deref()).unwrap_or(180.0);
                                (t + h).max(0.0)
                            })
                            .fold(0.0_f64, f64::max);
                        let form_top = if prepend || canvas_node.children.is_empty() {
                            80.0
                        } else {
                            (max_bottom + 40.0).round().max(80.0)
                        };
                        let needed_canvas_h = (form_top + form_h + 60.0).round();
                        let cur_canvas_h =
                            parse_px_val(canvas_node.styles.height.as_deref()).unwrap_or(0.0);
                        if needed_canvas_h > cur_canvas_h {
                            canvas_node.styles.height =
                                Some(format!("{}px", needed_canvas_h as i64));
                        }

                        let mut canvas_form = form_node;
                        canvas_form.styles.width = Some(format!("{}px", form_w as i64));
                        canvas_form.styles.height = Some(format!("{}px", form_h as i64));
                        canvas_form.styles.left = Some(format!("{}px", form_left as i64));
                        canvas_form.styles.top = Some(format!("{}px", form_top as i64));
                        canvas_node.children.push(canvas_form);
                        final_editor_mode = "canvas".to_string();
                    } else {
                        let container_node = daypress_ast::DaypressNode {
                            id: format!("dp-form-container-{form_id}-{ts_ms}"),
                            kind: daypress_ast::NodeKind::Container,
                            styles: daypress_ast::StyleProperties {
                                max_width: Some("760px".to_string()),
                                margin: Some(daypress_ast::Spacing {
                                    top: Some("0".to_string()),
                                    right: Some("auto".to_string()),
                                    bottom: Some("0".to_string()),
                                    left: Some("auto".to_string()),
                                }),
                                ..Default::default()
                            },
                            children: vec![form_node],
                        };
                        let section_node = daypress_ast::DaypressNode {
                            id: format!("dp-form-section-{form_id}-{ts_ms}"),
                            kind: daypress_ast::NodeKind::Section,
                            styles: daypress_ast::StyleProperties {
                                padding: Some(daypress_ast::Spacing {
                                    top: Some("40px".to_string()),
                                    right: Some("24px".to_string()),
                                    bottom: Some("40px".to_string()),
                                    left: Some("24px".to_string()),
                                }),
                                ..Default::default()
                            },
                            children: vec![container_node],
                        };
                        if prepend {
                            layout.root.children.insert(0, section_node);
                        } else {
                            layout.root.children.push(section_node);
                        }
                        final_editor_mode = "daystudio".to_string();
                    }

                    let next_json = serde_json::to_string(&layout).unwrap_or(existing_layout_str);
                    let rendered_html = daypress_ast::render_layout_to_html(&layout);
                    self.save_post_layout(post_id, &next_json, Some(&rendered_html))?;
                    {
                        let conn = self.conn.lock().unwrap();
                        Self::activate_builtin_plugin_with_conn(&conn, "daypress-forms");
                    }
                    placement_kind = "ast_form".to_string();
                }
            } else {
                // Fallback to shortcode embed if layout_json is malformed
                let already_present =
                    extract_form_ids_from_text(&post_content, None).contains(&form_id);
                let conn = self.conn.lock().unwrap();
                if !already_present {
                    let snippet = build_form_shortcode_block(form_id, heading_opt.as_deref());
                    let updated_content =
                        merge_shortcode_into_content(&post_content, &snippet, prepend);
                    let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    conn.execute(
                        "UPDATE posts SET post_content = ?1, post_modified = ?2, post_modified_gmt = ?2 WHERE ID = ?3",
                        params![updated_content, now, post_id],
                    )?;
                }
                Self::activate_builtin_plugin_with_conn(&conn, "daypress-forms");
            }
        } else {
            let already_present =
                extract_form_ids_from_text(&post_content, None).contains(&form_id);
            let conn = self.conn.lock().unwrap();
            if !already_present {
                let snippet = build_form_shortcode_block(form_id, heading_opt.as_deref());
                let updated_content =
                    merge_shortcode_into_content(&post_content, &snippet, prepend);
                let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
                conn.execute(
                    "UPDATE posts SET post_content = ?1, post_modified = ?2, post_modified_gmt = ?2 WHERE ID = ?3",
                    params![updated_content, now, post_id],
                )?;
            }
            Self::activate_builtin_plugin_with_conn(&conn, "daypress-forms");
        }

        self.invalidate_hot_cache("form_attached_to_post");

        let page_on_front: i64 = self
            .get_option("page_on_front")
            .ok()
            .flatten()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        let edit_url = match final_editor_mode.as_str() {
            "daystudio" => format!("/d-admin/builder?post={post_id}"),
            "canvas" => format!("/d-admin/canvas?post={post_id}"),
            _ => format!("/d-admin/post?post={post_id}&action=edit&post_type={post_type}"),
        };
        let view_url = if post_id == page_on_front {
            "/".to_string()
        } else if post_slug.trim().is_empty() {
            format!("/?p={post_id}")
        } else if matches!(post_type.as_str(), "post" | "page") {
            format!("/{post_slug}/")
        } else {
            format!("/{post_type}/{post_slug}/")
        };

        Ok(FormPlacement {
            target_type: post_type,
            target_id: post_id,
            title: if post_title.trim().is_empty() {
                format!("(Untitled #{post_id})")
            } else {
                post_title
            },
            slug: post_slug,
            status: post_status,
            editor_mode: final_editor_mode,
            placement_kind,
            edit_url,
            view_url,
        })
    }

    pub fn get_form_entry_by_id(&self, entry_id: i64) -> Result<Option<FormEntryItem>> {
        let conn = self.conn.lock().unwrap();
        let sql = r#"SELECT e.id, e.form_id, COALESCE(f.title, 'Form'), e.data_json,
                            COALESCE(e.attachments_json, '[]'), COALESCE(e.status, 'unread'),
                            COALESCE(e.is_starred, 0), COALESCE(e.email_status, 'disabled'),
                            COALESCE(e.email_error, ''), COALESCE(e.webhook_status, 'none'),
                            COALESCE(e.source_url, ''), e.ip_hash, e.user_agent, e.created_at
                     FROM daypress_form_entries e
                     LEFT JOIN daypress_forms f ON e.form_id = f.id
                     WHERE e.id = ?1"#;
        let mut stmt = conn.prepare(sql)?;
        let mut rows = stmt.query_map(params![entry_id], Self::map_form_entry_row)?;
        match rows.next() {
            Some(r) => Ok(Some(r?)),
            None => Ok(None),
        }
    }

    fn map_form_entry_row(r: &rusqlite::Row) -> rusqlite::Result<FormEntryItem> {
        let attachments_raw: String = r.get(4)?;
        let attachments: Vec<FormAttachmentMeta> =
            serde_json::from_str(&attachments_raw).unwrap_or_default();
        Ok(FormEntryItem {
            id: r.get(0)?,
            form_id: r.get(1)?,
            form_title: r.get(2)?,
            data_json: r.get(3)?,
            attachments,
            status: r.get(5)?,
            is_starred: r.get::<_, i64>(6).unwrap_or(0) != 0,
            email_status: r.get(7)?,
            email_error: r.get(8)?,
            webhook_status: r.get(9)?,
            source_url: r.get(10)?,
            ip_hash: r.get(11)?,
            user_agent: r.get(12)?,
            created_at: r.get(13)?,
        })
    }

    pub fn list_form_entries(
        &self,
        form_id: Option<i64>,
        limit: i64,
    ) -> Result<Vec<FormEntryItem>> {
        self.list_form_entries_filtered(form_id, None, None, limit)
    }

    pub fn list_form_entries_filtered(
        &self,
        form_id: Option<i64>,
        status_filter: Option<&str>,
        search: Option<&str>,
        limit: i64,
    ) -> Result<Vec<FormEntryItem>> {
        let conn = self.conn.lock().unwrap();
        let sql = if form_id.is_some() {
            r#"SELECT e.id, e.form_id, COALESCE(f.title, 'Form'), e.data_json,
                      COALESCE(e.attachments_json, '[]'), COALESCE(e.status, 'unread'),
                      COALESCE(e.is_starred, 0), COALESCE(e.email_status, 'disabled'),
                      COALESCE(e.email_error, ''), COALESCE(e.webhook_status, 'none'),
                      COALESCE(e.source_url, ''), e.ip_hash, e.user_agent, e.created_at
               FROM daypress_form_entries e
               LEFT JOIN daypress_forms f ON e.form_id = f.id
               WHERE e.form_id = ?1
               ORDER BY e.id DESC LIMIT ?2"#
        } else {
            r#"SELECT e.id, e.form_id, COALESCE(f.title, 'Form'), e.data_json,
                      COALESCE(e.attachments_json, '[]'), COALESCE(e.status, 'unread'),
                      COALESCE(e.is_starred, 0), COALESCE(e.email_status, 'disabled'),
                      COALESCE(e.email_error, ''), COALESCE(e.webhook_status, 'none'),
                      COALESCE(e.source_url, ''), e.ip_hash, e.user_agent, e.created_at
               FROM daypress_form_entries e
               LEFT JOIN daypress_forms f ON e.form_id = f.id
               ORDER BY e.id DESC LIMIT ?1"#
        };

        let mut stmt = conn.prepare(sql)?;
        let fetch_limit = limit.max(200);
        let raw_entries: Vec<FormEntryItem> = if let Some(fid) = form_id {
            stmt.query_map(params![fid, fetch_limit], Self::map_form_entry_row)?
                .filter_map(|r| r.ok())
                .collect()
        } else {
            stmt.query_map(params![fetch_limit], Self::map_form_entry_row)?
                .filter_map(|r| r.ok())
                .collect()
        };

        let status_clean = status_filter.map(str::trim).unwrap_or("");
        let search_lower = search.map(|s| s.trim().to_lowercase()).unwrap_or_default();

        let filtered = raw_entries
            .into_iter()
            .filter(|item| match status_clean {
                "" | "all" => item.status != "spam" && item.status != "trash",
                "starred" => item.is_starred && item.status != "trash",
                "unread" | "read" | "spam" | "trash" => item.status == status_clean,
                "failed_email" => item.email_status == "failed",
                _ => true,
            })
            .filter(|item| {
                if search_lower.is_empty() {
                    true
                } else {
                    item.data_json.to_lowercase().contains(&search_lower)
                        || item.form_title.to_lowercase().contains(&search_lower)
                        || item.source_url.to_lowercase().contains(&search_lower)
                }
            })
            .take(limit.max(1) as usize)
            .collect();

        Ok(filtered)
    }

    pub fn delete_form_entry(&self, entry_id: i64) -> Result<bool> {
        if let Ok(Some(entry)) = self.get_form_entry_by_id(entry_id) {
            for att in &entry.attachments {
                let p = Path::new(&att.stored_path);
                let has_traversal = p.components().any(|c| {
                    matches!(
                        c,
                        std::path::Component::ParentDir
                            | std::path::Component::RootDir
                            | std::path::Component::Prefix(_)
                    )
                });
                if !has_traversal
                    && (p.starts_with("data/form-submissions")
                        || p.starts_with("uploads/form-submissions"))
                    && p.exists()
                {
                    let _ = fs::remove_file(p);
                }
            }
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let rows = conn.execute(
            "DELETE FROM daypress_form_entries WHERE id = ?1",
            params![entry_id],
        )?;
        if rows > 0 {
            let _ = conn.execute(
                "DELETE FROM daypress_crm_sync_queue WHERE entry_id = ?1",
                params![entry_id],
            );
            let _ = conn.execute(
                "DELETE FROM daypress_thankyou_tokens WHERE entry_id = ?1",
                params![entry_id],
            );
            let _ = conn.execute(
                "DELETE FROM daypress_email_queue WHERE related_entry_id = ?1",
                params![entry_id],
            );
        }
        Ok(rows > 0)
    }

    // =========================================================================
    // NATIVE SUBSYSTEMS: SEO REDIRECTS, 404 MONITOR & GLOBAL SEO SETTINGS
    // =========================================================================

    pub fn get_global_seo_settings(&self) -> Result<GlobalSeoSettings> {
        Ok(GlobalSeoSettings {
            title_separator: self
                .get_option("daypress_seo_separator")?
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "–".to_string()),
            default_og_image: self
                .get_option("daypress_seo_default_og_image")?
                .unwrap_or_default(),
            org_name: self
                .get_option("daypress_seo_org_name")?
                .unwrap_or_default(),
            org_logo_url: self
                .get_option("daypress_seo_org_logo")?
                .unwrap_or_default(),
            twitter_site: self
                .get_option("daypress_seo_twitter_handle")?
                .unwrap_or_default(),
            enable_breadcrumbs: self
                .get_option("daypress_seo_enable_json_ld")?
                .map(|v| v != "0" && v != "false")
                .unwrap_or(true),
            auto_redirect_slug_changes: self
                .get_option("daypress_seo_auto_redirect")?
                .map(|v| v != "0" && v != "false")
                .unwrap_or(true),
            custom_robots_txt: self
                .get_option("daypress_seo_custom_robots")?
                .unwrap_or_default(),
        })
    }

    pub fn save_global_seo_settings(&self, s: &GlobalSeoSettings) -> Result<()> {
        self.set_option("daypress_seo_separator", s.title_separator.trim())?;
        self.set_option("daypress_seo_default_og_image", s.default_og_image.trim())?;
        self.set_option("daypress_seo_org_name", s.org_name.trim())?;
        self.set_option("daypress_seo_org_logo", s.org_logo_url.trim())?;
        self.set_option("daypress_seo_twitter_handle", s.twitter_site.trim())?;
        self.set_option(
            "daypress_seo_enable_json_ld",
            if s.enable_breadcrumbs { "1" } else { "0" },
        )?;
        self.set_option(
            "daypress_seo_auto_redirect",
            if s.auto_redirect_slug_changes {
                "1"
            } else {
                "0"
            },
        )?;
        self.set_option("daypress_seo_custom_robots", s.custom_robots_txt.trim())?;
        Ok(())
    }

    pub fn list_redirects(&self) -> Result<Vec<RedirectRule>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, source_path, target_url, status_code, hits, is_active, created_at,
                    COALESCE(match_type, 'exact'), COALESCE(query_match, ''),
                    COALESCE(preserve_query, 1), COALESCE(action_type, 'redirect')
             FROM daypress_redirects ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(RedirectRule {
                id: r.get(0)?,
                source_path: r.get(1)?,
                target_url: r.get(2)?,
                status_code: r.get::<_, i64>(3).unwrap_or(301),
                hits: r.get(4)?,
                active: r.get::<_, i64>(5)? != 0,
                created_at: r.get(6)?,
                match_type: r.get(7)?,
                query_match: r.get(8)?,
                preserve_query: r.get::<_, i64>(9).unwrap_or(1) != 0,
                action_type: r.get(10)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn create_redirect(&self, req: &CreateRedirectRequest) -> Result<RedirectRule> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let match_type = match req.match_type.trim().to_ascii_lowercase().as_str() {
            "prefix" => "prefix".to_string(),
            "regex" => "regex".to_string(),
            _ => "exact".to_string(),
        };
        let action_type = match req.action_type.trim().to_ascii_lowercase().as_str() {
            "rewrite_200" | "rewrite" | "alias_200" => "rewrite_200".to_string(),
            _ => "redirect".to_string(),
        };
        let mut src = req.source_path.trim().to_string();
        if match_type != "regex" && !src.starts_with('/') {
            src = format!("/{src}");
        }
        let dst = req.target_url.trim().to_string();
        if !is_safe_redirect_target(&dst) {
            return Err(rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Unsafe redirect target_url rejected",
                )
                .into(),
            ));
        }
        let code = if req.status_code == 302 || req.status_code == 307 || req.status_code == 308 {
            req.status_code
        } else {
            301
        };
        let query_match = req.query_match.trim().to_string();
        let preserve_query_int: i64 = if req.preserve_query { 1 } else { 0 };

        conn.execute(
            r#"INSERT INTO daypress_redirects
                   (source_path, target_url, status_code, hits, is_active, created_at, match_type, query_match, preserve_query, action_type)
               VALUES (?1, ?2, ?3, 0, 1, ?4, ?5, ?6, ?7, ?8)
               ON CONFLICT(source_path, match_type, query_match) DO UPDATE SET
                   target_url = excluded.target_url,
                   status_code = excluded.status_code,
                   preserve_query = excluded.preserve_query,
                   action_type = excluded.action_type,
                   is_active = 1"#,
            params![
                src,
                dst,
                code,
                now,
                match_type,
                query_match,
                preserve_query_int,
                action_type
            ],
        )?;

        let rule = conn.query_row(
            "SELECT id, source_path, target_url, status_code, hits, is_active, created_at,
                    COALESCE(match_type, 'exact'), COALESCE(query_match, ''),
                    COALESCE(preserve_query, 1), COALESCE(action_type, 'redirect')
             FROM daypress_redirects
             WHERE source_path = ?1 AND match_type = ?2 AND query_match = ?3",
            params![src, match_type, query_match],
            |r| {
                Ok(RedirectRule {
                    id: r.get(0)?,
                    source_path: r.get(1)?,
                    target_url: r.get(2)?,
                    status_code: r.get::<_, i64>(3).unwrap_or(301),
                    hits: r.get(4)?,
                    active: r.get::<_, i64>(5)? != 0,
                    created_at: r.get(6)?,
                    match_type: r.get(7)?,
                    query_match: r.get(8)?,
                    preserve_query: r.get::<_, i64>(9).unwrap_or(1) != 0,
                    action_type: r.get(10)?,
                })
            },
        )?;
        Ok(rule)
    }

    pub fn delete_redirect(&self, id: i64) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let rows = conn.execute("DELETE FROM daypress_redirects WHERE id = ?1", params![id])?;
        Ok(rows > 0)
    }

    /// Evaluates active `daypress_redirects` rules (`exact` > `prefix` > `regex`, with
    /// `query_match` rules outranking bare rules) against `request_path` and `raw_query`.
    /// Increments the hit counter when matched.
    pub fn match_redirect_and_increment_with_query(
        &self,
        request_path: &str,
        raw_query: &str,
    ) -> Option<MatchedRedirect> {
        let conn = self.conn.lock().ok()?;
        let normalized = if request_path.starts_with('/') {
            request_path.to_string()
        } else {
            format!("/{request_path}")
        };
        let with_slash = if normalized.ends_with('/') {
            normalized.clone()
        } else {
            format!("{normalized}/")
        };
        let without_slash = normalized.trim_end_matches('/');
        let without_slash = if without_slash.is_empty() {
            "/"
        } else {
            without_slash
        };

        let mut stmt = conn
            .prepare_cached(
                "SELECT id, source_path, target_url, status_code,
                        COALESCE(match_type, 'exact'), COALESCE(query_match, ''),
                        COALESCE(preserve_query, 1), COALESCE(action_type, 'redirect')
                 FROM daypress_redirects
                 WHERE is_active = 1
                 ORDER BY id ASC",
            )
            .ok()?;

        let rules: Vec<(i64, String, String, u16, String, String, bool, String)> = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get::<_, u16>(3).unwrap_or(301),
                    r.get(4)?,
                    r.get(5)?,
                    r.get::<_, i64>(6).unwrap_or(1) != 0,
                    r.get(7)?,
                ))
            })
            .ok()?
            .filter_map(|r| r.ok())
            .collect();

        if rules.is_empty() {
            return None;
        }

        let req_pairs = parse_raw_query_pairs(raw_query);

        #[allow(clippy::type_complexity)]
        let mut best: Option<((u8, u8, usize, usize, i64), MatchedRedirect)> = None;

        for (
            id,
            src_path,
            target_url,
            status_code,
            match_type,
            query_match,
            preserve_query,
            action_type,
        ) in rules
        {
            let Some((q_cond_count, consumed_keys)) =
                evaluate_query_match(&query_match, &req_pairs)
            else {
                continue;
            };
            let has_query_match = q_cond_count > 0;

            let (type_rank, resolved_target) = match match_type.trim().to_ascii_lowercase().as_str()
            {
                "prefix" => {
                    let src_trim = src_path.trim();
                    if src_trim.is_empty() {
                        continue;
                    }
                    let rest_opt = if let Some(r) = normalized.strip_prefix(src_trim) {
                        Some(r)
                    } else if let Some(r) = with_slash.strip_prefix(src_trim) {
                        Some(r)
                    } else if !src_trim.ends_with('/') {
                        let with_s = format!("{src_trim}/");
                        with_slash.strip_prefix(&with_s)
                    } else {
                        None
                    };
                    let Some(rest_raw) = rest_opt else {
                        continue;
                    };
                    let rest_clean = rest_raw.trim_start_matches('/');
                    if !is_safe_redirect_capture(rest_clean) {
                        continue;
                    }
                    let expanded = if target_url.contains("$rest") {
                        let rep = target_url.replace("$rest", rest_clean);
                        if rest_clean.is_empty() && rep.contains("//") && !rep.contains("://") {
                            rep.replace("//", "/")
                        } else {
                            rep
                        }
                    } else {
                        target_url.clone()
                    };
                    let Some(safe_target) =
                        finalize_expanded_redirect_target(&target_url, &expanded)
                    else {
                        continue;
                    };
                    (2_u8, safe_target)
                }
                "regex" => {
                    let pat = src_path.trim();
                    if pat.is_empty() || pat.len() > 256 {
                        continue;
                    }
                    let Ok(re) = regex::Regex::new(pat) else {
                        continue;
                    };
                    let Some(caps) = re
                        .captures(&normalized)
                        .or_else(|| re.captures(without_slash))
                    else {
                        continue;
                    };
                    let Some(safe_target) = expand_regex_captures(&target_url, &caps) else {
                        continue;
                    };
                    (1_u8, safe_target)
                }
                _ => {
                    let s = src_path.trim();
                    if s != normalized && s != with_slash && s != without_slash {
                        continue;
                    }
                    if !is_safe_redirect_target(&target_url) {
                        continue;
                    }
                    (3_u8, target_url.clone())
                }
            };

            let final_target = if preserve_query {
                append_unmatched_query_params(&resolved_target, &req_pairs, &consumed_keys)
            } else {
                resolved_target
            };
            if !is_safe_redirect_target(&final_target) {
                continue;
            }

            let norm_action = if action_type.trim().eq_ignore_ascii_case("rewrite_200") {
                "rewrite_200".to_string()
            } else {
                "redirect".to_string()
            };

            let score = (
                if has_query_match { 1_u8 } else { 0_u8 },
                type_rank,
                q_cond_count,
                src_path.len(),
                -id,
            );
            let candidate = MatchedRedirect {
                id,
                target_url: final_target,
                status_code,
                action_type: norm_action,
                preserve_query,
                has_query_match,
            };

            let replace = match &best {
                None => true,
                Some((best_score, _)) => score > *best_score,
            };
            if replace {
                best = Some((score, candidate));
            }
        }

        if let Some((_, matched)) = best {
            let _ = conn.execute(
                "UPDATE daypress_redirects SET hits = hits + 1 WHERE id = ?1",
                params![matched.id],
            );
            Some(matched)
        } else {
            None
        }
    }

    /// Checks if an incoming request path matches an active redirect rule (with or without trailing slash).
    /// Increments the hit counter when matched.
    pub fn match_redirect_and_increment(&self, request_path: &str) -> Option<(String, u16)> {
        self.match_redirect_and_increment_with_query(request_path, "")
            .map(|m| (m.target_url, m.status_code))
    }

    /// Checks whether thank-you `dp_lead` token gating is enabled for a given post/page
    /// via `_dp_thankyou_guard` post meta OR a matching FormStudio `thankyou_guard_enabled` target path.
    pub fn is_thankyou_guard_enabled_for_post(
        &self,
        post: &DaypressPostResponse,
        request_path: &str,
    ) -> bool {
        if let Some(meta_val) = post
            .meta
            .as_object()
            .and_then(|m| m.get("_dp_thankyou_guard"))
        {
            let is_enabled = match meta_val {
                serde_json::Value::Bool(b) => *b,
                serde_json::Value::Number(n) => n.as_i64().unwrap_or(0) != 0,
                serde_json::Value::String(s) => {
                    matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")
                }
                _ => false,
            };
            if is_enabled {
                return true;
            }
        }

        let norm_req = request_path
            .split(['?', '#'])
            .next()
            .unwrap_or(request_path)
            .trim()
            .trim_end_matches('/');
        let post_slug_path = format!("/{}", post.slug.trim_matches('/'));
        if let Ok(forms) = self.list_forms() {
            for (f, _) in forms {
                if let Ok(fs) = serde_json::from_str::<FormSettings>(&f.settings_json) {
                    if fs.thankyou_guard_enabled && !fs.redirect_url.trim().is_empty() {
                        let target_path = fs
                            .redirect_url
                            .trim()
                            .split(['?', '#'])
                            .next()
                            .unwrap_or("")
                            .trim_end_matches('/');
                        if !target_path.is_empty()
                            && (target_path == norm_req || target_path == post_slug_path)
                        {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn record_404_hit(&self, request_path: &str, referrer: &str, user_agent: &str) {
        if let Ok(conn) = self.conn.lock() {
            let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let _ = conn.execute(
                r#"INSERT INTO daypress_404_log (request_path, referrer, user_agent, hits, last_seen_at)
                   VALUES (?1, ?2, ?3, 1, ?4)
                   ON CONFLICT(request_path) DO UPDATE SET
                       hits = daypress_404_log.hits + 1,
                       referrer = CASE WHEN excluded.referrer != '' THEN excluded.referrer ELSE daypress_404_log.referrer END,
                       user_agent = CASE WHEN excluded.user_agent != '' THEN excluded.user_agent ELSE daypress_404_log.user_agent END,
                       last_seen_at = excluded.last_seen_at"#,
                params![request_path, referrer, user_agent, now],
            );
        }
    }

    pub fn list_404_logs(&self, limit: i64) -> Result<Vec<NotFoundLogEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, request_path, referrer, user_agent, hits, last_seen_at FROM daypress_404_log ORDER BY hits DESC, last_seen_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(NotFoundLogEntry {
                id: r.get(0)?,
                path: r.get(1)?,
                referrer: r.get(2)?,
                user_agent: r.get(3)?,
                hits: r.get(4)?,
                last_seen: r.get(5)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn clear_404_logs(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let count = conn.execute("DELETE FROM daypress_404_log", [])?;
        Ok(count)
    }

    // =========================================================================
    // NATIVE SUBSYSTEMS: PLUGIN ECOSYSTEM REGISTRY & COMMUNITY EXTENSIONS
    // =========================================================================

    pub(crate) fn activate_builtin_plugin_with_conn(conn: &Connection, slug: &str) {
        if crate::plugins::is_core_feature_slug(slug) {
            return;
        }
        let _ = Self::ensure_builtin_plugins_seeded_with_conn(conn);
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let _ = conn.execute(
            "UPDATE daypress_plugins SET is_active = 1, updated_at = ?2 WHERE slug = ?1",
            params![slug, now],
        );
        if let Ok(mut stmt) = conn.prepare(
            "SELECT slug FROM daypress_plugins WHERE is_active = 1 ORDER BY is_builtin DESC, name ASC",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                let active: Vec<String> = rows.flatten().collect();
                if let Ok(json_str) = serde_json::to_string(&active) {
                    let _ = conn.execute(
                        "INSERT INTO options (option_name, option_value) VALUES ('daypress_active_plugins', ?1)
                         ON CONFLICT(option_name) DO UPDATE SET option_value = excluded.option_value",
                        params![json_str],
                    );
                }
            }
        }
    }

    pub fn ensure_builtin_plugins_seeded_with_conn(conn: &Connection) -> Result<()> {
        let catalog_ready: Option<String> = conn
            .query_row(
                "SELECT option_value FROM options WHERE option_name = 'daypress_plugins_catalog_v100_core_split'",
                [],
                |r| r.get(0),
            )
            .ok();
        let preexisting_builtin_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM daypress_plugins WHERE is_builtin = 1",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if catalog_ready.as_deref() == Some("1") && preexisting_builtin_count == 6 {
            return Ok(());
        }

        // Preserve active cookie-consent state on upgraded DBs before purging core rows from `daypress_plugins`.
        let cookie_plugin_was_active: bool = conn
            .query_row(
                "SELECT is_active FROM daypress_plugins WHERE slug = 'daypress-cookie-consent'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|v| v != 0)
            .unwrap_or(false);
        if cookie_plugin_was_active {
            let existing_banner_opt: Option<String> = conn
                .query_row(
                    "SELECT option_value FROM options WHERE option_name = 'daypress_cookie_banner_enabled'",
                    [],
                    |r| r.get(0),
                )
                .ok();
            if existing_banner_opt.is_none() {
                let _ = conn.execute(
                    "INSERT INTO options (option_name, option_value) VALUES ('daypress_cookie_banner_enabled', '1')
                     ON CONFLICT(option_name) DO NOTHING",
                    [],
                );
            }
        }

        // Purge built-in Core features that are no longer treated as plugins.
        for core_slug in crate::plugins::CORE_FEATURE_SLUGS {
            let _ = conn.execute(
                "DELETE FROM daypress_plugins WHERE slug = ?1",
                params![core_slug],
            );
        }

        let remaining_preexisting_builtin: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM daypress_plugins WHERE is_builtin = 1",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        for manifest in crate::plugins::builtin_plugins_catalog() {
            let mut default_cfg = std::collections::HashMap::new();
            for field in &manifest.settings_schema {
                default_cfg.insert(field.key.clone(), field.default_value.clone());
            }
            let default_active = false;
            let manifest_json =
                serde_json::to_string(&manifest).unwrap_or_else(|_| "{}".to_string());
            let config_json =
                serde_json::to_string(&default_cfg).unwrap_or_else(|_| "{}".to_string());

            let _ = conn.execute(
                r#"INSERT INTO daypress_plugins (slug, name, version, description, category, is_builtin, is_active, manifest_json, config_json, updated_at)
                   VALUES (?1, ?2, ?3, ?4, 'builtin', 1, ?5, ?6, ?7, ?8)
                   ON CONFLICT(slug) DO UPDATE SET
                       name = excluded.name,
                       version = excluded.version,
                       description = excluded.description,
                       is_builtin = 1,
                       manifest_json = excluded.manifest_json"#,
                params![
                    manifest.slug,
                    manifest.name,
                    manifest.version,
                    manifest.description,
                    if default_active { 1 } else { 0 },
                    manifest_json,
                    config_json,
                    now,
                ],
            );
        }

        // One-time migration: ensure pre-0.9 databases reset built-in plugins to deactivated by default.
        let migrated: Option<String> = conn
            .query_row(
                "SELECT option_value FROM options WHERE option_name = 'daypress_plugins_default_inactive_v09'",
                [],
                |r| r.get(0),
            )
            .ok();
        if migrated.is_none() {
            if remaining_preexisting_builtin > 0 {
                let _ = conn.execute(
                    "UPDATE daypress_plugins SET is_active = 0 WHERE is_builtin = 1",
                    [],
                );
            }
            let _ = conn.execute(
                "INSERT INTO options (option_name, option_value) VALUES ('daypress_plugins_default_inactive_v09', '1')
                 ON CONFLICT(option_name) DO UPDATE SET option_value = '1'",
                [],
            );
        }

        // Re-synchronize `active_plugins` and `daypress_active_plugins` so purged Core slugs are removed.
        if let Ok(mut stmt) = conn.prepare(
            "SELECT slug FROM daypress_plugins WHERE is_active = 1 ORDER BY is_builtin DESC, name ASC",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                let active: Vec<String> = rows.flatten().collect();
                if let Ok(json_str) = serde_json::to_string(&active) {
                    let _ = conn.execute(
                        "INSERT INTO options (option_name, option_value) VALUES ('active_plugins', ?1)
                         ON CONFLICT(option_name) DO UPDATE SET option_value = excluded.option_value",
                        params![json_str],
                    );
                    let _ = conn.execute(
                        "INSERT INTO options (option_name, option_value) VALUES ('daypress_active_plugins', ?1)
                         ON CONFLICT(option_name) DO UPDATE SET option_value = excluded.option_value",
                        params![json_str],
                    );
                }
            }
        }

        let _ = conn.execute(
            "INSERT INTO options (option_name, option_value) VALUES ('daypress_plugins_catalog_v100_core_split', '1')
             ON CONFLICT(option_name) DO UPDATE SET option_value = '1'",
            [],
        );

        Ok(())
    }

    pub fn get_active_installed_plugins(&self) -> Result<Vec<InstalledPluginRecord>> {
        let conn = self.conn.lock().unwrap();
        let _ = Self::ensure_builtin_plugins_seeded_with_conn(&conn);
        let mut stmt = conn.prepare_cached(
            "SELECT slug, name, version, description, is_builtin, is_active, manifest_json, config_json, updated_at FROM daypress_plugins WHERE is_active = 1 ORDER BY is_builtin DESC, name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let slug: String = r.get(0)?;
            let name: String = r.get(1)?;
            let version: String = r.get(2)?;
            let description: String = r.get(3)?;
            let is_builtin: i64 = r.get(4)?;
            let is_active: i64 = r.get(5)?;
            let manifest_raw: String = r.get(6)?;
            let config_raw: String = r.get(7)?;
            let updated_at: String = r.get(8)?;

            let manifest: PluginManifest =
                serde_json::from_str(&manifest_raw).unwrap_or_else(|_| PluginManifest {
                    slug: slug.clone(),
                    name: name.clone(),
                    version: version.clone(),
                    author: "Community".to_string(),
                    description: description.clone(),
                    settings_url: None,
                    is_builtin: is_builtin != 0,
                    settings_schema: vec![],
                    hooks: PluginHooksManifest::default(),
                });
            let config: std::collections::HashMap<String, String> =
                serde_json::from_str(&config_raw).unwrap_or_default();

            Ok(InstalledPluginRecord {
                manifest,
                active: is_active != 0,
                config,
                installed_at: updated_at,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn get_all_installed_plugins(&self) -> Result<Vec<InstalledPluginRecord>> {
        let conn = self.conn.lock().unwrap();
        let _ = Self::ensure_builtin_plugins_seeded_with_conn(&conn);
        let mut stmt = conn.prepare(
            "SELECT slug, name, version, description, is_builtin, is_active, manifest_json, config_json, updated_at FROM daypress_plugins ORDER BY is_builtin DESC, name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let slug: String = r.get(0)?;
            let name: String = r.get(1)?;
            let version: String = r.get(2)?;
            let description: String = r.get(3)?;
            let is_builtin: i64 = r.get(4)?;
            let is_active: i64 = r.get(5)?;
            let manifest_raw: String = r.get(6)?;
            let config_raw: String = r.get(7)?;
            let updated_at: String = r.get(8)?;

            let manifest: PluginManifest =
                serde_json::from_str(&manifest_raw).unwrap_or_else(|_| PluginManifest {
                    slug: slug.clone(),
                    name: name.clone(),
                    version: version.clone(),
                    author: "Community".to_string(),
                    description: description.clone(),
                    settings_url: None,
                    is_builtin: is_builtin != 0,
                    settings_schema: vec![],
                    hooks: PluginHooksManifest::default(),
                });
            let config: std::collections::HashMap<String, String> =
                serde_json::from_str(&config_raw).unwrap_or_default();

            Ok(InstalledPluginRecord {
                manifest,
                active: is_active != 0,
                config,
                installed_at: updated_at,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn get_installed_plugin(&self, slug: &str) -> Result<Option<InstalledPluginRecord>> {
        let all = self.get_all_installed_plugins()?;
        Ok(all.into_iter().find(|p| p.manifest.slug == slug))
    }

    pub fn is_plugin_active(&self, slug: &str) -> bool {
        if crate::plugins::is_core_feature_slug(slug) {
            return false;
        }
        if let Ok(conn) = self.conn.lock() {
            let res: Result<i64> = conn.query_row(
                "SELECT is_active FROM daypress_plugins WHERE slug = ?1",
                params![slug],
                |r| r.get(0),
            );
            matches!(res, Ok(v) if v != 0)
        } else {
            false
        }
    }

    pub fn toggle_plugin_status(&self, slug: &str, active: Option<bool>) -> Result<bool> {
        if crate::plugins::is_core_feature_slug(slug) {
            return Err(rusqlite::Error::InvalidParameterName(format!(
                "'{}' is a built-in Daypress Core feature and is not managed as a plugin.",
                slug
            )));
        }
        let conn = self.conn.lock().unwrap();
        let _ = Self::ensure_builtin_plugins_seeded_with_conn(&conn);
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let current: Option<i64> = conn
            .query_row(
                "SELECT is_active FROM daypress_plugins WHERE slug = ?1",
                params![slug],
                |r| r.get(0),
            )
            .ok();

        let new_state = match (active, current) {
            (Some(explicit), _) => explicit,
            (None, Some(cur)) => cur == 0,
            (None, None) => true,
        };

        let updated = conn.execute(
            "UPDATE daypress_plugins SET is_active = ?1, updated_at = ?2 WHERE slug = ?3",
            params![if new_state { 1 } else { 0 }, now, slug],
        )?;

        if updated == 0 {
            // If toggling a known catalog plugin not yet in daypress_plugins, insert it
            let manifest = if let Some(m) = crate::plugins::builtin_manifest(slug) {
                m
            } else {
                PluginManifest {
                    slug: slug.to_string(),
                    name: slug.replace('-', " "),
                    version: "1.0.0".to_string(),
                    author: "Daypress Community".to_string(),
                    description: "Installed via Daypress Plugin Directory.".to_string(),
                    settings_url: None,
                    is_builtin: false,
                    settings_schema: vec![],
                    hooks: PluginHooksManifest::default(),
                }
            };
            let is_builtin = manifest.is_builtin;
            let manifest_json =
                serde_json::to_string(&manifest).unwrap_or_else(|_| "{}".to_string());
            conn.execute(
                "INSERT INTO daypress_plugins (slug, name, version, description, category, is_builtin, is_active, manifest_json, config_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '{}', ?9)",
                params![
                    slug,
                    manifest.name,
                    manifest.version,
                    manifest.description,
                    if is_builtin { "builtin" } else { "community" },
                    if is_builtin { 1 } else { 0 },
                    if new_state { 1 } else { 0 },
                    manifest_json,
                    now
                ],
            )?;
        }

        // Also keep legacy `active_plugins` wp_option synchronized
        let active_slugs: Vec<String> = conn
            .prepare("SELECT slug FROM daypress_plugins WHERE is_active = 1")
            .and_then(|mut s| {
                let rows = s.query_map([], |r| r.get::<_, String>(0))?;
                Ok(rows.filter_map(|r| r.ok()).collect())
            })
            .unwrap_or_default();
        if let Ok(json_str) = serde_json::to_string(&active_slugs) {
            let _ = conn.execute(
                "INSERT INTO options (option_name, option_value) VALUES ('active_plugins', ?1)
                 ON CONFLICT(option_name) DO UPDATE SET option_value = excluded.option_value",
                params![json_str],
            );
        }

        Ok(new_state)
    }

    pub fn save_plugin_config(
        &self,
        slug: &str,
        config: &std::collections::HashMap<String, String>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let config_json = serde_json::to_string(config).unwrap_or_else(|_| "{}".to_string());
        conn.execute(
            "UPDATE daypress_plugins SET config_json = ?1, updated_at = ?2 WHERE slug = ?3",
            params![config_json, now, slug],
        )?;
        Ok(())
    }

    pub fn install_custom_plugin(
        &self,
        manifest: &PluginManifest,
        initial_config: Option<&std::collections::HashMap<String, String>>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let mut cfg = std::collections::HashMap::new();
        for field in &manifest.settings_schema {
            cfg.insert(field.key.clone(), field.default_value.clone());
        }
        if let Some(overrides) = initial_config {
            for (k, v) in overrides {
                cfg.insert(k.clone(), v.clone());
            }
        }
        let manifest_json = serde_json::to_string(manifest).unwrap_or_else(|_| "{}".to_string());
        let config_json = serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".to_string());

        conn.execute(
            r#"INSERT INTO daypress_plugins (slug, name, version, description, category, is_builtin, is_active, manifest_json, config_json, updated_at)
               VALUES (?1, ?2, ?3, ?4, 'community', 0, 1, ?5, ?6, ?7)
               ON CONFLICT(slug) DO UPDATE SET
                   name = excluded.name,
                   version = excluded.version,
                   description = excluded.description,
                   is_active = 1,
                   manifest_json = excluded.manifest_json,
                   config_json = excluded.config_json,
                   updated_at = excluded.updated_at"#,
            params![
                manifest.slug,
                manifest.name,
                manifest.version,
                manifest.description,
                manifest_json,
                config_json,
                now
            ],
        )?;
        Ok(())
    }

    pub fn uninstall_custom_plugin(&self, slug: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let rows = conn.execute(
            "DELETE FROM daypress_plugins WHERE slug = ?1 AND is_builtin = 0",
            params![slug],
        )?;
        Ok(rows > 0)
    }

    // =========================================================================
    // NATIVE SUBSYSTEMS: HOT SQLITE SNAPSHOT & BACKUP MANAGER
    // =========================================================================

    pub fn list_backup_snapshots(&self) -> Result<Vec<BackupSnapshotItem>> {
        let _ = fs::create_dir_all("backups");
        let mut items = Vec::new();
        if let Ok(entries) = fs::read_dir("backups") {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                    if fname.ends_with(".sqlite") || fname.ends_with(".db") {
                        let meta = entry.metadata().ok();
                        let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                        let created_at = meta
                            .and_then(|m| m.modified().ok())
                            .map(|t| {
                                let dt: chrono::DateTime<Utc> = t.into();
                                dt.format("%Y-%m-%d %H:%M:%S UTC").to_string()
                            })
                            .unwrap_or_else(|| "Unknown".to_string());
                        items.push(BackupSnapshotItem {
                            filename: fname.to_string(),
                            size_bytes,
                            created_at,
                            format: "sqlite".to_string(),
                        });
                    }
                }
            }
        }
        items.sort_by(|a, b| b.filename.cmp(&a.filename));
        Ok(items)
    }

    pub fn create_sqlite_snapshot(&self, label: Option<&str>) -> Result<BackupSnapshotItem> {
        let _ = fs::create_dir_all("backups");
        let timestamp = Utc::now().format("%Y%m%d_%H%M%S").to_string();
        let clean_label: String = label
            .unwrap_or("snapshot")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(24)
            .collect();
        let prefix = if clean_label.is_empty() {
            "snapshot"
        } else {
            &clean_label
        };
        let filename = format!("daypress_{}_{}.sqlite", prefix, timestamp);
        let target_path = Path::new("backups").join(&filename);
        if target_path.exists() {
            let _ = fs::remove_file(&target_path);
        }

        let escaped_path = target_path
            .to_string_lossy()
            .replace('\\', "/")
            .replace('\'', "''");
        {
            let conn = self.conn.lock().unwrap();
            conn.execute_batch(&format!("VACUUM INTO '{}';", escaped_path))?;
        }

        let size_bytes = fs::metadata(&target_path).map(|m| m.len()).unwrap_or(0);
        Ok(BackupSnapshotItem {
            filename,
            size_bytes,
            created_at: Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string(),
            format: "sqlite".to_string(),
        })
    }

    pub fn delete_backup_snapshot(&self, filename: &str) -> Result<bool> {
        let Some(safe_name) = crate::media::sanitize_filename(filename) else {
            return Ok(false);
        };
        let path = Path::new("backups").join(safe_name);
        if path.exists() {
            Ok(fs::remove_file(path).is_ok())
        } else {
            Ok(false)
        }
    }

    pub fn restore_sqlite_snapshot(&self, filename: &str) -> Result<bool> {
        let Some(safe_name) = crate::media::sanitize_filename(filename) else {
            return Ok(false);
        };
        let backup_path = Path::new("backups").join(safe_name);
        if !backup_path.exists() {
            return Ok(false);
        }

        let conn = self.conn.lock().unwrap();
        let escaped_path = backup_path
            .to_string_lossy()
            .replace('\\', "/")
            .replace('\'', "''");
        conn.execute(
            &format!("ATTACH DATABASE '{}' AS snap_db;", escaped_path),
            [],
        )?;

        let tables = [
            "options",
            "posts",
            "postmeta",
            "terms",
            "term_taxonomy",
            "term_relationships",
            "comments",
            "users",
            "usermeta",
            "daypress_forms",
            "daypress_form_entries",
            "daypress_redirects",
            "daypress_plugins",
        ];
        let mut from_neopress = false;
        for tbl in tables {
            // A table the snapshot lacks is left alone instead of being emptied.
            let Some(source) = crate::legacy::snapshot_table(&conn, "snap_db", tbl)
                .ok()
                .flatten()
            else {
                continue;
            };
            from_neopress |= source != tbl;
            let _ = conn.execute(&format!("DELETE FROM main.{tbl};"), []);
            let _ = conn.execute(
                &format!("INSERT OR IGNORE INTO main.{tbl} SELECT * FROM snap_db.\"{source}\";"),
                [],
            );
        }
        let _ = conn.execute("DETACH DATABASE snap_db;", []);
        if from_neopress {
            crate::legacy::upgrade_data(&conn)?;
        }
        Ok(true)
    }

    // =========================================================================
    // NATIVE SUBSYSTEMS: TRANSACTIONAL EMAIL LOGGING
    // =========================================================================

    pub fn log_email(
        &self,
        recipient: &str,
        subject: &str,
        transport: &str,
        status: &str,
        latency_ms: i64,
        error_message: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            r#"INSERT INTO daypress_email_log 
               (recipient, subject, transport, status, latency_ms, error_message, created_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"#,
            params![
                recipient,
                subject,
                transport,
                status,
                latency_ms,
                error_message,
                now
            ],
        )?;
        Ok(())
    }

    pub fn get_email_logs(&self, limit: i64) -> Result<Vec<EmailLogEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"SELECT id, recipient, subject, transport, status, latency_ms, error_message, created_at,
                      COALESCE(delivery_mode, 'live'),
                      COALESCE(effective_recipient, ''),
                      COALESCE(from_email, ''),
                      COALESCE(reply_to, ''),
                      provider_message_id,
                      COALESCE(source, 'site'),
                      COALESCE(category, 'transactional')
               FROM daypress_email_log
               ORDER BY id DESC LIMIT ?1"#,
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(EmailLogEntry {
                id: r.get(0)?,
                recipient: r.get(1)?,
                subject: r.get(2)?,
                transport: r.get(3)?,
                status: r.get(4)?,
                latency_ms: r.get(5)?,
                error_message: r.get(6)?,
                created_at: r.get(7)?,
                delivery_mode: r.get(8)?,
                effective_recipient: r.get(9)?,
                from_email: r.get(10)?,
                reply_to: r.get(11)?,
                provider_message_id: r.get(12)?,
                source: r.get(13)?,
                category: r.get(14)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }
}

fn collect_ast_form_ids(val: &serde_json::Value, out: &mut Vec<i64>, default_form_id: Option<i64>) {
    match val {
        serde_json::Value::Object(map) => {
            let is_form_node = map
                .get("type")
                .and_then(|v| v.as_str())
                .is_some_and(|t| t == "Form" || t == "NativeForm");
            if is_form_node {
                let fid = map
                    .get("data")
                    .and_then(|d| d.get("form_id"))
                    .or_else(|| map.get("form_id"))
                    .and_then(|v| {
                        v.as_i64()
                            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
                    })
                    .filter(|&id| id > 0)
                    .or(default_form_id);
                if let Some(id) = fid {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
            // Also detect shortcodes inside Text / CustomHtml / Shortcode nodes
            for key in ["content_html", "raw", "code", "html"] {
                if let Some(s) = map.get(key).and_then(|v| v.as_str()) {
                    for fid in extract_form_ids_from_text(s, default_form_id) {
                        if !out.contains(&fid) {
                            out.push(fid);
                        }
                    }
                }
            }
            for child in map.values() {
                collect_ast_form_ids(child, out, default_form_id);
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_ast_form_ids(item, out, default_form_id);
            }
        }
        _ => {}
    }
}

fn extract_form_ids_from_layout_str(raw: &str, default_form_id: Option<i64>) -> Vec<i64> {
    let mut out = Vec::new();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return out;
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        collect_ast_form_ids(&val, &mut out, default_form_id);
    }
    out
}

fn parse_px_val(opt: Option<&str>) -> Option<f64> {
    let raw = opt?.trim();
    let stripped = raw.strip_suffix("px").unwrap_or(raw).trim();
    stripped.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn extract_form_ids_from_text(text: &str, default_form_id: Option<i64>) -> Vec<i64> {
    let mut out = Vec::new();
    if text.trim().is_empty() {
        return out;
    }
    static SC_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static ID_ATTR_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let sc_re =
        SC_RE.get_or_init(|| regex::Regex::new(r#"\[daypress_form(?:\s+([^\]]*))?\]"#).unwrap());
    let id_attr_re =
        ID_ATTR_RE.get_or_init(|| regex::Regex::new(r#"\bid\s*=\s*["']?(\d+)["']?"#).unwrap());
    for cap in sc_re.captures_iter(text) {
        let fid = cap
            .get(1)
            .and_then(|attrs| id_attr_re.captures(attrs.as_str()))
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i64>().ok())
            .filter(|&id| id > 0)
            .or(default_form_id);
        if let Some(id) = fid {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }

    static ATTR_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let attr_re = ATTR_RE.get_or_init(|| {
        regex::Regex::new(r#"(?:data-form-id=["'](\d+)["']|/forms/(\d+)/submit)"#).unwrap()
    });
    for cap in attr_re.captures_iter(text) {
        let fid = cap
            .get(1)
            .or_else(|| cap.get(2))
            .and_then(|m| m.as_str().parse::<i64>().ok())
            .filter(|&id| id > 0);
        if let Some(id) = fid {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

fn build_form_shortcode_block(form_id: i64, heading: Option<&str>) -> String {
    let mut block = String::new();
    if let Some(h) = heading.map(str::trim).filter(|s| !s.is_empty()) {
        block.push_str(&format!(
            "<!-- wp:heading -->\n<h2>{}</h2>\n<!-- /wp:heading -->\n\n",
            crate::templates::utils::escape_html(h)
        ));
    }
    block.push_str(&format!(
        "<!-- wp:shortcode -->\n[daypress_form id=\"{form_id}\"]\n<!-- /wp:shortcode -->"
    ));
    block
}

fn merge_shortcode_into_content(existing: &str, snippet: &str, prepend: bool) -> String {
    let trimmed = existing.trim();
    if trimmed.is_empty() {
        snippet.to_string()
    } else if prepend {
        format!("{snippet}\n\n{trimmed}")
    } else {
        format!("{trimmed}\n\n{snippet}")
    }
}

/// Canonical starter form presets shared by the Form Builder UI and MCP `daypress_create_form`.
pub fn starter_form_preset(preset: &str) -> (String, Vec<FormFieldSchema>, FormSettings) {
    match preset.trim().to_ascii_lowercase().as_str() {
        "quote" | "lead_funnel" | "funnel" => {
            let mut timeline_scores = std::collections::HashMap::new();
            timeline_scores.insert("Within 30 days".to_string(), 6);
            timeline_scores.insert("1–3 months".to_string(), 4);
            timeline_scores.insert("Just exploring".to_string(), 1);
            (
                "Quote Request Funnel".to_string(),
                vec![
                    FormFieldSchema {
                        name: "project_type".to_string(),
                        label: "What can we help you with?".to_string(),
                        field_type: "radio".to_string(),
                        required: true,
                        options: vec![
                            "New Website".to_string(),
                            "Redesign".to_string(),
                            "Lead Generation".to_string(),
                        ],
                        auto_advance: true,
                        width: "full".to_string(),
                        step: 1,
                        ..Default::default()
                    },
                    FormFieldSchema {
                        name: "timeline".to_string(),
                        label: "Target timeline".to_string(),
                        field_type: "radio".to_string(),
                        required: true,
                        options: vec![
                            "Within 30 days".to_string(),
                            "1–3 months".to_string(),
                            "Just exploring".to_string(),
                        ],
                        option_scores: timeline_scores,
                        width: "full".to_string(),
                        step: 1,
                        ..Default::default()
                    },
                    FormFieldSchema {
                        name: "budget".to_string(),
                        label: "Estimated budget".to_string(),
                        field_type: "range".to_string(),
                        min: Some(1500.0),
                        max: Some(25000.0),
                        step_increment: Some(500.0),
                        default_value: "5000".to_string(),
                        unit_prefix: "€".to_string(),
                        width: "full".to_string(),
                        step: 2,
                        ..Default::default()
                    },
                    FormFieldSchema {
                        name: "full_name".to_string(),
                        label: "Full Name".to_string(),
                        field_type: "text".to_string(),
                        required: true,
                        placeholder: "Alex van Dijk".to_string(),
                        width: "half".to_string(),
                        step: 2,
                        ..Default::default()
                    },
                    FormFieldSchema {
                        name: "email".to_string(),
                        label: "Work Email".to_string(),
                        field_type: "email".to_string(),
                        required: true,
                        placeholder: "alex@company.nl".to_string(),
                        validator_preset: "email".to_string(),
                        width: "half".to_string(),
                        step: 2,
                        ..Default::default()
                    },
                    FormFieldSchema {
                        name: "phone".to_string(),
                        label: "Phone Number".to_string(),
                        field_type: "tel".to_string(),
                        placeholder: "+31 6 12345678".to_string(),
                        width: "half".to_string(),
                        step: 2,
                        ..Default::default()
                    },
                    FormFieldSchema {
                        name: "postcode".to_string(),
                        label: "Postcode".to_string(),
                        field_type: "text".to_string(),
                        placeholder: "1012 AB".to_string(),
                        validator_preset: "nl_postcode".to_string(),
                        width: "half".to_string(),
                        step: 2,
                        ..Default::default()
                    },
                    FormFieldSchema {
                        name: "privacy_consent".to_string(),
                        label: "I agree that my details may be used to prepare this quote."
                            .to_string(),
                        field_type: "consent".to_string(),
                        required: true,
                        width: "full".to_string(),
                        step: 2,
                        ..Default::default()
                    },
                ],
                FormSettings {
                    submit_label: "Request Quote".to_string(),
                    success_message:
                        "Thank you! We received your request and will reply within one business day."
                            .to_string(),
                    step_titles: vec![
                        "Project Scope".to_string(),
                        "Budget & Contact".to_string(),
                    ],
                    lead_scoring_enabled: true,
                    conversion_event_name: "generate_lead".to_string(),
                    ..Default::default()
                },
            )
        }
        "callback" => (
            "Callback Request".to_string(),
            vec![
                FormFieldSchema {
                    name: "name".to_string(),
                    label: "Your Name".to_string(),
                    field_type: "text".to_string(),
                    required: true,
                    width: "half".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "phone".to_string(),
                    label: "Phone Number".to_string(),
                    field_type: "tel".to_string(),
                    required: true,
                    placeholder: "06 12345678".to_string(),
                    width: "half".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "preferred_time".to_string(),
                    label: "Best time to call".to_string(),
                    field_type: "select".to_string(),
                    options: vec![
                        "Morning (09:00–12:00)".to_string(),
                        "Afternoon (12:00–17:00)".to_string(),
                        "Any time today".to_string(),
                    ],
                    width: "full".to_string(),
                    step: 1,
                    ..Default::default()
                },
            ],
            FormSettings {
                submit_label: "Call Me Back".to_string(),
                success_message: "Got it — we will call you back shortly.".to_string(),
                ..Default::default()
            },
        ),
        "newsletter" => (
            "Newsletter Signup".to_string(),
            vec![
                FormFieldSchema {
                    name: "first_name".to_string(),
                    label: "First Name".to_string(),
                    field_type: "text".to_string(),
                    width: "half".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "email".to_string(),
                    label: "Email Address".to_string(),
                    field_type: "email".to_string(),
                    required: true,
                    validator_preset: "email".to_string(),
                    width: "half".to_string(),
                    step: 1,
                    ..Default::default()
                },
            ],
            FormSettings {
                submit_label: "Subscribe".to_string(),
                success_message: "You are subscribed. Thank you!".to_string(),
                ..Default::default()
            },
        ),
        "application" | "upload" => (
            "Application & Document Upload".to_string(),
            vec![
                FormFieldSchema {
                    name: "full_name".to_string(),
                    label: "Full Name".to_string(),
                    field_type: "text".to_string(),
                    required: true,
                    width: "half".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "email".to_string(),
                    label: "Email Address".to_string(),
                    field_type: "email".to_string(),
                    required: true,
                    width: "half".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "attachment".to_string(),
                    label: "Upload Resume / Document (PDF or DOCX)".to_string(),
                    field_type: "file".to_string(),
                    required: true,
                    accept_extensions: ".pdf,.doc,.docx".to_string(),
                    max_file_size_mb: 10,
                    width: "full".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "notes".to_string(),
                    label: "Short Motivation".to_string(),
                    field_type: "textarea".to_string(),
                    width: "full".to_string(),
                    step: 1,
                    ..Default::default()
                },
            ],
            FormSettings {
                submit_label: "Submit Application".to_string(),
                ..Default::default()
            },
        ),
        "blank" => ("Untitled Form".to_string(), vec![], FormSettings::default()),
        _ => (
            "Contact Form".to_string(),
            vec![
                FormFieldSchema {
                    name: "name".to_string(),
                    label: "Full Name".to_string(),
                    field_type: "text".to_string(),
                    required: true,
                    placeholder: "Your full name".to_string(),
                    width: "half".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "email".to_string(),
                    label: "Email Address".to_string(),
                    field_type: "email".to_string(),
                    required: true,
                    placeholder: "name@company.com".to_string(),
                    validator_preset: "email".to_string(),
                    width: "half".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "phone".to_string(),
                    label: "Phone (Optional)".to_string(),
                    field_type: "tel".to_string(),
                    width: "full".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "message".to_string(),
                    label: "Message".to_string(),
                    field_type: "textarea".to_string(),
                    required: true,
                    placeholder: "How can we help?".to_string(),
                    width: "full".to_string(),
                    step: 1,
                    ..Default::default()
                },
            ],
            FormSettings::default(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redirects_exact_prefix_regex_query_match_and_upsert() {
        let db = Database::new_in_memory().expect("in-memory db");

        // 1. Multiple query-matched rules on the same source_path ("/") do not collide
        let r1 = db
            .create_redirect(&CreateRedirectRequest {
                source_path: "/".to_string(),
                target_url: "/onderzoek/".to_string(),
                status_code: 301,
                match_type: "exact".to_string(),
                query_match: "thema=onderzoek".to_string(),
                preserve_query: true,
                action_type: "rewrite_200".to_string(),
            })
            .expect("create r1");
        let r2 = db
            .create_redirect(&CreateRedirectRequest {
                source_path: "/".to_string(),
                target_url: "/advies/".to_string(),
                status_code: 301,
                match_type: "exact".to_string(),
                query_match: "thema=advies".to_string(),
                preserve_query: true,
                action_type: "redirect".to_string(),
            })
            .expect("create r2");
        assert_ne!(r1.id, r2.id);

        // Bare rule on "/" is outranked by query-matched rules when query matches
        let _bare = db
            .create_redirect(&CreateRedirectRequest {
                source_path: "/".to_string(),
                target_url: "/fallback/".to_string(),
                status_code: 302,
                match_type: "exact".to_string(),
                query_match: String::new(),
                preserve_query: true,
                action_type: "redirect".to_string(),
            })
            .expect("create bare");

        let m1 = db
            .match_redirect_and_increment_with_query("/", "thema=onderzoek&utm_source=google")
            .expect("match r1");
        assert_eq!(m1.action_type, "rewrite_200");
        assert_eq!(m1.target_url, "/onderzoek/?utm_source=google");

        let m2 = db
            .match_redirect_and_increment_with_query("/", "thema=advies")
            .expect("match r2");
        assert_eq!(m2.action_type, "redirect");
        assert_eq!(m2.target_url, "/advies/");

        // 2. Prefix ($rest) and Regex ($1/$2) rules + invalid regex resilience
        db.create_redirect(&CreateRedirectRequest {
            source_path: "/old-blog/".to_string(),
            target_url: "/artikelen/$rest".to_string(),
            status_code: 301,
            match_type: "prefix".to_string(),
            query_match: String::new(),
            preserve_query: true,
            action_type: "redirect".to_string(),
        })
        .expect("prefix rule");

        let mp = db
            .match_redirect_and_increment_with_query("/old-blog/2025/hello/", "ref=nl")
            .expect("prefix match");
        assert_eq!(mp.target_url, "/artikelen/2025/hello/?ref=nl");

        db.create_redirect(&CreateRedirectRequest {
            source_path: r"^/product/([a-z0-9-]+)/([0-9]+)/?$".to_string(),
            target_url: "/shop/$1?sku=$2".to_string(),
            status_code: 308,
            match_type: "regex".to_string(),
            query_match: String::new(),
            preserve_query: true,
            action_type: "redirect".to_string(),
        })
        .expect("regex rule");

        let mr = db
            .match_redirect_and_increment_with_query("/product/whisky-cask/42/", "cur=eur")
            .expect("regex match");
        assert_eq!(mr.status_code, 308);
        assert_eq!(mr.target_url, "/shop/whisky-cask?sku=42&cur=eur");

        // Invalid regex >256 or broken syntax must not panic
        db.create_redirect(&CreateRedirectRequest {
            source_path: "[unclosed".to_string(),
            target_url: "/nope".to_string(),
            status_code: 301,
            match_type: "regex".to_string(),
            ..Default::default()
        })
        .expect("invalid regex stored safely");
        assert!(db
            .match_redirect_and_increment_with_query("/unmatched-path/", "")
            .is_none());
    }

    #[test]
    fn test_redirect_blocks_open_redirect_and_unsafe_targets() {
        let db = Database::new_in_memory().expect("in-memory db");

        // Unsafe static targets rejected in create_redirect
        for bad in [
            "//evil.com/phish",
            r"/\evil.com",
            r"\evil.com",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "/ok\r\nLocation: https://evil.com",
            "$1",
        ] {
            assert!(
                db.create_redirect(&CreateRedirectRequest {
                    source_path: "/bad-static/".to_string(),
                    target_url: bad.to_string(),
                    status_code: 301,
                    ..Default::default()
                })
                .is_err(),
                "expected create_redirect to reject unsafe target {bad:?}"
            );
        }

        // Regex rule `^/legacy/(.*)$ -> /$1` must never redirect off-site
        db.create_redirect(&CreateRedirectRequest {
            source_path: r"^/legacy/(.*)$".to_string(),
            target_url: "/$1".to_string(),
            status_code: 301,
            match_type: "regex".to_string(),
            ..Default::default()
        })
        .expect("create legacy regex redirect");

        // Protocol-relative capture `/legacy//evil.com/` collapses safely to `/evil.com/` (never `//evil.com/`)
        if let Some(m) = db.match_redirect_and_increment_with_query("/legacy//evil.com/", "") {
            assert!(
                m.target_url.starts_with('/') && !m.target_url.starts_with("//"),
                "must never expand to protocol-relative URL, got {}",
                m.target_url
            );
            assert!(is_safe_redirect_target(&m.target_url));
        }

        // Scheme / backslash / control-char captures must be rejected outright
        assert!(db
            .match_redirect_and_increment_with_query("/legacy/https://evil.com", "")
            .is_none());
        assert!(db
            .match_redirect_and_increment_with_query(r"/legacy/\evil.com", "")
            .is_none());
        assert!(db
            .match_redirect_and_increment_with_query("/legacy/javascript:alert(1)", "")
            .is_none());

        // Prefix `$rest` must also reject scheme / backslash captures
        db.create_redirect(&CreateRedirectRequest {
            source_path: "/go-rel/".to_string(),
            target_url: "/dest/$rest".to_string(),
            status_code: 302,
            match_type: "prefix".to_string(),
            ..Default::default()
        })
        .expect("create prefix redirect");
        assert!(db
            .match_redirect_and_increment_with_query("/go-rel/https://evil.com", "")
            .is_none());
        assert!(db
            .match_redirect_and_increment_with_query(r"/go-rel/\evil.com", "")
            .is_none());
        assert_eq!(
            db.match_redirect_and_increment_with_query("/go-rel/safe-page", "")
                .expect("safe prefix match")
                .target_url,
            "/dest/safe-page"
        );
    }

    #[test]
    fn test_thankyou_guard_post_meta_and_form_target() {
        let db = Database::new_in_memory().expect("in-memory db");
        let mut post = DaypressPostResponse {
            slug: "bedankt".to_string(),
            ..Default::default()
        };
        assert!(!db.is_thankyou_guard_enabled_for_post(&post, "/bedankt/"));

        post.meta = serde_json::json!({ "_dp_thankyou_guard": true });
        assert!(db.is_thankyou_guard_enabled_for_post(&post, "/bedankt/"));

        post.meta = serde_json::json!({});
        db.save_form_record(&CreateFormRequest {
            id: Some(9),
            title: "Lead Form".to_string(),
            fields: vec![],
            settings: FormSettings {
                redirect_url: "/bedankt?src=form".to_string(),
                thankyou_guard_enabled: true,
                ..Default::default()
            },
        })
        .expect("save form");
        assert!(db.is_thankyou_guard_enabled_for_post(&post, "/bedankt/"));
    }
}
