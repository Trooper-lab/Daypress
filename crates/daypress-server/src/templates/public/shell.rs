//! Public Base HTML Document Shell (`templates/public/shell.rs`).
//!
//! Renders SEO meta tags, OpenGraph cards, Schema.org JSON-LD structured data,
//! Cookieless Analytics beacon, GDPR Cookie Consent Banner, Admin Bar,
//! dynamic Theme Builder Header/Footer, scoped responsive stylesheets,
//! and 3-tier DOM leak sanitizer.

use super::admin_bar::render_admin_bar;
pub use super::head_meta::plain_text_excerpt;
use super::head_meta::{render_head_meta_with_seo_options, HeadMetaOptions, HeadMetaOutput};
use super::site_chrome;
use crate::auth::AuthUser;
use crate::models::{CustomFontFace, DaypressPostResponse, DaypressSettingsResponse};
use crate::templates::utils::{escape_html, escape_style_tag_contents};
use crate::theme_builder::models::ResolvedThemePartials;
use daypress_ast::{sanitize_editor_html, sanitize_ssr_html};

fn sanitize_tracking_token(raw: &str, max_len: usize) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '/')
        .take(max_len)
        .collect()
}

fn sanitize_digits(raw: &str, max_len: usize) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(max_len)
        .collect()
}

fn escape_js_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '<' => out.push_str("\\x3C"),
            '>' => out.push_str("\\x3E"),
            '&' => out.push_str("\\x26"),
            '/' => out.push_str("\\/"),
            c if !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

fn sanitize_font_url(raw: &str) -> String {
    let candidate = daypress_ast::sanitize_media_url(raw.trim());
    if candidate.is_empty() {
        return String::new();
    }
    let valid_scheme = (candidate.starts_with('/') && !candidate.starts_with("//"))
        || candidate.starts_with("https://")
        || candidate.starts_with("http://");
    if !valid_scheme
        || candidate
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\'' | '(' | ')' | '\\' | '<' | '>'))
    {
        return String::new();
    }
    candidate
}

pub fn render_custom_fonts_css(fonts: &[CustomFontFace]) -> String {
    let mut css = String::new();
    for f in fonts {
        let family: String = f
            .family
            .trim()
            .chars()
            .filter(|c| !c.is_control() && !matches!(c, '"' | '\'' | ';' | '{' | '}' | '<' | '>'))
            .take(100)
            .collect();
        let url = sanitize_font_url(&f.url);
        if family.is_empty() || url.is_empty() {
            continue;
        }
        let weight: String = f
            .weight
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
            .take(24)
            .collect();
        let weight = if weight.is_empty() {
            "400".to_string()
        } else {
            weight
        };
        let style = match f.style.trim().to_ascii_lowercase().as_str() {
            "italic" => "italic",
            "oblique" => "oblique",
            _ => "normal",
        };
        let format = match f.format.trim().to_ascii_lowercase().as_str() {
            "woff" => "woff",
            "ttf" | "truetype" => "truetype",
            "otf" | "opentype" => "opentype",
            _ => "woff2",
        };
        css.push_str(&format!(
            "@font-face {{ font-family: \"{family}\"; src: url(\"{url}\") format(\"{format}\"); font-weight: {weight}; font-style: {style}; font-display: swap; }}\n"
        ));
    }
    css
}

pub fn inject_custom_fonts_into_head(html: String, fonts: &[CustomFontFace]) -> String {
    let css = render_custom_fonts_css(fonts);
    if css.trim().is_empty() {
        return html;
    }
    let block = format!(
        "\n\t<style id=\"daypress-custom-fonts\">\n{}\t</style>",
        escape_style_tag_contents(&css)
    );
    if let Some(pos) = html.find("<style id=\"daystudio-kit-css\">") {
        let mut out = String::with_capacity(html.len() + block.len());
        out.push_str(&html[..pos]);
        out.push_str(block.trim_start_matches('\n').trim_start_matches('\t'));
        out.push_str("\n\t");
        out.push_str(&html[pos..]);
        out
    } else if let Some(pos) = html
        .find("<style id=\"daypress-typography\">")
        .or_else(|| html.find("<style id=\"daypress-custom-css\">"))
        .or_else(|| html.find("</head>"))
    {
        let mut out = String::with_capacity(html.len() + block.len());
        out.push_str(&html[..pos]);
        out.push_str(block.trim_start_matches('\n').trim_start_matches('\t'));
        out.push_str("\n\t");
        out.push_str(&html[pos..]);
        out
    } else {
        html
    }
}

fn render_tracking_and_consent_head(settings: &DaypressSettingsResponse) -> (String, String) {
    let priv_cfg = &settings.privacy_settings;
    let gtm_id = sanitize_tracking_token(&priv_cfg.gtm_id, 32);
    let ga4_id = sanitize_tracking_token(&priv_cfg.ga4_id, 32);
    let ads_id = sanitize_tracking_token(&priv_cfg.google_ads_id, 32);
    let meta_id = sanitize_digits(&priv_cfg.meta_pixel_id, 32);
    let hotjar_id = sanitize_digits(&priv_cfg.hotjar_id, 16);
    let adflow_url = if priv_cfg.adflow_tracker_enabled {
        let candidate = daypress_ast::sanitize_media_url(priv_cfg.adflow_tracker_url.trim());
        if (candidate.starts_with("https://")
            || (candidate.starts_with('/') && !candidate.starts_with("//")))
            && !candidate
                .chars()
                .any(|c| c.is_control() || matches!(c, '"' | '\'' | '<' | '>'))
        {
            candidate
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let has_any_tag = !gtm_id.is_empty()
        || !ga4_id.is_empty()
        || !ads_id.is_empty()
        || !meta_id.is_empty()
        || !hotjar_id.is_empty()
        || !adflow_url.is_empty();
    let emit_consent =
        has_any_tag || priv_cfg.cookie_banner_enabled || priv_cfg.consent_mode != "strict_opt_in";

    let strict_gate = priv_cfg.cookie_banner_enabled && priv_cfg.consent_mode == "strict_opt_in";

    let mut head = String::new();
    let mut body_noscript = String::new();

    if emit_consent {
        let default_granted = priv_cfg.consent_mode == "consent_mode_default_granted";
        let wait_ms = priv_cfg.consent_wait_for_update_ms.clamp(100, 10_000);
        let url_pt_js = if priv_cfg.consent_url_passthrough {
            "gtag('set','url_passthrough',true);"
        } else {
            ""
        };
        let ads_redact_js = if priv_cfg.consent_ads_data_redaction {
            "gtag('set','ads_data_redaction',true);"
        } else {
            ""
        };
        let enh_conv_js = if priv_cfg.google_ads_enhanced_conversions {
            "gtag('set','allow_enhanced_conversions',true);"
        } else {
            ""
        };
        head.push_str(&format!(
            r#"
	<script id="dp-consent-mode-v2">
	(function(){{
		window.dataLayer = window.dataLayer || [];
		function gtag(){{ window.dataLayer.push(arguments); }}
		window.gtag = window.gtag || gtag;
		var saved = null;
		try {{
			var raw = localStorage.getItem('daypress_cookie_consent');
			if (raw) saved = JSON.parse(raw);
		}} catch(e) {{}}
		var defG = {default_granted};
		var aG = saved ? !!saved.analytics : defG;
		var mG = saved ? !!saved.marketing : defG;
		window.__dpConsentState = {{ analytics: aG, marketing: mG }};
		gtag('consent', 'default', {{
			ad_storage: mG ? 'granted' : 'denied',
			analytics_storage: aG ? 'granted' : 'denied',
			ad_user_data: mG ? 'granted' : 'denied',
			ad_personalization: mG ? 'granted' : 'denied',
			wait_for_update: {wait_ms}
		}});
		{url_pt_js}{ads_redact_js}{enh_conv_js}
	}})();
	</script>"#
        ));
    }

    let script_open = |cat: &str| -> String {
        if strict_gate {
            format!(r#"<script type="text/plain" data-cookie-category="{cat}">"#)
        } else {
            "<script>".to_string()
        }
    };

    if !gtm_id.is_empty() {
        let open = script_open("analytics");
        let gtm_js = escape_js_string(&gtm_id);
        let gtm_attr = escape_html(&gtm_id);
        head.push_str(&format!(
            r#"
	{open}(function(w,d,s,l,i){{w[l]=w[l]||[];w[l].push({{'gtm.start':new Date().getTime(),event:'gtm.js'}});var f=d.getElementsByTagName(s)[0],j=d.createElement(s),dl=l!='dataLayer'?'&l='+l:'';j.async=true;j.src='https://www.googletagmanager.com/gtm.js?id='+i+dl;f.parentNode.insertBefore(j,f);}})(window,document,'script','dataLayer','{gtm_js}');</script>"#
        ));
        body_noscript.push_str(&format!(
            r#"<noscript><iframe src="https://www.googletagmanager.com/ns.html?id={gtm_attr}" height="0" width="0" style="display:none;visibility:hidden"></iframe></noscript>"#
        ));
    }

    let primary_gtag = if !ga4_id.is_empty() {
        ga4_id.as_str()
    } else {
        ads_id.as_str()
    };
    if !primary_gtag.is_empty() {
        let cat = if !ga4_id.is_empty() {
            "analytics"
        } else {
            "marketing"
        };
        let gtag_src = format!(
            "https://www.googletagmanager.com/gtag/js?id={}",
            escape_html(primary_gtag)
        );
        if strict_gate {
            head.push_str(&format!(
                r#"
	<script type="text/plain" data-cookie-category="{cat}" async src="{gtag_src}"></script>"#
            ));
        } else {
            head.push_str(&format!(
                r#"
	<script async src="{gtag_src}"></script>"#
            ));
        }
        let open = script_open(cat);
        let mut cfg_calls = String::from("window.dataLayer=window.dataLayer||[];function gtag(){window.dataLayer.push(arguments);}window.gtag=window.gtag||gtag;gtag('js',new Date());");
        if !ga4_id.is_empty() {
            cfg_calls.push_str(&format!("gtag('config','{}');", escape_js_string(&ga4_id)));
        }
        if !ads_id.is_empty() {
            if priv_cfg.google_ads_enhanced_conversions {
                cfg_calls.push_str(&format!(
                    "gtag('config','{}',{{allow_enhanced_conversions:true}});",
                    escape_js_string(&ads_id)
                ));
            } else {
                cfg_calls.push_str(&format!("gtag('config','{}');", escape_js_string(&ads_id)));
            }
        }
        head.push_str(&format!("\n\t{open}{cfg_calls}</script>"));
    }

    if !meta_id.is_empty() {
        let open = script_open("marketing");
        let meta_js = escape_js_string(&meta_id);
        let meta_attr = escape_html(&meta_id);
        head.push_str(&format!(
            r#"
	{open}
	!function(f,b,e,v,n,t,s){{if(f.fbq)return;n=f.fbq=function(){{n.callMethod?n.callMethod.apply(n,arguments):n.queue.push(arguments)}};if(!f._fbq)f._fbq=n;n.push=n;n.loaded=!0;n.version='2.0';n.queue=[];t=b.createElement(e);t.async=!0;t.src=v;s=b.getElementsByTagName(e)[0];s.parentNode.insertBefore(t,s)}}(window,document,'script','https://connect.facebook.net/en_US/fbevents.js');
	var _dpMkt = window.__dpConsentState ? !!window.__dpConsentState.marketing : false;
	fbq('consent', _dpMkt ? 'grant' : 'revoke');
	fbq('init', '{meta_js}');
	fbq('track', 'PageView');
	</script>
	<noscript><img height="1" width="1" style="display:none" src="https://www.facebook.com/tr?id={meta_attr}&ev=PageView&noscript=1" alt="" /></noscript>"#
        ));
    }

    if !hotjar_id.is_empty() {
        // Hotjar does not implement Consent Mode v2, so always gate it behind analytics consent
        // whenever the cookie banner is enabled.
        let open = if priv_cfg.cookie_banner_enabled {
            r#"<script type="text/plain" data-cookie-category="analytics">"#.to_string()
        } else {
            "<script>".to_string()
        };
        let hj_js = escape_js_string(&hotjar_id);
        head.push_str(&format!(
            r#"
	{open}(function(h,o,t,j,a,r){{h.hj=h.hj||function(){{(h.hj.q=h.hj.q||[]).push(arguments)}};h._hjSettings={{hjid:{hj_js},hjsv:6}};a=o.getElementsByTagName('head')[0];r=o.createElement('script');r.async=1;r.src=t+h._hjSettings.hjid+j+h._hjSettings.hjsv;a.appendChild(r);}})(window,document,'https://static.hotjar.com/c/hotjar-','.js?sv=');</script>"#
        ));
    }

    if !adflow_url.is_empty() {
        let url_esc = escape_html(&adflow_url);
        if strict_gate {
            head.push_str(&format!(
                r#"
	<script type="text/plain" data-cookie-category="marketing" async src="{url_esc}"></script>"#
            ));
        } else {
            head.push_str(&format!(
                r#"
	<script async src="{url_esc}"></script>"#
            ));
        }
    }

    (head, body_noscript)
}

fn render_attribution_and_hooks_head(settings: &DaypressSettingsResponse) -> String {
    let priv_cfg = &settings.privacy_settings;
    let mut out = String::new();

    if priv_cfg.attribution_capture_enabled {
        out.push_str(
            r#"
	<script id="dp-attribution-script">
	(function(){
		var SS_KEY = 'dp_attribution';
		var FT_KEY = 'dp_attribution_ft';
		var FT_TTL_MS = 30 * 86400 * 1000;
		var KEYS = ['utm_source','utm_medium','utm_campaign','utm_term','utm_content','gclid','wbraid','gbraid','fbclid','msclkid','ttclid'];
		function readCookie(name) {
			try {
				var m = document.cookie.match(new RegExp('(?:^|;\\s*)' + name + '=([^;]*)'));
				return m ? decodeURIComponent(m[1]) : '';
			} catch(e) { return ''; }
		}
		function parseGclAw() {
			var raw = readCookie('_gcl_aw');
			if (!raw) return '';
			var parts = raw.split('.');
			return parts.length >= 3 ? parts.slice(2).join('.') : '';
		}
		function extReferrer() {
			try {
				if (!document.referrer) return '';
				var u = new URL(document.referrer);
				return (u.hostname && u.hostname !== window.location.hostname) ? document.referrer : '';
			} catch(e) { return ''; }
		}
		function detectChannel(d, ref) {
			var src = (d.utm_source || '').toLowerCase();
			var med = (d.utm_medium || '').toLowerCase();
			if (d.gclid || d.wbraid || d.gbraid || (src === 'google' && (med === 'cpc' || med === 'ppc' || med === 'paid'))) return 'Google Ads';
			if (d.fbclid || ((src === 'facebook' || src === 'meta' || src === 'instagram' || src === 'fb' || src === 'ig') && (med === 'cpc' || med === 'paid' || med === 'paidsocial' || med === 'paid_social'))) return 'Meta Ads';
			if (d.msclkid || (src === 'bing' && (med === 'cpc' || med === 'ppc'))) return 'Microsoft Ads';
			if (d.ttclid || (src === 'tiktok' && (med === 'cpc' || med === 'paid'))) return 'TikTok Ads';
			if (med === 'email' || src === 'newsletter') return 'Email';
			if (src) return d.utm_source + (d.utm_medium ? ' / ' + d.utm_medium : '');
			var rl = (ref || '').toLowerCase();
			if (rl.indexOf('google.') !== -1) return 'Google Organisch';
			if (rl.indexOf('facebook.') !== -1 || rl.indexOf('instagram.') !== -1 || rl.indexOf('fb.com') !== -1) return 'Meta Organisch';
			if (rl.indexOf('bing.') !== -1) return 'Bing Organisch';
			if (rl) return 'Referral';
			return 'Direct';
		}
		var sp = new URLSearchParams(window.location.search || '');
		var incoming = {};
		var hasSignal = false;
		KEYS.forEach(function(k) {
			var v = sp.get(k);
			if (v !== null && v.trim() !== '') {
				incoming[k] = v.trim();
				hasSignal = true;
			}
		});
		if (!incoming.gclid) {
			var gclCookie = parseGclAw();
			if (gclCookie) incoming.gclid = gclCookie;
		}
		var prevSs = {};
		try {
			var rawSs = sessionStorage.getItem(SS_KEY);
			if (rawSs) prevSs = JSON.parse(rawSs) || {};
		} catch(e) {}
		var ref = prevSs.referrer || extReferrer();
		var merged = {};
		KEYS.forEach(function(k) {
			merged[k] = incoming[k] || prevSs[k] || '';
		});
		merged.landing_page = prevSs.landing_page || window.location.href;
		merged.landing_url = merged.landing_page;
		merged.source_url = window.location.pathname + window.location.search;
		merged.referrer = ref;
		merged.captured_at = (hasSignal || !prevSs.captured_at) ? new Date().toISOString() : prevSs.captured_at;
		merged.channel = detectChannel(merged, ref);
		merged.attribution_channel = merged.channel;
		try { sessionStorage.setItem(SS_KEY, JSON.stringify(merged)); } catch(e) {}

		var ft = null;
		try {
			var rawFt = localStorage.getItem(FT_KEY);
			if (rawFt) {
				var parsedFt = JSON.parse(rawFt);
				if (parsedFt && (!parsedFt.expires_at || parsedFt.expires_at > Date.now())) ft = parsedFt;
			}
		} catch(e) {}
		if (!ft) {
			ft = Object.assign({}, merged, { expires_at: Date.now() + FT_TTL_MS });
			try { localStorage.setItem(FT_KEY, JSON.stringify(ft)); } catch(e) {}
		}

		function currentData() {
			var out = {};
			var src = merged;
			try {
				var raw = sessionStorage.getItem(SS_KEY);
				if (raw) src = JSON.parse(raw) || merged;
			} catch(e) {}
			KEYS.forEach(function(k) { out[k] = src[k] || (ft && ft[k]) || ''; });
			out.landing_page = src.landing_page || (ft && ft.landing_page) || window.location.href;
			out.landing_url = out.landing_page;
			out.source_url = window.location.pathname + window.location.search;
			out.referrer = src.referrer || (ft && ft.referrer) || '';
			out.captured_at = src.captured_at || new Date().toISOString();
			out.channel = src.channel || (ft && ft.channel) || 'Direct';
			out.attribution_channel = out.channel;
			return out;
		}
		function hydrateForms(root) {
			var d = currentData();
			var map = {
				_utm_source: d.utm_source,
				_utm_medium: d.utm_medium,
				_utm_campaign: d.utm_campaign,
				_utm_term: d.utm_term,
				_utm_content: d.utm_content,
				_gclid: d.gclid,
				_wbraid: d.wbraid,
				_gbraid: d.gbraid,
				_fbclid: d.fbclid,
				_msclkid: d.msclkid,
				_ttclid: d.ttclid,
				_landing_url: d.landing_page,
				_source_url: d.source_url,
				_referrer: d.referrer,
				_attribution_channel: d.channel
			};
			var scope = root || document;
			if (!scope.querySelectorAll) return;
			scope.querySelectorAll('form[data-dp-form], form.dp-form').forEach(function(form) {
				Object.keys(map).forEach(function(name) {
					var val = map[name];
					if (!val) return;
					var inp = form.querySelector('input[name="' + name + '"]');
					if (!inp) {
						inp = document.createElement('input');
						inp.type = 'hidden';
						inp.name = name;
						form.appendChild(inp);
					}
					if (!inp.value) inp.value = String(val);
				});
			});
		}
		window.dpAttribution = {
			get: currentData,
			firstTouch: function() { return ft || currentData(); },
			hydrate: hydrateForms
		};
		if (document.readyState === 'loading') {
			document.addEventListener('DOMContentLoaded', function() { hydrateForms(document); });
		} else {
			hydrateForms(document);
		}
	})();
	</script>"#,
        );
    }

    if priv_cfg.track_tel_clicks || priv_cfg.track_mailto_clicks || priv_cfg.track_whatsapp_clicks {
        let track_tel = priv_cfg.track_tel_clicks;
        let tel_label = escape_js_string(priv_cfg.tel_conversion_label.trim());
        let track_mailto = priv_cfg.track_mailto_clicks;
        let mailto_label = escape_js_string(priv_cfg.mailto_conversion_label.trim());
        let track_wa = priv_cfg.track_whatsapp_clicks;
        let wa_label = escape_js_string(priv_cfg.whatsapp_conversion_label.trim());
        out.push_str(&format!(
            r#"
	<script id="dp-click-conversion-hooks">
	(function(){{
		function fireClickConv(evName, methodName, customFbqName, sendTo, href, navigateUrl) {{
			var navigated = false;
			function finishNav() {{
				if (navigated || !navigateUrl) return;
				navigated = true;
				window.location.href = navigateUrl;
			}}
			function schedNav() {{
				if (navigated || !navigateUrl) return;
				setTimeout(finishNav, 80);
			}}
			if (navigateUrl) {{
				setTimeout(finishNav, 400);
			}}
			try {{
				window.dataLayer = window.dataLayer || [];
				window.dataLayer.push({{ event: evName, method: methodName, link_url: href }});
			}} catch(e) {{}}
			try {{
				if (typeof window.fbq === 'function') {{
					window.fbq('track', 'Contact', {{ content_name: evName }});
					if (customFbqName) {{
						window.fbq('trackCustom', customFbqName, {{ link_url: href }});
					}}
				}}
			}} catch(e) {{}}
			try {{
				if (typeof window.daypressTrack === 'function') {{
					window.daypressTrack(evName, true);
				}} else if (!navigator.webdriver && navigator.sendBeacon) {{
					var sp = new URLSearchParams(window.location.search || '');
					var attr = (window.dpAttribution && typeof window.dpAttribution.get === 'function') ? (window.dpAttribution.get() || {{}}) : {{}};
					var body = JSON.stringify({{
						page_url: window.location.pathname,
						referrer: document.referrer || '',
						device_type: window.innerWidth < 768 ? 'mobile' : (window.innerWidth < 1024 ? 'tablet' : 'desktop'),
						utm_source: sp.get('utm_source') || attr.utm_source || '',
						utm_medium: sp.get('utm_medium') || attr.utm_medium || '',
						utm_campaign: sp.get('utm_campaign') || attr.utm_campaign || '',
						event_type: 'goal',
						goal_name: evName
					}});
					navigator.sendBeacon('/wp-json/daypress/v1/analytics/event', new Blob([body], {{ type: 'application/json' }}));
				}}
			}} catch(e) {{}}
			try {{
				if (typeof window.gtag === 'function') {{
					var isAdsConv = !!(sendTo && (/^AW-/i.test(sendTo) || sendTo.indexOf('/') !== -1));
					var contactParams = {{
						method: methodName,
						value: 1.0,
						currency: 'EUR',
						transport_type: 'beacon'
					}};
					if (sendTo && !isAdsConv) {{
						contactParams.send_to = sendTo;
						if (navigateUrl) contactParams.event_callback = schedNav;
					}}
					window.gtag('event', 'contact', contactParams);
					if (isAdsConv) {{
						var convParams = {{
							send_to: sendTo,
							value: 1.0,
							currency: 'EUR',
							transport_type: 'beacon'
						}};
						if (navigateUrl) convParams.event_callback = schedNav;
						window.gtag('event', 'conversion', convParams);
					}}
				}}
			}} catch(e) {{}}
		}}
		document.addEventListener('click', function(e) {{
			var a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
			if (!a) return;
			var href = (a.getAttribute('href') || '').trim();
			var low = href.toLowerCase();
			var canDelayNav = !e.defaultPrevented && e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;
			var isBlankTarget = (a.getAttribute('target') || '').toLowerCase() === '_blank';
			if ({track_tel} && low.indexOf('tel:') === 0) {{
				var navTel = (canDelayNav && '{tel_label}') ? href : '';
				if (navTel) e.preventDefault();
				fireClickConv('tel_click', 'phone', 'tel_click', '{tel_label}', href, navTel);
			}} else if ({track_mailto} && low.indexOf('mailto:') === 0) {{
				var navMail = (canDelayNav && '{mailto_label}') ? href : '';
				if (navMail) e.preventDefault();
				fireClickConv('mailto_click', 'email', 'email_click', '{mailto_label}', href, navMail);
			}} else if ({track_wa} && (low.indexOf('wa.me/') !== -1 || low.indexOf('api.whatsapp.com') !== -1 || low.indexOf('whatsapp://') === 0)) {{
				var navWa = (canDelayNav && !isBlankTarget && '{wa_label}') ? href : '';
				if (navWa) e.preventDefault();
				fireClickConv('whatsapp_click', 'whatsapp', 'whatsapp_click', '{wa_label}', href, navWa);
			}}
		}}, true);
	}})();
	</script>"#
        ));
    }

    let rules_raw = priv_cfg.hash_query_route_rules.trim();
    if !rules_raw.is_empty() && rules_raw != "[]" && rules_raw != "{}" {
        if let Ok(parsed_rules) = serde_json::from_str::<serde_json::Value>(rules_raw) {
            let safe_json = serde_json::to_string(&parsed_rules)
                .unwrap_or_else(|_| "[]".to_string())
                .replace("</", "<\\/");
            out.push_str(&format!(
                r#"
	<script id="dp-hash-query-router">
	(function(){{
		var rules = {safe_json};
		if (!Array.isArray(rules)) return;
		function applyRules() {{
			var h = (window.location.hash || '').toLowerCase();
			var sp = new URLSearchParams(window.location.search || '');
			rules.forEach(function(r) {{
				if (!r || typeof r !== 'object') return;
				var matched = false;
				if (r.hash && h === String(r.hash).toLowerCase()) matched = true;
				if (r.hash_prefix && h.indexOf(String(r.hash_prefix).toLowerCase()) === 0) matched = true;
				if (r.query_param) {{
					var qv = sp.get(String(r.query_param));
					if (qv !== null && (!r.query_value || String(qv).toLowerCase() === String(r.query_value).toLowerCase())) matched = true;
				}}
				if (!matched) return;
				if (r.event_name) {{
					window.dataLayer = window.dataLayer || [];
					window.dataLayer.push({{ event: String(r.event_name), hash: h }});
				}}
				if (r.action === 'open_modal' && r.target) {{
					var el = document.querySelector(String(r.target));
					if (el) el.style.display = 'flex';
				}} else if (r.action === 'click_selector' && r.target) {{
					var btn = document.querySelector(String(r.target));
					if (btn && typeof btn.click === 'function') btn.click();
				}} else if (r.action === 'redirect' && r.target) {{
					var t = String(r.target);
					if (/^\/(?!\/)/.test(t)) window.location.replace(t);
				}}
			}});
		}}
		if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', applyRules);
		else applyRules();
		window.addEventListener('hashchange', applyRules);
	}})();
	</script>"#
            ));
        }
    }

    out
}

fn render_global_floating_widget(settings: &DaypressSettingsResponse) -> String {
    let priv_cfg = &settings.privacy_settings;
    let raw = priv_cfg.global_floating_widget_html.trim();
    if raw.is_empty() {
        return String::new();
    }
    let clean = sanitize_editor_html(raw);
    if clean.trim().is_empty() {
        return String::new();
    }
    let consent_cat = match priv_cfg
        .global_floating_widget_consent
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "analytics" => "analytics",
        "marketing" => "marketing",
        _ => "necessary",
    };
    if consent_cat != "necessary"
        && priv_cfg.cookie_banner_enabled
        && priv_cfg.consent_mode == "strict_opt_in"
    {
        format!(
            r#"<div id="dp-global-floating-widget" data-dp-widget-consent="{consent_cat}"></div><template id="dp-global-widget-tpl" data-cookie-category="{consent_cat}">{clean}</template>"#
        )
    } else {
        format!(r#"<div id="dp-global-floating-widget">{clean}</div>"#)
    }
}

fn render_cookie_consent_banner(settings: &DaypressSettingsResponse) -> String {
    let priv_cfg = &settings.privacy_settings;
    if !priv_cfg.cookie_banner_enabled {
        return String::new();
    }

    let pos_class = match priv_cfg.cookie_banner_position.as_str() {
        "floating-right" => "dp-cc-floating-right",
        "floating-left" => "dp-cc-floating-left",
        "brand" => "dp-cc-bottom-bar dp-cc-brand",
        _ => "dp-cc-bottom-bar",
    };

    let title = if priv_cfg.cookie_banner_title.trim().is_empty() {
        "Privacy & Cookie Preferences"
    } else {
        priv_cfg.cookie_banner_title.trim()
    };
    let msg = if priv_cfg.cookie_banner_message.trim().is_empty() {
        "We use essential cookies to keep this site reliable and cookieless first-party analytics to improve your experience."
    } else {
        priv_cfg.cookie_banner_message.trim()
    };
    let lbl_accept = if priv_cfg.cookie_accept_all_label.trim().is_empty() {
        "Accept All"
    } else {
        priv_cfg.cookie_accept_all_label.trim()
    };
    let lbl_reject = if priv_cfg.cookie_reject_label.trim().is_empty() {
        "Essential Only"
    } else {
        priv_cfg.cookie_reject_label.trim()
    };
    let lbl_manage = if priv_cfg.cookie_manage_label.trim().is_empty() {
        "Preferences"
    } else {
        priv_cfg.cookie_manage_label.trim()
    };

    let analytics_tpl = if !priv_cfg.analytics_scripts_html.trim().is_empty() {
        format!(
            r#"<template id="dp-cc-tpl-analytics">{}</template>"#,
            priv_cfg.analytics_scripts_html
        )
    } else {
        String::new()
    };
    let marketing_tpl = if !priv_cfg.marketing_scripts_html.trim().is_empty() {
        format!(
            r#"<template id="dp-cc-tpl-marketing">{}</template>"#,
            priv_cfg.marketing_scripts_html
        )
    } else {
        String::new()
    };

    format!(
        r##"<style id="dp-cookie-consent-css">
.dp-cc-banner{{position:fixed;z-index:99998;background:var(--paper-raised,#fbf8f2);color:var(--ink,#16171a);border:1px solid var(--rule,#16171a2e);border-top:2px solid var(--rule-strong,#16171a);box-shadow:0 16px 40px rgba(22,23,26,.16);font-family:var(--font-sans,system-ui,-apple-system,sans-serif);font-size:13.5px;line-height:1.5;display:none;box-sizing:border-box}}
.dp-cc-bottom-bar{{left:16px;right:16px;bottom:16px;max-width:980px;margin:0 auto;padding:14px 20px;border-radius:2px;align-items:center;justify-content:space-between;gap:18px;flex-wrap:wrap}}
.dp-cc-floating-right{{right:20px;bottom:20px;max-width:400px;padding:18px;border-radius:2px;flex-direction:column;gap:14px}}
.dp-cc-floating-left{{left:20px;bottom:20px;max-width:400px;padding:18px;border-radius:2px;flex-direction:column;gap:14px}}
.dp-cc-title{{font-family:var(--font-mono,monospace);font-weight:600;font-size:12px;text-transform:uppercase;letter-spacing:.08em;margin:0 0 4px;color:var(--ink,#16171a)}}
.dp-cc-msg{{margin:0;color:var(--ink-muted,#5a5852);font-size:13px}}
.dp-cc-actions{{display:flex;gap:8px;flex-wrap:wrap;align-items:center;flex-shrink:0}}
.dp-cc-btn{{border:1px solid var(--rule,#16171a2e);background:var(--paper,#f3eee4);color:var(--ink,#16171a);padding:7px 13px;border-radius:2px;font-family:var(--font-mono,monospace);font-size:11.5px;font-weight:600;text-transform:uppercase;letter-spacing:.05em;cursor:pointer}}
.dp-cc-btn-primary{{background:var(--oxide,#a8401b);border-color:var(--oxide,#a8401b);color:var(--on-oxide,#fff8f0)}}
.dp-cc-brand{{border-radius:20px;background:var(--ink,#141833);color:var(--paper,#dbe1f2);border:none;padding:18px 22px;max-width:760px}}
.dp-cc-brand .dp-cc-title{{font-family:var(--font-serif,Georgia,serif);font-size:22px;font-weight:400;text-transform:none;letter-spacing:-0.02em;color:inherit}}
.dp-cc-brand .dp-cc-msg{{color:inherit;opacity:.78}}
.dp-cc-brand .dp-cc-btn{{border-radius:999px;background:transparent;color:inherit;border-color:color-mix(in srgb,currentColor 35%,transparent);font-family:var(--font-sans,sans-serif);text-transform:none;letter-spacing:0;font-size:13.5px;padding:8px 16px}}
.dp-cc-brand .dp-cc-btn-primary{{background:var(--paper,#dbe1f2);color:var(--ink,#141833);border-color:var(--paper,#dbe1f2)}}
dialog.dp-cc-dialog-el{{background:var(--paper-raised,#fbf8f2);color:var(--ink,#16171a);border:1px solid var(--rule,#16171a2e);border-top:2px solid var(--rule-strong,#16171a);border-radius:8px;max-width:460px;width:calc(100% - 32px);padding:22px;margin:auto;box-sizing:border-box;box-shadow:0 24px 60px rgba(0,0,0,.28);overscroll-behavior:contain}}
dialog.dp-cc-dialog-el::backdrop{{background:rgba(22,23,26,.55);backdrop-filter:blur(4px);-webkit-backdrop-filter:blur(4px);overflow:hidden;overscroll-behavior:contain}}
.dp-cc-cat{{display:flex;justify-content:space-between;align-items:center;padding:10px 0;border-bottom:1px solid var(--rule,#16171a2e);font-size:13px}}
</style>
<div id="dp-cookie-banner" class="dp-cc-banner {pos_class}" role="region" aria-label="{title}">
	<div style="flex:1;min-width:240px;">
		<div class="dp-cc-title">{title}</div>
		<p class="dp-cc-msg">{msg}</p>
	</div>
	<div class="dp-cc-actions">
		<button type="button" class="dp-cc-btn dp-cc-btn-primary" onclick="window.daypressSetCookieConsent(true,true)">{lbl_accept}</button>
		<button type="button" class="dp-cc-btn" onclick="window.daypressSetCookieConsent(false,false)">{lbl_reject}</button>
		<button type="button" class="dp-cc-btn" onclick="window.daypressOpenCookiePreferences()">{lbl_manage}</button>
	</div>
</div>
<dialog id="dp-cookie-prefs-modal" class="dp-cc-dialog-el" closedby="any" aria-labelledby="dp-cc-prefs-title">
	<h1 id="dp-cc-prefs-title" class="dp-cc-title" style="margin-bottom:8px;">{title}</h1>
	<p class="dp-cc-msg" style="margin-bottom:12px;">Choose which cookie categories you allow on this device.</p>
	<label class="dp-cc-cat"><span><strong>Essential</strong> (Security &amp; Session)</span><input type="checkbox" checked disabled /></label>
	<label class="dp-cc-cat"><span><strong>Analytics</strong> (Traffic &amp; Usage)</span><input type="checkbox" id="dp-cc-chk-analytics" checked /></label>
	<label class="dp-cc-cat" style="border-bottom:none;"><span><strong>Marketing</strong> (Campaigns &amp; Pixels)</span><input type="checkbox" id="dp-cc-chk-marketing" /></label>
	<div class="dp-cc-actions" style="margin-top:14px;justify-content:flex-end;">
		<button type="button" class="dp-cc-btn" onclick="var m=document.getElementById('dp-cookie-prefs-modal');if(m&&m.close)m.close();else if(m)m.style.display='none';">Cancel</button>
		<button type="button" class="dp-cc-btn dp-cc-btn-primary" autofocus onclick="window.daypressSaveModalConsent()">Save Preferences</button>
	</div>
</dialog>
{analytics_tpl}{marketing_tpl}
<script>
(function(){{
	var KEY = 'daypress_cookie_consent';
	var activated = {{}};
	function activateCategory(cat) {{
		if (activated[cat]) return;
		activated[cat] = true;
		document.querySelectorAll('script[type="text/plain"][data-cookie-category="' + cat + '"]').forEach(function(oldScript) {{
			var s = document.createElement('script');
			Array.from(oldScript.attributes).forEach(function(attr) {{
				if (attr.name !== 'type' && attr.name !== 'data-cookie-category') s.setAttribute(attr.name, attr.value);
			}});
			s.text = oldScript.textContent || '';
			oldScript.parentNode.replaceChild(s, oldScript);
		}});
		var tpl = document.getElementById('dp-cc-tpl-' + cat);
		if (tpl && tpl.content) {{
			document.head.appendChild(tpl.content.cloneNode(true));
		}}
		var wTpl = document.querySelector('template#dp-global-widget-tpl[data-cookie-category="' + cat + '"]');
		var wTarget = document.getElementById('dp-global-floating-widget');
		if (wTpl && wTpl.content && wTarget) {{
			wTarget.appendChild(wTpl.content.cloneNode(true));
		}}
	}}
	function applyConsent(c) {{
		if (!c) return;
		window.__dpConsentState = {{ analytics: !!c.analytics, marketing: !!c.marketing }};
		if (typeof window.gtag === 'function') {{
			window.gtag('consent', 'update', {{
				ad_storage: c.marketing ? 'granted' : 'denied',
				ad_user_data: c.marketing ? 'granted' : 'denied',
				ad_personalization: c.marketing ? 'granted' : 'denied',
				analytics_storage: c.analytics ? 'granted' : 'denied'
			}});
		}}
		try {{
			window.dataLayer = window.dataLayer || [];
			window.dataLayer.push({{
				event: 'cookie_consent_update',
				analytics_storage: c.analytics ? 'granted' : 'denied',
				ad_storage: c.marketing ? 'granted' : 'denied',
				ad_user_data: c.marketing ? 'granted' : 'denied',
				ad_personalization: c.marketing ? 'granted' : 'denied'
			}});
		}} catch(e) {{}}
		if (typeof window.fbq === 'function') {{
			window.fbq('consent', c.marketing ? 'grant' : 'revoke');
		}}
		if (c.analytics) activateCategory('analytics');
		if (c.marketing) activateCategory('marketing');
		try {{ window.dispatchEvent(new CustomEvent('daypress:consent', {{ detail: c }})); }} catch(e) {{}}
	}}
	window.daypressGetCookieConsent = function() {{
		try {{
			var raw = localStorage.getItem(KEY);
			return raw ? JSON.parse(raw) : null;
		}} catch(e) {{ return null; }}
	}};
	window.daypressSetCookieConsent = function(analytics, marketing) {{
		var c = {{ essential: true, analytics: !!analytics, marketing: !!marketing, ts: Date.now() }};
		try {{
			localStorage.setItem(KEY, JSON.stringify(c));
			document.cookie = 'daypress_consent=' + (c.analytics ? '1' : '0') + (c.marketing ? '1' : '0') + '; path=/; max-age=31536000; SameSite=Lax';
		}} catch(e) {{}}
		var b = document.getElementById('dp-cookie-banner');
		if (b) b.style.display = 'none';
		var m = document.getElementById('dp-cookie-prefs-modal');
		if (m) {{ if (m.open && m.close) m.close(); else m.style.display = 'none'; }}
		applyConsent(c);
	}};
	window.daypressOpenCookiePreferences = function() {{
		var c = window.daypressGetCookieConsent() || {{ analytics: true, marketing: false }};
		var ca = document.getElementById('dp-cc-chk-analytics');
		var cm = document.getElementById('dp-cc-chk-marketing');
		if (ca) ca.checked = !!c.analytics;
		if (cm) cm.checked = !!c.marketing;
		var m = document.getElementById('dp-cookie-prefs-modal');
		if (m) {{ if (m.showModal) {{ if (!m.open) m.showModal(); }} else m.style.display = 'block'; }}
	}};
	(function() {{
		var m = document.getElementById('dp-cookie-prefs-modal');
		if (!m || ('closedBy' in HTMLDialogElement.prototype)) return;
		var outside = function(e) {{ var r = m.getBoundingClientRect(); return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom; }};
		var downOut = false;
		m.addEventListener('pointerdown', function(e) {{ downOut = outside(e); }});
		m.addEventListener('pointerup', function(e) {{ if (downOut && outside(e) && m.open) m.close(); }});
	}})();
	window.daypressSaveModalConsent = function() {{
		var ca = document.getElementById('dp-cc-chk-analytics');
		var cm = document.getElementById('dp-cc-chk-marketing');
		window.daypressSetCookieConsent(ca ? ca.checked : false, cm ? cm.checked : false);
	}};
	var existing = window.daypressGetCookieConsent();
	if (existing) {{
		applyConsent(existing);
	}} else {{
		var b = document.getElementById('dp-cookie-banner');
		if (b) b.style.display = 'flex';
	}}
}})();
</script>"##,
        pos_class = pos_class,
        title = escape_html(title),
        msg = escape_html(msg),
        lbl_accept = escape_html(lbl_accept),
        lbl_reject = escape_html(lbl_reject),
        lbl_manage = escape_html(lbl_manage),
        analytics_tpl = analytics_tpl,
        marketing_tpl = marketing_tpl,
    )
}

/// Renders the drop-in `Cmd+K` / `Ctrl+K` SQLite FTS5 Instant Search Modal in the Daypress Editorial Design System.
fn render_cmdk_search_modal() -> &'static str {
    r##"<style id="dp-cmdk-search-css">
.dp-search-trigger {
	display: inline-flex;
	align-items: center;
	gap: 7px;
	height: 32px;
	padding: 0 10px;
	background: var(--paper, #f3eee4);
	color: var(--ink-muted, #5a5852);
	border: 1px solid var(--rule, #16171a2e);
	border-radius: 2px;
	font-family: var(--font-sans, sans-serif);
	font-size: 12.5px;
	font-weight: 500;
	cursor: pointer;
	transition: border-color 0.15s ease, color 0.15s ease;
}
.dp-search-trigger:hover {
	border-color: var(--rule-strong, #16171a);
	color: var(--ink, #16171a);
}
.dp-search-kbd {
	font-family: var(--font-mono, monospace);
	font-size: 10.5px;
	padding: 1px 5px;
	background: var(--paper-raised, #fbf8f2);
	border: 1px solid var(--rule, #16171a2e);
	border-radius: 2px;
	color: var(--ink-muted, #5a5852);
}
dialog.dp-cmdk-dialog {
	width: min(640px, calc(100vw - 32px));
	background: var(--paper-raised, #fbf8f2);
	color: var(--ink, #16171a);
	border: 1px solid var(--rule, #16171a2e);
	border-top: 2px solid var(--rule-strong, #16171a);
	border-radius: 6px;
	box-shadow: 0 24px 60px rgba(0, 0, 0, 0.28);
	padding: 0;
	margin: 9vh auto auto;
	overflow: hidden;
	max-height: 78vh;
	overscroll-behavior: contain;
}
dialog.dp-cmdk-dialog[open] {
	display: flex;
	flex-direction: column;
}
dialog.dp-cmdk-dialog::backdrop {
	background: rgba(16, 17, 20, 0.62);
	backdrop-filter: blur(4px);
	-webkit-backdrop-filter: blur(4px);
	overflow: hidden;
	overscroll-behavior: contain;
}
.dp-cmdk-header {
	display: flex;
	align-items: center;
	gap: 12px;
	padding: 14px 18px;
	border-bottom: 1px solid var(--rule, #16171a2e);
	background: var(--paper-raised, #fbf8f2);
}
.dp-cmdk-icon {
	color: var(--oxide, #a8401b);
	font-size: 15px;
	flex-shrink: 0;
}
.dp-cmdk-input {
	flex: 1;
	border: none;
	outline: none;
	background: transparent;
	color: var(--ink, #16171a);
	font-family: var(--font-sans, sans-serif);
	font-size: 16px;
	line-height: 1.4;
}
.dp-cmdk-input::placeholder {
	color: var(--ink-muted, #5a5852);
	opacity: 0.75;
}
.dp-cmdk-latency {
	font-family: var(--font-mono, monospace);
	font-size: 10.5px;
	text-transform: uppercase;
	letter-spacing: 0.06em;
	color: var(--ink-muted, #5a5852);
	padding: 2px 7px;
	background: var(--paper, #f3eee4);
	border: 1px solid var(--rule, #16171a2e);
	border-radius: 2px;
	white-space: nowrap;
}
.dp-cmdk-filters {
	display: flex;
	align-items: center;
	gap: 6px;
	padding: 8px 18px;
	background: var(--paper, #f3eee4);
	border-bottom: 1px solid var(--rule, #16171a2e);
	overflow-x: auto;
}
.dp-cmdk-filter-pill {
	font-family: var(--font-mono, monospace);
	font-size: 11px;
	text-transform: uppercase;
	letter-spacing: 0.06em;
	padding: 3px 9px;
	border: 1px solid var(--rule, #16171a2e);
	border-radius: 2px;
	background: var(--paper-raised, #fbf8f2);
	color: var(--ink-muted, #5a5852);
	cursor: pointer;
}
.dp-cmdk-filter-pill.is-active {
	background: var(--ink, #16171a);
	color: var(--paper-raised, #fbf8f2);
	border-color: var(--ink, #16171a);
}
.dp-cmdk-typo-bar {
	display: none;
	padding: 7px 18px;
	font-family: var(--font-mono, monospace);
	font-size: 11.5px;
	background: color-mix(in srgb, var(--ochre, #d9a42a) 16%, var(--paper-raised, #fbf8f2));
	color: var(--ink, #16171a);
	border-bottom: 1px solid var(--rule, #16171a2e);
}
.dp-cmdk-results {
	overflow-y: auto;
	padding: 6px 0;
	flex: 1;
}
.dp-cmdk-item {
	display: block;
	padding: 12px 18px;
	text-decoration: none;
	color: var(--ink, #16171a);
	border-bottom: 1px solid var(--rule, #16171a2e);
	transition: background 0.1s ease;
}
.dp-cmdk-item:last-child {
	border-bottom: none;
}
.dp-cmdk-item:hover,
.dp-cmdk-item.is-selected {
	background: var(--paper, #f3eee4);
}
.dp-cmdk-item-top {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 8px;
	margin-bottom: 4px;
}
.dp-cmdk-item-title {
	font-family: var(--font-serif, Georgia, serif);
	font-size: 17px;
	font-weight: 500;
	color: var(--ink, #16171a);
	line-height: 1.25;
}
.dp-cmdk-item-meta {
	display: inline-flex;
	align-items: center;
	gap: 6px;
	font-family: var(--font-mono, monospace);
	font-size: 10.5px;
	text-transform: uppercase;
	letter-spacing: 0.06em;
	color: var(--ink-muted, #5a5852);
	flex-shrink: 0;
}
.dp-cmdk-type-badge {
	padding: 1px 6px;
	background: var(--paper, #f3eee4);
	border: 1px solid var(--rule, #16171a2e);
	color: var(--oxide, #a8401b);
	border-radius: 2px;
	font-weight: 600;
}
.dp-cmdk-item-snippet {
	font-family: var(--font-sans, sans-serif);
	font-size: 13px;
	color: var(--ink-muted, #5a5852);
	line-height: 1.5;
}
mark.dp-search-hl {
	background: color-mix(in srgb, var(--ochre, #d9a42a) 34%, transparent);
	color: var(--ink, #16171a);
	padding: 0 2px;
	border-radius: 1px;
	font-weight: 600;
}
.dp-cmdk-empty {
	padding: 28px 18px;
	text-align: center;
	font-size: 13.5px;
	color: var(--ink-muted, #5a5852);
}
.dp-cmdk-footer {
	display: flex;
	align-items: center;
	justify-content: space-between;
	padding: 8px 18px;
	background: var(--paper, #f3eee4);
	border-top: 1px solid var(--rule, #16171a2e);
	font-family: var(--font-mono, monospace);
	font-size: 11px;
	color: var(--ink-muted, #5a5852);
}
</style>
<dialog id="dp-cmdk-modal" class="dp-cmdk-dialog" closedby="any" aria-label="Site Instant Search">
	<div class="dp-cmdk-header">
		<i class="fa-solid fa-magnifying-glass dp-cmdk-icon" aria-hidden="true"></i>
		<input type="search" id="dp-cmdk-input" class="dp-cmdk-input" placeholder="Search articles, pages, features... (SQLite FTS5)" autocomplete="off" autofocus />
		<span id="dp-cmdk-latency" class="dp-cmdk-latency">FTS5 READY</span>
	</div>
	<div class="dp-cmdk-filters" id="dp-cmdk-filters">
		<button type="button" class="dp-cmdk-filter-pill is-active" data-pt="all">All</button>
		<button type="button" class="dp-cmdk-filter-pill" data-pt="page">Pages</button>
		<button type="button" class="dp-cmdk-filter-pill" data-pt="post">Articles</button>
		<button type="button" class="dp-cmdk-filter-pill" data-pt="feature">Features</button>
	</div>
	<div id="dp-cmdk-typo" class="dp-cmdk-typo-bar"></div>
	<div id="dp-cmdk-results" class="dp-cmdk-results">
		<div class="dp-cmdk-empty">Type at least 2 characters to search with BM25 ranking &amp; typo tolerance.</div>
	</div>
	<div class="dp-cmdk-footer">
		<span><kbd class="dp-search-kbd">&uarr;&darr;</kbd> Navigate &nbsp;&bull;&nbsp; <kbd class="dp-search-kbd">&crarr;</kbd> Open &nbsp;&bull;&nbsp; <kbd class="dp-search-kbd">ESC</kbd> Close</span>
		<span>SQLite FTS5 &bull; BM25</span>
	</div>
</dialog>
<script>
(function(){
	var modal = document.getElementById('dp-cmdk-modal');
	var input = document.getElementById('dp-cmdk-input');
	var resultsEl = document.getElementById('dp-cmdk-results');
	var latencyEl = document.getElementById('dp-cmdk-latency');
	var typoEl = document.getElementById('dp-cmdk-typo');
	var filtersEl = document.getElementById('dp-cmdk-filters');
	if (!modal || !input || !resultsEl) return;

	var activeType = 'all';
	var selectedIdx = 0;
	var currentItems = [];
	var debounceTimer = null;

	function isSearchOpen() {
		return !!modal.open;
	}
	function openSearch(initialQuery) {
		if (!modal.open && modal.showModal) modal.showModal();
		if (typeof initialQuery === 'string' && initialQuery.trim()) {
			input.value = initialQuery.trim();
		}
		setTimeout(function(){ input.focus(); input.select(); }, 20);
		if (input.value.trim().length >= 2) {
			runSearch(input.value.trim());
		}
	}
	function closeSearch() {
		if (modal.open && modal.close) modal.close();
	}
	window.daypressOpenSearch = openSearch;
	window.daypressCloseSearch = closeSearch;

	if (!('closedBy' in HTMLDialogElement.prototype)) {
		var outside = function(e) { var r = modal.getBoundingClientRect(); return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom; };
		var downOut = false;
		modal.addEventListener('pointerdown', function(e) { downOut = outside(e); });
		modal.addEventListener('pointerup', function(e) { if (downOut && outside(e) && modal.open) modal.close(); });
	}

	if (filtersEl) {
		filtersEl.addEventListener('click', function(e) {
			var btn = e.target.closest('.dp-cmdk-filter-pill');
			if (!btn) return;
			filtersEl.querySelectorAll('.dp-cmdk-filter-pill').forEach(function(b){ b.classList.remove('is-active'); });
			btn.classList.add('is-active');
			activeType = btn.getAttribute('data-pt') || 'all';
			if (input.value.trim().length >= 2) {
				runSearch(input.value.trim());
			}
		});
	}

	document.addEventListener('click', function(e) {
		var trig = e.target && e.target.closest ? e.target.closest('[data-dp-search-open], .dp-search-trigger, a[href="#search"]') : null;
		if (trig) {
			e.preventDefault();
			openSearch('');
		}
	});

	document.addEventListener('keydown', function(e) {
		if ((e.metaKey || e.ctrlKey) && (e.key === 'k' || e.key === 'K')) {
			e.preventDefault();
			if (isSearchOpen()) closeSearch();
			else openSearch('');
			return;
		}
		if (!isSearchOpen()) return;
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			if (currentItems.length > 0) {
				selectedIdx = (selectedIdx + 1) % currentItems.length;
				updateSelection();
			}
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			if (currentItems.length > 0) {
				selectedIdx = (selectedIdx - 1 + currentItems.length) % currentItems.length;
				updateSelection();
			}
		} else if (e.key === 'Enter') {
			if (currentItems[selectedIdx]) {
				e.preventDefault();
				window.location.href = currentItems[selectedIdx].link;
			}
		}
	});

	input.addEventListener('input', function() {
		clearTimeout(debounceTimer);
		var q = input.value.trim();
		if (q.length < 2) {
			typoEl.style.display = 'none';
			resultsEl.innerHTML = '<div class="dp-cmdk-empty">Type at least 2 characters to search with BM25 ranking &amp; typo tolerance.</div>';
			currentItems = [];
			return;
		}
		debounceTimer = setTimeout(function(){ runSearch(q); }, 70);
	});

	function updateSelection() {
		var rows = resultsEl.querySelectorAll('.dp-cmdk-item');
		rows.forEach(function(r, idx) {
			if (idx === selectedIdx) {
				r.classList.add('is-selected');
				if (r.scrollIntoView) r.scrollIntoView({ block: 'nearest' });
			} else {
				r.classList.remove('is-selected');
			}
		});
	}

	function escHtml(s) {
		return String(s || '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
	}

	function renderSearchResults(data, q) {
		var ms = ((data.took_us || 0) / 1000).toFixed(2);
		latencyEl.textContent = 'FTS5 • ' + ms + 'ms';
		currentItems = data.results || [];
		selectedIdx = 0;
		if (data.typo_corrected) {
			typoEl.style.display = 'block';
			typoEl.textContent = 'Fuzzy typo-tolerant match for "' + data.typo_corrected + '"';
		} else {
			typoEl.style.display = 'none';
		}
		if (currentItems.length === 0) {
			resultsEl.innerHTML = '<div class="dp-cmdk-empty">No matching results found for <strong>' + escHtml(q) + '</strong>.</div>';
			return;
		}
		var html = '';
		for (var i = 0; i < currentItems.length; i++) {
			var it = currentItems[i];
			var sel = i === 0 ? ' is-selected' : '';
			html += '<a class="dp-cmdk-item' + sel + '" href="' + escHtml(it.link) + '">'
				+ '<div class="dp-cmdk-item-top">'
				+ '<span class="dp-cmdk-item-title">' + escHtml(it.title) + '</span>'
				+ '<span class="dp-cmdk-item-meta"><span class="dp-cmdk-type-badge">' + escHtml(it.post_type_label || it.post_type) + '</span><span>' + (it.reading_time_minutes || 1) + ' min read</span></span>'
				+ '</div>'
				+ '<div class="dp-cmdk-item-snippet">' + (it.snippet_html || escHtml(it.excerpt)) + '</div>'
				+ '</a>';
		}
		resultsEl.innerHTML = html;
	}
	window.daypressRenderSearchResults = renderSearchResults;

	function runSearch(q) {
		if (window.DAYPRESS_PRELOADED_SEARCH_RESPONSE) {
			renderSearchResults(window.DAYPRESS_PRELOADED_SEARCH_RESPONSE, q);
			return;
		}
		var url = '/wp-json/daypress/v1/search?q=' + encodeURIComponent(q) + '&limit=12';
		if (activeType && activeType !== 'all') {
			url += '&post_type=' + encodeURIComponent(activeType);
		}
		fetch(url)
			.then(function(r){ return r.json(); })
			.then(function(data) {
				renderSearchResults(data, q);
			})
			.catch(function(){});
	}
})();
</script>"##
}

/// Renders the unified Daypress HTML shell driven 100% by database settings,
/// dynamic Theme Builder partials, and Daypress AST element styles.
pub fn render_base_layout(
    title: &str,
    settings: &DaypressSettingsResponse,
    content: &str,
    current_user: Option<&AuthUser>,
    current_post: Option<&DaypressPostResponse>,
    partials: Option<&ResolvedThemePartials>,
) -> String {
    render_base_layout_with_lang(
        title,
        settings,
        content,
        current_user,
        current_post,
        partials,
        None,
    )
}

pub fn render_base_layout_404(
    title: &str,
    settings: &DaypressSettingsResponse,
    content: &str,
    current_user: Option<&AuthUser>,
    partials: Option<&ResolvedThemePartials>,
) -> String {
    render_base_layout_inner(
        title,
        settings,
        content,
        current_user,
        None,
        partials,
        None,
        HeadMetaOptions {
            is_404: true,
            force_noindex: true,
            canonical_path_override: None,
        },
    )
}

pub fn render_base_layout_noindex(
    title: &str,
    settings: &DaypressSettingsResponse,
    content: &str,
    current_user: Option<&AuthUser>,
    partials: Option<&ResolvedThemePartials>,
) -> String {
    render_base_layout_inner(
        title,
        settings,
        content,
        current_user,
        None,
        partials,
        None,
        HeadMetaOptions {
            is_404: false,
            force_noindex: true,
            canonical_path_override: None,
        },
    )
}

pub fn render_base_layout_with_canonical(
    title: &str,
    settings: &DaypressSettingsResponse,
    content: &str,
    current_user: Option<&AuthUser>,
    partials: Option<&ResolvedThemePartials>,
    canonical_path: Option<&str>,
) -> String {
    render_base_layout_inner(
        title,
        settings,
        content,
        current_user,
        None,
        partials,
        None,
        HeadMetaOptions {
            is_404: false,
            force_noindex: false,
            canonical_path_override: canonical_path,
        },
    )
}

pub fn render_base_layout_with_lang(
    title: &str,
    settings: &DaypressSettingsResponse,
    content: &str,
    current_user: Option<&AuthUser>,
    current_post: Option<&DaypressPostResponse>,
    partials: Option<&ResolvedThemePartials>,
    route_lang_override: Option<&str>,
) -> String {
    render_base_layout_inner(
        title,
        settings,
        content,
        current_user,
        current_post,
        partials,
        route_lang_override,
        HeadMetaOptions::default(),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_base_layout_inner(
    title: &str,
    settings: &DaypressSettingsResponse,
    content: &str,
    current_user: Option<&AuthUser>,
    current_post: Option<&DaypressPostResponse>,
    partials: Option<&ResolvedThemePartials>,
    route_lang_override: Option<&str>,
    meta_opts: HeadMetaOptions<'_>,
) -> String {
    let site_name = site_chrome::site_name(settings);
    let site_desc = site_chrome::site_description(settings);

    let HeadMetaOutput {
        page_title,
        meta_desc,
        robots_meta,
        canonical_tag,
        og_url_tag,
        og_image_tags,
        schema_type: _,
        schema_json_ld,
        feed_links,
    } = render_head_meta_with_seo_options(
        title,
        settings,
        current_post,
        site_name,
        site_desc,
        meta_opts,
    );

    let brand_color = site_chrome::brand_color(settings);

    let (admin_bar_html, body_class_admin) =
        render_admin_bar(current_user, current_post, settings, site_name);

    // Customizer → Typography: swap the site font stack (custom CSS below can still override it).
    let typography_css = site_chrome::typography_css(settings);
    let typography_block = if typography_css.is_empty() {
        String::new()
    } else {
        format!(
            "\n\t<style id=\"daypress-typography\">{}</style>",
            crate::templates::utils::escape_style_tag_contents(typography_css)
        )
    };
    let custom_css_block = if !settings.custom_css.trim().is_empty() {
        format!(
            "{}\n\t<style id=\"daypress-custom-css\">\n{}\n\t</style>",
            typography_block,
            crate::templates::utils::escape_style_tag_contents(&settings.custom_css)
        )
    } else {
        typography_block
    };

    let is_blank_template = site_chrome::is_blank_template(current_post);

    let daystudio_kit_css_block = if !settings.daystudio_kit_css.trim().is_empty() {
        format!(
            "\n\t<style id=\"daystudio-kit-css\">\n{}\n\t</style>",
            crate::templates::utils::escape_style_tag_contents(&settings.daystudio_kit_css)
        )
    } else {
        String::new()
    };

    let page_css_block = current_post
        .and_then(|p| p.meta.get("_daypress_page_css"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|css| {
            format!(
                "\n\t<style id=\"dp-page-css\">\n{}\n\t</style>",
                crate::templates::utils::escape_style_tag_contents(css)
            )
        })
        .unwrap_or_default();

    let page_scripts_block = current_post
        .and_then(|p| p.meta.get("_daypress_page_scripts"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| format!("\n\t{}\n", raw))
        .unwrap_or_default();

    let motion_runtime_block = if content.contains("data-dp-enter=")
        || content.contains("data-dp-scroll-progress=")
        || content.contains("data-dp-scroll-slot=")
    {
        r#"
	<style id="dp-motion-css">
	.dp-m-w{display:inline-block;overflow:hidden;vertical-align:top;padding-bottom:.22em;margin-bottom:-.22em}
	.dp-m-wi{display:inline-block;transform:translateY(115%);opacity:0;transition:transform var(--dp-mdur,850ms) cubic-bezier(.16,1,.3,1) var(--dp-mdel,0ms),opacity var(--dp-mdur,850ms) ease var(--dp-mdel,0ms)}
	.dp-m-in .dp-m-wi{transform:none;opacity:1}
	[data-dp-enter="fade-up"]{opacity:0;transform:translateY(28px);transition:transform var(--dp-mdur,750ms) cubic-bezier(.16,1,.3,1) var(--dp-mdel,0ms),opacity var(--dp-mdur,750ms) ease var(--dp-mdel,0ms)}
	[data-dp-enter="fade-in"]{opacity:0;transition:opacity var(--dp-mdur,750ms) ease var(--dp-mdel,0ms)}
	[data-dp-enter="fade-up"].dp-m-in,[data-dp-enter="fade-in"].dp-m-in{opacity:1;transform:none}
	[data-dp-enter="stagger"]>*{opacity:0;transform:translateY(24px);transition:transform var(--dp-mdur,700ms) cubic-bezier(.16,1,.3,1) var(--dp-mdel,0ms),opacity var(--dp-mdur,700ms) ease var(--dp-mdel,0ms)}
	[data-dp-enter="stagger"].dp-m-in>*{opacity:1;transform:none}
	@media(prefers-reduced-motion:reduce){[data-dp-enter],[data-dp-enter]>*,[data-dp-enter] .dp-m-wi{opacity:1!important;transform:none!important;transition:none!important}}
	</style>
	<script id="dp-motion-runtime">
	(function(){
		var reduce=window.matchMedia&&window.matchMedia('(prefers-reduced-motion:reduce)').matches;
		var slots=Array.prototype.slice.call(document.querySelectorAll('[data-dp-scroll-slot]'));
		if(slots.length){
			var cur=null;
			function syncSlot(){
				var mid=window.innerHeight*0.55,pick=slots[0];
				for(var i=0;i<slots.length;i++){if(slots[i].getBoundingClientRect().top<mid)pick=slots[i];}
				var s=pick.getAttribute('data-dp-scroll-slot');
				if(s&&s!==cur){cur=s;document.body.setAttribute('data-dp-slot',s);}
			}
			window.addEventListener('scroll',syncSlot,{passive:true});window.addEventListener('resize',syncSlot);syncSlot();
		}
		if(document.querySelector('[data-dp-scroll-progress="1"]')){
			var shown=null,running=false;
			function target(){var max=Math.max(1,document.documentElement.scrollHeight-window.innerHeight);return Math.min(1,Math.max(0,window.scrollY/max));}
			function tick(){var t=target();shown=(shown===null||reduce)?t:shown+(t-shown)*0.08;document.documentElement.style.setProperty('--dp-scroll',shown.toFixed(4));if(Math.abs(t-shown)>0.0005)requestAnimationFrame(tick);else running=false;}
			function kick(){if(!running){running=true;requestAnimationFrame(tick);}}
			window.addEventListener('scroll',kick,{passive:true});window.addEventListener('resize',kick);kick();
		}
		var els=Array.prototype.slice.call(document.querySelectorAll('[data-dp-enter]'));
		if(!els.length)return;
		if(reduce||!('IntersectionObserver' in window)){els.forEach(function(e){e.classList.add('dp-m-in');});return;}
		function split(el,byChar){
			var w=document.createTreeWalker(el,NodeFilter.SHOW_TEXT),ns=[],n;while((n=w.nextNode()))ns.push(n);
			var idx=0;
			ns.forEach(function(t){
				var parts=byChar?t.textContent.split(''):t.textContent.split(/(\s+)/),f=document.createDocumentFragment();
				parts.forEach(function(p){
					if(!p)return;
					if(/^\s+$/.test(p)){f.appendChild(document.createTextNode(p));return;}
					var o=document.createElement('span');o.className='dp-m-w';
					var i=document.createElement('span');i.className='dp-m-wi';i.textContent=p;
					i.style.setProperty('--dp-mdel',(idx*(byChar?30:55))+'ms');idx++;
					o.appendChild(i);f.appendChild(o);
				});
				t.parentNode.replaceChild(f,t);
			});
		}
		els.forEach(function(el){
			var kind=el.getAttribute('data-dp-enter');
			var d=el.getAttribute('data-dp-delay');if(d)el.style.setProperty('--dp-mdel',d+'ms');
			var dur=el.getAttribute('data-dp-duration');if(dur)el.style.setProperty('--dp-mdur',dur+'ms');
			if(kind==='word-rise')split(el,false);
			else if(kind==='letter-rise')split(el,true);
			else if(kind==='stagger'){Array.prototype.slice.call(el.children).forEach(function(c,i){c.style.setProperty('--dp-mdel',(i*70)+'ms');});}
			else if(kind==='draw-svg'){el.querySelectorAll('path,circle,rect,line,polyline,polygon').forEach(function(s){var l=s.getTotalLength?s.getTotalLength():60;s.style.strokeDasharray=l;s.style.strokeDashoffset=l;s.style.transition='stroke-dashoffset var(--dp-mdur,1000ms) cubic-bezier(.45,0,.2,1)';});}
		});
		var io=new IntersectionObserver(function(entries){
			entries.forEach(function(e){
				if(!e.isIntersecting)return;
				e.target.classList.add('dp-m-in');
				if(e.target.getAttribute('data-dp-enter')==='draw-svg'){e.target.querySelectorAll('path,circle,rect,line,polyline,polygon').forEach(function(s){s.style.strokeDashoffset='0';});}
				io.unobserve(e.target);
			});
		},{threshold:0.12});
		els.forEach(function(el){io.observe(el);});
	})();
	</script>"#
    } else {
        ""
    };

    let favicon_href = {
        let safe = daypress_ast::sanitize_media_url(settings.site_favicon_url.trim());
        if !safe.is_empty() {
            escape_html(&safe)
        } else {
            "/static/favicon.svg".to_string()
        }
    };

    let html_theme_class = site_chrome::html_theme_class(settings, content, is_blank_template);

    // Header & Footer Resolution Pipelines (Theme Builder → Elementor → native Daypress)
    let site_header_html =
        site_chrome::render_site_header(settings, current_user, partials, is_blank_template);
    let site_footer_html = site_chrome::render_site_footer(settings, partials, is_blank_template);

    let theme_header_css = partials
        .and_then(|p| p.header_css.as_ref())
        .map(|css| {
            format!(
                "\n\t<style id=\"dp-theme-header-css\">\n{}\n\t</style>",
                crate::templates::utils::escape_style_tag_contents(css)
            )
        })
        .unwrap_or_default();

    let theme_footer_css = partials
        .and_then(|p| p.footer_css.as_ref())
        .map(|css| {
            format!(
                "\n\t<style id=\"dp-theme-footer-css\">\n{}\n\t</style>",
                crate::templates::utils::escape_style_tag_contents(css)
            )
        })
        .unwrap_or_default();

    let theme_popups_css = partials
        .and_then(|p| p.popups_css.as_ref())
        .filter(|css| !css.trim().is_empty())
        .map(|css| {
            format!(
                "\n\t<style id=\"dp-theme-popups-css\">\n{}\n\t</style>",
                crate::templates::utils::escape_style_tag_contents(css)
            )
        })
        .unwrap_or_default();

    let theme_popups_html = partials
        .and_then(|p| p.popups_html.as_ref())
        .map(|html| html.as_str())
        .unwrap_or("");

    let theme_head_assets = if !settings.theme_assets_html.trim().is_empty() {
        settings.theme_assets_html.as_str()
    } else {
        ""
    };

    let theme_slug = if settings.active_theme.trim().is_empty() {
        "daypress".to_string()
    } else {
        settings
            .active_theme
            .trim()
            .to_lowercase()
            .replace(' ', "-")
    };
    let theme_body_class = format!("wp-theme-{}", theme_slug);
    let post_classes = if let Some(p) = current_post {
        if p.post_type == "archive" {
            format!("archive post-type-archive-{} {}", p.slug, theme_body_class)
        } else if p.post_type == "page" {
            if settings.page_on_front > 0 && p.id == settings.page_on_front {
                format!(
                    "home wp-singular page-template-default page page-id-{} {}",
                    p.id, theme_body_class
                )
            } else {
                format!(
                    "wp-singular page-template-default page page-id-{} {}",
                    p.id, theme_body_class
                )
            }
        } else {
            format!(
                "single single-{} wp-singular {}",
                p.post_type, theme_body_class
            )
        }
    } else {
        format!("home wp-singular page {}", theme_body_class)
    };
    let full_body_class = if body_class_admin.trim().is_empty() {
        post_classes
    } else {
        format!("{} {}", body_class_admin.trim(), post_classes)
    };

    let gate_analytics = if settings.privacy_settings.cookie_banner_enabled
        && settings.privacy_settings.gate_builtin_analytics
    {
        "true"
    } else {
        "false"
    };
    let staff_skip_analytics = if current_user.is_some_and(|u| u.is_editor_or_above()) {
        "true"
    } else {
        "false"
    };
    let cookie_consent_html = render_cookie_consent_banner(settings);
    let cmdk_search_html = render_cmdk_search_modal();
    let (tracking_head_html, tracking_body_noscript) = render_tracking_and_consent_head(settings);
    let attribution_hooks_head_html = render_attribution_and_hooks_head(settings);
    let global_floating_widget_html = render_global_floating_widget(settings);
    let raw_lang = current_post
        .map(|p| p.lang_code.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| route_lang_override.map(str::trim).filter(|s| !s.is_empty()))
        .or_else(|| {
            let s = settings.language.trim();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        })
        .unwrap_or("en");
    let html_lang = crate::i18n::canonical_bcp47_lang(raw_lang);
    let lang_lower = html_lang.to_ascii_lowercase();
    let html_dir = if lang_lower.starts_with("ar")
        || lang_lower.starts_with("he")
        || lang_lower.starts_with("fa")
        || lang_lower.starts_with("ur")
        || lang_lower.starts_with("yi")
    {
        "rtl"
    } else {
        "ltr"
    };

    let doc = format!(
        r##"<!DOCTYPE html>
<html lang="{html_lang}" dir="{html_dir}" class="{html_theme_class}">
<head>
	<meta charset="UTF-8" />
	<meta name="viewport" content="width=device-width, initial-scale=1" />
	<title>{page_title}</title>
	<meta name="description" content="{meta_desc}" />
	{robots_meta}
	{canonical_tag}
	{feed_links}
	<meta name="generator" content="Daypress Rust CMS" />{tracking_head_html}{attribution_hooks_head_html}

	<!-- Native SEO: OpenGraph & Twitter Cards -->
	<meta property="og:title" content="{page_title}" />
	<meta property="og:description" content="{meta_desc}" />
	<meta property="og:type" content="website" />
	{og_url_tag}
	<meta property="og:site_name" content="{site_name}" />
	<meta name="twitter:card" content="summary_large_image" />
	<meta name="twitter:title" content="{page_title}" />
	<meta name="twitter:description" content="{meta_desc}" />
	{og_image_tags}
	<link rel="icon" href="{favicon_href}" />

	<link rel="stylesheet" href="https://cdnjs.cloudflare.com/ajax/libs/font-awesome/6.5.1/css/all.min.css" crossorigin="anonymous" referrerpolicy="no-referrer" />

	<script type="application/ld+json">
{schema_json_ld}
	</script>

	<script>
	(function(){{
		var gate = {gate_analytics};
		var isStaff = {staff_skip_analytics};
		if (isStaff || navigator.webdriver) return;
		function canTrack() {{
			if (!gate) return true;
			try {{
				var raw = localStorage.getItem('daypress_cookie_consent');
				if (!raw) return false;
				var c = JSON.parse(raw);
				return !!(c && c.analytics);
			}} catch(e) {{ return false; }}
		}}
		function detectDevice() {{
			return window.innerWidth < 768 ? 'mobile' : (window.innerWidth < 1024 ? 'tablet' : 'desktop');
		}}
		function transmitJson(url, obj, preferBeacon) {{
			if (!canTrack()) return;
			try {{
				var body = JSON.stringify(obj);
				if (preferBeacon && navigator.sendBeacon) {{
					var blob = new Blob([body], {{ type: 'application/json' }});
					if (navigator.sendBeacon(url, blob)) return;
				}}
				if (window.fetch) {{
					fetch(url, {{
						method: 'POST',
						headers: {{ 'Content-Type': 'application/json' }},
						body: body,
						keepalive: true
					}}).catch(function(){{}});
				}}
			}} catch(e) {{}}
		}}
		function sendEvent(eventType, goalName, extra, preferBeacon) {{
			if (!canTrack()) return;
			try {{
				var sp = new URLSearchParams(window.location.search || '');
				var attr = (window.dpAttribution && typeof window.dpAttribution.get === 'function') ? (window.dpAttribution.get() || {{}}) : {{}};
				var payload = {{
					page_url: window.location.pathname,
					referrer: document.referrer || attr.referrer || '',
					device_type: detectDevice(),
					utm_source: sp.get('utm_source') || attr.utm_source || '',
					utm_medium: sp.get('utm_medium') || attr.utm_medium || '',
					utm_campaign: sp.get('utm_campaign') || attr.utm_campaign || '',
					event_type: eventType || 'pageview',
					goal_name: goalName || ''
				}};
				if (extra) {{
					if (typeof extra.duration_secs === 'number') payload.duration_secs = extra.duration_secs;
					if (typeof extra.scroll_depth === 'number') payload.scroll_depth = extra.scroll_depth;
				}}
				transmitJson('/wp-json/daypress/v1/analytics/event', payload, !!preferBeacon);
			}} catch(e) {{}}
		}}
		window.daypressTrack = function(goalName, preferBeacon) {{
			if (goalName) sendEvent('goal', String(goalName), null, preferBeacon !== false);
		}};
		var pvSent = false;
		function trackPageviewOnce() {{
			if (pvSent || !canTrack()) return;
			pvSent = true;
			sendEvent('pageview', '', null, false);
		}}
		trackPageviewOnce();
		window.addEventListener('daypress:consent', function() {{ trackPageviewOnce(); }});

		// Engaged reading time + max scroll depth tracking
		var activeMs = 0;
		var lastTick = Date.now();
		var lastInteract = Date.now();
		var maxScrollPct = 0;
		var engFlushedDur = 0;
		var engFlushedScroll = 0;
		function updateScrollDepth() {{
			try {{
				var docEl = document.documentElement;
				var totalH = Math.max(docEl.scrollHeight || 0, document.body ? document.body.scrollHeight : 0);
				var winH = window.innerHeight || docEl.clientHeight || 0;
				var scY = window.scrollY || window.pageYOffset || 0;
				if (totalH <= 0) return;
				var pct = Math.min(100, Math.round(((scY + winH) / totalH) * 100));
				if (pct > maxScrollPct) maxScrollPct = pct;
			}} catch(e) {{}}
		}}
		function markInteraction() {{
			var now = Date.now();
			if (document.visibilityState === 'visible' && (now - lastInteract) < 45000) {{
				activeMs += Math.max(0, Math.min(now - lastTick, 5000));
			}}
			lastTick = now;
			lastInteract = now;
		}}
		setInterval(function() {{
			var now = Date.now();
			if (document.visibilityState === 'visible' && (now - lastInteract) < 45000) {{
				activeMs += Math.max(0, Math.min(now - lastTick, 5000));
			}}
			lastTick = now;
		}}, 2000);
		window.addEventListener('scroll', function() {{ markInteraction(); updateScrollDepth(); }}, {{ passive: true }});
		document.addEventListener('pointerdown', markInteraction, {{ passive: true }});
		document.addEventListener('keydown', markInteraction, {{ passive: true }});
		window.addEventListener('load', updateScrollDepth, {{ once: true }});

		// Delegated click tracking: custom [data-dp-goal], outbound links & file downloads
		var dlExtRe = /\.(pdf|zip|tar|gz|tgz|7z|dmg|exe|msi|pkg|deb|rpm|appimage|csv|xlsx|xls|docx|pptx|epub|mp4|mp3)$/i;
		document.addEventListener('click', function(e) {{
			markInteraction();
			var target = e.target && e.target.closest ? e.target : null;
			if (!target) return;
			var goalEl = target.closest('[data-dp-goal]');
			if (goalEl) {{
				var g = goalEl.getAttribute('data-dp-goal');
				if (g) sendEvent('goal', g, null, true);
				return;
			}}
			var link = target.closest('a[href]');
			if (!link) return;
			try {{
				var u = new URL(link.href, window.location.origin);
				if (u.protocol !== 'http:' && u.protocol !== 'https:') return;
				if (u.hostname && u.hostname !== window.location.hostname) {{
					sendEvent('outbound_click', u.hostname + (u.pathname && u.pathname !== '/' ? u.pathname : ''), null, true);
				}} else if (dlExtRe.test(u.pathname || '')) {{
					sendEvent('file_download', u.pathname, null, true);
				}}
			}} catch(err) {{}}
		}});

		var vitals = {{ lcp_ms: null, inp_ms: null, cls_score: 0, ttfb_ms: null }};
		var vitalsSent = false;
		if (window.PerformanceObserver) {{
			try {{
				var navEntry = performance.getEntriesByType && performance.getEntriesByType('navigation')[0];
				if (navEntry && navEntry.responseStart > 0) vitals.ttfb_ms = Math.round(navEntry.responseStart);
				new PerformanceObserver(function(list) {{
					var entries = list.getEntries();
					var last = entries[entries.length - 1];
					if (last) vitals.lcp_ms = Math.round(last.startTime);
				}}).observe({{ type: 'largest-contentful-paint', buffered: true }});
				new PerformanceObserver(function(list) {{
					list.getEntries().forEach(function(entry) {{
						if (!entry.hadRecentInput) vitals.cls_score = Math.round((vitals.cls_score + entry.value) * 1000) / 1000;
					}});
				}}).observe({{ type: 'layout-shift', buffered: true }});
				new PerformanceObserver(function(list) {{
					list.getEntries().forEach(function(entry) {{
						if (entry.duration && (!vitals.inp_ms || entry.duration > vitals.inp_ms)) vitals.inp_ms = Math.round(entry.duration);
					}});
				}}).observe({{ type: 'event', buffered: true, durationThreshold: 16 }});
			}} catch(e) {{}}
		}}
		function flushUnloadTelemetry() {{
			if (!canTrack()) return;
			updateScrollDepth();
			var now = Date.now();
			if ((now - lastInteract) < 45000) {{
				activeMs += Math.max(0, Math.min(now - lastTick, 5000));
			}}
			lastTick = now;
			var durSecs = Math.min(3600, Math.round(activeMs / 1000));
			if (pvSent && (durSecs > engFlushedDur || maxScrollPct > engFlushedScroll) && (durSecs >= 1 || maxScrollPct > 0)) {{
				engFlushedDur = Math.max(engFlushedDur, durSecs);
				engFlushedScroll = Math.max(engFlushedScroll, maxScrollPct);
				sendEvent('engagement', '', {{ duration_secs: engFlushedDur, scroll_depth: engFlushedScroll }}, true);
			}}
			if (!vitalsSent && (vitals.lcp_ms !== null || vitals.ttfb_ms !== null)) {{
				vitalsSent = true;
				transmitJson('/wp-json/daypress/v1/analytics/vitals', {{
					page_url: window.location.pathname,
					device_type: detectDevice(),
					lcp_ms: vitals.lcp_ms,
					inp_ms: vitals.inp_ms,
					cls_score: vitals.cls_score,
					ttfb_ms: vitals.ttfb_ms
				}}, true);
			}}
		}}
		document.addEventListener('visibilitychange', function() {{
			if (document.visibilityState === 'hidden') flushUnloadTelemetry();
			else lastTick = Date.now();
		}});
		window.addEventListener('pagehide', flushUnloadTelemetry);
	}})();
	</script>

	<style>
		{public_theme_css}
	</style>{daystudio_kit_css_block}{custom_css_block}{page_css_block}{theme_header_css}{theme_footer_css}{theme_popups_css}{theme_head_assets}
</head>
<body class="{full_body_class}">
	{tracking_body_noscript}
	{admin_bar_html}

	<!-- Global Site Header (100% Database-Driven) -->
	{site_header_html}

	<!-- Main Content Area (Rendered via Daypress AST Elements) -->
	<main class="day-main">
		{content}
	</main>

	<!-- Global Site Footer (100% Database-Driven) -->
	{site_footer_html}

	{daystudio_popups_html}
	{theme_popups_html}
	{global_floating_widget_html}
	<div id="dp-lightbox-modal" class="dp-lightbox-modal" role="dialog" aria-modal="true">
		<div class="dp-lightbox-backdrop" onclick="this.parentElement.classList.remove('active')"></div>
		<button type="button" class="dp-lightbox-close" aria-label="Close" onclick="document.getElementById('dp-lightbox-modal').classList.remove('active')">&times;</button>
		<div class="dp-lightbox-content">
			<img id="dp-lightbox-img" src="" alt="" />
		</div>
	</div>
	{cookie_consent_html}
	{cmdk_search_html}{motion_runtime_block}{page_scripts_block}
</body>
</html>
"##,
        html_theme_class = html_theme_class,
        page_title = escape_html(&page_title),
        site_name = escape_html(site_name),
        meta_desc = escape_html(&meta_desc),
        robots_meta = robots_meta,
        canonical_tag = canonical_tag,
        og_url_tag = og_url_tag,
        feed_links = feed_links,
        og_image_tags = og_image_tags,
        favicon_href = favicon_href,
        schema_json_ld = schema_json_ld,
        gate_analytics = gate_analytics,
        staff_skip_analytics = staff_skip_analytics,
        public_theme_css = super::styles::render_public_theme_css(&escape_html(brand_color)),
        daystudio_kit_css_block = daystudio_kit_css_block,
        custom_css_block = custom_css_block,
        page_css_block = page_css_block,
        page_scripts_block = page_scripts_block,
        motion_runtime_block = motion_runtime_block,
        theme_header_css = theme_header_css,
        theme_footer_css = theme_footer_css,
        theme_popups_css = theme_popups_css,
        theme_head_assets = theme_head_assets,
        site_header_html = site_header_html,
        site_footer_html = site_footer_html,
        daystudio_popups_html = settings.daystudio_popups_html,
        theme_popups_html = theme_popups_html,
        global_floating_widget_html = global_floating_widget_html,
        tracking_head_html = tracking_head_html,
        attribution_hooks_head_html = attribution_hooks_head_html,
        tracking_body_noscript = tracking_body_noscript,
        content = content,
        full_body_class = full_body_class,
        admin_bar_html = admin_bar_html,
        cookie_consent_html = cookie_consent_html,
        cmdk_search_html = cmdk_search_html,
        html_lang = escape_html(&html_lang),
        html_dir = html_dir
    );

    sanitize_ssr_html(&doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PrivacySettings;

    #[test]
    fn test_consent_mode_v2_tracking_attribution_and_floating_widget() {
        let settings = DaypressSettingsResponse {
            privacy_settings: PrivacySettings {
                cookie_banner_enabled: true,
                gtm_id: "GTM-MQ3P922".to_string(),
                ga4_id: "G-MDF2E0K401".to_string(),
                google_ads_id: "AW-11124120638".to_string(),
                google_ads_enhanced_conversions: true,
                meta_pixel_id: "1417953532975544".to_string(),
                hotjar_id: "1234567".to_string(),
                adflow_tracker_enabled: true,
                consent_mode: "consent_mode_default_denied".to_string(),
                consent_wait_for_update_ms: 650,
                track_tel_clicks: true,
                tel_conversion_label: "AW-11124120638/tel".to_string(),
                global_floating_widget_html: r#"<div id="booking-widget">Book Tour</div>"#
                    .to_string(),
                global_floating_widget_consent: "necessary".to_string(),
                hash_query_route_rules:
                    r##"[{"hash_prefix":"#bus-winterweekend","action":"open_modal","target":"#booking-widget"}]"##
                        .to_string(),
                ..Default::default()
            },
            ..Default::default()
        };

        let html = render_base_layout("Home", &settings, "<p>Body</p>", None, None, None);
        assert!(html.contains("gtag('consent', 'default'"));
        assert!(html.contains("wait_for_update: 650"));
        assert!(html.contains("GTM-MQ3P922"));
        assert!(html.contains("https://www.googletagmanager.com/ns.html?id=GTM-MQ3P922"));
        assert!(html.contains("allow_enhanced_conversions:true"));
        assert!(html.contains("fbq('consent',"));
        assert!(html.contains("fbq('init', '1417953532975544')"));
        assert!(html.contains("go.adpagina.nl/tracker.js"));
        assert!(html.contains("window.dpAttribution"));
        assert!(html.contains("_gcl_aw"));
        assert!(html.contains("dp_attribution_ft"));
        assert!(html.contains("gtag('consent', 'update'"));
        assert!(html.contains("fbq('consent', c.marketing ? 'grant' : 'revoke')"));
        assert!(html.contains("tel_click"));
        assert!(html.contains(r#"<div id="booking-widget">Book Tour</div>"#));
        assert!(html.contains("dp-hash-query-router"));
        assert!(
            html.contains(r#"<script type="text/plain" data-cookie-category="analytics">(function(h,o,t,j,a,r)"#),
            "Hotjar must stay gated behind analytics consent when cookie banner is enabled"
        );
        assert!(html.contains("event: 'cookie_consent_update'"));
        assert!(html.contains("ad_user_data: c.marketing ? 'granted' : 'denied'"));
        assert!(html.contains("transport_type: 'beacon'"));
        assert!(html.contains("window.daypressTrack(evName, true)"));
        assert!(html.contains("window.fbq('trackCustom'"));
        assert!(!html.contains("/__daypress_event"));
        let click_fbq = html
            .find("window.fbq('track', 'Contact'")
            .expect("click fbq");
        let click_dp = html
            .find("window.daypressTrack(evName, true)")
            .expect("click dp");
        let click_conv = html
            .find("window.gtag('event', 'conversion', convParams)")
            .expect("click conv");
        assert!(
            click_fbq < click_conv && click_dp < click_conv,
            "click fbq and daypressTrack must execute before gtag conversion event_callback"
        );
    }

    #[test]
    fn test_custom_fonts_injected_before_daystudio_kit_css() {
        let settings = DaypressSettingsResponse {
            daystudio_kit_css: ":root { --dp-test: 1; }".to_string(),
            ..Default::default()
        };
        let html = render_base_layout("Home", &settings, "<p>Hi</p>", None, None, None);
        let fonts = vec![
            CustomFontFace {
                family: "Cormorant Garamond".to_string(),
                weight: "500".to_string(),
                style: "normal".to_string(),
                url: "/wp-content/uploads/fonts/cormorant.woff2".to_string(),
                format: "woff2".to_string(),
            },
            CustomFontFace {
                family: "Evil".to_string(),
                weight: "400".to_string(),
                style: "normal".to_string(),
                url: "javascript:alert(1)".to_string(),
                format: "woff2".to_string(),
            },
        ];
        let out = inject_custom_fonts_into_head(html, &fonts);
        let font_pos = out
            .find(r#"<style id="daypress-custom-fonts">"#)
            .expect("custom fonts style");
        let kit_pos = out
            .find(r#"<style id="daystudio-kit-css">"#)
            .expect("kit css style");
        assert!(
            font_pos < kit_pos,
            "Custom fonts must precede daystudio-kit-css"
        );
        assert!(out.contains("Cormorant Garamond"));
        assert!(!out.contains("javascript:alert"));
    }

    #[test]
    fn test_404_page_emits_noindex_and_omits_canonical_and_og_url() {
        let settings = DaypressSettingsResponse {
            title: "Example Brand".to_string(),
            url: "https://example.nl".to_string(),
            blog_public: true,
            ..Default::default()
        };
        let html_404 =
            crate::templates::public::archives::render_not_found_page(&settings, None, None);
        assert!(
            html_404.contains(r#"<meta name="robots" content="noindex, follow" />"#),
            "404 page must emit noindex robots meta"
        );
        assert!(
            !html_404.contains(r#"<link rel="canonical""#),
            "404 page must not emit canonical pointing to homepage"
        );
        assert!(
            !html_404.contains(r#"<meta property="og:url""#),
            "404 page must not emit og:url pointing to homepage"
        );

        let post = DaypressPostResponse {
            id: 42,
            slug: "over-ons".to_string(),
            post_type: "page".to_string(),
            status: "publish".to_string(),
            link: "https://example.nl/over-ons/".to_string(),
            featured_image_url: Some("/uploads/team.webp".to_string()),
            ..Default::default()
        };
        let html_page = render_base_layout(
            "Over ons",
            &settings,
            "<p>Hallo</p>",
            None,
            Some(&post),
            None,
        );
        assert!(html_page.contains(r#"<meta name="robots" content="index, follow" />"#));
        assert!(
            html_page.contains(r#"<link rel="canonical" href="https://example.nl/over-ons/" />"#)
        );
        assert!(html_page
            .contains(r#"<meta property="og:url" content="https://example.nl/over-ons/" />"#));
        assert!(html_page.contains(
            r#"<meta property="og:image" content="https://example.nl/uploads/team.webp" />"#
        ));
        assert!(
            !html_page.contains("dp-motion-runtime"),
            "Ordinary pages without motion hooks must not load motion runtime"
        );
    }

    #[test]
    fn page_scoped_css_scripts_and_conditional_motion_runtime_render_cleanly() {
        let settings = DaypressSettingsResponse {
            title: "Daypress".to_string(),
            url: "https://daypress.dev".to_string(),
            blog_public: true,
            ..Default::default()
        };
        let post = DaypressPostResponse {
            id: 7,
            slug: "launch".to_string(),
            post_type: "page".to_string(),
            status: "publish".to_string(),
            link: "https://daypress.dev/launch/".to_string(),
            meta: serde_json::json!({
                "_daypress_page_css": ".hero { color: var(--ink); }",
                "_daypress_page_scripts": "<script>window.__dpReady = true;</script>"
            }),
            ..Default::default()
        };
        let html = render_base_layout(
            "Launch",
            &settings,
            r#"<section data-dp-scroll-slot="dawn" data-dp-scroll-progress="1"><h1 data-dp-enter="word-rise">Hello</h1></section>"#,
            None,
            Some(&post),
            None,
        );
        assert!(html.contains(r#"<style id="dp-page-css">"#));
        assert!(html.contains(".hero { color: var(--ink); }"));
        assert!(html.contains("<script>window.__dpReady = true;</script>"));
        assert!(html.contains(r#"<script id="dp-motion-runtime">"#));
    }
}
