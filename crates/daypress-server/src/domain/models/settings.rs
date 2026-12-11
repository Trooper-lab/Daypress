use serde::{Deserialize, Serialize};

use super::common::NavMenuItemDto;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaypressSettingsResponse {
    pub title: String,
    pub description: String,
    pub url: String,
    pub email: String,
    pub timezone: String,
    pub date_format: String,
    pub time_format: String,
    pub start_of_week: i64,
    pub language: String,
    pub use_smilies: bool,
    pub default_category: i64,
    pub default_post_format: String,
    pub posts_per_page: i64,
    #[serde(default = "default_show_on_front")]
    pub show_on_front: String,
    #[serde(default)]
    pub page_on_front: i64,
    #[serde(default)]
    pub page_for_posts: i64,
    #[serde(default = "default_active_theme")]
    pub active_theme: String,
    #[serde(default)]
    pub custom_css: String,
    #[serde(default = "default_brand_color")]
    pub brand_color: String,
    #[serde(default = "default_typography_scale")]
    pub typography_scale: String,
    #[serde(default)]
    pub nav_menu_items: Vec<NavMenuItemDto>,
    #[serde(default)]
    pub widgets_json: String,
    #[serde(default)]
    pub active_plugins: Vec<String>,
    #[serde(default)]
    pub pending_comments_count: i64,
    /// Settings → Reading "Search engine visibility" (`blog_public`); false adds noindex sitewide.
    #[serde(default = "default_blog_public")]
    pub blog_public: bool,
    /// Page chosen under Settings → Privacy (`wp_page_for_privacy_policy`); 0 when unset.
    #[serde(default)]
    pub privacy_policy_page_id: i64,
    #[serde(default, alias = "elementor_kit_css")]
    pub daystudio_kit_css: String,
    #[serde(default, alias = "elementor_header_html")]
    pub daystudio_header_html: String,
    #[serde(default, alias = "elementor_footer_html")]
    pub daystudio_footer_html: String,
    #[serde(default, alias = "elementor_popups_html")]
    pub daystudio_popups_html: String,
    #[serde(default)]
    pub site_logo_url: String,
    #[serde(default)]
    pub site_favicon_url: String,
    #[serde(default)]
    pub custom_post_types: Vec<String>,
    #[serde(default)]
    pub cpt_definitions: Vec<super::content_model::CustomPostTypeDefinition>,
    #[serde(default)]
    pub custom_taxonomies: Vec<super::content_model::CustomTaxonomyDefinition>,
    #[serde(default)]
    pub theme_assets_html: String,
    #[serde(default)]
    pub update_available: Option<String>,
    #[serde(default)]
    pub privacy_settings: PrivacySettings,
}

pub fn default_show_on_front() -> String {
    "posts".to_string()
}

pub fn default_active_theme() -> String {
    "twentytwentyfour".to_string()
}

pub fn default_brand_color() -> String {
    "#2271b1".to_string()
}

pub fn default_blog_public() -> bool {
    true
}

pub fn default_typography_scale() -> String {
    "Inter (Modern Default)".to_string()
}

impl Default for DaypressSettingsResponse {
    fn default() -> Self {
        Self {
            title: "Daypress".to_string(),
            description: "Next-Gen All-in-One Rust CMS".to_string(),
            url: "http://localhost:8090".to_string(),
            email: "admin@example.com".to_string(),
            timezone: "UTC".to_string(),
            date_format: "F j, Y".to_string(),
            time_format: "g:i a".to_string(),
            start_of_week: 1,
            language: "en_US".to_string(),
            use_smilies: true,
            default_category: 1,
            default_post_format: "standard".to_string(),
            posts_per_page: 10,
            show_on_front: default_show_on_front(),
            page_on_front: 0,
            page_for_posts: 0,
            active_theme: default_active_theme(),
            custom_css: String::new(),
            brand_color: default_brand_color(),
            typography_scale: default_typography_scale(),
            nav_menu_items: Vec::new(),
            widgets_json: String::new(),
            active_plugins: Vec::new(),
            pending_comments_count: 0,
            blog_public: true,
            privacy_policy_page_id: 0,
            daystudio_kit_css: String::new(),
            daystudio_header_html: String::new(),
            daystudio_footer_html: String::new(),
            daystudio_popups_html: String::new(),
            site_logo_url: String::new(),
            site_favicon_url: String::new(),
            custom_post_types: Vec::new(),
            cpt_definitions: Vec::new(),
            custom_taxonomies: Vec::new(),
            theme_assets_html: String::new(),
            update_available: None,
            privacy_settings: PrivacySettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateSettingsRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub email: Option<String>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub timezone_string: Option<String>,
    #[serde(default)]
    pub date_format: Option<String>,
    #[serde(default)]
    pub time_format: Option<String>,
    #[serde(default)]
    pub start_of_week: Option<i64>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub use_smilies: Option<bool>,
    #[serde(default)]
    pub default_category: Option<i64>,
    #[serde(default)]
    pub default_post_format: Option<String>,
    #[serde(default)]
    pub posts_per_page: Option<i64>,
    #[serde(default)]
    pub default_comment_status: Option<String>,
    #[serde(default)]
    pub show_on_front: Option<String>,
    #[serde(default)]
    pub page_on_front: Option<i64>,
    #[serde(default)]
    pub page_for_posts: Option<i64>,
    #[serde(default)]
    pub permalink_structure: Option<String>,
    #[serde(default)]
    pub active_theme: Option<String>,
    #[serde(default)]
    pub brand_color: Option<String>,
    #[serde(default)]
    pub typography_scale: Option<String>,
    #[serde(default)]
    pub custom_css: Option<String>,
    #[serde(default)]
    pub active_plugins: Option<Vec<String>>,
    #[serde(default)]
    pub nav_menu_items: Option<Vec<NavMenuItemDto>>,
    #[serde(default)]
    pub widgets: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WritingSettings {
    pub default_category: i64,
    pub default_post_format: String,
    pub use_smilies: bool,
    pub default_pingback_flag: bool,
    pub mailserver_url: String,
    pub mailserver_login: String,
    pub mailserver_pass: String,
    pub mailserver_port: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadingSettings {
    pub show_on_front: String,
    pub page_on_front: i64,
    pub page_for_posts: i64,
    pub posts_per_page: i64,
    pub posts_per_rss: i64,
    pub blog_public: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscussionSettings {
    pub default_ping_status: String,
    pub default_comment_status: String,
    pub require_name_email: bool,
    pub comment_registration: bool,
    pub close_comments_for_old_posts: bool,
    pub close_comments_days_old: i64,
    pub thread_comments: bool,
    pub thread_comments_depth: i64,
    pub comment_moderation: bool,
    pub comment_previously_approved: bool,
    pub show_avatars: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaSettings {
    pub thumbnail_size_w: i64,
    pub thumbnail_size_h: i64,
    pub thumbnail_crop: bool,
    pub medium_size_w: i64,
    pub medium_size_h: i64,
    pub large_size_w: i64,
    pub large_size_h: i64,
    pub uploads_use_yearmonth_folders: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermalinkSettings {
    pub permalink_structure: String,
    pub category_base: String,
    pub tag_base: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacySettings {
    #[serde(default)]
    pub wp_page_for_privacy_policy: i64,
    #[serde(default)]
    pub cookie_banner_enabled: bool,
    #[serde(default = "default_cookie_banner_position")]
    pub cookie_banner_position: String,
    #[serde(default = "default_cookie_banner_title")]
    pub cookie_banner_title: String,
    #[serde(default = "default_cookie_banner_message")]
    pub cookie_banner_message: String,
    #[serde(default = "default_cookie_accept_label")]
    pub cookie_accept_all_label: String,
    #[serde(default = "default_cookie_reject_label")]
    pub cookie_reject_label: String,
    #[serde(default = "default_cookie_manage_label")]
    pub cookie_manage_label: String,
    #[serde(default)]
    pub gate_builtin_analytics: bool,
    #[serde(default)]
    pub analytics_scripts_html: String,
    #[serde(default)]
    pub marketing_scripts_html: String,
    // --- v1.2 Tag IDs ---
    #[serde(default)]
    pub gtm_id: String,
    #[serde(default)]
    pub ga4_id: String,
    #[serde(default)]
    pub google_ads_id: String,
    #[serde(default)]
    pub google_ads_enhanced_conversions: bool,
    #[serde(default)]
    pub meta_pixel_id: String,
    #[serde(default)]
    pub hotjar_id: String,
    #[serde(default)]
    pub adflow_tracker_enabled: bool,
    #[serde(default = "default_adflow_tracker_url")]
    pub adflow_tracker_url: String,
    // --- v1.2 Consent Mode v2 & Banner Modes ---
    #[serde(default = "default_consent_mode")]
    pub consent_mode: String,
    #[serde(default = "default_privacy_true_bool")]
    pub consent_url_passthrough: bool,
    #[serde(default = "default_privacy_true_bool")]
    pub consent_ads_data_redaction: bool,
    #[serde(default = "default_consent_wait_ms")]
    pub consent_wait_for_update_ms: u32,
    // --- v1.2 Attribution & Event Config ---
    #[serde(default = "default_privacy_true_bool")]
    pub attribution_capture_enabled: bool,
    #[serde(default)]
    pub track_tel_clicks: bool,
    #[serde(default)]
    pub tel_conversion_label: String,
    #[serde(default)]
    pub track_mailto_clicks: bool,
    #[serde(default)]
    pub mailto_conversion_label: String,
    #[serde(default)]
    pub track_whatsapp_clicks: bool,
    #[serde(default)]
    pub whatsapp_conversion_label: String,
    #[serde(default)]
    pub global_floating_widget_html: String,
    #[serde(default = "default_widget_consent")]
    pub global_floating_widget_consent: String,
    #[serde(default = "default_payment_origins")]
    pub permissions_policy_payment_origins: Vec<String>,
    #[serde(default)]
    pub extra_csp_directives: String,
    #[serde(default)]
    pub hash_query_route_rules: String,
}

pub fn default_cookie_banner_position() -> String {
    "bottom-bar".to_string()
}

pub fn default_cookie_banner_title() -> String {
    "Privacy & Cookie Preferences".to_string()
}

pub fn default_cookie_banner_message() -> String {
    "We use strictly necessary cookies to make our site work. With your consent, we may also enable optional analytics and marketing scripts.".to_string()
}

pub fn default_cookie_accept_label() -> String {
    "Accept All".to_string()
}

pub fn default_cookie_reject_label() -> String {
    "Necessary Only".to_string()
}

pub fn default_cookie_manage_label() -> String {
    "Manage Preferences".to_string()
}

pub fn default_adflow_tracker_url() -> String {
    "https://go.adpagina.nl/tracker.js".to_string()
}

pub fn default_consent_mode() -> String {
    "strict_opt_in".to_string()
}

pub fn default_privacy_true_bool() -> bool {
    true
}

pub fn default_consent_wait_ms() -> u32 {
    500
}

pub fn default_widget_consent() -> String {
    "necessary".to_string()
}

pub fn default_payment_origins() -> Vec<String> {
    vec!["self".to_string()]
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            wp_page_for_privacy_policy: 0,
            cookie_banner_enabled: false,
            cookie_banner_position: default_cookie_banner_position(),
            cookie_banner_title: default_cookie_banner_title(),
            cookie_banner_message: default_cookie_banner_message(),
            cookie_accept_all_label: default_cookie_accept_label(),
            cookie_reject_label: default_cookie_reject_label(),
            cookie_manage_label: default_cookie_manage_label(),
            gate_builtin_analytics: false,
            analytics_scripts_html: String::new(),
            marketing_scripts_html: String::new(),
            gtm_id: String::new(),
            ga4_id: String::new(),
            google_ads_id: String::new(),
            google_ads_enhanced_conversions: false,
            meta_pixel_id: String::new(),
            hotjar_id: String::new(),
            adflow_tracker_enabled: false,
            adflow_tracker_url: default_adflow_tracker_url(),
            consent_mode: default_consent_mode(),
            consent_url_passthrough: default_privacy_true_bool(),
            consent_ads_data_redaction: default_privacy_true_bool(),
            consent_wait_for_update_ms: default_consent_wait_ms(),
            attribution_capture_enabled: default_privacy_true_bool(),
            track_tel_clicks: false,
            tel_conversion_label: String::new(),
            track_mailto_clicks: false,
            mailto_conversion_label: String::new(),
            track_whatsapp_clicks: false,
            whatsapp_conversion_label: String::new(),
            global_floating_widget_html: String::new(),
            global_floating_widget_consent: default_widget_consent(),
            permissions_policy_payment_origins: default_payment_origins(),
            extra_csp_directives: String::new(),
            hash_query_route_rules: String::new(),
        }
    }
}

/// Partial patch payload for `POST /d-admin/api/options-privacy` so omitted JSON fields
/// preserve existing persisted settings instead of resetting to defaults.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PrivacySettingsUpdate {
    pub wp_page_for_privacy_policy: Option<i64>,
    pub cookie_banner_enabled: Option<bool>,
    pub cookie_banner_position: Option<String>,
    pub cookie_banner_title: Option<String>,
    pub cookie_banner_message: Option<String>,
    pub cookie_accept_all_label: Option<String>,
    pub cookie_reject_label: Option<String>,
    pub cookie_manage_label: Option<String>,
    pub gate_builtin_analytics: Option<bool>,
    pub analytics_scripts_html: Option<String>,
    pub marketing_scripts_html: Option<String>,
    pub gtm_id: Option<String>,
    pub ga4_id: Option<String>,
    pub google_ads_id: Option<String>,
    pub google_ads_enhanced_conversions: Option<bool>,
    pub meta_pixel_id: Option<String>,
    pub hotjar_id: Option<String>,
    pub adflow_tracker_enabled: Option<bool>,
    pub adflow_tracker_url: Option<String>,
    pub consent_mode: Option<String>,
    pub consent_url_passthrough: Option<bool>,
    pub consent_ads_data_redaction: Option<bool>,
    pub consent_wait_for_update_ms: Option<u32>,
    pub attribution_capture_enabled: Option<bool>,
    pub track_tel_clicks: Option<bool>,
    pub tel_conversion_label: Option<String>,
    pub track_mailto_clicks: Option<bool>,
    pub mailto_conversion_label: Option<String>,
    pub track_whatsapp_clicks: Option<bool>,
    pub whatsapp_conversion_label: Option<String>,
    pub global_floating_widget_html: Option<String>,
    pub global_floating_widget_consent: Option<String>,
    pub permissions_policy_payment_origins: Option<Vec<String>>,
    pub extra_csp_directives: Option<String>,
    pub hash_query_route_rules: Option<String>,
}

impl PrivacySettingsUpdate {
    pub fn apply_to(&self, target: &mut PrivacySettings) {
        if let Some(v) = self.wp_page_for_privacy_policy {
            target.wp_page_for_privacy_policy = v;
        }
        if let Some(v) = self.cookie_banner_enabled {
            target.cookie_banner_enabled = v;
        }
        if let Some(ref v) = self.cookie_banner_position {
            target.cookie_banner_position = v.clone();
        }
        if let Some(ref v) = self.cookie_banner_title {
            target.cookie_banner_title = v.clone();
        }
        if let Some(ref v) = self.cookie_banner_message {
            target.cookie_banner_message = v.clone();
        }
        if let Some(ref v) = self.cookie_accept_all_label {
            target.cookie_accept_all_label = v.clone();
        }
        if let Some(ref v) = self.cookie_reject_label {
            target.cookie_reject_label = v.clone();
        }
        if let Some(ref v) = self.cookie_manage_label {
            target.cookie_manage_label = v.clone();
        }
        if let Some(v) = self.gate_builtin_analytics {
            target.gate_builtin_analytics = v;
        }
        if let Some(ref v) = self.analytics_scripts_html {
            target.analytics_scripts_html = v.clone();
        }
        if let Some(ref v) = self.marketing_scripts_html {
            target.marketing_scripts_html = v.clone();
        }
        if let Some(ref v) = self.gtm_id {
            target.gtm_id = v.clone();
        }
        if let Some(ref v) = self.ga4_id {
            target.ga4_id = v.clone();
        }
        if let Some(ref v) = self.google_ads_id {
            target.google_ads_id = v.clone();
        }
        if let Some(v) = self.google_ads_enhanced_conversions {
            target.google_ads_enhanced_conversions = v;
        }
        if let Some(ref v) = self.meta_pixel_id {
            target.meta_pixel_id = v.clone();
        }
        if let Some(ref v) = self.hotjar_id {
            target.hotjar_id = v.clone();
        }
        if let Some(v) = self.adflow_tracker_enabled {
            target.adflow_tracker_enabled = v;
        }
        if let Some(ref v) = self.adflow_tracker_url {
            target.adflow_tracker_url = v.clone();
        }
        if let Some(ref v) = self.consent_mode {
            target.consent_mode = v.clone();
        }
        if let Some(v) = self.consent_url_passthrough {
            target.consent_url_passthrough = v;
        }
        if let Some(v) = self.consent_ads_data_redaction {
            target.consent_ads_data_redaction = v;
        }
        if let Some(v) = self.consent_wait_for_update_ms {
            target.consent_wait_for_update_ms = v;
        }
        if let Some(v) = self.attribution_capture_enabled {
            target.attribution_capture_enabled = v;
        }
        if let Some(v) = self.track_tel_clicks {
            target.track_tel_clicks = v;
        }
        if let Some(ref v) = self.tel_conversion_label {
            target.tel_conversion_label = v.clone();
        }
        if let Some(v) = self.track_mailto_clicks {
            target.track_mailto_clicks = v;
        }
        if let Some(ref v) = self.mailto_conversion_label {
            target.mailto_conversion_label = v.clone();
        }
        if let Some(v) = self.track_whatsapp_clicks {
            target.track_whatsapp_clicks = v;
        }
        if let Some(ref v) = self.whatsapp_conversion_label {
            target.whatsapp_conversion_label = v.clone();
        }
        if let Some(ref v) = self.global_floating_widget_html {
            target.global_floating_widget_html = v.clone();
        }
        if let Some(ref v) = self.global_floating_widget_consent {
            target.global_floating_widget_consent = v.clone();
        }
        if let Some(ref v) = self.permissions_policy_payment_origins {
            target.permissions_policy_payment_origins = v.clone();
        }
        if let Some(ref v) = self.extra_csp_directives {
            target.extra_csp_directives = v.clone();
        }
        if let Some(ref v) = self.hash_query_route_rules {
            target.hash_query_route_rules = v.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_privacy_settings_explicit_serde_defaults() {
        let parsed: PrivacySettings = serde_json::from_str("{}").expect("deserialize empty json");
        assert_eq!(parsed.consent_mode, "strict_opt_in");
        assert!(parsed.consent_url_passthrough);
        assert!(parsed.consent_ads_data_redaction);
        assert_eq!(parsed.consent_wait_for_update_ms, 500);
        assert!(parsed.attribution_capture_enabled);
        assert_eq!(
            parsed.adflow_tracker_url,
            "https://go.adpagina.nl/tracker.js"
        );
        assert_eq!(parsed.global_floating_widget_consent, "necessary");
        assert_eq!(
            parsed.permissions_policy_payment_origins,
            vec!["self".to_string()]
        );

        let patch: PrivacySettingsUpdate =
            serde_json::from_str(r#"{"gtm_id":"GTM-123","consent_wait_for_update_ms":750}"#)
                .expect("patch parse");
        let mut merged = PrivacySettings::default();
        patch.apply_to(&mut merged);
        assert_eq!(merged.gtm_id, "GTM-123");
        assert_eq!(merged.consent_wait_for_update_ms, 750);
        assert!(merged.consent_url_passthrough);
        assert_eq!(merged.consent_mode, "strict_opt_in");
    }
}
