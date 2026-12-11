use super::RenderArgs;
use crate::render::sanitizer::{escape_attr, sanitize_editor_html, with_extra_classes};
use crate::schema::NodeKind;
use crate::url_utils::{
    sanitize_css_class_token, sanitize_css_value, sanitize_media_url, sanitize_safe_url,
    sanitize_untrusted_html,
};

fn escape_js_string(raw: &str) -> String {
    serde_json::to_string(raw)
        .unwrap_or_else(|_| "\"\"".to_string())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('/', "\\/")
}

pub(crate) fn render_content(args: &RenderArgs) -> Option<String> {
    let RenderArgs {
        node,
        extra_cls,
        style_attr,
        ..
    } = *args;

    match &node.kind {
        NodeKind::IconBox {
            icon,
            title,
            description,
            link,
        } => {
            let align_justify = match node.styles.text_align.as_deref() {
                Some("center") => "center",
                Some("right") => "flex-end",
                _ => "flex-start",
            };
            let desc_html = if description.trim().is_empty() {
                String::new()
            } else {
                format!(
                    "\n<div class=\"dp-iconbox-desc\">{}</div>",
                    sanitize_untrusted_html(description)
                )
            };
            let inner = format!(
                "<div class=\"dp-iconbox-icon\" style=\"justify-content: {};\"><i class=\"{}\"></i></div>\n<h3 class=\"dp-iconbox-title\">{}</h3>{}",
                align_justify,
                escape_attr(icon),
                sanitize_untrusted_html(title),
                desc_html
            );
            Some(
                if let Some(href) = link.as_ref().filter(|s| !s.is_empty()) {
                    format!(
                        "<a id=\"{}\" href=\"{}\" class=\"dp-iconbox\"{}>\n{}\n</a>",
                        escape_attr(&node.id),
                        escape_attr(&sanitize_safe_url(href)),
                        style_attr,
                        inner
                    )
                } else {
                    format!(
                        "<div id=\"{}\" class=\"dp-iconbox\"{}>\n{}\n</div>",
                        escape_attr(&node.id),
                        style_attr,
                        inner
                    )
                },
            )
        }
        NodeKind::ImageBox {
            image_url,
            title,
            description,
            link,
        } => {
            let desc_html = if description.trim().is_empty() {
                String::new()
            } else {
                format!(
                    "\n<div class=\"dp-imagebox-desc\">{}</div>",
                    sanitize_untrusted_html(description)
                )
            };
            let inner = format!(
                "<div class=\"dp-imagebox-img\"><img src=\"{}\" alt=\"{}\" loading=\"lazy\" /></div>\n<h3 class=\"dp-imagebox-title\">{}</h3>{}",
                escape_attr(&sanitize_media_url(image_url)),
                escape_attr(title),
                sanitize_untrusted_html(title),
                desc_html
            );
            Some(
                if let Some(href) = link.as_ref().filter(|s| !s.is_empty()) {
                    format!(
                        "<a id=\"{}\" href=\"{}\" class=\"dp-imagebox\"{}>\n{}\n</a>",
                        escape_attr(&node.id),
                        escape_attr(&sanitize_safe_url(href)),
                        style_attr,
                        inner
                    )
                } else {
                    format!(
                        "<div id=\"{}\" class=\"dp-imagebox\"{}>\n{}\n</div>",
                        escape_attr(&node.id),
                        style_attr,
                        inner
                    )
                },
            )
        }
        NodeKind::IconList { items } => {
            let mut list_html = String::new();
            for item in items {
                let safe_item_text = sanitize_untrusted_html(&item.text);
                let text_part = if let Some(href) = item.link.as_ref().filter(|s| !s.is_empty()) {
                    format!(
                        "<a href=\"{}\">{}</a>",
                        escape_attr(&sanitize_safe_url(href)),
                        safe_item_text
                    )
                } else {
                    safe_item_text
                };
                if item.icon.trim().is_empty() {
                    list_html.push_str(&format!(
                        "<li class=\"dp-iconlist-item\"><span>{}</span></li>\n",
                        text_part
                    ));
                } else {
                    list_html.push_str(&format!(
                        "<li class=\"dp-iconlist-item\"><i class=\"{}\"></i><span>{}</span></li>\n",
                        escape_attr(&item.icon),
                        text_part
                    ));
                }
            }
            let cls = with_extra_classes("dp-iconlist", extra_cls);
            Some(format!(
                "<ul id=\"{}\" class=\"{}\"{}>\n{}</ul>",
                escape_attr(&node.id),
                escape_attr(&cls),
                style_attr,
                list_html
            ))
        }
        NodeKind::CustomHtml { raw } => {
            let cleaned = sanitize_editor_html(raw);
            let needs_target =
                !style_attr.is_empty() || extra_cls.is_some() || node.styles.has_scoped_rules();
            Some(if !needs_target {
                cleaned
            } else if let Some(injected) =
                super::inject::inject_root_attrs(&cleaned, &node.id, extra_cls, args.css)
            {
                injected
            } else {
                let cls = with_extra_classes("dp-custom-widget", extra_cls);
                format!(
                    "<div id=\"{}\" class=\"{}\"{}>{}</div>",
                    escape_attr(&node.id),
                    escape_attr(&cls),
                    style_attr,
                    cleaned
                )
            })
        }
        NodeKind::ShortcodeFallback {
            tag,
            attributes: _,
            content,
        } => Some(format!(
            "<div id=\"{}\" class=\"dp-shortcode-fallback\" data-shortcode=\"{}\"{}>\n{}\n</div>",
            escape_attr(&node.id),
            escape_attr(tag),
            style_attr,
            sanitize_untrusted_html(content)
        )),
        NodeKind::ExternalEmbed {
            embed_type,
            src,
            trigger_hash,
            trigger_query,
            consent_category,
            lazy_load,
            decorate_attribution,
            event_bridge_json,
            aspect_ratio,
            height_px,
            fallback_html,
        } => {
            let norm_type = match embed_type.trim().to_ascii_lowercase().as_str() {
                "modal_drawer" => "modal_drawer",
                "floating_widget" => "floating_widget",
                "script_widget" => "script_widget",
                _ => "iframe",
            };
            let norm_consent = match consent_category.trim().to_ascii_lowercase().as_str() {
                "analytics" => "analytics",
                "marketing" => "marketing",
                _ => "necessary",
            };
            let checked_src = sanitize_media_url(src);
            let lower_src = checked_src.to_ascii_lowercase();
            let safe_src = if checked_src.is_empty()
                || lower_src.starts_with("data:")
                || lower_src.starts_with("mailto:")
                || lower_src.starts_with("tel:")
            {
                String::new()
            } else {
                checked_src
            };
            let cleaned_fallback = sanitize_editor_html(&sanitize_untrusted_html(fallback_html));
            let trig_hash_str = trigger_hash.as_deref().map(str::trim).unwrap_or("");
            let trig_query_str = trigger_query.as_deref().map(str::trim).unwrap_or("");

            let mut frame_style = String::from("width: 100%; border: 0;");
            if let Some(ar) = aspect_ratio
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let safe_ar = sanitize_css_value(ar);
                if !safe_ar.is_empty() {
                    frame_style.push_str(&format!(" aspect-ratio: {};", safe_ar));
                }
            }
            if let Some(h) = height_px {
                frame_style.push_str(&format!(" height: {}px;", h));
            } else if aspect_ratio
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
            {
                frame_style.push_str(" min-height: 480px;");
            }

            let loading_attr = if *lazy_load { " loading=\"lazy\"" } else { "" };
            let src_attr =
                if !safe_src.is_empty() && norm_consent == "necessary" && norm_type == "iframe" {
                    format!(" src=\"{}\"", escape_attr(&safe_src))
                } else {
                    String::new()
                };
            let data_src_attr = if safe_src.is_empty() {
                String::new()
            } else {
                format!(" data-src=\"{}\"", escape_attr(&safe_src))
            };

            let fallback_block = if cleaned_fallback.trim().is_empty() {
                String::new()
            } else if safe_src.is_empty() || norm_type == "script_widget" {
                format!(
                    "<div class=\"dp-embed-fallback\">{}</div>",
                    cleaned_fallback
                )
            } else {
                format!(
                    "<div class=\"dp-embed-fallback\" hidden>{}</div>",
                    cleaned_fallback
                )
            };

            let body_html = match norm_type {
                "modal_drawer" => format!(
                    "<div class=\"dp-embed-drawer\" style=\"display:none;position:fixed;inset:0;z-index:9999;background:rgba(0,0,0,0.6);\" hidden>\n<div class=\"dp-embed-drawer-panel\" style=\"position:relative;max-width:720px;width:92%;margin:4vh auto;background:#fff;border-radius:12px;overflow:hidden;padding:16px;\">\n<button type=\"button\" class=\"dp-embed-close\" aria-label=\"Close\" style=\"position:absolute;top:10px;right:12px;z-index:2;\">&times;</button>\n<iframe class=\"dp-embed-frame\"{data_src_attr} style=\"{frame_style}\"{loading_attr} allow=\"payment *; fullscreen *; autoplay *\" allowfullscreen></iframe>\n{fallback_block}\n</div>\n</div>",
                    data_src_attr = data_src_attr,
                    frame_style = escape_attr(&frame_style),
                    loading_attr = loading_attr,
                    fallback_block = fallback_block,
                ),
                "floating_widget" => format!(
                    "<button type=\"button\" class=\"dp-embed-launcher\" aria-haspopup=\"dialog\">Open</button>\n<div class=\"dp-embed-drawer\" style=\"display:none;position:fixed;bottom:24px;right:24px;z-index:9999;max-width:440px;width:92%;background:#fff;border-radius:12px;box-shadow:0 20px 50px rgba(0,0,0,0.25);overflow:hidden;\" hidden>\n<button type=\"button\" class=\"dp-embed-close\" aria-label=\"Close\" style=\"position:absolute;top:8px;right:10px;z-index:2;\">&times;</button>\n<iframe class=\"dp-embed-frame\"{data_src_attr} style=\"{frame_style}\"{loading_attr} allow=\"payment *; fullscreen *; autoplay *\" allowfullscreen></iframe>\n{fallback_block}\n</div>",
                    data_src_attr = data_src_attr,
                    frame_style = escape_attr(&frame_style),
                    loading_attr = loading_attr,
                    fallback_block = fallback_block,
                ),
                "script_widget" => format!(
                    "<div class=\"dp-embed-script-slot\"{data_src_attr}></div>\n{fallback_block}",
                    data_src_attr = data_src_attr,
                    fallback_block = fallback_block,
                ),
                _ => {
                    if safe_src.is_empty() {
                        fallback_block
                    } else {
                        format!(
                            "<iframe class=\"dp-embed-frame\"{src_attr}{data_src_attr} style=\"{frame_style}\"{loading_attr} allow=\"payment *; fullscreen *; autoplay *\" allowfullscreen></iframe>\n{fallback_block}",
                            src_attr = src_attr,
                            data_src_attr = data_src_attr,
                            frame_style = escape_attr(&frame_style),
                            loading_attr = loading_attr,
                            fallback_block = fallback_block,
                        )
                    }
                }
            };

            let cls = with_extra_classes(
                &format!(
                    "dp-external-embed dp-embed-{}",
                    sanitize_css_class_token(norm_type)
                ),
                extra_cls,
            );
            let id_js = escape_js_string(&node.id);
            let bridge_script = format!(
                r##"<script>(function(){{var root=document.getElementById({id_js});if(!root)return;var type=root.getAttribute('data-dp-embed-type')||'iframe';var consentCat=root.getAttribute('data-consent-category')||'necessary';var deco=root.getAttribute('data-decorate-attribution')==='true';var rawHashes=(root.getAttribute('data-trigger-hash')||'').split(',').map(function(s){{return s.trim();}}).filter(Boolean);var rawQueries=(root.getAttribute('data-trigger-query')||'').split(',').map(function(s){{return s.trim();}}).filter(Boolean);var bridge={{}};try{{bridge=JSON.parse(root.getAttribute('data-event-bridge')||'{{}}')||{{}};}}catch(_){{}}function hasConsent(){{if(consentCat==='necessary')return true;try{{var raw=localStorage.getItem('daypress_cookie_consent')||'';if(!raw)return false;if(raw==='all'||raw==='accepted'||raw==='granted'||raw===consentCat)return true;var p=JSON.parse(raw);return !!(p&&(p[consentCat]===true||p.all===true));}}catch(_){{return false;}}}}function getAttrMap(){{if(window.dpAttribution&&typeof window.dpAttribution.get==='function')return window.dpAttribution.get()||{{}};var m={{}};try{{var ss=sessionStorage.getItem('dp_attribution');if(ss)Object.assign(m,JSON.parse(ss)||{{}});}}catch(_){{}}try{{var sp=new URLSearchParams(window.location.search);['utm_source','utm_medium','utm_campaign','utm_term','utm_content','gclid','wbraid','gbraid','fbclid','msclkid','ttclid'].forEach(function(k){{var v=sp.get(k);if(v)m[k]=v;}});}}catch(_){{}}return m;}}function decorateUrl(url){{if(!url||!deco)return url;try{{var u=new URL(url,window.location.origin);var attr=getAttrMap();['utm_source','utm_medium','utm_campaign','utm_term','utm_content','gclid','wbraid','gbraid','fbclid','msclkid','ttclid'].forEach(function(k){{var v=attr[k];if(v&&!u.searchParams.has(k))u.searchParams.set(k,String(v));}});return u.toString();}}catch(_){{return url;}}}}function fireBridge(evKey,detail){{var cfg=bridge[evKey]||(bridge['*']?bridge['*']:null);if(!cfg&&bridge.event)cfg=bridge;if(!cfg)return;var dlEv=cfg.dataLayer||cfg.event||(typeof cfg==='string'?cfg:'');if(dlEv){{window.dataLayer=window.dataLayer||[];window.dataLayer.push({{event:dlEv,embed_id:root.id,embed_trigger:evKey,detail:detail||null}});}}if(cfg.fbq&&typeof window.fbq==='function')window.fbq('track',cfg.fbq,{{content_name:evKey}});var bName=cfg.beacon||dlEv||evKey;if(bName&&navigator.sendBeacon)navigator.sendBeacon('/__daypress_event?name='+encodeURIComponent(bName));}}function loadEmbed(){{if(!hasConsent())return;var iframe=root.querySelector('iframe.dp-embed-frame');if(iframe){{var base=iframe.getAttribute('data-src')||iframe.getAttribute('src')||'';if(base){{var next=decorateUrl(base);if(iframe.getAttribute('src')!==next)iframe.setAttribute('src',next);}}}}var slot=root.querySelector('.dp-embed-script-slot');if(slot&&!slot.getAttribute('data-loaded')){{var sUrl=slot.getAttribute('data-src');if(sUrl){{slot.setAttribute('data-loaded','1');var sc=document.createElement('script');sc.src=decorateUrl(sUrl);sc.async=true;slot.appendChild(sc);}}}}}}function openEmbed(reason){{loadEmbed();var drawer=root.querySelector('.dp-embed-drawer');if(drawer){{drawer.hidden=false;drawer.style.display='';}}fireBridge(reason||'on_open',{{}});}}function closeEmbed(){{var drawer=root.querySelector('.dp-embed-drawer');if(drawer){{drawer.hidden=true;drawer.style.display='none';}}}}function normHash(h){{return h.charAt(0)==='#'?h:'#'+h;}}function checkTriggers(){{var curHash=window.location.hash||'';if(curHash&&rawHashes.some(function(h){{return normHash(h)===curHash;}})){{openEmbed('trigger_hash');return;}}try{{var sp=new URLSearchParams(window.location.search);if(rawQueries.some(function(q){{return sp.has(q);}})){{openEmbed('trigger_query');}}}}catch(_){{}}}}root.addEventListener('click',function(e){{var t=e.target;if(t&&t.closest&&t.closest('.dp-embed-launcher'))openEmbed('launcher');if(t&&t.closest&&t.closest('.dp-embed-close'))closeEmbed();}});if(rawHashes.length){{document.addEventListener('click',function(e){{var a=e.target&&e.target.closest?e.target.closest('a[href^="#"]'):null;if(!a)return;var href=a.getAttribute('href')||'';if(rawHashes.some(function(h){{return normHash(h)===href;}})){{e.preventDefault();openEmbed('trigger_hash');}}}});window.addEventListener('hashchange',checkTriggers);}}window.addEventListener('message',function(ev){{var iframe=root.querySelector('iframe.dp-embed-frame');var allowed=iframe&&ev.source===iframe.contentWindow;if(!allowed&&iframe){{try{{var u=new URL(iframe.getAttribute('data-src')||iframe.getAttribute('src')||'',window.location.origin);if(u.origin===ev.origin)allowed=true;}}catch(_){{}}}}if(!allowed)return;var d=ev.data;var evName=typeof d==='string'?d:(d&&(d.event||d.type||d.action))||'';if(evName==='close'||evName==='dp:close'){{closeEmbed();return;}}if(evName)fireBridge(evName,d);}});window.addEventListener('daypress:consent-updated',function(){{loadEmbed();}});if(type==='iframe'||type==='script_widget')loadEmbed();checkTriggers();}})();</script>"##,
                id_js = id_js
            );

            Some(format!(
                "<div id=\"{}\" class=\"{}\" data-dp-embed-type=\"{}\" data-trigger-hash=\"{}\" data-trigger-query=\"{}\" data-consent-category=\"{}\" data-lazy-load=\"{}\" data-decorate-attribution=\"{}\" data-event-bridge=\"{}\"{}>\n{}\n{}\n</div>",
                escape_attr(&node.id),
                escape_attr(&cls),
                escape_attr(norm_type),
                escape_attr(trig_hash_str),
                escape_attr(trig_query_str),
                escape_attr(norm_consent),
                lazy_load,
                decorate_attribution,
                escape_attr(event_bridge_json),
                style_attr,
                body_html,
                bridge_script
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::schema::{DaypressNode, NodeKind, StyleProperties};

    #[test]
    fn external_embed_renders_bridge_sanitizes_src_and_fallback_and_roundtrips_json() {
        let node = DaypressNode {
            id: "embed_booking".to_string(),
            kind: NodeKind::ExternalEmbed {
                embed_type: "modal_drawer".to_string(),
                src: "https://booking.example.com/reserve".to_string(),
                trigger_hash: Some("#reserveren,#cadeaubon".to_string()),
                trigger_query: Some("arrangement,serviceCode".to_string()),
                consent_category: "necessary".to_string(),
                lazy_load: true,
                decorate_attribution: true,
                event_bridge_json: r#"{"booking_complete":{"event":"purchase","fbq":"Purchase","beacon":"booking_complete"}}"#.to_string(),
                aspect_ratio: Some("16/9".to_string()),
                height_px: Some(640),
                fallback_html: r#"<p class="active-element" contenteditable="true" onclick="alert(1)">Reserveer online</p><script>evilFallback()</script><a href="javascript:alert(2)">Bad link</a>"#.to_string(),
            },
            styles: StyleProperties::default(),
            children: vec![],
        };

        // JSON roundtrip
        let json = serde_json::to_string(&node).expect("serialize ExternalEmbed");
        let parsed: DaypressNode = serde_json::from_str(&json).expect("deserialize ExternalEmbed");
        assert_eq!(parsed.kind, node.kind);

        // Render + SSR sanitization
        let html = crate::render_node_to_html(&node);
        let ssr = crate::render::sanitize_ssr_html(&html);
        assert!(
            ssr.contains(r#"data-dp-embed-type="modal_drawer""#),
            "{ssr}"
        );
        assert!(ssr.contains(r#"data-trigger-hash="#), "{ssr}");
        assert!(
            ssr.contains(r#"data-trigger-query="arrangement,serviceCode""#),
            "{ssr}"
        );
        assert!(
            ssr.contains(r#"data-consent-category="necessary""#),
            "{ssr}"
        );
        assert!(ssr.contains(r#"data-decorate-attribution="true""#), "{ssr}");
        assert!(ssr.contains(r#"data-event-bridge="#), "{ssr}");
        assert!(
            ssr.contains(r#"data-src="https://booking.example.com/reserve""#),
            "{ssr}"
        );
        assert!(ssr.contains("dpAttribution"), "{ssr}");
        assert!(ssr.contains("dataLayer.push"), "{ssr}");
        assert!(ssr.contains("fbq"), "{ssr}");
        assert!(ssr.contains("/__daypress_event?name="), "{ssr}");
        assert!(ssr.contains("Reserveer online"), "{ssr}");
        assert!(!ssr.contains("contenteditable"), "{ssr}");
        assert!(!ssr.contains("active-element"), "{ssr}");
        assert!(!ssr.contains("evilFallback"), "{ssr}");
        assert!(!ssr.contains("onclick"), "{ssr}");
        assert!(!ssr.contains("javascript:"), "{ssr}");

        // Dangerous javascript: URL is stripped
        let evil = DaypressNode {
            id: "embed_evil".to_string(),
            kind: NodeKind::ExternalEmbed {
                embed_type: "iframe".to_string(),
                src: "javascript:alert(1)".to_string(),
                trigger_hash: None,
                trigger_query: None,
                consent_category: "necessary".to_string(),
                lazy_load: true,
                decorate_attribution: false,
                event_bridge_json: String::new(),
                aspect_ratio: None,
                height_px: None,
                fallback_html: "<p>Fallback only</p>".to_string(),
            },
            styles: StyleProperties::default(),
            children: vec![],
        };
        let evil_html = crate::render_node_to_html(&evil);
        assert!(!evil_html.contains("javascript:"), "{evil_html}");
        assert!(!evil_html.contains("<iframe"), "{evil_html}");
        assert!(evil_html.contains("Fallback only"), "{evil_html}");
    }
}
