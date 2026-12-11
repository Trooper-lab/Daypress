//! Submenu Settings persistence (Writing, Reading, Discussion, Media, Permalinks, Privacy).

use super::Database;
use crate::models::*;
use rusqlite::Result;

impl Database {
    pub fn get_writing_settings(&self) -> Result<WritingSettings> {
        Ok(WritingSettings {
            default_category: self
                .get_option("default_category")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
            default_post_format: self
                .get_option("default_post_format")?
                .unwrap_or_else(|| "standard".to_string()),
            use_smilies: self
                .get_option("use_smilies")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
            default_pingback_flag: self
                .get_option("default_pingback_flag")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
            mailserver_url: self
                .get_option("mailserver_url")?
                .unwrap_or_else(|| "mail.example.com".to_string()),
            mailserver_login: self
                .get_option("mailserver_login")?
                .unwrap_or_else(|| "login@example.com".to_string()),
            mailserver_pass: self.get_option("mailserver_pass")?.unwrap_or_default(),
            mailserver_port: self
                .get_option("mailserver_port")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(110),
        })
    }

    pub fn update_writing_settings(&self, s: &WritingSettings) -> Result<()> {
        self.set_option("default_category", &s.default_category.to_string())?;
        self.set_option("default_post_format", &s.default_post_format)?;
        self.set_option("use_smilies", if s.use_smilies { "1" } else { "0" })?;
        self.set_option(
            "default_pingback_flag",
            if s.default_pingback_flag { "1" } else { "0" },
        )?;
        self.set_option("mailserver_url", &s.mailserver_url)?;
        self.set_option("mailserver_login", &s.mailserver_login)?;
        self.set_option("mailserver_pass", &s.mailserver_pass)?;
        self.set_option("mailserver_port", &s.mailserver_port.to_string())?;
        Ok(())
    }

    pub fn get_reading_settings(&self) -> Result<ReadingSettings> {
        Ok(ReadingSettings {
            show_on_front: self
                .get_option("show_on_front")?
                .unwrap_or_else(|| "posts".to_string()),
            page_on_front: self
                .get_option("page_on_front")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            page_for_posts: self
                .get_option("page_for_posts")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            posts_per_page: self
                .get_option("posts_per_page")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(10),
            posts_per_rss: self
                .get_option("posts_per_rss")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(10),
            blog_public: self
                .get_option("blog_public")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
        })
    }

    pub fn update_reading_settings(&self, s: &ReadingSettings) -> Result<()> {
        self.set_option("show_on_front", &s.show_on_front)?;
        self.set_option("page_on_front", &s.page_on_front.to_string())?;
        self.set_option("page_for_posts", &s.page_for_posts.to_string())?;
        self.set_option("posts_per_page", &s.posts_per_page.to_string())?;
        self.set_option("posts_per_rss", &s.posts_per_rss.to_string())?;
        self.set_option("blog_public", if s.blog_public { "1" } else { "0" })?;
        Ok(())
    }

    pub fn get_discussion_settings(&self) -> Result<DiscussionSettings> {
        Ok(DiscussionSettings {
            default_ping_status: self
                .get_option("default_ping_status")?
                .unwrap_or_else(|| "open".to_string()),
            default_comment_status: self
                .get_option("default_comment_status")?
                .unwrap_or_else(|| "open".to_string()),
            require_name_email: self
                .get_option("require_name_email")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
            comment_registration: self
                .get_option("comment_registration")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(false),
            close_comments_for_old_posts: self
                .get_option("close_comments_for_old_posts")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(false),
            close_comments_days_old: self
                .get_option("close_comments_days_old")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(14),
            thread_comments: self
                .get_option("thread_comments")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
            thread_comments_depth: self
                .get_option("thread_comments_depth")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(5),
            comment_moderation: self
                .get_option("comment_moderation")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(false),
            comment_previously_approved: self
                .get_option("comment_previously_approved")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
            show_avatars: self
                .get_option("show_avatars")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
        })
    }

    pub fn update_discussion_settings(&self, s: &DiscussionSettings) -> Result<()> {
        self.set_option("default_ping_status", &s.default_ping_status)?;
        self.set_option("default_comment_status", &s.default_comment_status)?;
        self.set_option(
            "require_name_email",
            if s.require_name_email { "1" } else { "0" },
        )?;
        self.set_option(
            "comment_registration",
            if s.comment_registration { "1" } else { "0" },
        )?;
        self.set_option(
            "close_comments_for_old_posts",
            if s.close_comments_for_old_posts {
                "1"
            } else {
                "0"
            },
        )?;
        self.set_option(
            "close_comments_days_old",
            &s.close_comments_days_old.to_string(),
        )?;
        self.set_option("thread_comments", if s.thread_comments { "1" } else { "0" })?;
        self.set_option(
            "thread_comments_depth",
            &s.thread_comments_depth.to_string(),
        )?;
        self.set_option(
            "comment_moderation",
            if s.comment_moderation { "1" } else { "0" },
        )?;
        self.set_option(
            "comment_previously_approved",
            if s.comment_previously_approved {
                "1"
            } else {
                "0"
            },
        )?;
        self.set_option("show_avatars", if s.show_avatars { "1" } else { "0" })?;
        Ok(())
    }

    pub fn get_media_settings(&self) -> Result<MediaSettings> {
        Ok(MediaSettings {
            thumbnail_size_w: self
                .get_option("thumbnail_size_w")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(150),
            thumbnail_size_h: self
                .get_option("thumbnail_size_h")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(150),
            thumbnail_crop: self
                .get_option("thumbnail_crop")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
            medium_size_w: self
                .get_option("medium_size_w")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(300),
            medium_size_h: self
                .get_option("medium_size_h")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(300),
            large_size_w: self
                .get_option("large_size_w")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(1024),
            large_size_h: self
                .get_option("large_size_h")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(1024),
            uploads_use_yearmonth_folders: self
                .get_option("uploads_use_yearmonth_folders")?
                .map(|v| v == "1" || v == "true")
                .unwrap_or(true),
        })
    }

    pub fn update_media_settings(&self, s: &MediaSettings) -> Result<()> {
        self.set_option("thumbnail_size_w", &s.thumbnail_size_w.to_string())?;
        self.set_option("thumbnail_size_h", &s.thumbnail_size_h.to_string())?;
        self.set_option("thumbnail_crop", if s.thumbnail_crop { "1" } else { "0" })?;
        self.set_option("medium_size_w", &s.medium_size_w.to_string())?;
        self.set_option("medium_size_h", &s.medium_size_h.to_string())?;
        self.set_option("large_size_w", &s.large_size_w.to_string())?;
        self.set_option("large_size_h", &s.large_size_h.to_string())?;
        self.set_option(
            "uploads_use_yearmonth_folders",
            if s.uploads_use_yearmonth_folders {
                "1"
            } else {
                "0"
            },
        )?;
        Ok(())
    }

    pub fn get_permalink_settings(&self) -> Result<PermalinkSettings> {
        Ok(PermalinkSettings {
            permalink_structure: self
                .get_option("permalink_structure")?
                .unwrap_or_else(|| "/%postname%/".to_string()),
            category_base: self.get_option("category_base")?.unwrap_or_default(),
            tag_base: self.get_option("tag_base")?.unwrap_or_default(),
        })
    }

    pub fn update_permalink_settings(&self, s: &PermalinkSettings) -> Result<()> {
        self.set_option("permalink_structure", &s.permalink_structure)?;
        self.set_option("category_base", &s.category_base)?;
        self.set_option("tag_base", &s.tag_base)?;
        Ok(())
    }

    pub fn get_privacy_settings(&self) -> Result<PrivacySettings> {
        let defaults = PrivacySettings::default();
        let banner_opt = self.get_option("daypress_cookie_banner_enabled")?;
        let cookie_banner_enabled = banner_opt
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let bool_opt = |key: &str, default_val: bool| -> Result<bool> {
            Ok(self
                .get_option(key)?
                .map(|v| {
                    let t = v.trim();
                    t == "1" || t.eq_ignore_ascii_case("true")
                })
                .unwrap_or(default_val))
        };
        let payment_origins =
            match self.get_option("daypress_permissions_policy_payment_origins")? {
                Some(raw) if !raw.trim().is_empty() => serde_json::from_str::<Vec<String>>(&raw)
                    .unwrap_or(defaults.permissions_policy_payment_origins),
                _ => defaults.permissions_policy_payment_origins,
            };

        Ok(PrivacySettings {
            wp_page_for_privacy_policy: self
                .get_option("wp_page_for_privacy_policy")?
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            cookie_banner_enabled,
            cookie_banner_position: self
                .get_option("daypress_cookie_banner_position")?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.cookie_banner_position),
            cookie_banner_title: self
                .get_option("daypress_cookie_banner_title")?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.cookie_banner_title),
            cookie_banner_message: self
                .get_option("daypress_cookie_banner_message")?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.cookie_banner_message),
            cookie_accept_all_label: self
                .get_option("daypress_cookie_accept_label")?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.cookie_accept_all_label),
            cookie_reject_label: self
                .get_option("daypress_cookie_reject_label")?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.cookie_reject_label),
            cookie_manage_label: self
                .get_option("daypress_cookie_manage_label")?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.cookie_manage_label),
            gate_builtin_analytics: self
                .get_option("daypress_cookie_gate_builtin_analytics")?
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            analytics_scripts_html: self
                .get_option("daypress_cookie_analytics_scripts")?
                .unwrap_or_default(),
            marketing_scripts_html: self
                .get_option("daypress_cookie_marketing_scripts")?
                .unwrap_or_default(),
            gtm_id: self
                .get_option("daypress_privacy_gtm_id")?
                .unwrap_or_default(),
            ga4_id: self
                .get_option("daypress_privacy_ga4_id")?
                .unwrap_or_default(),
            google_ads_id: self
                .get_option("daypress_privacy_google_ads_id")?
                .unwrap_or_default(),
            google_ads_enhanced_conversions: bool_opt(
                "daypress_privacy_google_ads_enhanced_conversions",
                false,
            )?,
            meta_pixel_id: self
                .get_option("daypress_privacy_meta_pixel_id")?
                .unwrap_or_default(),
            hotjar_id: self
                .get_option("daypress_privacy_hotjar_id")?
                .unwrap_or_default(),
            adflow_tracker_enabled: bool_opt("daypress_privacy_adflow_tracker_enabled", false)?,
            adflow_tracker_url: self
                .get_option("daypress_privacy_adflow_tracker_url")?
                .unwrap_or(defaults.adflow_tracker_url),
            consent_mode: self
                .get_option("daypress_consent_mode")?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.consent_mode),
            consent_url_passthrough: bool_opt(
                "daypress_consent_url_passthrough",
                defaults.consent_url_passthrough,
            )?,
            consent_ads_data_redaction: bool_opt(
                "daypress_consent_ads_data_redaction",
                defaults.consent_ads_data_redaction,
            )?,
            consent_wait_for_update_ms: self
                .get_option("daypress_consent_wait_for_update_ms")?
                .and_then(|v| v.trim().parse::<u32>().ok())
                .unwrap_or(defaults.consent_wait_for_update_ms),
            attribution_capture_enabled: bool_opt(
                "daypress_attribution_capture_enabled",
                defaults.attribution_capture_enabled,
            )?,
            track_tel_clicks: bool_opt("daypress_privacy_track_tel_clicks", false)?,
            tel_conversion_label: self
                .get_option("daypress_privacy_tel_conversion_label")?
                .unwrap_or_default(),
            track_mailto_clicks: bool_opt("daypress_privacy_track_mailto_clicks", false)?,
            mailto_conversion_label: self
                .get_option("daypress_privacy_mailto_conversion_label")?
                .unwrap_or_default(),
            track_whatsapp_clicks: bool_opt("daypress_privacy_track_whatsapp_clicks", false)?,
            whatsapp_conversion_label: self
                .get_option("daypress_privacy_whatsapp_conversion_label")?
                .unwrap_or_default(),
            global_floating_widget_html: self
                .get_option("daypress_global_floating_widget_html")?
                .unwrap_or_default(),
            global_floating_widget_consent: self
                .get_option("daypress_global_floating_widget_consent")?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.global_floating_widget_consent),
            permissions_policy_payment_origins: payment_origins,
            extra_csp_directives: self
                .get_option("daypress_extra_csp_directives")?
                .unwrap_or_default(),
            hash_query_route_rules: self
                .get_option("daypress_hash_query_route_rules")?
                .unwrap_or_default(),
        })
    }

    pub fn update_privacy_settings(&self, s: &PrivacySettings) -> Result<()> {
        let bool_str = |b: bool| if b { "1" } else { "0" };
        self.set_option(
            "wp_page_for_privacy_policy",
            &s.wp_page_for_privacy_policy.to_string(),
        )?;
        self.set_option(
            "daypress_cookie_banner_enabled",
            bool_str(s.cookie_banner_enabled),
        )?;
        self.set_option(
            "daypress_cookie_banner_position",
            s.cookie_banner_position.trim(),
        )?;
        self.set_option("daypress_cookie_banner_title", s.cookie_banner_title.trim())?;
        self.set_option(
            "daypress_cookie_banner_message",
            s.cookie_banner_message.trim(),
        )?;
        self.set_option(
            "daypress_cookie_accept_label",
            s.cookie_accept_all_label.trim(),
        )?;
        self.set_option("daypress_cookie_reject_label", s.cookie_reject_label.trim())?;
        self.set_option("daypress_cookie_manage_label", s.cookie_manage_label.trim())?;
        self.set_option(
            "daypress_cookie_gate_builtin_analytics",
            bool_str(s.gate_builtin_analytics),
        )?;
        self.set_option(
            "daypress_cookie_analytics_scripts",
            &s.analytics_scripts_html,
        )?;
        self.set_option(
            "daypress_cookie_marketing_scripts",
            &s.marketing_scripts_html,
        )?;
        self.set_option("daypress_privacy_gtm_id", s.gtm_id.trim())?;
        self.set_option("daypress_privacy_ga4_id", s.ga4_id.trim())?;
        self.set_option("daypress_privacy_google_ads_id", s.google_ads_id.trim())?;
        self.set_option(
            "daypress_privacy_google_ads_enhanced_conversions",
            bool_str(s.google_ads_enhanced_conversions),
        )?;
        self.set_option("daypress_privacy_meta_pixel_id", s.meta_pixel_id.trim())?;
        self.set_option("daypress_privacy_hotjar_id", s.hotjar_id.trim())?;
        self.set_option(
            "daypress_privacy_adflow_tracker_enabled",
            bool_str(s.adflow_tracker_enabled),
        )?;
        self.set_option(
            "daypress_privacy_adflow_tracker_url",
            s.adflow_tracker_url.trim(),
        )?;
        self.set_option("daypress_consent_mode", s.consent_mode.trim())?;
        self.set_option(
            "daypress_consent_url_passthrough",
            bool_str(s.consent_url_passthrough),
        )?;
        self.set_option(
            "daypress_consent_ads_data_redaction",
            bool_str(s.consent_ads_data_redaction),
        )?;
        self.set_option(
            "daypress_consent_wait_for_update_ms",
            &s.consent_wait_for_update_ms.to_string(),
        )?;
        self.set_option(
            "daypress_attribution_capture_enabled",
            bool_str(s.attribution_capture_enabled),
        )?;
        self.set_option(
            "daypress_privacy_track_tel_clicks",
            bool_str(s.track_tel_clicks),
        )?;
        self.set_option(
            "daypress_privacy_tel_conversion_label",
            s.tel_conversion_label.trim(),
        )?;
        self.set_option(
            "daypress_privacy_track_mailto_clicks",
            bool_str(s.track_mailto_clicks),
        )?;
        self.set_option(
            "daypress_privacy_mailto_conversion_label",
            s.mailto_conversion_label.trim(),
        )?;
        self.set_option(
            "daypress_privacy_track_whatsapp_clicks",
            bool_str(s.track_whatsapp_clicks),
        )?;
        self.set_option(
            "daypress_privacy_whatsapp_conversion_label",
            s.whatsapp_conversion_label.trim(),
        )?;
        self.set_option(
            "daypress_global_floating_widget_html",
            &s.global_floating_widget_html,
        )?;
        self.set_option(
            "daypress_global_floating_widget_consent",
            s.global_floating_widget_consent.trim(),
        )?;
        let origins_json = serde_json::to_string(&s.permissions_policy_payment_origins)
            .unwrap_or_else(|_| r#"["self"]"#.to_string());
        self.set_option("daypress_permissions_policy_payment_origins", &origins_json)?;
        self.set_option(
            "daypress_extra_csp_directives",
            s.extra_csp_directives.trim(),
        )?;
        self.set_option(
            "daypress_hash_query_route_rules",
            s.hash_query_route_rules.trim(),
        )?;
        self.invalidate_hot_cache("privacy_settings_updated");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_privacy_settings_sqlite_roundtrip_and_defaults() {
        let db = Database::new_in_memory().expect("in-memory db");
        let initial = db.get_privacy_settings().expect("initial defaults");
        assert_eq!(initial.consent_mode, "strict_opt_in");
        assert!(initial.consent_url_passthrough);
        assert!(initial.consent_ads_data_redaction);
        assert_eq!(initial.consent_wait_for_update_ms, 500);
        assert!(initial.attribution_capture_enabled);
        assert_eq!(
            initial.adflow_tracker_url,
            "https://go.adpagina.nl/tracker.js"
        );
        assert_eq!(
            initial.permissions_policy_payment_origins,
            vec!["self".to_string()]
        );

        let updated = PrivacySettings {
            gtm_id: "GTM-MQ3P922".to_string(),
            ga4_id: "G-MDF2E0K401".to_string(),
            google_ads_id: "AW-11124120638".to_string(),
            google_ads_enhanced_conversions: true,
            meta_pixel_id: "1417953532975544".to_string(),
            adflow_tracker_enabled: true,
            consent_mode: "consent_mode_default_denied".to_string(),
            consent_wait_for_update_ms: 800,
            track_tel_clicks: true,
            tel_conversion_label: "AW-11124120638/tel123".to_string(),
            permissions_policy_payment_origins: vec![
                "self".to_string(),
                "https://buswhisky.com".to_string(),
            ],
            ..Default::default()
        };
        db.update_privacy_settings(&updated)
            .expect("update privacy");
        let fetched = db.get_privacy_settings().expect("fetch privacy");
        assert_eq!(fetched.gtm_id, "GTM-MQ3P922");
        assert_eq!(fetched.ga4_id, "G-MDF2E0K401");
        assert_eq!(fetched.google_ads_id, "AW-11124120638");
        assert!(fetched.google_ads_enhanced_conversions);
        assert_eq!(fetched.meta_pixel_id, "1417953532975544");
        assert!(fetched.adflow_tracker_enabled);
        assert_eq!(fetched.consent_mode, "consent_mode_default_denied");
        assert_eq!(fetched.consent_wait_for_update_ms, 800);
        assert!(fetched.track_tel_clicks);
        assert_eq!(fetched.tel_conversion_label, "AW-11124120638/tel123");
        assert_eq!(
            fetched.permissions_policy_payment_origins,
            vec!["self".to_string(), "https://buswhisky.com".to_string()]
        );
    }
}
