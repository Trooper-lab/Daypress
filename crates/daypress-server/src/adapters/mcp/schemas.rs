//! MCP Tool Manifest Schemas (dapters/mcp/schemas.rs).

use serde_json::{json, Value};

/// Returns the MCP tool manifest describing all AI-accessible CMS capabilities.
pub fn mcp_tools_manifest() -> Value {
    json!({
        "tools": [
            {
                "name": "daypress_list_posts",
                "description": "List WordPress posts or pages in Daypress with optional status and search filters.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "post_type": { "type": "string", "default": "post", "description": "Post type ('post', 'page', or 'any')" },
                        "status": { "type": "string", "default": "publish", "description": "Post status ('publish', 'draft', 'any')" },
                        "search": { "type": "string", "description": "Optional keyword search query" },
                        "limit": { "type": "integer", "default": 20 }
                    }
                }
            },
            {
                "name": "daypress_get_post",
                "description": "Retrieve a single WordPress post or page by numeric ID or URL slug.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer", "description": "Numeric post ID" },
                        "slug": { "type": "string", "description": "Post URL slug (used if id is omitted)" }
                    }
                }
            },
            {
                "name": "daypress_create_post",
                "description": "Create and publish or draft a new WordPress post or page.",
                "inputSchema": {
                    "type": "object",
                    "required": ["title", "content"],
                    "properties": {
                        "title": { "type": "string" },
                        "content": { "type": "string", "description": "HTML or Gutenberg block markup" },
                        "excerpt": { "type": "string" },
                        "slug": { "type": "string" },
                        "status": { "type": "string", "default": "publish" },
                        "post_type": { "type": "string", "default": "post" }
                    }
                }
            },
            {
                "name": "daypress_update_post",
                "description": "Update an existing WordPress post or page by ID (title, HTML content, excerpt, status, or SEO metadata).",
                "inputSchema": {
                    "type": "object",
                    "required": ["id"],
                    "properties": {
                        "id": { "type": "integer" },
                        "title": { "type": "string" },
                        "content": { "type": "string" },
                        "excerpt": { "type": "string" },
                        "slug": { "type": "string" },
                        "status": { "type": "string" },
                        "seo_title": { "type": "string" },
                        "seo_description": { "type": "string" },
                        "page_css": { "type": "string", "description": "Optional page-scoped CSS injected in <head> only on this post/page (_daypress_page_css)" },
                        "page_scripts": { "type": "string", "description": "Optional page-scoped <script> markup injected before </body> only on this post/page (_daypress_page_scripts)" }
                    }
                }
            },
            {
                "name": "daypress_get_post_layout",
                "description": "Get the unified DaypressLayout AST for a visual-builder page or post. Returns {\"post_id\", \"layout_json\"} where `layout_json` is the layout as a JSON string (parse it; pass the parsed object as `layout` to daypress_save_template).",
                "inputSchema": {
                    "type": "object",
                    "required": ["post_id"],
                    "properties": {
                        "post_id": { "type": "integer" }
                    }
                }
            },
            {
                "name": "daypress_update_post_layout",
                "description": "Validate and persist a unified DaypressLayout AST JSON for a post/page and compile SSR HTML.",
                "inputSchema": {
                    "type": "object",
                    "required": ["post_id", "layout_json"],
                    "properties": {
                        "post_id": { "type": "integer" },
                        "layout_json": { "type": "string", "description": "JSON string conforming to daypress_ast::DaypressLayout" }
                    }
                }
            },
            {
                "name": "daypress_import_html_design",
                "description": "Import a complete HTML/CSS design document in one call: the page becomes 100% native DayStudio AST blocks (zero CustomHtml fallbacks) with the design's stylesheet in its DaystudioKit; the body-level <header> (everything before <main>) and <footer> (everything after it, e.g. a mobile call bar) become active, site-wide 'header'/'footer' theme templates titled '{site_name} header'/'{site_name} footer'; every <form> becomes a FormStudio form titled '{site_name}: {submit label}' (fields from labels, names, required, placeholders and options; checkbox groups -> checkbox_group, file inputs -> file) rendered with the design's own field markup, so submissions land in the Submissions Vault. Re-importing updates the same page, templates and forms instead of duplicating them. Scripts are not imported (tabs, carousels, script menus need native equivalents). IMPORTANT: External <img src=\"https://...\"> URLs and inline data:image/... URIs are kept verbatim in the AST and NOT auto-uploaded; after importing, always upload all page and header/footer images into the Media Library (/uploads/...) via daypress_import_wp_bundle (bundle.media), rewrite the page and template AST URLs to /uploads/<file_name>, and verify with daypress_audit_post.",
                "inputSchema": {
                    "type": "object",
                    "required": ["html"],
                    "properties": {
                        "html": { "type": "string", "description": "Full HTML5 document or HTML + <style> fragment" },
                        "post_id": { "type": "integer", "description": "Existing post/page ID to update (if omitted, matches by slug or creates a new page)" },
                        "title": { "type": "string", "description": "Optional page title override" },
                        "slug": { "type": "string", "description": "Optional page slug (defaults to 'home' when set_as_front_page is true)" },
                        "site_name": { "type": "string", "description": "Name used for the header/footer template and form titles (defaults to the last segment of the design's <title>, e.g. 'Acme')" },
                        "post_type": { "type": "string", "default": "page" },
                        "extract_header_footer": { "type": "boolean", "default": true, "description": "Save the design's header and footer as site-wide theme templates (false keeps them in the page)" },
                        "extract_forms": { "type": "boolean", "default": true, "description": "Turn <form> elements into FormStudio forms + Form blocks" },
                        "preserve_scripts": { "type": "boolean", "default": false, "description": "Extract inline and https:// <script> tags into page-scoped _daypress_page_scripts so scroll choreography and interactions work out of the box" },
                        "page_css": { "type": "string", "description": "Optional page-scoped CSS injected in <head> only on this page" },
                        "page_scripts": { "type": "string", "description": "Optional explicit page-scoped <script> markup injected before </body> only on this page" },
                        "set_as_front_page": { "type": "boolean", "default": false }
                    }
                }
            },
            {
                "name": "daypress_update_global_styles",
                "description": "Update Global Design Tokens (DaystudioKit colors, typography scales, content measure, button defaults, and custom CSS) on a page and/or site-wide.",
                "inputSchema": {
                    "type": "object",
                    "required": ["global_styles"],
                    "properties": {
                        "global_styles": { "type": "object", "description": "DaystudioKit JSON object" },
                        "post_id": { "type": "integer", "description": "Optional post/page ID whose layout AST global_styles should also be updated" }
                    }
                }
            },
            {
                "name": "daypress_list_terms",
                "description": "List WordPress taxonomy terms ('category' or 'post_tag').",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "taxonomy": { "type": "string", "default": "category" }
                    }
                }
            },
            {
                "name": "daypress_get_settings",
                "description": "Retrieve full WordPress site settings (title, tagline, URLs, front page configuration, active theme, and menus).",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_update_option",
                "description": "Update a WordPress option in options (e.g. 'blogname', 'blogdescription', 'posts_per_page').",
                "inputSchema": {
                    "type": "object",
                    "required": ["name", "value"],
                    "properties": {
                        "name": { "type": "string" },
                        "value": { "type": "string" }
                    }
                }
            },
            {
                "name": "daypress_update_privacy_settings",
                "description": "Partially update this site's Privacy, Cookie Banner, Google Consent Mode v2, Ad Tracking (Google Ads, Meta Pixel, GTM, GA4, Hotjar, AdFlow), and click conversion labels in one call. Omitted fields preserve existing persisted settings.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "wp_page_for_privacy_policy": { "type": "integer", "description": "Page ID for Privacy Policy (0 to unset)" },
                        "cookie_banner_enabled": { "type": "boolean" },
                        "cookie_banner_position": { "type": "string", "enum": ["bottom-bar", "floating-right", "floating-left"] },
                        "cookie_banner_title": { "type": "string" },
                        "cookie_banner_message": { "type": "string" },
                        "cookie_accept_all_label": { "type": "string" },
                        "cookie_reject_label": { "type": "string" },
                        "cookie_manage_label": { "type": "string" },
                        "gate_builtin_analytics": { "type": "boolean" },
                        "analytics_scripts_html": { "type": "string", "description": "Optional custom analytics scripts HTML gated by analytics consent" },
                        "marketing_scripts_html": { "type": "string", "description": "Optional custom marketing scripts HTML gated by marketing consent" },
                        "gtm_id": { "type": "string", "description": "Google Tag Manager container ID, e.g. 'GTM-XXXXXXX'" },
                        "ga4_id": { "type": "string", "description": "Google Analytics 4 measurement ID, e.g. 'G-XXXXXXXXXX'" },
                        "google_ads_id": { "type": "string", "description": "Google Ads tag ID, e.g. 'AW-123456789'" },
                        "google_ads_enhanced_conversions": { "type": "boolean", "description": "Enable SHA-256 Enhanced Conversions for Google Ads form & click conversions" },
                        "meta_pixel_id": { "type": "string", "description": "Meta / Facebook Pixel ID" },
                        "hotjar_id": { "type": "string", "description": "Hotjar site ID" },
                        "adflow_tracker_enabled": { "type": "boolean", "description": "Enable AdFlow tracker script" },
                        "adflow_tracker_url": { "type": "string", "description": "AdFlow tracker script URL (default 'https://go.adpagina.nl/tracker.js')" },
                        "consent_mode": {
                            "type": "string",
                            "enum": ["strict_opt_in", "consent_mode_default_denied", "consent_mode_default_granted"],
                            "description": "Consent Mode v2 strategy"
                        },
                        "consent_url_passthrough": { "type": "boolean" },
                        "consent_ads_data_redaction": { "type": "boolean" },
                        "consent_wait_for_update_ms": { "type": "integer", "description": "Consent Mode v2 wait_for_update milliseconds (0..=10000, default 500)" },
                        "attribution_capture_enabled": { "type": "boolean", "description": "Capture UTM / gclid / fbclid / wbraid / gbraid first-touch & last-touch attribution" },
                        "track_tel_clicks": { "type": "boolean" },
                        "tel_conversion_label": { "type": "string", "description": "Google Ads conversion label for tel: link clicks" },
                        "track_mailto_clicks": { "type": "boolean" },
                        "mailto_conversion_label": { "type": "string", "description": "Google Ads conversion label for mailto: link clicks" },
                        "track_whatsapp_clicks": { "type": "boolean" },
                        "whatsapp_conversion_label": { "type": "string", "description": "Google Ads conversion label for WhatsApp link clicks" },
                        "global_floating_widget_html": { "type": "string" },
                        "global_floating_widget_consent": { "type": "string", "enum": ["necessary", "analytics", "marketing"] },
                        "permissions_policy_payment_origins": { "type": "array", "items": { "type": "string" } },
                        "extra_csp_directives": { "type": "string" },
                        "hash_query_route_rules": { "type": "string" }
                    }
                }
            },
            {
                "name": "daypress_import_wp_bundle",
                "description": "Execute a 1-Click WordPress migration bundle import with relational ID remapping and Elementor/Divi/Gutenberg AST transpilation, OR incrementally upload media files into the Media Library (/uploads/...) with automatic WebP/AVIF & dimension metadata by passing bundle: {\"media\": [{\"file_name\", \"mime_type\", \"title\", \"alt_text\", \"base64_data\"}]} with site_settings omitted.",
                "inputSchema": {
                    "type": "object",
                    "required": ["bundle"],
                    "properties": {
                        "bundle": { "type": "object", "description": "ImportBundleRequest JSON payload" }
                    }
                }
            },
            {
                "name": "daypress_get_publish_status",
                "description": "Retrieve static edge publishing configuration (Cloudflare Pages, Netlify, or Local/ZIP), published page count, and unpublished change queue.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_publish_site",
                "description": "Configure or trigger a static edge deployment of the local Daypress site to Cloudflare Pages, Netlify, or a local static export directory.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "provider": { "type": "string", "description": "Optional target override ('local', 'cloudflare', or 'netlify')" },
                        "production_url": { "type": "string", "description": "Optional canonical production URL (e.g. 'https://example.com')" },
                        "local_export_dir": { "type": "string", "description": "Optional local export folder path when provider is 'local'" }
                    }
                }
            },
            {
                "name": "daypress_list_forms",
                "description": "List all Daypress forms with their field schemas, multi-step settings, shortcodes, submission counts, and linked page/template placements.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_get_form",
                "description": "Retrieve a single Daypress form by numeric ID, including parsed fields, redacted settings, shortcode, and linked page/template placements.",
                "inputSchema": {
                    "type": "object",
                    "required": ["id"],
                    "properties": {
                        "id": { "type": "integer", "description": "Numeric form ID" }
                    }
                }
            },
            {
                "name": "daypress_create_form",
                "description": "Create a new Daypress form from either a custom `fields` array (`FormFieldSchema`) or a starter `preset` ('contact', 'quote', 'lead_funnel', 'callback', 'newsletter', 'application', 'blank'), with optional `settings`, optional per-form write-only AEAD-encrypted GoHighLevel credentials (`ghl_location_id`, `ghl_api_token` / `ghl_api_key`, `ghl_webhook_signing_secret`), and optional 1-step `attach_to_post_id` linking.",
                "inputSchema": {
                    "type": "object",
                    "required": ["title"],
                    "properties": {
                        "title": { "type": "string" },
                        "preset": { "type": "string", "description": "Optional starter template ('contact', 'quote', 'callback', 'newsletter', 'application', 'blank') used when fields is omitted" },
                        "fields": { "type": "array", "description": "Array of FormFieldSchema objects (required unless preset is provided). Supports optional ghl_custom_field_key, ghl_custom_field_id, monday_column_id, and monday_column_type." },
                        "settings": { "type": "object", "description": "Optional FormSettings object (email, webhook, GoHighLevel ghl_*, and Monday.com monday_enabled, monday_board_id, monday_group_id, monday_item_name_template, monday_column_mappings, monday_dry_run)" },
                        "ghl_location_id": { "type": "string", "description": "Optional per-form GoHighLevel Location ID override (AEAD encrypted on save; never returned)." },
                        "ghl_api_token": { "type": "string", "description": "Optional per-form GoHighLevel Private Integration Token override (AEAD encrypted on save; never returned)." },
                        "ghl_api_key": { "type": "string", "description": "Alias for ghl_api_token (AEAD encrypted on save; never returned)." },
                        "ghl_webhook_signing_secret": { "type": "string", "description": "Optional per-form GoHighLevel webhook signing secret override (AEAD encrypted on save; never returned)." },
                        "attach_to_post_id": { "type": "integer", "description": "Optional page/post ID to immediately attach this form to" },
                        "attach_position": { "type": "string", "enum": ["append", "prepend"], "default": "append" },
                        "attach_heading": { "type": "string", "description": "Optional heading inserted above the attached form" }
                    }
                }
            },
            {
                "name": "daypress_update_form",
                "description": "Update an existing Daypress form's title, fields array, or partial settings object by ID (unspecified settings keys are preserved), optional per-form write-only AEAD-encrypted GoHighLevel credentials (`ghl_location_id`, `ghl_api_token` / `ghl_api_key`, `ghl_webhook_signing_secret`, `clear_ghl_secrets`), and optional 1-step `attach_to_post_id` linking.",
                "inputSchema": {
                    "type": "object",
                    "required": ["id"],
                    "properties": {
                        "id": { "type": "integer" },
                        "title": { "type": "string" },
                        "fields": { "type": "array" },
                        "settings": { "type": "object" },
                        "ghl_location_id": { "type": "string", "description": "Optional per-form GoHighLevel Location ID override (AEAD encrypted on save; never returned)." },
                        "ghl_api_token": { "type": "string", "description": "Optional per-form GoHighLevel Private Integration Token override (AEAD encrypted on save; never returned)." },
                        "ghl_api_key": { "type": "string", "description": "Alias for ghl_api_token (AEAD encrypted on save; never returned)." },
                        "ghl_webhook_signing_secret": { "type": "string", "description": "Optional per-form GoHighLevel webhook signing secret override (AEAD encrypted on save; never returned)." },
                        "clear_ghl_secrets": { "type": "array", "items": { "type": "string" }, "description": "Optional list of per-form GHL secrets to clear ('ghl_location_id', 'ghl_api_token', 'ghl_api_key', 'ghl_webhook_signing_secret')." },
                        "attach_to_post_id": { "type": "integer", "description": "Optional page/post ID to immediately attach this form to" },
                        "attach_position": { "type": "string", "enum": ["append", "prepend"], "default": "append" },
                        "attach_heading": { "type": "string", "description": "Optional heading inserted above the attached form" }
                    }
                }
            },
            {
                "name": "daypress_attach_form",
                "description": "Link/embed an existing Daypress form onto any page or post. Automatically adapts to Block Editor ([daypress_form id=\"X\"]), DayStudio Flow AST (native Form section), or DayCanvas AST.",
                "inputSchema": {
                    "type": "object",
                    "required": ["form_id", "post_id"],
                    "properties": {
                        "form_id": { "type": "integer", "description": "Numeric form ID to attach" },
                        "post_id": { "type": "integer", "description": "Target page or post ID" },
                        "position": { "type": "string", "enum": ["append", "prepend"], "default": "append" },
                        "heading": { "type": "string", "description": "Optional heading placed above the form" }
                    }
                }
            },
            {
                "name": "daypress_delete_form",
                "description": "Delete a Daypress form and its associated submissions by numeric ID.",
                "inputSchema": {
                    "type": "object",
                    "required": ["id"],
                    "properties": {
                        "id": { "type": "integer", "description": "Numeric form ID to delete" }
                    }
                }
            },
            {
                "name": "daypress_list_form_submissions",
                "description": "Query the FormStudio Submissions Vault with optional form_id, status ('unread', 'read', 'spam', 'trash', 'all'), search, and starred filters.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "form_id": { "type": "integer" },
                        "status": { "type": "string", "default": "all" },
                        "search": { "type": "string" },
                        "starred_only": { "type": "boolean", "default": false },
                        "limit": { "type": "integer", "default": 50 }
                    }
                }
            },
            {
                "name": "daypress_get_analytics",
                "description": "Retrieve the Plausible-style Cookieless Analytics dashboard summary (pageviews, unique visitors, live visitors, engaged time, scroll depth, bounce rate, period-over-period deltas, time-series, top/entry/exit pages, channels, referrers, UTMs, devices, browsers, OS, countries, conversions, outbound clicks, and file downloads).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "range": { "type": "string", "default": "30d", "description": "Date range ('today', '24h', '7d', '30d', '90d', '12m', or 'all')" },
                        "page": { "type": "string", "description": "Optional page path filter (e.g. '/pricing')" },
                        "channel": { "type": "string", "description": "Optional acquisition channel filter ('Direct', 'Organic Search', 'Social', 'Referral', 'Email', 'Paid')" },
                        "referrer": { "type": "string", "description": "Optional normalized referrer domain filter (e.g. 'google.com')" },
                        "country": { "type": "string", "description": "Optional 2-letter ISO country filter (e.g. 'NL', 'US')" },
                        "device": { "type": "string", "description": "Optional device filter ('desktop', 'mobile', 'tablet')" },
                        "browser": { "type": "string", "description": "Optional browser family filter ('Chrome', 'Safari', 'Firefox', 'Edge')" },
                        "os": { "type": "string", "description": "Optional OS filter ('macOS', 'Windows', 'iOS', 'Android', 'Linux')" },
                        "goal": { "type": "string", "description": "Optional goal/conversion filter to inspect converting visitors" }
                    }
                }
            },
            {
                "name": "daypress_list_templates",
                "description": "List Dynamic Theme Templates, Synced Components (Symbols), and Site-Wide Popups/Announcement Bars ('header', 'footer', 'single_post', 'single_page', 'archive', 'error_404', 'symbol', 'popup') with their display conditions.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "template_type": { "type": "string", "description": "Optional filter ('header', 'footer', 'single_post', 'single_page', 'archive', 'error_404', 'symbol', 'popup', or 'all')" }
                    }
                }
            },
            {
                "name": "daypress_save_template",
                "description": "Create or update a Dynamic Theme Template, Synced Component ('symbol'), or Site-Wide Popup ('popup') with DaypressLayout AST, settings, and display conditions.",
                "inputSchema": {
                    "type": "object",
                    "required": ["title", "template_type"],
                    "properties": {
                        "id": { "type": "integer", "description": "Optional template ID to update an existing template" },
                        "title": { "type": "string" },
                        "template_type": { "type": "string", "description": "Template type ('header', 'footer', 'single_post', 'single_page', 'archive', 'error_404', 'symbol', 'popup')" },
                        "status": { "type": "string", "default": "publish" },
                        "priority": { "type": "integer", "default": 10 },
                        "is_active": { "type": "boolean", "default": true },
                        "layout": { "type": "object", "description": "DaypressLayout AST JSON object with a `root` node ({\"version\": 1, \"root\": {\"id\": \"root\", \"type\": \"Root\", \"children\": [...]}}); a layout without `root` is rejected" },
                        "settings": { "type": "object", "description": "Optional TemplateSettings (e.g. popup_variant, trigger, dismiss_days)" },
                        "conditions": { "type": "array", "description": "Optional array of CreateConditionDto rules" }
                    }
                }
            },
            {
                "name": "daypress_list_media_folders",
                "description": "List all virtual Media Library DAM folders with item counts, or create a new virtual folder when 'create_name' is provided.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "create_name": { "type": "string", "description": "Optional folder name to create before returning the folder list" },
                        "parent_id": { "type": "integer", "default": 0, "description": "Optional parent folder ID when creating a folder" }
                    }
                }
            },
            {
                "name": "daypress_scan_unused_media",
                "description": "Scan all media attachments across posts, daypress_templates, _thumbnail_id, and site options, returning unreferenced media assets.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_get_storage_s3_status",
                "description": "Retrieve S3 / Cloudflare R2 object storage offload configuration and continuous SQLite replica status.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_list_post_types",
                "description": "List all registered Custom Post Types (CPTs) with their labels, rewrite slugs, taxonomies, and item counts.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_save_post_type",
                "description": "Create or update a Custom Post Type definition in SQLite (`daypress_post_types`).",
                "inputSchema": {
                    "type": "object",
                    "required": ["slug", "singular_label", "plural_label"],
                    "properties": {
                        "slug": { "type": "string", "description": "Machine key (e.g. 'case_study')" },
                        "singular_label": { "type": "string" },
                        "plural_label": { "type": "string" },
                        "description": { "type": "string" },
                        "menu_icon": { "type": "string", "default": "dashicons-portfolio" },
                        "public": { "type": "boolean", "default": true },
                        "has_archive": { "type": "boolean", "default": true },
                        "hierarchical": { "type": "boolean", "default": false },
                        "show_in_rest": { "type": "boolean", "default": true },
                        "rest_base": { "type": "string" },
                        "rewrite_slug": { "type": "string" },
                        "supports": { "type": "array", "items": { "type": "string" } },
                        "taxonomies": { "type": "array", "items": { "type": "string" } }
                    }
                }
            },
            {
                "name": "daypress_provision_cpt_preset",
                "description": "Provision a complete 1-click Custom Post Type blueprint ('case_studies', 'team', 'docs', 'jobs', 'events', 'portfolio', or 'testimonials') including linked taxonomies, ACF structured field group, and single/archive theme templates.",
                "inputSchema": {
                    "type": "object",
                    "required": ["preset"],
                    "properties": {
                        "preset": { "type": "string", "description": "Preset key ('case_studies', 'team', 'docs', 'jobs', 'events', 'portfolio', 'testimonials')" }
                    }
                }
            },
            {
                "name": "daypress_list_field_groups",
                "description": "List all Structured Field Groups (ACF parity) with their field schemas and location rules.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "post_type": { "type": "string", "description": "Optional post_type filter" }
                    }
                }
            },
            {
                "name": "daypress_save_field_group",
                "description": "Create or update a Structured Field Group (`daypress_field_groups`) with typed fields ('text', 'textarea', 'wysiwyg', 'number', 'date', 'url', 'true_false', 'select', 'checkbox', 'media', 'post_object', 'repeater') and location rules.",
                "inputSchema": {
                    "type": "object",
                    "required": ["title", "fields"],
                    "properties": {
                        "id": { "type": "integer" },
                        "group_key": { "type": "string" },
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "position": { "type": "string", "default": "normal" },
                        "menu_order": { "type": "integer", "default": 0 },
                        "is_active": { "type": "boolean", "default": true },
                        "location_rules": { "type": "array" },
                        "fields": { "type": "array" }
                    }
                }
            },
            {
                "name": "daypress_search",
                "description": "Search published posts, pages, and Custom Post Types using the native SQLite FTS5 BM25 full-text index with typo tolerance and highlighted snippets.",
                "inputSchema": {
                    "type": "object",
                    "required": ["query"],
                    "properties": {
                        "query": { "type": "string", "description": "Full-text search query (supports prefix and typo-tolerant matching)" },
                        "post_type": { "type": "string", "description": "Optional post_type filter (e.g. 'post', 'page', 'feature', or 'all')" },
                        "limit": { "type": "integer", "default": 12 }
                    }
                }
            },
            {
                "name": "daypress_audit_post",
                "description": "Run the real-time WCAG 2.1 AA/AAA Contrast, Media Library Image Check (flags external hotlinks, inline data:image/ URIs, and unregistered /uploads/ assets), Broken-Link (SQLite-verified), Heading Hierarchy, and SEO Linter on a post/page by post_id or draft payload.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "post_id": { "type": "integer", "description": "Optional post/page ID to audit and persist _daypress_audit_score" },
                        "title": { "type": "string" },
                        "html": { "type": "string" },
                        "layout_json": { "type": "string" },
                        "theme": { "type": "string", "default": "light" }
                    }
                }
            },
            {
                "name": "daypress_list_languages",
                "description": "List all configured site languages, the default language, and whether the default language uses a URL prefix.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_link_translations",
                "description": "Link localized posts/pages into a shared translation group (`daypress_translations`) so `<link rel=\"alternate\" hreflang>` and the LanguageSwitcher widget resolve across locales.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "source_post_id": { "type": "integer" },
                        "target_post_id": { "type": "integer" },
                        "target_lang": { "type": "string", "description": "ISO language code (e.g. 'de', 'nl', 'fr', 'es')" },
                        "translations": { "type": "object", "description": "Map of lang_code -> post_id (e.g. {\"en\": 1, \"de\": 2})" },
                        "upsert_language_code": { "type": "string", "description": "Optional language code to auto-enable in daypress_languages" }
                    }
                }
            },
            {
                "name": "daypress_duplicate_post",
                "description": "1-Click clone of any post, page, or Custom Post Type item into a new Draft, preserving its Daystudio layout_json, structured fields (ACF/postmeta), taxonomies, co-authors, and language.",
                "inputSchema": {
                    "type": "object",
                    "required": ["post_id"],
                    "properties": {
                        "post_id": { "type": "integer", "description": "ID of the source post or page to duplicate" }
                    }
                }
            },
            {
                "name": "daypress_create_preview_link",
                "description": "Generate a time-bound, revocable secret draft preview link (`?preview_token=...` and `/preview/{token}`) so external stakeholders can preview an unpublished draft without logging in.",
                "inputSchema": {
                    "type": "object",
                    "required": ["post_id"],
                    "properties": {
                        "post_id": { "type": "integer" },
                        "expires_in_hours": { "type": "integer", "default": 48 },
                        "label": { "type": "string", "default": "Stakeholder Preview" }
                    }
                }
            },
            {
                "name": "daypress_schedule_revision",
                "description": "Schedule a future revision update to an already-published post or page without unpublishing the live URL. When `scheduled_date_gmt` arrives, Daypress snapshots the live post and atomically swaps in the scheduled revision.",
                "inputSchema": {
                    "type": "object",
                    "required": ["post_id", "scheduled_date_gmt"],
                    "properties": {
                        "post_id": { "type": "integer" },
                        "scheduled_date_gmt": { "type": "string", "description": "ISO-8601 / SQLite UTC timestamp (e.g. '2026-12-01 09:00:00')" },
                        "title": { "type": "string" },
                        "content": { "type": "string" },
                        "excerpt": { "type": "string" },
                        "layout_json": { "type": "string" }
                    }
                }
            },
            {
                "name": "daypress_diff_revisions",
                "description": "Compute a structural AST & content diff between a post's revision and its current live state (or between two revisions), returning added, modified, and removed AST nodes and property-level diffs.",
                "inputSchema": {
                    "type": "object",
                    "required": ["post_id"],
                    "properties": {
                        "post_id": { "type": "integer" },
                        "from_revision_id": { "type": "integer", "description": "Baseline revision ID (defaults to latest revision)" },
                        "to_revision_id": { "type": "integer", "description": "Target revision ID (defaults to live post state when omitted)" }
                    }
                }
            },
            {
                "name": "daypress_list_subscribers",
                "description": "List newsletter subscribers and summary statistics from `daypress_subscribers` (`status`, `list`).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "status": { "type": "string", "description": "'subscribed', 'pending', 'unsubscribed', or 'all'" },
                        "list": { "type": "string", "description": "Filter by mailing list name (e.g. 'general')" }
                    }
                }
            },
            {
                "name": "daypress_create_newsletter_campaign",
                "description": "Create and optionally send a newsletter email broadcast to confirmed subscribers in `target_list`.",
                "inputSchema": {
                    "type": "object",
                    "required": ["subject", "body_html"],
                    "properties": {
                        "subject": { "type": "string" },
                        "body_html": { "type": "string" },
                        "target_list": { "type": "string", "default": "general" },
                        "send_now": { "type": "boolean", "default": true }
                    }
                }
            },
            {
                "name": "daypress_manage_shortlinks",
                "description": "List, create, or delete branded `/go/{slug}` shortlinks with UTM tagging and affiliate `nofollow`/`sponsored` headers.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["list", "create", "delete"], "default": "list" },
                        "id": { "type": "integer" },
                        "slug": { "type": "string" },
                        "target_url": { "type": "string" },
                        "title": { "type": "string" },
                        "status_code": { "type": "integer", "enum": [301, 302, 307], "default": 307 },
                        "nofollow": { "type": "boolean", "default": true },
                        "sponsored": { "type": "boolean", "default": false },
                        "utm_source": { "type": "string" },
                        "utm_medium": { "type": "string" },
                        "utm_campaign": { "type": "string" }
                    }
                }
            },
            {
                "name": "daypress_manage_webhooks",
                "description": "List, create, delete, or replay HMAC-SHA256 signed outbound webhooks (`post.published`, `form.submitted`, `subscriber.confirmed`).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["list", "create", "delete", "replay"], "default": "list" },
                        "id": { "type": "integer" },
                        "delivery_id": { "type": "integer" },
                        "name": { "type": "string" },
                        "target_url": { "type": "string" },
                        "preset": { "type": "string", "enum": ["generic", "slack", "discord", "hubspot", "zapier"], "default": "generic" },
                        "events": { "type": "array", "items": { "type": "string" } }
                    }
                }
            },
            {
                "name": "daypress_manage_ab_tests",
                "description": "List, create, delete, or promote the winner of a zero-flicker server-side A/B split experiment.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["list", "create", "promote", "delete"], "default": "list" },
                        "id": { "type": "integer" },
                        "name": { "type": "string" },
                        "post_id": { "type": "integer" },
                        "control_text": { "type": "string" },
                        "variant_text": { "type": "string" },
                        "goal_event": { "type": "string", "default": "conversion" },
                        "traffic_split": { "type": "integer", "default": 50 },
                        "winner": { "type": "string", "enum": ["A", "B"] }
                    }
                }
            },
            {
                "name": "daypress_get_web_vitals",
                "description": "Read the real-user Core Web Vitals (`LCP`, `INP`, `CLS`, `TTFB`) p75 summary.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_manage_wasm_extensions",
                "description": "List, install/compile, execute, or delete sandboxed WebAssembly (`.wasm`) extensions with fuel metering and capability permissions.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["list", "install", "execute", "delete"], "default": "list" },
                        "slug": { "type": "string" },
                        "name": { "type": "string" },
                        "shortcode": { "type": "string" },
                        "wasm_base64": { "type": "string" },
                        "template_source": { "type": "string" },
                        "fuel_limit": { "type": "integer", "default": 50000 },
                        "max_memory_pages": { "type": "integer", "default": 16 },
                        "capabilities": { "type": "object" },
                        "attrs": { "type": "object" }
                    }
                }
            },
            {
                "name": "daypress_security_audit",
                "description": "Run the Daypress 1.0 Security & Production Readiness Audit, SQLite Schema v100 Contract check, Wasm Host ABI v1 check, and 70%+ WordPress Migration Corpus Sign-Off.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "daypress_run_benchmark",
                "description": "Run the reproducible Daypress 1.0 Performance, Latency (p50/p95/p99 µs) & Memory Benchmark Suite across SSR Hot Cache, Cold AST Compile, SQLite FTS5 BM25 Search, REST API v2, and Wasm Sandbox.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "iterations": {
                            "type": "integer",
                            "default": 25,
                            "description": "Number of timed iterations per workload (5..=500)."
                        }
                    }
                }
            },
            {
                "name": "daypress_get_email_status",
                "description": "Inspect this site's active 2-tier email configuration (Agency Relay vs Custom override), effective provider (postmark/resend/ses/smtp), delivery safety mode (live/catch_all/log_only), staging guard, masked encrypted secret status (never plaintext), retry queue counts, and metadata-only delivery logs.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "logs_limit": {
                            "type": "integer",
                            "default": 20,
                            "description": "Number of recent metadata-only delivery log rows to include (0..=200)."
                        },
                        "queue_limit": {
                            "type": "integer",
                            "default": 20,
                            "description": "Number of recent retry queue rows to include (0..=100)."
                        }
                    }
                }
            },
            {
                "name": "daypress_update_email_settings",
                "description": "Update this site's email delivery settings (Agency Relay inheritance or Custom per-site override with Postmark, Resend, AWS SES, or SMTP), delivery safety mode (inherit/live/catch_all/log_only), custom From/Reply-To, and AEAD-encrypted provider credentials. Never echoes plaintext secrets back.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "source": { "type": "string", "enum": ["agency", "custom"] },
                        "provider": { "type": "string", "enum": ["none", "postmark", "resend", "ses", "smtp"] },
                        "delivery_mode": { "type": "string", "enum": ["inherit", "live", "catch_all", "log_only"] },
                        "catch_all_to": { "type": "string" },
                        "from_email": { "type": "string" },
                        "from_name": { "type": "string" },
                        "reply_to": { "type": "string" },
                        "postmark_stream": { "type": "string" },
                        "ses_region": { "type": "string" },
                        "ses_auth_mode": { "type": "string", "enum": ["sigv4", "smtp"] },
                        "ses_smtp_user": { "type": "string" },
                        "smtp_host": { "type": "string" },
                        "smtp_port": { "type": "integer" },
                        "smtp_security": { "type": "string", "enum": ["starttls", "tls", "none"] },
                        "smtp_user": { "type": "string" },
                        "retention_days": { "type": "integer" },
                        "postmark_token": { "type": "string", "description": "AEAD encrypted on save; never returned." },
                        "resend_api_key": { "type": "string", "description": "AEAD encrypted on save; never returned." },
                        "ses_access_key_id": { "type": "string", "description": "AEAD encrypted on save; never returned." },
                        "ses_secret_access_key": { "type": "string", "description": "AEAD encrypted on save; never returned." },
                        "ses_smtp_password": { "type": "string", "description": "AEAD encrypted on save; never returned." },
                        "smtp_password": { "type": "string", "description": "AEAD encrypted on save; never returned." },
                        "clear_secrets": { "type": "array", "items": { "type": "string" } }
                    }
                }
            },
            {
                "name": "daypress_send_test_email",
                "description": "Send a synchronous diagnostic test email (bypassing the retry queue) to verify the active email transport. Always honors log_only and catch_all safety modes.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "to": { "type": "string", "description": "Recipient email address (defaults to site admin_email)." },
                        "subject": { "type": "string", "description": "Optional custom subject line." }
                    }
                }
            },
            {
                "name": "daypress_manage_monday_integration",
                "description": "Manage the Monday.com FormStudio integration securely: check masked token status & enabled forms ('status'), store an AEAD-encrypted API v2 token write-only ('set_token' — never echoed back), clear token ('clear_token'), test API v2 connectivity ('test'), fetch active boards or inspect a board's groups & column IDs/types ('list_boards'), inspect the Monday sync queue ('queue'), or retry a failed sync job ('retry'). Always locked to official api.monday.com with SSRF protection.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": {
                            "type": "string",
                            "enum": ["status", "set_token", "clear_token", "test", "list_boards", "queue", "retry"],
                            "default": "status",
                            "description": "Operation to perform on the Monday.com integration."
                        },
                        "api_token": {
                            "type": "string",
                            "description": "Monday.com API v2 token for action='set_token'. Encrypted at rest with ChaCha20-Poly1305 AEAD and never returned in plaintext."
                        },
                        "form_id": {
                            "type": "integer",
                            "description": "Optional form ID for per-form token override (omitted = sitewide token)."
                        },
                        "board_id": {
                            "type": "string",
                            "description": "Optional numeric Monday.com board ID for action='list_boards' to inspect its groups and column IDs/types."
                        },
                        "api_version": {
                            "type": "string",
                            "description": "Optional Monday.com API-Version header (defaults to 'current')."
                        },
                        "job_id": {
                            "type": "integer",
                            "description": "Monday sync queue job ID for action='retry'."
                        },
                        "entry_id": {
                            "type": "integer",
                            "description": "Optional form entry ID filter for action='queue'."
                        },
                        "status": {
                            "type": "string",
                            "description": "Optional status filter for action='queue' ('pending', 'succeeded', 'dead_letter')."
                        },
                        "limit": {
                            "type": "integer",
                            "default": 50,
                            "description": "Maximum number of queue rows to return for action='queue' (1..=200)."
                        }
                    }
                }
            },
            {
                "name": "daypress_get_ghl_status",
                "description": "Read-only inspection of this site's GoHighLevel (LeadConnector v2) integration: masked AEAD secret status (never plaintext), GHL-enabled forms, and CRM sync queue summary and recent jobs.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "form_id": {
                            "type": "integer",
                            "description": "Optional form ID to inspect effective credentials (per-form override vs sitewide fallback)."
                        },
                        "entry_id": {
                            "type": "integer",
                            "description": "Optional form entry ID filter for sync queue jobs."
                        },
                        "status": {
                            "type": "string",
                            "description": "Optional sync job status filter ('pending', 'succeeded', 'dead_letter')."
                        },
                        "queue_limit": {
                            "type": "integer",
                            "default": 20,
                            "description": "Maximum number of recent GHL sync jobs to include (0..=100)."
                        }
                    }
                }
            },
            {
                "name": "daypress_update_ghl_settings",
                "description": "Store, rotate, or clear GoHighLevel (LeadConnector v2) credentials write-only in this site's ChaCha20-Poly1305 AEAD secret vault (sitewide or per-form override via form_id). Never echoes plaintext credentials or ciphertext back; optionally tests LeadConnector v2 connectivity.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "form_id": {
                            "type": "integer",
                            "description": "Optional form ID to store per-form credential overrides (:form:{id}); omit for sitewide GHL credentials."
                        },
                        "ghl_location_id": {
                            "type": "string",
                            "description": "GoHighLevel Sub-Account Location ID (AEAD encrypted on save; never returned)."
                        },
                        "ghl_api_token": {
                            "type": "string",
                            "description": "GoHighLevel Private Integration Token / Bearer token (AEAD encrypted on save; never returned)."
                        },
                        "ghl_api_key": {
                            "type": "string",
                            "description": "Alias for ghl_api_token (AEAD encrypted on save; never returned)."
                        },
                        "ghl_webhook_signing_secret": {
                            "type": "string",
                            "description": "Optional GoHighLevel webhook signing secret (AEAD encrypted on save; never returned)."
                        },
                        "clear_secrets": {
                            "type": "array",
                            "items": {
                                "type": "string",
                                "enum": ["ghl_location_id", "ghl_api_token", "ghl_api_key", "ghl_webhook_signing_secret"]
                            },
                            "description": "Optional list of GHL secret keys to remove from the AEAD vault."
                        },
                        "test_connection": {
                            "type": "boolean",
                            "default": false,
                            "description": "Run a live SSRF-safe LeadConnector v2 GET /locations/{location_id} connectivity check after saving."
                        }
                    }
                }
            }
        ]
    })
}
