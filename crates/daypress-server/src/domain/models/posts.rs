use serde::{Deserialize, Serialize};

use super::comments::DaypressCommentResponse;
use super::common::{DaypressGuid, DaypressRenderedText};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DaypressPostResponse {
    pub id: i64,
    pub date: String,
    pub date_gmt: String,
    pub guid: DaypressGuid,
    pub modified: String,
    pub modified_gmt: String,
    pub slug: String,
    pub status: String,
    #[serde(rename = "type")]
    pub post_type: String,
    pub link: String,
    pub title: DaypressRenderedText,
    pub content: DaypressRenderedText,
    pub excerpt: DaypressRenderedText,
    pub author: i64,
    pub featured_media: i64,
    pub comment_status: String,
    pub ping_status: String,
    pub sticky: bool,
    #[serde(default)]
    pub password: String,
    pub template: String,
    pub format: String,
    pub meta: serde_json::Value,
    #[serde(default = "default_empty_json_obj")]
    pub acf: serde_json::Value,
    pub categories: Vec<i64>,
    pub tags: Vec<i64>,
    #[serde(default)]
    pub parent: i64,
    #[serde(default)]
    pub menu_order: i64,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub category_names: Vec<String>,
    #[serde(default)]
    pub tag_names: Vec<String>,
    #[serde(default)]
    pub featured_image_url: Option<String>,
    #[serde(default)]
    pub comments: Vec<DaypressCommentResponse>,
    #[serde(default)]
    pub seo_title: String,
    #[serde(default)]
    pub seo_description: String,
    #[serde(default)]
    pub seo_keyword: String,
    #[serde(default)]
    pub seo_canonical: String,
    #[serde(default)]
    pub seo_noindex: bool,
    #[serde(default)]
    pub seo_schema_type: String,
    #[serde(default)]
    pub seo_og_image: String,
    #[serde(default = "default_post_lang_code")]
    pub lang_code: String,
    #[serde(default)]
    pub translation_group_id: String,
    #[serde(default)]
    pub translations: std::collections::HashMap<String, i64>,
    #[serde(default)]
    pub coauthors: Vec<DaypressCoAuthor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_revision_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_revision_date: Option<String>,
    /// Member gate visibility (`"public"`, `"subscribers_only"`, `"members_only"`).
    #[serde(default = "default_member_gate")]
    pub member_gate: String,
    /// Owning editor workflow (`"blocks"`, `"daystudio"`, `"canvas"`).
    #[serde(default = "default_editor_mode")]
    pub editor_mode: String,
}

impl DaypressPostResponse {
    /// Returns `true` when the post requires a password or member/subscriber authentication.
    pub fn is_content_restricted(&self) -> bool {
        !self.password.trim().is_empty()
            || matches!(
                self.member_gate.trim().to_ascii_lowercase().as_str(),
                "subscribers_only" | "members_only"
            )
    }
}

pub fn default_member_gate() -> String {
    "public".to_string()
}

pub fn default_editor_mode() -> String {
    "blocks".to_string()
}

pub fn normalize_editor_mode(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "blocks" => Some("blocks"),
        "daystudio" => Some("daystudio"),
        "canvas" => Some("canvas"),
        _ => None,
    }
}

pub fn default_post_lang_code() -> String {
    "en".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct DaypressCoAuthor {
    pub id: i64,
    pub display_name: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct DaypressLanguage {
    pub code: String,
    #[serde(default)]
    pub locale: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub native_name: String,
    #[serde(default)]
    pub flag_emoji: String,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub is_rtl: bool,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct HreflangLink {
    pub hreflang: String,
    pub href: String,
    pub lang_name: String,
    pub flag_emoji: String,
    pub post_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DaypressPreviewTokenRecord {
    pub id: i64,
    pub post_id: i64,
    pub token_preview: String,
    pub label: String,
    pub created_by: i64,
    pub created_at: i64,
    pub expires_at: i64,
    pub revoked_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_token: Option<String>,
    #[serde(default)]
    pub preview_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScheduleRevisionRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub excerpt: Option<String>,
    #[serde(default)]
    pub layout: Option<serde_json::Value>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub date_gmt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScheduledRevisionSummary {
    pub revision_post_id: i64,
    pub parent_post_id: i64,
    pub title: String,
    pub scheduled_date: String,
    pub scheduled_date_gmt: String,
    pub has_layout: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreatePostRequest {
    // Both optional, as in the WordPress REST API (e.g. DayStudio's quick "New Page").
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default = "default_post_status")]
    pub status: String,
    pub slug: Option<String>,
    #[serde(default = "default_post_type")]
    pub post_type: String,
    pub excerpt: Option<String>,
    pub parent: Option<i64>,
    pub menu_order: Option<i64>,
    pub featured_media: Option<i64>,
    #[serde(default)]
    pub categories: Vec<i64>,
    #[serde(default)]
    pub tags: Vec<i64>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub author: Option<i64>,
    #[serde(default)]
    pub seo_title: Option<String>,
    #[serde(default)]
    pub seo_description: Option<String>,
    #[serde(default)]
    pub seo_keyword: Option<String>,
    #[serde(default)]
    pub seo_canonical: Option<String>,
    #[serde(default)]
    pub seo_noindex: Option<bool>,
    #[serde(default)]
    pub seo_schema_type: Option<String>,
    #[serde(default)]
    pub seo_og_image: Option<String>,
    #[serde(default)]
    pub meta: Option<serde_json::Value>,
    #[serde(default)]
    pub acf: Option<serde_json::Value>,
    #[serde(default)]
    pub taxonomies: Option<std::collections::HashMap<String, Vec<i64>>>,
    /// Publish date (ISO 8601, site time = UTC). A `publish` post dated ahead is stored as
    /// `future` (scheduled), as in WordPress.
    #[serde(default)]
    pub date: Option<String>,
    /// Publish date in UTC; wins over `date` when both are given.
    #[serde(default)]
    pub date_gmt: Option<String>,
    #[serde(default)]
    pub lang_code: Option<String>,
    #[serde(default)]
    pub translation_group_id: Option<String>,
    #[serde(default)]
    pub coauthors: Option<Vec<i64>>,
    #[serde(default)]
    pub sticky: Option<bool>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub comment_status: Option<String>,
    #[serde(default)]
    pub ping_status: Option<String>,
    #[serde(default)]
    pub member_gate: Option<String>,
    #[serde(default)]
    pub send_newsletter_digest: Option<bool>,
    #[serde(default)]
    pub editor_mode: Option<String>,
}

pub fn default_post_status() -> String {
    "publish".to_string()
}

pub fn default_post_type() -> String {
    "post".to_string()
}

pub fn default_empty_json_obj() -> serde_json::Value {
    serde_json::json!({})
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdatePostRequest {
    pub title: Option<String>,
    pub content: Option<String>,
    pub status: Option<String>,
    pub slug: Option<String>,
    pub excerpt: Option<String>,
    pub parent: Option<i64>,
    pub menu_order: Option<i64>,
    pub featured_media: Option<i64>,
    pub categories: Option<Vec<i64>>,
    pub tags: Option<Vec<i64>>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub author: Option<i64>,
    #[serde(default)]
    pub seo_title: Option<String>,
    #[serde(default)]
    pub seo_description: Option<String>,
    #[serde(default)]
    pub seo_keyword: Option<String>,
    #[serde(default)]
    pub seo_canonical: Option<String>,
    #[serde(default)]
    pub seo_noindex: Option<bool>,
    #[serde(default)]
    pub seo_schema_type: Option<String>,
    #[serde(default)]
    pub seo_og_image: Option<String>,
    #[serde(default)]
    pub meta: Option<serde_json::Value>,
    #[serde(default)]
    pub acf: Option<serde_json::Value>,
    #[serde(default)]
    pub taxonomies: Option<std::collections::HashMap<String, Vec<i64>>>,
    /// New publish date (ISO 8601, site time = UTC); see [`CreatePostRequest::date`].
    #[serde(default)]
    pub date: Option<String>,
    /// New publish date in UTC; wins over `date` when both are given.
    #[serde(default)]
    pub date_gmt: Option<String>,
    #[serde(default)]
    pub lang_code: Option<String>,
    #[serde(default)]
    pub translation_group_id: Option<String>,
    #[serde(default)]
    pub coauthors: Option<Vec<i64>>,
    #[serde(default)]
    pub sticky: Option<bool>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub comment_status: Option<String>,
    #[serde(default)]
    pub ping_status: Option<String>,
    #[serde(default)]
    pub member_gate: Option<String>,
    #[serde(default)]
    pub send_newsletter_digest: Option<bool>,
    #[serde(default)]
    pub editor_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaypressLayoutPayload {
    pub layout: serde_json::Value,
    #[serde(default)]
    pub rendered_html: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaypressRevisionResponse {
    pub id: i64,
    pub author: i64,
    #[serde(default)]
    pub author_name: String,
    pub date: String,
    pub date_gmt: String,
    pub modified: String,
    pub modified_gmt: String,
    pub parent: i64,
    pub slug: String,
    pub guid: DaypressGuid,
    pub title: DaypressRenderedText,
    pub content: DaypressRenderedText,
    pub excerpt: DaypressRenderedText,
    #[serde(default)]
    pub has_layout: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CleanRevisionsRequest {
    /// Keep the N most recent revisions per post (0 deletes all revisions).
    #[serde(default)]
    pub keep_per_post: Option<usize>,
    /// Optional age filter: only delete revisions older than N days.
    #[serde(default)]
    pub older_than_days: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanRevisionsResponse {
    pub deleted_count: usize,
    pub remaining_count: i64,
}
