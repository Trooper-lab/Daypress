use crate::render::sanitizer::escape_attr;
use crate::url_utils::sanitize_safe_url;

/// Submit handler for AST `Form` nodes: hydrates attribution hidden inputs from
/// `window.dpAttribution`, reads `data-dp-form-config`, posts to FormStudio (multipart when a file
/// input is present, JSON otherwise, with repeated names such as checkbox groups joined by ", "),
/// fires configured conversion trackers (`dataLayer.push`, `gtag`, `fbq`, `afzLead`), handles
/// `prg_303` / `dp_lead` redirects, and reveals the form-scoped `.dp-form-status` line.
const FORM_SUBMIT_JS: &str = "event.preventDefault();var f=this,s=f.querySelector('.dp-form-status'),b=f.querySelector('[type=submit]'),cfg={};try{cfg=JSON.parse(f.getAttribute('data-dp-form-config')||'{}')||{};}catch(_){}var attr={};try{if(window.dpAttribution){attr=typeof window.dpAttribution.get==='function'?(window.dpAttribution.get()||{}):window.dpAttribution;}else{var ss=sessionStorage.getItem('dp_attribution');if(ss)attr=JSON.parse(ss)||{};}}catch(_){}var amap={utm_source:attr.utm_source||'',utm_medium:attr.utm_medium||'',utm_campaign:attr.utm_campaign||'',utm_term:attr.utm_term||'',utm_content:attr.utm_content||'',gclid:attr.gclid||'',wbraid:attr.wbraid||'',gbraid:attr.gbraid||'',fbclid:attr.fbclid||'',msclkid:attr.msclkid||'',ttclid:attr.ttclid||'',landing_url:attr.landing_url||attr.landing_page||window.location.href,source_url:attr.source_url||(window.location.pathname+window.location.search),referrer:attr.referrer||document.referrer||'',attribution_channel:attr.attribution_channel||attr.channel||''};Object.keys(amap).forEach(function(k){var v=amap[k];if(!v)return;var n='_'+k,inp=null;f.querySelectorAll('input[name]').forEach(function(el){if(el.name===n)inp=el;});if(!inp){inp=document.createElement('input');inp.type='hidden';inp.name=n;f.appendChild(inp);}if(!inp.value)inp.value=String(v);});var fd=new FormData(f),hasFile=!!f.querySelector('input[type=file]'),o={};fd.forEach(function(v,k){o[k]=Object.prototype.hasOwnProperty.call(o,k)?o[k]+', '+v:v;});var reqInit=hasFile?{method:'POST',headers:{'Accept':'application/json'},body:fd}:{method:'POST',headers:{'Content-Type':'application/json','Accept':'application/json'},body:JSON.stringify(o)};if(b)b.disabled=true;fetch(f.action,reqInit).then(function(r){return r.json().then(function(j){return {ok:r.ok,j:j};}).catch(function(){return {ok:r.ok,j:{}};});}).catch(function(){return {ok:false,j:{}};}) .then(function(res){if(b)b.disabled=false;var j=res.j||{};var okMsg=j.message||(s&&s.getAttribute('data-success-msg'))||'Thank you! Your message has been sent.';if(s){s.hidden=false;s.style.display='';s.textContent=res.ok?okMsg:(j.message||'Submission failed.');}if(res.ok){var fid=f.getAttribute('data-form-id')||'';var txId=j.dp_lead?String(j.dp_lead):(j.entry_id?('dp_entry_'+String(j.entry_id)):('dp_'+String(Date.now())));var evName=j.conversion_event||cfg.conversion_event_name||'generate_lead';var sendTo=j.gtag_send_to||cfg.gtag_send_to||'';var fbqEv=j.fbq_event_name||cfg.fbq_event_name||'';var afzLbl=j.adflow_lead_label||cfg.adflow_lead_label||'';var redir=j.redirect_url||cfg.redirect_url||(s&&s.getAttribute('data-redirect-url'))||'';var safeRedir=(redir&&(/^\\/(?!\\/)/.test(redir)||/^https?:\\/\\//i.test(redir)))?redir:'';if(safeRedir){if(j.dp_lead&&redir.indexOf('dp_lead=')===-1){safeRedir+=(safeRedir.indexOf('?')===-1?'?':'&')+'dp_lead='+encodeURIComponent(j.dp_lead);}}var redirPath='';if(safeRedir){try{redirPath=new URL(safeRedir,window.location.origin).pathname.replace(/\\/+$/,'');}catch(_){redirPath=safeRedir.split('?')[0].split('#')[0].replace(/\\/+$/,'');}}try{sessionStorage.setItem('dp_conv_fired_'+txId,'1');sessionStorage.setItem('dp_last_conv_tx',txId);sessionStorage.setItem('dp_last_conv_redir',redirPath);}catch(_){}if(j.dp_lead){try{sessionStorage.setItem('form_submitted',String(j.dp_lead));}catch(_){}}var didRedir=false;var doRedir=function(){if(!safeRedir||didRedir)return;didRedir=true;window.location.href=safeRedir;};var schedRedir=function(){if(!safeRedir||didRedir)return;setTimeout(doRedir,180);};if(evName){window.dataLayer=window.dataLayer||[];window.dataLayer.push({event:evName,form_id:fid,entry_id:j.entry_id||'',transaction_id:txId,dp_lead:j.dp_lead||'',lead_score:j.lead_score});}if(cfg.enhanced_conversions&&typeof window.gtag==='function'){var ud={};var rawEm=o.email||o.your_email||o.e_mail||o.contact_email||'';if(rawEm)ud.email=String(rawEm).trim().toLowerCase();var rawPh=o.phone||o.telefoon||o.phone_number||o.telefoonnummer||o.mobiel||o.tel||'';if(rawPh){var pStr=(o.country_code&&String(rawPh).trim().charAt(0)!=='+')?(String(o.country_code).trim()+String(rawPh).trim()):String(rawPh).trim();var pCl=pStr.replace(/[^\\d+]/g,'');if(pCl.indexOf('00')===0)pCl='+'+pCl.slice(2);pCl=pCl.replace(/^\\+(31|32|33|44|49)0/,'+$1');if(pCl.charAt(0)!=='+'){if(pCl.charAt(0)==='0'&&pCl.slice(9))pCl='+31'+pCl.slice(1);else if(pCl.indexOf('31')===0&&pCl.length===11)pCl='+'+pCl;else if(/^[1-9]\\d{8}$/.test(pCl))pCl='+31'+pCl;else if(pCl.length===8)pCl='+316'+pCl;}if(pCl.charAt(0)==='+'&&pCl.slice(9))ud.phone_number=pCl;}var fn=String(o.first_name||o.voornaam||'').trim(),ln=String(o.last_name||o.achternaam||'').trim();if(!fn&&!ln){var fullN=String(o.name||o.naam||o.your_name||o.full_name||'').trim();if(fullN){var np=fullN.split(/\\s+/).filter(Boolean);fn=np[0]||'';ln=np.slice(1).join(' ');}}var pc=String(o.postcode||o.postal_code||'').trim(),ct=String(o.city||o.plaats||'').trim();if(fn||ln||pc||ct){ud.address={country:'NL'};if(fn)ud.address.first_name=fn;if(ln)ud.address.last_name=ln;if(pc)ud.address.postal_code=pc;if(ct)ud.address.city=ct;}if(ud.email||ud.phone_number||ud.address)window.gtag('set','user_data',ud);}if(fbqEv&&typeof window.fbq==='function'){String(fbqEv).split(',').forEach(function(part,idx){var tok=part.trim();if(!tok)return;var eid=idx===0?txId:(txId+'_'+tok.replace(/[^a-zA-Z0-9_-]/g,''));if(tok.indexOf('custom:')===0){var cn=tok.slice(7).trim();if(cn)window.fbq('trackCustom',cn,{content_name:evName,currency:'EUR',value:1.0},{eventID:eid});}else{window.fbq('track',tok,{content_name:evName,currency:'EUR',value:1.0},{eventID:eid});}});}if(afzLbl&&typeof window.afzLead==='function'){window.afzLead(afzLbl,o);}try{window.dispatchEvent(new CustomEvent('daypress:form:success',{detail:{form_id:fid,entry_id:j.entry_id||null,transaction_id:txId,conversion_event:evName,payload:j,data:o}}));}catch(_){}if(typeof window.gtag==='function'){var isAds=!!(sendTo&&(/^AW-/i.test(sendTo)||sendTo.indexOf('/')!==-1));if(evName){var evCfg={transaction_id:txId,value:1.0,currency:'EUR',form_id:String(fid),transport_type:'beacon'};if(sendTo&&!isAds){evCfg.send_to=sendTo;if(safeRedir)evCfg.event_callback=schedRedir;}window.gtag('event',evName,evCfg);}if(isAds){var cc={send_to:sendTo,value:1.0,currency:'EUR',transaction_id:txId,transport_type:'beacon'};if(safeRedir)cc.event_callback=schedRedir;window.gtag('event','conversion',cc);}}f.reset();if(safeRedir){setTimeout(doRedir,650);}}});return false;";

pub(crate) fn render_form_html(
    node_id: &str,
    form_id: i64,
    title: Option<&str>,
    button_text: Option<&str>,
    endpoint: Option<&str>,
    style_attr: &str,
    inner_html: &str,
) -> String {
    render_form_html_with_classes(
        node_id,
        form_id,
        title,
        button_text,
        endpoint,
        style_attr,
        inner_html,
        None,
    )
}

/// Same as [`render_form_html`], adding the node's own classes when the form renders its child
/// blocks (an imported design's form markup). Placeholder forms keep the exact
/// `class="dp-form"` the server hydrates with the FormStudio form.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_form_html_with_classes(
    node_id: &str,
    form_id: i64,
    title: Option<&str>,
    button_text: Option<&str>,
    endpoint: Option<&str>,
    style_attr: &str,
    inner_html: &str,
    extra_cls: Option<&str>,
) -> String {
    let action = sanitize_safe_url(
        &endpoint
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("/wp-json/daypress/v1/forms/{}/submit", form_id)),
    );

    let title_html = title
        .filter(|t| !t.trim().is_empty())
        .map(|t| format!("<h3 class=\"dp-form-title\">{}</h3>\n", escape_attr(t)))
        .unwrap_or_default();

    let btn_label = button_text
        .filter(|b| !b.trim().is_empty())
        .unwrap_or("Send Message");

    let has_children = !inner_html.trim().is_empty();
    let fields_html = if !has_children {
        format!(
            "<div class=\"dp-form-fields\">\n<input type=\"text\" name=\"name\" class=\"dp-input\" placeholder=\"Your Name\" required />\n<input type=\"email\" name=\"email\" class=\"dp-input\" placeholder=\"Email Address\" required />\n<textarea name=\"message\" class=\"dp-textarea\" rows=\"4\" placeholder=\"Your Message\" required></textarea>\n<button type=\"submit\" class=\"dp-button dp-form-submit\">{}</button>\n</div>\n<div class=\"dp-form-status\" aria-live=\"polite\"></div>",
            escape_attr(btn_label)
        )
    } else if inner_html.contains("dp-form-status") {
        inner_html.to_string()
    } else {
        format!(
            "{}\n<div class=\"dp-form-status\" role=\"status\" aria-live=\"polite\" hidden></div>",
            inner_html
        )
    };

    // Forms that render their own field blocks get `dp-form-markup`, so the server never mistakes
    // them for a placeholder form to hydrate.
    let class_attr = if has_children {
        match extra_cls.map(str::trim).filter(|c| !c.is_empty()) {
            Some(extra) => format!("dp-form dp-form-markup {}", escape_attr(extra)),
            None => "dp-form dp-form-markup".to_string(),
        }
    } else {
        "dp-form".to_string()
    };

    format!(
        "<form id=\"{}\" class=\"{}\" data-form-id=\"{}\" data-dp-form=\"1\" method=\"POST\" action=\"{}\" onsubmit=\"{}\"{}>\n{}<input type=\"text\" name=\"_np_hp\" style=\"display:none\" tabindex=\"-1\" autocomplete=\"off\" />\n{}\n</form>",
        escape_attr(node_id),
        class_attr,
        form_id,
        escape_attr(&action),
        FORM_SUBMIT_JS,
        style_attr,
        title_html,
        fields_html
    )
}

pub(crate) fn render_search_form_html(
    node_id: &str,
    placeholder: &str,
    button_text: &str,
    endpoint: &str,
    style_attr: &str,
) -> String {
    let raw_action = if endpoint.trim().is_empty() {
        "/"
    } else {
        endpoint.trim()
    };
    let action = sanitize_safe_url(raw_action);
    format!(
        "<form id=\"{}\" class=\"dp-search-form\" method=\"GET\" action=\"{}\"{}>\n<div class=\"dp-search-input-wrap\">\n<input type=\"search\" name=\"s\" class=\"dp-search-input\" placeholder=\"{}\" required />\n<button type=\"submit\" class=\"dp-search-btn\">{}</button>\n</div>\n</form>",
        escape_attr(node_id),
        escape_attr(&action),
        style_attr,
        escape_attr(placeholder),
        escape_attr(button_text),
    )
}

pub(crate) fn render_login_form_html(
    node_id: &str,
    label_user: &str,
    label_pass: &str,
    redirect_url: &str,
    remember_me: bool,
    style_attr: &str,
) -> String {
    let rem_html = if remember_me {
        "<label class=\"dp-login-remember\"><input type=\"checkbox\" name=\"rememberme\" value=\"forever\" /> Remember Me</label>\n"
    } else {
        ""
    };
    let safe_redirect = {
        let candidate = sanitize_safe_url(redirect_url);
        if candidate.starts_with("//") {
            "/".to_string()
        } else {
            candidate
        }
    };
    format!(
        "<form id=\"{}\" class=\"dp-login-form\" method=\"POST\" action=\"/login\"{}>\n<div class=\"dp-form-field\">\n<label>{}</label>\n<input type=\"text\" name=\"log\" class=\"dp-input\" required autocomplete=\"username\" />\n</div>\n<div class=\"dp-form-field\">\n<label>{}</label>\n<input type=\"password\" name=\"pwd\" class=\"dp-input\" required autocomplete=\"current-password\" />\n</div>\n{}<input type=\"hidden\" name=\"redirect_to\" value=\"{}\" />\n<button type=\"submit\" class=\"dp-button dp-login-btn\">Log In</button>\n</form>",
        escape_attr(node_id),
        style_attr,
        escape_attr(label_user),
        escape_attr(label_pass),
        rem_html,
        escape_attr(&safe_redirect)
    )
}

#[cfg(test)]
mod tests {
    use crate::schema::{DaypressNode, NodeKind, StyleProperties};

    fn form_node(children: Vec<DaypressNode>, classes: Option<&str>) -> DaypressNode {
        DaypressNode {
            id: "f1".into(),
            kind: NodeKind::Form {
                form_id: 7,
                title: None,
                button_text: Some("Verstuur".into()),
                endpoint: None,
            },
            styles: StyleProperties {
                css_classes: classes.map(String::from),
                ..Default::default()
            },
            children,
        }
    }

    fn submit_button() -> DaypressNode {
        DaypressNode {
            id: "b1".into(),
            kind: NodeKind::Button {
                text: "Verstuur".into(),
                url: String::new(),
                target: "submit".into(),
            },
            styles: StyleProperties {
                html_tag: Some("button".into()),
                css_classes: Some("btn".into()),
                ..Default::default()
            },
            children: Vec::new(),
        }
    }

    #[test]
    fn form_with_design_markup_keeps_classes_and_gets_a_status_line() {
        let html = crate::render_node_to_html(&form_node(vec![submit_button()], Some("js-form")));
        assert!(
            html.contains(r#"class="dp-form dp-form-markup js-form" data-form-id="7""#),
            "{html}"
        );
        assert!(html.contains(r#"action="/wp-json/daypress/v1/forms/7/submit""#));
        assert!(html
            .contains(r#"<button type="submit" class="dp-button btn" id="b1">Verstuur</button>"#));
        assert!(html.contains(
            r#"<div class="dp-form-status" role="status" aria-live="polite" hidden></div>"#
        ));
        // Repeated names (checkbox groups) are joined instead of keeping only the last value.
        assert!(html.contains("hasOwnProperty.call(o,k)?o[k]+', '+v:v"));
        assert!(!html.contains("Object.fromEntries"));
    }

    #[test]
    fn placeholder_form_keeps_the_hydration_markup() {
        let html = crate::render_node_to_html(&form_node(Vec::new(), Some("js-form")));
        assert!(
            html.contains(r#"class="dp-form" data-form-id="7""#),
            "{html}"
        );
        assert!(html.contains(r#"<div class="dp-form-fields">"#));
    }

    #[test]
    fn plain_buttons_stay_type_button() {
        let mut b = submit_button();
        b.kind = NodeKind::Button {
            text: "Menu".into(),
            url: String::new(),
            target: "_self".into(),
        };
        assert!(crate::render_node_to_html(&b).starts_with(r#"<button type="button""#));
    }

    #[test]
    fn form_submit_js_hydrates_attribution_supports_config_and_is_form_scoped() {
        let html = crate::render_node_to_html(&form_node(vec![submit_button()], Some("js-form")));
        assert!(html.contains("data-dp-form=\"1\""), "{html}");
        assert!(html.contains("window.dpAttribution"), "{html}");
        assert!(html.contains("data-dp-form-config"), "{html}");
        assert!(html.contains("dataLayer.push"), "{html}");
        assert!(html.contains("window.gtag"), "{html}");
        assert!(html.contains("window.fbq"), "{html}");
        assert!(html.contains("window.afzLead"), "{html}");
        assert!(
            html.contains("if(j.dp_lead&&redir.indexOf('dp_lead=')===-1)"),
            "{html}"
        );
        assert!(!html.contains("rMode==='prg_303'"), "{html}");
        assert!(html.contains("dp_lead="), "{html}");
        assert!(html.contains("attribution_channel"), "{html}");
        assert!(html.contains("landing_url"), "{html}");
        assert!(!html.contains("document.getElementById"), "{html}");
        // Ensure inline onsubmit attribute never contains raw HTML delimiters that break regex tag matching.
        assert!(!super::FORM_SUBMIT_JS.contains('>'));
        assert!(!super::FORM_SUBMIT_JS.contains('<'));
        assert!(!super::FORM_SUBMIT_JS.contains('"'));
        assert!(super::FORM_SUBMIT_JS.contains("transport_type:'beacon'"));
        assert!(super::FORM_SUBMIT_JS.contains("user_data"));
        assert!(super::FORM_SUBMIT_JS.contains("trackCustom"));
        assert!(super::FORM_SUBMIT_JS.contains("daypress:form:success"));
        assert!(super::FORM_SUBMIT_JS.contains("dp_last_conv_redir"));
        assert!(super::FORM_SUBMIT_JS.contains("isAds"));
        // Verify Meta fbq & AdFlow run BEFORE gtag conversion event_callback so fast callbacks never abort beacons.
        let fbq_pos = super::FORM_SUBMIT_JS
            .find("window.fbq('track'")
            .expect("fbq track");
        let afz_pos = super::FORM_SUBMIT_JS
            .find("window.afzLead")
            .expect("afzLead");
        let conv_pos = super::FORM_SUBMIT_JS
            .find("window.gtag('event','conversion'")
            .expect("gtag conversion");
        assert!(
            fbq_pos < conv_pos,
            "fbq must execute before gtag conversion callback"
        );
        assert!(
            afz_pos < conv_pos,
            "afzLead must execute before gtag conversion callback"
        );
    }
}
