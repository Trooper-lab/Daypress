//! Post creation, update, duplication, trash, and deletion (`adapters/database/posts_write.rs`).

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

impl Database {
    /// Slugs that would be shadowed by a built-in route, so content can never claim them.
    const RESERVED_SLUGS: [&'static str; 19] = [
        "admin",
        "author",
        "category",
        "feed",
        "go",
        "login",
        "logout",
        "d-admin",
        "newsletter",
        "page",
        "robots.txt",
        "search",
        "sitemap.xml",
        "static",
        "studio",
        "tag",
        "uploads",
        "wp-admin",
        "wp-json",
    ];

    /// Returns `desired` (or `untitled`) made unique across all routable content in the same language,
    /// appending `-2`, `-3`, … like WordPress.
    pub(crate) fn unique_post_slug_for_lang(
        conn: &Connection,
        desired: &str,
        exclude_id: Option<i64>,
        lang_code: &str,
    ) -> Result<String> {
        let base = if desired.trim().is_empty() {
            "untitled".to_string()
        } else {
            desired.trim().to_string()
        };
        let def_lang = Self::get_default_language_code_with_conn(conn);
        let eff_lang = if lang_code.trim().is_empty() {
            def_lang.as_str()
        } else {
            lang_code.trim()
        };
        let taken = |candidate: &str| -> Result<bool> {
            if Self::RESERVED_SLUGS.contains(&candidate) {
                return Ok(true);
            }
            conn.query_row(
                "SELECT COUNT(*)
                   FROM posts p
                   LEFT JOIN daypress_translations tr ON tr.object_type = 'post' AND tr.object_id = p.ID
                   WHERE p.post_name = ?1 AND p.ID <> ?2
                     AND p.post_type NOT IN ('nav_menu_item', 'revision', 'elementor_library')
                     AND p.post_status <> 'trash'
                     AND LOWER(COALESCE(NULLIF(tr.lang_code, ''), ?3)) = LOWER(?4)",
                params![candidate, exclude_id.unwrap_or(-1), def_lang, eff_lang],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n > 0)
        };
        if !taken(&base)? {
            return Ok(base);
        }
        let mut n = 2;
        loop {
            let candidate = format!("{}-{}", base, n);
            if !taken(&candidate)? {
                return Ok(candidate);
            }
            n += 1;
        }
    }

    pub fn create_post(&self, req: &CreatePostRequest) -> Result<DaypressPostResponse> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let desired = match &req.slug {
            Some(s) if !s.trim().is_empty() => generated_slugify::slugify(s.trim()),
            _ => generated_slugify::slugify(&req.title),
        };
        let req_lang = req
            .lang_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| Self::get_default_language_code_with_conn(&conn));
        let slug = Self::unique_post_slug_for_lang(&conn, &desired, None, &req_lang)?;

        let is_pw = !req.password.as_deref().unwrap_or("").trim().is_empty();
        let is_gated = matches!(
            req.member_gate
                .as_deref()
                .map(str::trim)
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("subscribers_only" | "members_only")
        );
        let excerpt = req.excerpt.clone().unwrap_or_else(|| {
            if is_pw {
                String::new()
            } else if is_gated {
                if let Some(more_idx) = req.content.find("<!--more-->") {
                    req.content[..more_idx].to_string()
                } else {
                    String::new()
                }
            } else if req.content.chars().count() > 140 {
                let prefix: String = req.content.chars().take(140).collect();
                format!("{}...", prefix)
            } else {
                req.content.clone()
            }
        });
        let parent = req.parent.unwrap_or(0);
        let menu_order = req.menu_order.unwrap_or(0);
        let author = req.author.unwrap_or(1);
        // `publish` dated ahead becomes `future` (scheduled), like WordPress, using site timezone.
        let (post_date_local, post_date_gmt, status) =
            super::scheduling::schedule_for_new_post_in_site_tz(
                &conn,
                &req.status,
                &req.post_type,
                req.date.as_deref(),
                req.date_gmt.as_deref(),
                &now,
            );
        let site_offset_secs = super::scheduling::read_site_timezone_offset(&conn, None);
        let now_local = (Utc::now().naive_utc()
            + chrono::Duration::seconds(site_offset_secs as i64))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();

        conn.execute(
            r#"INSERT INTO posts (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, post_name, post_modified, post_modified_gmt, guid, post_type, post_parent, menu_order)
               VALUES (?1, ?11, ?12, ?3, ?4, ?5, ?6, ?7, ?13, ?2, '', ?8, ?9, ?10)"#,
            params![author, now, req.content, req.title, excerpt, status, slug, req.post_type, parent, menu_order, post_date_local, post_date_gmt, now_local],
        )?;

        let id = conn.last_insert_rowid();
        let base_url = Self::get_base_url_with_conn(&conn);
        let guid = format!("{}/?p={}", base_url.trim_end_matches('/'), id);
        conn.execute(
            "UPDATE posts SET guid = ?1 WHERE ID = ?2",
            params![guid, id],
        )?;

        // Settings → Discussion "Allow people to submit comments on new posts" and
        // Settings → Writing "Default Post Category" apply to new blog posts.
        let read_option = |name: &str| -> Option<String> {
            conn.query_row(
                "SELECT option_value FROM options WHERE option_name = ?1",
                params![name],
                |r| r.get(0),
            )
            .ok()
        };
        if req.post_type == "post"
            && read_option("default_comment_status").as_deref() == Some("closed")
        {
            conn.execute(
                "UPDATE posts SET comment_status = 'closed' WHERE ID = ?1",
                params![id],
            )?;
        }
        if let Some(ref cs) = req.comment_status {
            let norm = if cs.eq_ignore_ascii_case("closed")
                || cs == "0"
                || cs.eq_ignore_ascii_case("false")
            {
                "closed"
            } else {
                "open"
            };
            let _ = conn.execute(
                "UPDATE posts SET comment_status = ?1 WHERE ID = ?2",
                params![norm, id],
            );
        }
        if let Some(ref ps) = req.ping_status {
            let norm = if ps.eq_ignore_ascii_case("closed")
                || ps == "0"
                || ps.eq_ignore_ascii_case("false")
            {
                "closed"
            } else {
                "open"
            };
            let _ = conn.execute(
                "UPDATE posts SET ping_status = ?1 WHERE ID = ?2",
                params![norm, id],
            );
        }
        if let Some(sticky) = req.sticky {
            let _ = conn.execute(
                "UPDATE posts SET is_sticky = ?1 WHERE ID = ?2",
                params![if sticky { 1_i64 } else { 0_i64 }, id],
            );
        }
        if let Some(ref pw) = req.password {
            let _ = conn.execute(
                "UPDATE posts SET post_password = ?1 WHERE ID = ?2",
                params![pw.trim(), id],
            );
        }

        if let Some(fm) = req.featured_media {
            if fm > 0 {
                let _ = conn.execute(
                    "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_thumbnail_id', ?2)",
                    params![id, fm.to_string()],
                );
            }
        }

        if let Some(ref tpl) = req.template {
            if !tpl.is_empty() {
                let _ = conn.execute(
                    "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_wp_page_template', ?2)",
                    params![id, tpl],
                );
            }
        }

        let mut all_taxonomies: std::collections::HashMap<String, Vec<i64>> =
            req.taxonomies.clone().unwrap_or_default();
        if !req.categories.is_empty() && !all_taxonomies.contains_key("category") {
            all_taxonomies.insert("category".to_string(), req.categories.clone());
        }
        if req.post_type == "post"
            && all_taxonomies
                .get("category")
                .is_none_or(|ids| ids.is_empty())
        {
            let default_category = read_option("default_category")
                .and_then(|v| v.trim().parse::<i64>().ok())
                .filter(|id| *id > 0)
                .unwrap_or(1);
            all_taxonomies.insert("category".to_string(), vec![default_category]);
        }
        if !req.tags.is_empty() && !all_taxonomies.contains_key("post_tag") {
            all_taxonomies.insert("post_tag".to_string(), req.tags.clone());
        }

        for (tax_name, term_ids) in all_taxonomies {
            for term_id in term_ids {
                let tt_id: Option<i64> = conn.query_row(
                    "SELECT term_taxonomy_id FROM term_taxonomy WHERE term_id = ?1 AND taxonomy = ?2",
                    params![term_id, &tax_name],
                    |r| r.get(0)
                ).ok();
                if let Some(tid) = tt_id {
                    let _ = conn.execute("INSERT OR IGNORE INTO term_relationships (object_id, term_taxonomy_id) VALUES (?1, ?2)", params![id, tid]);
                }
            }
        }

        // Persist custom / ACF postmeta fields when provided in `req.meta` or `req.acf`
        for src_meta in [&req.meta, &req.acf] {
            if let Some(serde_json::Value::Object(ref meta_map)) = src_meta {
                for (mk, mv) in meta_map {
                    let k = mk.trim();
                    if k.is_empty()
                        || k.starts_with("_tax_")
                        || k == "_daypress_layout"
                        || mv.is_null()
                    {
                        continue;
                    }
                    let val_str = match mv {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    let _ = conn.execute(
                        "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = ?2",
                        params![id, k],
                    );
                    let _ = conn.execute(
                        "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, ?2, ?3)",
                        params![id, k, val_str],
                    );
                }
            }
        }

        // Persist SEO & OpenGraph metadata if provided
        let seo_pairs = [
            ("_daypress_seo_title", req.seo_title.as_deref()),
            ("_daypress_seo_desc", req.seo_description.as_deref()),
            ("_daypress_seo_keyword", req.seo_keyword.as_deref()),
            ("_daypress_seo_canonical", req.seo_canonical.as_deref()),
            ("_daypress_seo_schema_type", req.seo_schema_type.as_deref()),
            ("_daypress_seo_og_image", req.seo_og_image.as_deref()),
        ];
        for (meta_key, val_opt) in seo_pairs {
            if let Some(val) = val_opt.map(str::trim).filter(|s| !s.is_empty()) {
                let _ = conn.execute(
                    "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, ?2, ?3)",
                    params![id, meta_key, val],
                );
            }
        }
        if let Some(noindex) = req.seo_noindex {
            if noindex {
                let _ = conn.execute(
                    "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_daypress_seo_noindex', '1')",
                    params![id],
                );
            }
        }
        if let Some(ref gate) = req.member_gate {
            let norm = match gate.trim().to_ascii_lowercase().as_str() {
                "subscribers_only" | "subscribers" => "subscribers_only",
                "members_only" | "members" => "members_only",
                _ => "public",
            };
            if norm != "public" {
                let _ = conn.execute(
                    "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_daypress_member_gate', ?2)",
                    params![id, norm],
                );
            }
        }

        if let Some(ref coauthors) = req.coauthors {
            let _ = Self::set_post_coauthors_with_conn(&conn, id, coauthors);
        }
        if req.lang_code.is_some() || req.translation_group_id.is_some() {
            let _ = Self::link_post_translation_with_conn(
                &conn,
                id,
                &req_lang,
                req.translation_group_id.as_deref(),
            );
        }

        if let Some(mode) = req.editor_mode.as_deref().and_then(normalize_editor_mode) {
            let _ = Self::upsert_editor_mode_with_conn(&conn, id, mode);
        }

        // Synchronize AST layout from post content (Gutenberg, Elementor, Divi) only for blocks-mode creation
        let effective_create_mode = req
            .editor_mode
            .as_deref()
            .and_then(normalize_editor_mode)
            .unwrap_or("blocks");
        if effective_create_mode == "blocks" {
            let _ = super::post_ast::synchronize_post_ast_layout(
                &conn,
                id,
                &req.content,
                req.meta.as_ref(),
            );
        }
        Self::sync_post_fts_row(&conn, id);

        drop(conn);
        self.invalidate_hot_cache("post_created");
        let created_post = self.get_post_by_id(id)?.unwrap();
        let _ = self.maybe_send_new_post_digest(&created_post, req.send_newsletter_digest);
        if created_post.status == "publish"
            && (created_post.post_type == "post" || created_post.post_type == "page")
        {
            let _ = self.dispatch_outbound_webhook_event(
                "post.published",
                serde_json::json!({
                    "post_id": created_post.id,
                    "post_type": created_post.post_type,
                    "title": created_post.title.rendered,
                    "slug": created_post.slug,
                    "link": created_post.link
                }),
            );
        }
        Ok(created_post)
    }

    pub fn update_post(
        &self,
        id: i64,
        req: &UpdatePostRequest,
    ) -> Result<Option<DaypressPostResponse>> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let site_offset_secs = super::scheduling::read_site_timezone_offset(&tx, None);
        let now_local = (Utc::now().naive_utc()
            + chrono::Duration::seconds(site_offset_secs as i64))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();

        // Capture old slug & status before updating so we can auto-create a 301 redirect if slug changes on a published post
        let old_slug_and_status: Option<(String, String)> = tx
            .query_row(
                "SELECT post_name, post_status FROM posts WHERE ID = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();

        let pre_update_raw_layout = Self::read_raw_layout_with_conn(&tx, id);
        let pre_update_content: String = tx
            .query_row(
                "SELECT COALESCE(post_content, '') FROM posts WHERE ID = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let effective_editor_mode = req
            .editor_mode
            .as_deref()
            .and_then(normalize_editor_mode)
            .unwrap_or_else(|| {
                Self::resolve_editor_mode_with_conn(
                    &tx,
                    id,
                    pre_update_raw_layout.as_deref(),
                    &pre_update_content,
                )
            });

        let revision_candidate =
            req.title.is_some() || req.content.is_some() || req.excerpt.is_some();
        if revision_candidate {
            let _ = Self::snapshot_post_revision_with_conn(&tx, id, &now_local, &now);
        }

        if let Some(title) = &req.title {
            tx.execute(
                "UPDATE posts SET post_title = ?1, post_modified = ?2, post_modified_gmt = ?3 WHERE ID = ?4",
                params![title, now_local, now, id],
            )?;
        }
        if let Some(content) = &req.content {
            tx.execute(
                "UPDATE posts SET post_content = ?1, post_modified = ?2, post_modified_gmt = ?3 WHERE ID = ?4",
                params![content, now_local, now, id],
            )?;
        }
        if let Some(status) = &req.status {
            tx.execute(
                "UPDATE posts SET post_status = ?1, post_modified = ?2, post_modified_gmt = ?3 WHERE ID = ?4",
                params![status, now_local, now, id],
            )?;
            // Keep WordPress trash bookkeeping in sync when status moves into / out of the Trash.
            if let Some((_, old_status)) = old_slug_and_status.as_ref() {
                if status == "trash" && old_status != "trash" {
                    Self::record_trash_meta(&tx, id, old_status);
                } else if status != "trash" && old_status == "trash" {
                    Self::clear_trash_meta(&tx, id);
                }
            }
        }
        // A new date and/or status can (un)schedule the post, like WordPress, respecting site timezone.
        let tz_str: String = tx
            .query_row(
                "SELECT option_value FROM options WHERE option_name = 'timezone_string'",
                [],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let gmt_off_str: Option<String> = tx
            .query_row(
                "SELECT option_value FROM options WHERE option_name = 'gmt_offset'",
                [],
                |r| r.get(0),
            )
            .ok();
        let new_dates = super::scheduling::requested_post_dates_with_tz(
            req.date.as_deref(),
            req.date_gmt.as_deref(),
            &tz_str,
            gmt_off_str.as_deref(),
        );
        super::scheduling::apply_schedule_on_update(
            &tx,
            id,
            req.status.is_some(),
            new_dates.as_ref().map(|(l, u)| (l.as_str(), u.as_str())),
            &now,
        )?;
        if let Some(slug) = &req.slug {
            let clean_slug = if slug.trim().is_empty() {
                req.title
                    .as_deref()
                    .map(generated_slugify::slugify)
                    .unwrap_or_default()
            } else {
                generated_slugify::slugify(slug.trim())
            };
            if !clean_slug.is_empty() {
                let eff_lang = req
                    .lang_code
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| Self::get_post_translation_info_with_conn(&tx, id).0);
                let clean_slug =
                    Self::unique_post_slug_for_lang(&tx, &clean_slug, Some(id), &eff_lang)?;
                tx.execute(
                    "UPDATE posts SET post_name = ?1, post_modified = ?2 WHERE ID = ?3",
                    params![clean_slug, now, id],
                )?;

                // Auto-create 301 redirect if a published post's slug changed
                if let Some((old_slug, old_status)) = old_slug_and_status {
                    if !old_slug.is_empty()
                        && old_slug != clean_slug
                        && (old_status == "publish" || req.status.as_deref() == Some("publish"))
                    {
                        let auto_redir: bool = tx
                            .query_row(
                                "SELECT option_value FROM options WHERE option_name = 'daypress_seo_auto_redirect'",
                                [],
                                |r| r.get::<_, String>(0),
                            )
                            .map(|v| v != "0" && v != "false")
                            .unwrap_or(true);
                        if auto_redir {
                            let src = format!("/{}/", old_slug.trim_matches('/'));
                            let dst = format!("/{}/", clean_slug.trim_matches('/'));
                            let _ = tx.execute(
                                "INSERT INTO daypress_redirects (source_path, target_url, status_code, is_active, match_type, query_match)
                                 VALUES (?1, ?2, 301, 1, 'exact', '')
                                 ON CONFLICT(source_path, match_type, query_match) DO UPDATE SET target_url = excluded.target_url, is_active = 1",
                                params![src, dst],
                            );
                        }
                    }
                }
            }
        }
        if let Some(excerpt) = &req.excerpt {
            tx.execute(
                "UPDATE posts SET post_excerpt = ?1, post_modified = ?2 WHERE ID = ?3",
                params![excerpt, now, id],
            )?;
        }
        if let Some(parent) = req.parent {
            tx.execute(
                "UPDATE posts SET post_parent = ?1, post_modified = ?2 WHERE ID = ?3",
                params![parent, now, id],
            )?;
        }
        if let Some(order) = req.menu_order {
            tx.execute(
                "UPDATE posts SET menu_order = ?1, post_modified = ?2 WHERE ID = ?3",
                params![order, now, id],
            )?;
        }
        if let Some(author) = req.author {
            tx.execute(
                "UPDATE posts SET post_author = ?1, post_modified = ?2 WHERE ID = ?3",
                params![author, now, id],
            )?;
        }
        if let Some(ref cs) = req.comment_status {
            let norm = if cs.eq_ignore_ascii_case("closed")
                || cs == "0"
                || cs.eq_ignore_ascii_case("false")
            {
                "closed"
            } else {
                "open"
            };
            tx.execute(
                "UPDATE posts SET comment_status = ?1, post_modified = ?2 WHERE ID = ?3",
                params![norm, now, id],
            )?;
        }
        if let Some(ref ps) = req.ping_status {
            let norm = if ps.eq_ignore_ascii_case("closed")
                || ps == "0"
                || ps.eq_ignore_ascii_case("false")
            {
                "closed"
            } else {
                "open"
            };
            tx.execute(
                "UPDATE posts SET ping_status = ?1, post_modified = ?2 WHERE ID = ?3",
                params![norm, now, id],
            )?;
        }
        if let Some(sticky) = req.sticky {
            tx.execute(
                "UPDATE posts SET is_sticky = ?1, post_modified = ?2 WHERE ID = ?3",
                params![if sticky { 1_i64 } else { 0_i64 }, now, id],
            )?;
        }
        if let Some(ref pw) = req.password {
            tx.execute(
                "UPDATE posts SET post_password = ?1, post_modified = ?2 WHERE ID = ?3",
                params![pw.trim(), now, id],
            )?;
        }
        if let Some(ref tpl) = req.template {
            let _ = tx.execute(
                "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = '_wp_page_template'",
                params![id],
            );
            if !tpl.is_empty() {
                let _ = tx.execute(
                    "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_wp_page_template', ?2)",
                    params![id, tpl],
                );
            }
            if let Some(raw_layout) = Self::read_raw_layout_with_conn(&tx, id) {
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw_layout) {
                    if let Some(root_obj) = val.get_mut("root").and_then(|v| v.as_object_mut()) {
                        let trimmed_tpl = tpl.trim();
                        if trimmed_tpl.is_empty() || trimmed_tpl == "default" {
                            if let Some(data_obj) =
                                root_obj.get_mut("data").and_then(|d| d.as_object_mut())
                            {
                                data_obj.remove("page_template");
                            }
                        } else {
                            let data_val = root_obj
                                .entry("data")
                                .or_insert_with(|| serde_json::json!({}));
                            if !data_val.is_object() {
                                *data_val = serde_json::json!({});
                            }
                            if let Some(data_obj) = data_val.as_object_mut() {
                                data_obj.insert(
                                    "page_template".to_string(),
                                    serde_json::Value::String(trimmed_tpl.to_string()),
                                );
                            }
                        }
                        if let Ok(synced_json) = serde_json::to_string(&val) {
                            let _ = tx.execute(
                                "UPDATE posts SET layout_json = ?1 WHERE ID = ?2",
                                params![synced_json, id],
                            );
                            let _ = tx.execute(
                                "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = '_daypress_layout'",
                                params![id],
                            );
                            let _ = tx.execute(
                                "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_daypress_layout', ?2)",
                                params![id, synced_json],
                            );
                        }
                    }
                }
            }
        }
        if let Some(fm) = req.featured_media {
            let _ = tx.execute(
                "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = '_thumbnail_id'",
                params![id],
            );
            if fm > 0 {
                let _ = tx.execute("INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_thumbnail_id', ?2)", params![id, fm.to_string()]);
            }
        }
        let mut all_taxonomies: std::collections::HashMap<String, Vec<i64>> =
            req.taxonomies.clone().unwrap_or_default();
        if let Some(cats) = &req.categories {
            if !all_taxonomies.contains_key("category") {
                all_taxonomies.insert("category".to_string(), cats.clone());
            }
        }
        if let Some(tags) = &req.tags {
            if !all_taxonomies.contains_key("post_tag") {
                all_taxonomies.insert("post_tag".to_string(), tags.clone());
            }
        }

        for (tax_name, term_ids) in all_taxonomies {
            let _ = tx.execute(
                "DELETE FROM term_relationships WHERE object_id = ?1 AND term_taxonomy_id IN (SELECT term_taxonomy_id FROM term_taxonomy WHERE taxonomy = ?2)",
                params![id, &tax_name],
            );
            for term_id in term_ids {
                let tt_id: Option<i64> = tx.query_row(
                    "SELECT term_taxonomy_id FROM term_taxonomy WHERE term_id = ?1 AND taxonomy = ?2",
                    params![term_id, &tax_name],
                    |r| r.get(0)
                ).ok();
                if let Some(tid) = tt_id {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO term_relationships (object_id, term_taxonomy_id) VALUES (?1, ?2)",
                        params![id, tid],
                    );
                }
            }
        }

        // Update SEO & OpenGraph postmeta fields when provided
        let seo_updates = [
            ("_daypress_seo_title", req.seo_title.as_deref()),
            ("_daypress_seo_desc", req.seo_description.as_deref()),
            ("_daypress_seo_keyword", req.seo_keyword.as_deref()),
            ("_daypress_seo_canonical", req.seo_canonical.as_deref()),
            ("_daypress_seo_schema_type", req.seo_schema_type.as_deref()),
            ("_daypress_seo_og_image", req.seo_og_image.as_deref()),
        ];
        for (meta_key, val_opt) in seo_updates {
            if let Some(val) = val_opt {
                let _ = tx.execute(
                    "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = ?2",
                    params![id, meta_key],
                );
                if !val.trim().is_empty() {
                    let _ = tx.execute(
                        "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, ?2, ?3)",
                        params![id, meta_key, val.trim()],
                    );
                }
            }
        }
        if let Some(noindex) = req.seo_noindex {
            let _ = tx.execute(
                "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = '_daypress_seo_noindex'",
                params![id],
            );
            if noindex {
                let _ = tx.execute(
                    "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_daypress_seo_noindex', '1')",
                    params![id],
                );
            }
        }
        if let Some(ref gate) = req.member_gate {
            let _ = tx.execute(
                "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = '_daypress_member_gate'",
                params![id],
            );
            let norm = match gate.trim().to_ascii_lowercase().as_str() {
                "subscribers_only" | "subscribers" => "subscribers_only",
                "members_only" | "members" => "members_only",
                _ => "public",
            };
            if norm != "public" {
                let _ = tx.execute(
                    "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_daypress_member_gate', ?2)",
                    params![id, norm],
                );
            }
        }

        // Persist custom / ACF postmeta fields when provided in `req.meta` or `req.acf`
        for src_meta in [&req.meta, &req.acf] {
            if let Some(serde_json::Value::Object(ref meta_map)) = src_meta {
                for (mk, mv) in meta_map {
                    let k = mk.trim();
                    if k.is_empty() || k.starts_with("_tax_") || k == "_daypress_layout" {
                        continue;
                    }
                    let _ = tx.execute(
                        "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = ?2",
                        params![id, k],
                    );
                    if !mv.is_null() {
                        let val_str = match mv {
                            serde_json::Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        let _ = tx.execute(
                            "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, ?2, ?3)",
                            params![id, k, val_str],
                        );
                    }
                }
            }
        }

        if let Some(ref coauthors) = req.coauthors {
            let _ = Self::set_post_coauthors_with_conn(&tx, id, coauthors);
        }
        if let Some(ref lang_code) = req.lang_code {
            if !lang_code.trim().is_empty() {
                let _ = Self::link_post_translation_with_conn(
                    &tx,
                    id,
                    lang_code.trim(),
                    req.translation_group_id.as_deref(),
                );
            }
        }

        if let Some(mode) = req.editor_mode.as_deref().and_then(normalize_editor_mode) {
            let _ = Self::upsert_editor_mode_with_conn(&tx, id, mode);
        }

        // Keep `layout_json` / `_daypress_layout` synchronized when `post_content` is updated in `"blocks"` mode
        if let Some(ref content) = req.content {
            if effective_editor_mode == "blocks" {
                if content.trim().is_empty() {
                    let _ = tx.execute(
                        "UPDATE posts SET layout_json = NULL WHERE ID = ?1",
                        params![id],
                    );
                    let _ = tx.execute(
                        "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key = '_daypress_layout'",
                        params![id],
                    );
                } else {
                    let _ = super::post_ast::synchronize_post_ast_layout(
                        &tx,
                        id,
                        content,
                        req.meta.as_ref(),
                    );
                }
            }
        }
        Self::sync_post_fts_row(&tx, id);

        tx.commit()?;
        drop(conn);
        self.invalidate_hot_cache("post_updated");
        let updated_post = self.get_post_by_id(id)?;
        if let Some(ref p) = updated_post {
            let _ = self.maybe_send_new_post_digest(p, req.send_newsletter_digest);
            let evt = if p.status == "publish" {
                "post.published"
            } else {
                "post.updated"
            };
            let _ = self.dispatch_outbound_webhook_event(
                evt,
                serde_json::json!({
                    "post_id": p.id,
                    "post_type": p.post_type,
                    "status": p.status,
                    "title": p.title.rendered,
                    "slug": p.slug,
                    "link": p.link
                }),
            );
        }
        Ok(updated_post)
    }

    /// 1-Click Duplicate Post / Page (`Yoast Duplicate Post` parity):
    /// Deep-clones the `posts` row (with `post_status = 'draft'`, `" (Copy)"` suffix,
    /// and unique `-copy` slug), `layout_json`, all `postmeta` rows (SEO, featured image,
    /// custom fields, Elementor/Daypress layout), and `term_relationships` in a single transaction.
    pub fn duplicate_post(&self, source_id: i64) -> Result<Option<DaypressPostResponse>> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let source_row: Option<(
            i64,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            i64,
            i64,
            Option<String>,
        )> = tx
            .query_row(
                r#"SELECT post_author, post_content, post_title, post_excerpt, comment_status, ping_status, post_name, post_type, COALESCE(post_parent, 0), COALESCE(menu_order, 0), layout_json
                   FROM posts WHERE ID = ?1"#,
                params![source_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                    ))
                },
            )
            .ok();

        let Some((
            author,
            content,
            title,
            excerpt,
            comment_status,
            ping_status,
            old_slug,
            post_type,
            parent,
            menu_order,
            layout_json,
        )) = source_row
        else {
            return Ok(None);
        };

        let new_title = format!("{} (Copy)", title);
        let base_slug = if old_slug.trim().is_empty() {
            generated_slugify::slugify(&title)
        } else {
            old_slug
        };
        let mut candidate_slug = format!("{}-copy", base_slug);
        let mut suffix = 2;
        while tx
            .query_row(
                "SELECT ID FROM posts WHERE post_name = ?1",
                params![candidate_slug],
                |r| r.get::<_, i64>(0),
            )
            .is_ok()
        {
            candidate_slug = format!("{}-copy-{}", base_slug, suffix);
            suffix += 1;
        }

        tx.execute(
            r#"INSERT INTO posts (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, comment_status, ping_status, post_name, post_modified, post_modified_gmt, guid, post_type, post_parent, menu_order, layout_json)
               VALUES (?1, ?2, ?2, ?3, ?4, ?5, 'draft', ?6, ?7, ?8, ?2, ?2, '', ?9, ?10, ?11, ?12)"#,
            params![
                author,
                now,
                content,
                new_title,
                excerpt,
                comment_status,
                ping_status,
                candidate_slug,
                post_type,
                parent,
                menu_order,
                layout_json
            ],
        )?;
        let new_id = tx.last_insert_rowid();
        let guid = format!(
            "{}/?p={}",
            Self::get_base_url_with_conn(&tx).trim_end_matches('/'),
            new_id
        );
        let _ = tx.execute(
            "UPDATE posts SET guid = ?1 WHERE ID = ?2",
            params![guid, new_id],
        );

        // Clone all postmeta rows (except Trash bookkeeping of a trashed source)
        tx.execute(
            "INSERT INTO postmeta (post_id, meta_key, meta_value)
             SELECT ?1, meta_key, meta_value FROM postmeta WHERE post_id = ?2
               AND meta_key NOT IN ('_wp_trash_meta_status', '_wp_trash_meta_time')",
            params![new_id, source_id],
        )?;

        // Clone all term_relationships rows
        tx.execute(
            "INSERT OR IGNORE INTO term_relationships (object_id, term_taxonomy_id, term_order)
             SELECT ?1, term_taxonomy_id, term_order FROM term_relationships WHERE object_id = ?2",
            params![new_id, source_id],
        )?;

        // Clone co-authors
        tx.execute(
            "INSERT OR IGNORE INTO daypress_post_authors (post_id, user_id, author_order)
             SELECT ?1, user_id, author_order FROM daypress_post_authors WHERE post_id = ?2",
            params![new_id, source_id],
        )?;

        // Preserve the source post's language code in its own standalone translation group
        let (src_lang, _, _) = Self::get_post_translation_info_with_conn(&tx, source_id);
        let _ = Self::link_post_translation_with_conn(&tx, new_id, &src_lang, None);

        tx.commit()?;
        drop(conn);
        self.invalidate_hot_cache("duplicate_post");
        self.get_post_by_id(new_id)
    }

    pub fn trash_post(&self, id: i64) -> Result<Option<DaypressPostResponse>> {
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        {
            let conn = self.conn.lock().unwrap();
            let prev_status: Option<String> = conn
                .query_row(
                    "SELECT post_status FROM posts WHERE ID = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .ok();
            let Some(prev_status) = prev_status else {
                return Ok(None);
            };
            if prev_status != "trash" {
                conn.execute(
                    "UPDATE posts SET post_status = 'trash', post_modified = ?1 WHERE ID = ?2",
                    params![now, id],
                )?;
                Self::record_trash_meta(&conn, id, &prev_status);
            }
        }
        self.invalidate_hot_cache("post_trashed");
        self.get_post_by_id(id)
    }

    /// WordPress `wp_trash_post()` parity: remember the pre-trash status and trash time
    /// (`_wp_trash_meta_status` / `_wp_trash_meta_time`) so the item can be restored.
    pub(crate) fn record_trash_meta(conn: &Connection, id: i64, prev_status: &str) {
        let _ = conn.execute(
            "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key IN ('_wp_trash_meta_status', '_wp_trash_meta_time')",
            params![id],
        );
        let _ = conn.execute(
            "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_wp_trash_meta_status', ?2)",
            params![id, prev_status],
        );
        let _ = conn.execute(
            "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_wp_trash_meta_time', ?2)",
            params![id, Utc::now().timestamp().to_string()],
        );
    }

    /// WordPress `wp_untrash_post()` parity: drop the trash bookkeeping meta.
    pub(crate) fn clear_trash_meta(conn: &Connection, id: i64) {
        let _ = conn.execute(
            "DELETE FROM postmeta WHERE post_id = ?1 AND meta_key IN ('_wp_trash_meta_status', '_wp_trash_meta_time')",
            params![id],
        );
    }

    pub fn delete_post(&self, id: i64) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "DELETE FROM postmeta WHERE post_id IN (SELECT ID FROM posts WHERE post_parent = ?1 AND post_type = 'revision')",
            params![id],
        );
        let _ = conn.execute(
            "DELETE FROM posts WHERE post_parent = ?1 AND post_type = 'revision'",
            params![id],
        );
        let _ = conn.execute("DELETE FROM postmeta WHERE post_id = ?1", params![id]);
        let _ = conn.execute(
            "DELETE FROM term_relationships WHERE object_id = ?1",
            params![id],
        );
        let rows = conn.execute("DELETE FROM posts WHERE ID = ?1", params![id])?;
        drop(conn);
        self.invalidate_hot_cache("post_deleted");
        Ok(rows > 0)
    }

    pub fn empty_trash_posts(&self, post_type: Option<&str>) -> Result<usize> {
        let ids: Vec<i64> = {
            let conn = self.conn.lock().unwrap();
            let mut out = Vec::new();
            match post_type
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && *s != "any")
            {
                Some(pt) => {
                    let mut stmt = conn.prepare(
                        "SELECT ID FROM posts WHERE post_status = 'trash' AND post_type = ?1",
                    )?;
                    let rows = stmt.query_map(params![pt], |r| r.get::<_, i64>(0))?;
                    for id in rows.flatten() {
                        out.push(id);
                    }
                }
                None => {
                    let mut stmt =
                        conn.prepare("SELECT ID FROM posts WHERE post_status = 'trash'")?;
                    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
                    for id in rows.flatten() {
                        out.push(id);
                    }
                }
            }
            out
        };
        let mut deleted = 0usize;
        for id in ids {
            if self.delete_post(id).unwrap_or(false) {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}
