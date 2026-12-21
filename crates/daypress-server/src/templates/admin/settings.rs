use super::layout::render_admin_shell;
use crate::models::{
    DaypressCategoryResponse, DaypressPostResponse, DaypressSettingsResponse, DiscussionSettings,
    MediaSettings, PermalinkSettings, PrivacySettings, ReadingSettings, WritingSettings,
};
use crate::templates::utils::escape_html;

pub fn render_settings_view(settings: &DaypressSettingsResponse) -> String {
    let tz_val = if settings.timezone.trim().is_empty() {
        "UTC"
    } else {
        settings.timezone.trim()
    };
    let tz_presets: &[(&str, &[(&str, &str)])] = &[
        (
            "UTC & Manual Offsets",
            &[
                ("UTC", "UTC (Coordinated Universal Time)"),
                ("UTC-12:00", "UTC-12:00"),
                ("UTC-08:00", "UTC-08:00"),
                ("UTC-07:00", "UTC-07:00"),
                ("UTC-06:00", "UTC-06:00"),
                ("UTC-05:00", "UTC-05:00"),
                ("UTC-04:00", "UTC-04:00"),
                ("UTC-03:00", "UTC-03:00"),
                ("UTC+01:00", "UTC+01:00"),
                ("UTC+02:00", "UTC+02:00"),
                ("UTC+03:00", "UTC+03:00"),
                ("UTC+05:30", "UTC+05:30"),
                ("UTC+08:00", "UTC+08:00"),
                ("UTC+09:00", "UTC+09:00"),
                ("UTC+10:00", "UTC+10:00"),
                ("UTC+12:00", "UTC+12:00"),
            ],
        ),
        (
            "Europe",
            &[
                ("Europe/Amsterdam", "Europe/Amsterdam"),
                ("Europe/Berlin", "Europe/Berlin"),
                ("Europe/Brussels", "Europe/Brussels"),
                ("Europe/London", "Europe/London"),
                ("Europe/Madrid", "Europe/Madrid"),
                ("Europe/Paris", "Europe/Paris"),
                ("Europe/Rome", "Europe/Rome"),
                ("Europe/Stockholm", "Europe/Stockholm"),
                ("Europe/Vienna", "Europe/Vienna"),
                ("Europe/Warsaw", "Europe/Warsaw"),
                ("Europe/Zurich", "Europe/Zurich"),
                ("Europe/Athens", "Europe/Athens"),
                ("Europe/Helsinki", "Europe/Helsinki"),
                ("Europe/Istanbul", "Europe/Istanbul"),
            ],
        ),
        (
            "America",
            &[
                ("America/New_York", "America/New_York (Eastern)"),
                ("America/Chicago", "America/Chicago (Central)"),
                ("America/Denver", "America/Denver (Mountain)"),
                ("America/Los_Angeles", "America/Los_Angeles (Pacific)"),
                ("America/Phoenix", "America/Phoenix"),
                ("America/Toronto", "America/Toronto"),
                ("America/Vancouver", "America/Vancouver"),
                ("America/Mexico_City", "America/Mexico_City"),
                ("America/Sao_Paulo", "America/Sao_Paulo"),
                ("America/Buenos_Aires", "America/Buenos_Aires"),
            ],
        ),
        (
            "Asia & Pacific",
            &[
                ("Asia/Dubai", "Asia/Dubai"),
                ("Asia/Kolkata", "Asia/Kolkata"),
                ("Asia/Bangkok", "Asia/Bangkok"),
                ("Asia/Singapore", "Asia/Singapore"),
                ("Asia/Shanghai", "Asia/Shanghai"),
                ("Asia/Hong_Kong", "Asia/Hong_Kong"),
                ("Asia/Tokyo", "Asia/Tokyo"),
                ("Asia/Seoul", "Asia/Seoul"),
                ("Australia/Sydney", "Australia/Sydney"),
                ("Australia/Melbourne", "Australia/Melbourne"),
                ("Australia/Perth", "Australia/Perth"),
                ("Pacific/Auckland", "Pacific/Auckland"),
            ],
        ),
    ];
    let mut tz_options = String::new();
    let mut matched_tz = false;
    for (group_label, items) in tz_presets {
        tz_options.push_str(&format!(r#"<optgroup label="{}">"#, group_label));
        for (val, label) in *items {
            let sel = if val.eq_ignore_ascii_case(tz_val) {
                matched_tz = true;
                "selected"
            } else {
                ""
            };
            tz_options.push_str(&format!(
                r#"<option value="{}" {}>{}</option>"#,
                escape_html(val),
                sel,
                escape_html(label)
            ));
        }
        tz_options.push_str("</optgroup>");
    }
    if !matched_tz {
        tz_options.push_str(&format!(
            r#"<option value="{0}" selected>{0}</option>"#,
            escape_html(tz_val)
        ));
    }
    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">General Settings</h1>
            </div>
        </div>

        <form id="settingsForm" onsubmit="saveSettings(event)">
            <button type="submit" id="settingsFormSubmit" style="display: none;"></button>

            <table class="form-table" role="presentation">
                <tbody>
                    <tr>
                        <th scope="row"><label for="blogname">Site Title</label></th>
                        <td><input name="blogname" type="text" id="blogname" value="{title}" class="form-input regular-text" required></td>
                    </tr>
                    <tr>
                        <th scope="row"><label for="blogdescription">Tagline</label></th>
                        <td>
                            <input name="blogdescription" type="text" id="blogdescription" value="{desc}" class="form-input regular-text">
                            <p class="description">In a few words, explain what this site is about.</p>
                        </td>
                    </tr>
                    <tr>
                        <th scope="row"><label for="siteurl">Site Address (URL)</label></th>
                        <td><input name="siteurl" type="text" id="siteurl" value="{url}" class="form-input regular-text" style="font-family: var(--font-mono);"></td>
                    </tr>
                    <tr>
                        <th scope="row"><label for="admin_email">Administration Email Address</label></th>
                        <td>
                            <input name="admin_email" type="email" id="admin_email" value="{email}" class="form-input regular-text">
                            <p class="description">This address is used for admin purposes and engine alerts.</p>
                        </td>
                    </tr>
                    <tr>
                        <th scope="row"><label for="timezone_string">Timezone</label></th>
                        <td>
                            <select name="timezone_string" id="timezone_string" class="form-select regular-text">
                                {tz_options}
                            </select>
                            <p class="description">Choose either a city in the same timezone as you or a UTC (Coordinated Universal Time) time offset. Scheduled posts and naive timestamps use this timezone.</p>
                        </td>
                    </tr>
                    <tr>
                        <th scope="row"><label for="date_format">Date Format</label></th>
                        <td>
                            <input name="date_format" type="text" id="date_format" value="{date_format}" class="form-input regular-text" style="font-family: var(--font-mono); max-width: 180px;">
                        </td>
                    </tr>
                    <tr>
                        <th scope="row"><label for="time_format">Time Format</label></th>
                        <td>
                            <input name="time_format" type="text" id="time_format" value="{time_format}" class="form-input regular-text" style="font-family: var(--font-mono); max-width: 180px;">
                        </td>
                    </tr>
                    <tr>
                        <th scope="row">Email Delivery</th>
                        <td>
                            <p style="font-size: 13px; color: var(--ink-muted); line-height: 1.55; margin-bottom: 10px; max-width: 64ch;">
                                Form notifications, password reset links, newsletters, and user alerts are delivered through the 2-tier Email Relay (Agency Relay or custom Postmark, Resend, AWS SES, and SMTP).
                                Manage providers, encrypted secrets, delivery safety mode (<code>live</code> / <code>catch_all</code> / <code>log_only</code>), and logs under <a href="/d-admin/options-email" style="color: var(--press); font-weight: 500;">Settings &rarr; Email</a>.
                            </p>
                            <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
                                <a href="/d-admin/options-email" class="btn btn-secondary">Open Email Delivery Settings &rarr;</a>
                                <button type="button" class="btn btn-secondary" id="sendTestEmailBtn" onclick="sendTestEmail()">Send test email to the administration address</button>
                            </div>
                            <p id="testEmailResult" style="font-size: 13px; margin-top: 8px;"></p>
                        </td>
                    </tr>
                </tbody>
            </table>

            <p class="submit" style="margin: 12px 0 24px;">
                <button type="submit" class="btn btn-primary">Save Changes</button>
            </p>
        </form>

        <div class="day-card" style="margin-top: 20px;">
            <div class="day-card-header" style="display: flex; align-items: center; justify-content: space-between;">
                <h2 class="day-card-title">Automatic HTTPS / Let's Encrypt TLS (<code>:443</code>)</h2>
                <span class="badge" id="acmeTlsStatusBadge" style="background: var(--paper-sunk); color: var(--ink-muted); border: 1px solid var(--rule);">unconfigured</span>
            </div>
            <div class="day-card-body">
                <p style="font-size: 13px; color: var(--ink-muted); line-height: 1.55; margin-bottom: 16px;">
                    Provision zero-config TLS certificates via Let's Encrypt (<code>HTTP-01</code> and <code>TLS-ALPN-01</code> challenge validation). You can also pass <code>--tls-domain</code> and <code>--tls-email</code> on startup.
                </p>
                <div style="display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 16px; margin-bottom: 14px;">
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="acme_tls_domain">Domain</label>
                        <input type="text" id="acme_tls_domain" placeholder="cms.yourdomain.org" class="form-input" style="font-family: var(--font-mono);">
                    </div>
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="acme_tls_email">Certificate Contact Email</label>
                        <input type="email" id="acme_tls_email" value="{email}" placeholder="ops@yourdomain.org" class="form-input">
                    </div>
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="acme_https_port">HTTPS Port</label>
                        <input type="number" id="acme_https_port" value="443" min="1" max="65535" class="form-input" style="font-family: var(--font-mono);">
                    </div>
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="acme_tls_env">Let's Encrypt Directory</label>
                        <select id="acme_tls_env" class="form-select">
                            <option value="production">Production (letsencrypt.org)</option>
                            <option value="staging">Staging (letsencrypt.org)</option>
                        </select>
                    </div>
                </div>
                <div style="display: flex; align-items: center; gap: 14px; flex-wrap: wrap;">
                    <button type="button" class="btn btn-primary" id="saveAcmeTlsBtn" onclick="saveAcmeTlsConfig()">Save &amp; Arm Let's Encrypt TLS</button>
                    <span id="acmeTlsResult" style="font-size: 13px; color: var(--ink-muted);"></span>
                </div>
            </div>
        </div>

        <script>
            async function loadAcmeTlsStatus() {{
                try {{
                    const res = await fetch('/wp-json/daypress/v1/tls/status');
                    if (!res.ok) return;
                    const data = await res.json();
                    if (data.domain) document.getElementById('acme_tls_domain').value = data.domain;
                    if (data.email) document.getElementById('acme_tls_email').value = data.email;
                    if (data.https_port) document.getElementById('acme_https_port').value = data.https_port;
                    document.getElementById('acme_tls_env').value = data.staging ? 'staging' : 'production';
                    const badge = document.getElementById('acmeTlsStatusBadge');
                    if (badge && data.cert_status) {{
                        badge.textContent = data.cert_status;
                    }}
                }} catch (_) {{}}
            }}

            async function saveAcmeTlsConfig() {{
                const domain = document.getElementById('acme_tls_domain').value.trim();
                const email = document.getElementById('acme_tls_email').value.trim();
                const https_port = parseInt(document.getElementById('acme_https_port').value, 10) || 443;
                const staging = document.getElementById('acme_tls_env').value === 'staging';
                const out = document.getElementById('acmeTlsResult');
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Arming ACME TLS...';

                const res = await fetch('/wp-json/daypress/v1/tls/config', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || '' }},
                    body: JSON.stringify({{
                        enabled: domain.length > 0,
                        domain,
                        email,
                        https_port,
                        cert_dir: 'data/tls',
                        staging
                    }})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    const badge = document.getElementById('acmeTlsStatusBadge');
                    if (badge && data.cert_status) badge.textContent = data.cert_status;
                    out.style.color = '#059669';
                    out.textContent = 'ACME TLS armed (' + (data.cert_status || 'challenge_ready') + ')';
                    showToast('ACME / Let\'s Encrypt TLS configuration saved to SQLite');
                }} else {{
                    out.style.color = '#dc2626';
                    out.textContent = data.message || 'Failed to save ACME TLS config.';
                    showToast('Error saving ACME TLS settings', true);
                }}
            }}

            document.addEventListener('DOMContentLoaded', loadAcmeTlsStatus);

            async function sendTestEmail() {{
                const out = document.getElementById('testEmailResult');
                const to = document.getElementById('admin_email').value;
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Sending to ' + to + '...';
                const res = await fetch('/wp-json/daypress/v1/email/send', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || '' }},
                    body: JSON.stringify({{
                        to,
                        subject: 'Daypress test email',
                        body_html: '<p>Your Daypress site can send email.</p>'
                    }})
                }});
                const data = await res.json().catch(() => ({{}}));
                out.style.color = res.ok ? '#059669' : '#dc2626';
                out.textContent = res.ok ? 'Test email sent to ' + to + '.' : (data.message || 'Sending failed.');
            }}

            async function saveSettings(e) {{
                e.preventDefault();
                const title = document.getElementById('blogname').value;
                const description = document.getElementById('blogdescription').value;
                const email = document.getElementById('admin_email').value;
                const url = document.getElementById('siteurl').value;
                const timezone_string = document.getElementById('timezone_string').value;
                const date_format = document.getElementById('date_format').value;
                const time_format = document.getElementById('time_format').value;

                const res = await fetch('/wp-json/wp/v2/settings', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ title, description, email, url, timezone_string, timezone: timezone_string, date_format, time_format }})
                }});

                if (res.ok) {{
                    showToast('General settings updated successfully in SQLite');
                }} else {{
                    showToast('Error saving settings', true);
                }}
            }}
        </script>
        "##,
        title = escape_html(&settings.title),
        desc = escape_html(&settings.description),
        url = escape_html(&settings.url),
        email = escape_html(
            if settings.email.eq_ignore_ascii_case("admin@example.com") {
                "admin@daypress.dev"
            } else {
                &settings.email
            }
        ),
        tz_options = tz_options,
        date_format = escape_html(&settings.date_format),
        time_format = escape_html(&settings.time_format)
    );

    render_admin_shell("settings", "General Settings", &body, settings)
}

// 2. Writing Settings (/d-admin/options-writing)
pub fn render_settings_writing_view(
    settings: &DaypressSettingsResponse,
    writing: &WritingSettings,
    categories: &[DaypressCategoryResponse],
) -> String {
    let mut category_options = String::new();
    for cat in categories {
        let selected = if cat.id == writing.default_category {
            "selected"
        } else {
            ""
        };
        category_options.push_str(&format!(
            r#"<option value="{}" {}>{}</option>"#,
            cat.id,
            selected,
            escape_html(&cat.name)
        ));
    }

    let formats = [
        ("standard", "Standard"),
        ("aside", "Aside"),
        ("chat", "Chat"),
        ("gallery", "Gallery"),
        ("link", "Link"),
        ("image", "Image"),
        ("quote", "Quote"),
        ("status", "Status"),
        ("video", "Video"),
        ("audio", "Audio"),
    ];

    let mut format_options = String::new();
    for (f_val, f_label) in formats {
        let selected = if f_val == writing.default_post_format {
            "selected"
        } else {
            ""
        };
        format_options.push_str(&format!(
            r#"<option value="{}" {}>{}</option>"#,
            f_val, selected, f_label
        ));
    }

    let smilies_checked = if writing.use_smilies { "checked" } else { "" };
    let pingback_checked = if writing.default_pingback_flag {
        "checked"
    } else {
        ""
    };

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Writing Settings</h1>
                <p class="page-subtitle">Configure publishing conventions, default categories, and mail servers</p>
            </div>
            <div>
                <button type="button" class="btn btn-primary" onclick="document.getElementById('writingFormSubmit').click()">Save Changes</button>
            </div>
        </div>

        <form id="writingForm" onsubmit="saveWritingSettings(event)">
            <button type="submit" id="writingFormSubmit" style="display: none;"></button>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Default Publishing Defaults</h2></div>
                <div class="day-card-body">
                    <div class="form-group">
                        <label class="form-label" for="default_category">Default Post Category</label>
                        <select name="default_category" id="default_category" class="form-select" style="max-width: 380px;">
                            {category_options}
                        </select>
                    </div>
                    <!-- Post formats, smilies and pingbacks are not implemented in v0.1; kept hidden so saved values round-trip. -->
                    <div hidden>
                    <div class="form-group">
                        <label class="form-label" for="default_post_format">Default Post Format</label>
                        <select name="default_post_format" id="default_post_format" class="form-select" style="max-width: 380px;">
                            {format_options}
                        </select>
                    </div>
                    <div class="form-group">
                        <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                            <input type="checkbox" id="use_smilies" {smilies_checked}>
                            <span>Convert emoticons like :-) and :-P to graphics on display</span>
                        </label>
                    </div>
                    <div class="form-group">
                        <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                            <input type="checkbox" id="default_pingback_flag" {pingback_checked}>
                            <span>Attempt to notify any blogs linked to from the post</span>
                        </label>
                    </div>
                    </div>
                </div>
            </div>

            <!-- Post via Email is not implemented in v0.1. -->
            <div class="day-card" hidden>
                <div class="day-card-header"><h2 class="day-card-title">Post via Email</h2></div>
                <div class="day-card-body">
                    <p style="font-size: 13px; color: var(--ink-muted); margin-bottom: 16px;">To post to WordPress by email, set up a secret email account with POP3 access.</p>
                    <div style="display: grid; grid-template-columns: 2fr 1fr; gap: 16px;">
                        <div class="form-group">
                            <label class="form-label" for="mailserver_url">Mail Server</label>
                            <input type="text" id="mailserver_url" value="{mailserver_url}" class="form-input">
                        </div>
                        <div class="form-group">
                            <label class="form-label" for="mailserver_port">Port</label>
                            <input type="number" id="mailserver_port" value="{mailserver_port}" class="form-input">
                        </div>
                    </div>
                    <div style="display: grid; grid-template-columns: 1fr 1fr; gap: 16px;">
                        <div class="form-group">
                            <label class="form-label" for="mailserver_login">Login Name</label>
                            <input type="text" id="mailserver_login" value="{mailserver_login}" class="form-input">
                        </div>
                        <div class="form-group">
                            <label class="form-label" for="mailserver_pass">Password</label>
                            <input type="password" id="mailserver_pass" value="" class="form-input">
                        </div>
                    </div>
                </div>
            </div>
        </form>

        <script>
            async function saveWritingSettings(e) {{
                e.preventDefault();
                const payload = {{
                    default_category: parseInt(document.getElementById('default_category').value, 10),
                    default_post_format: document.getElementById('default_post_format').value,
                    use_smilies: document.getElementById('use_smilies').checked,
                    default_pingback_flag: document.getElementById('default_pingback_flag').checked,
                    mailserver_url: document.getElementById('mailserver_url').value,
                    mailserver_port: parseInt(document.getElementById('mailserver_port').value, 10),
                    mailserver_login: document.getElementById('mailserver_login').value,
                    mailserver_pass: document.getElementById('mailserver_pass').value
                }};

                const res = await fetch('/d-admin/api/options-writing', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify(payload)
                }});

                if (res.ok) {{
                    showToast('✓ Writing settings updated successfully in SQLite!');
                }} else {{
                    showToast('Error saving writing settings', true);
                }}
            }}
        </script>
        "##,
        category_options = category_options,
        format_options = format_options,
        smilies_checked = smilies_checked,
        pingback_checked = pingback_checked,
        mailserver_url = escape_html(&writing.mailserver_url),
        mailserver_port = writing.mailserver_port,
        mailserver_login = escape_html(&writing.mailserver_login),
    );

    render_admin_shell("writing", "Writing Settings", &body, settings)
}

// 3. Reading Settings (/d-admin/options-reading)
pub fn render_settings_reading_view(
    settings: &DaypressSettingsResponse,
    reading: &ReadingSettings,
    pages: &[DaypressPostResponse],
) -> String {
    let posts_checked = if reading.show_on_front == "posts" {
        "checked"
    } else {
        ""
    };
    let page_checked = if reading.show_on_front == "page" {
        "checked"
    } else {
        ""
    };
    let search_checked = if !reading.blog_public { "checked" } else { "" };

    let mut front_page_options = r#"<option value="0">&mdash; Select &mdash;</option>"#.to_string();
    let mut posts_page_options = r#"<option value="0">&mdash; Select &mdash;</option>"#.to_string();
    for p in pages {
        let sel_front = if p.id == reading.page_on_front {
            "selected"
        } else {
            ""
        };
        let sel_posts = if p.id == reading.page_for_posts {
            "selected"
        } else {
            ""
        };
        front_page_options.push_str(&format!(
            r#"<option value="{}" {}>{}</option>"#,
            p.id,
            sel_front,
            escape_html(&p.title.rendered)
        ));
        posts_page_options.push_str(&format!(
            r#"<option value="{}" {}>{}</option>"#,
            p.id,
            sel_posts,
            escape_html(&p.title.rendered)
        ));
    }

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Reading Settings</h1>
                <p class="page-subtitle">Configure homepage display, article pagination, and syndication feeds</p>
            </div>
            <div>
                <button type="button" class="btn btn-primary" onclick="document.getElementById('readingFormSubmit').click()">Save Changes</button>
            </div>
        </div>

        <form id="readingForm" onsubmit="saveReadingSettings(event)">
            <button type="submit" id="readingFormSubmit" style="display: none;"></button>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Your homepage displays</h2></div>
                <div class="day-card-body">
                    <div style="margin-bottom: 14px;">
                        <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                            <input type="radio" name="show_on_front" value="posts" {posts_checked}>
                            <span>Your latest posts</span>
                        </label>
                    </div>
                    <div>
                        <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                            <input type="radio" name="show_on_front" value="page" {page_checked}>
                            <span>A static page (select below)</span>
                        </label>
                        <div style="margin-left: 24px; margin-top: 10px; display: flex; flex-direction: column; gap: 8px;">
                            <div style="display: flex; align-items: center; gap: 10px;">
                                <span style="font-size: 13px; color: var(--ink-muted); width: 100px;">Homepage:</span>
                                <select id="page_on_front" class="form-select" style="max-width: 320px;">{front_page_options}</select>
                            </div>
                            <div style="display: flex; align-items: center; gap: 10px;">
                                <span style="font-size: 13px; color: var(--ink-muted); width: 100px;">Posts page:</span>
                                <select id="page_for_posts" class="form-select" style="max-width: 320px;">{posts_page_options}</select>
                            </div>
                        </div>
                    </div>
                </div>
            </div>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Pagination &amp; Feeds</h2></div>
                <div class="day-card-body">
                    <div class="form-group" style="display: flex; align-items: center; gap: 12px;">
                        <label class="form-label" style="margin-bottom: 0;">Blog pages show at most</label>
                        <input type="number" id="posts_per_page" value="{posts_per_page}" min="1" max="100" class="form-input" style="width: 80px;">
                        <span style="font-size: 13px; color: var(--ink-muted);">posts</span>
                    </div>
                    <div class="form-group" style="display: flex; align-items: center; gap: 12px;">
                        <label class="form-label" style="margin-bottom: 0;">Syndication feeds show the most recent</label>
                        <input type="number" id="posts_per_rss" value="{posts_per_rss}" min="1" max="100" class="form-input" style="width: 80px;">
                        <span style="font-size: 13px; color: var(--ink-muted);">items</span>
                    </div>
                </div>
            </div>

            <div class="day-card">
                <div class="day-card-header"><h2 class="day-card-title">Search Engine Visibility</h2></div>
                <div class="day-card-body">
                    <label style="display: flex; align-items: flex-start; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="discourage_search" {search_checked} style="margin-top: 3px;">
                        <div>
                            <span>Discourage search engines from indexing this site</span>
                            <p class="form-hint" style="margin-top: 2px;">It is up to search engines to honor this request.</p>
                        </div>
                    </label>
                </div>
            </div>
        </form>

        <script>
            async function saveReadingSettings(e) {{
                e.preventDefault();
                const show_on_front = document.querySelector('input[name="show_on_front"]:checked').value;
                const page_on_front = parseInt(document.getElementById('page_on_front').value, 10);
                const page_for_posts = parseInt(document.getElementById('page_for_posts').value, 10);
                const posts_per_page = parseInt(document.getElementById('posts_per_page').value, 10);
                const posts_per_rss = parseInt(document.getElementById('posts_per_rss').value, 10);
                const blog_public = !document.getElementById('discourage_search').checked;

                const res = await fetch('/d-admin/api/options-reading', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ show_on_front, page_on_front, page_for_posts, posts_per_page, posts_per_rss, blog_public }})
                }});

                if (res.ok) {{
                    showToast('✓ Reading settings saved in SQLite!');
                }} else {{
                    showToast('Failed to save reading settings', true);
                }}
            }}
        </script>
        "##,
        posts_checked = posts_checked,
        page_checked = page_checked,
        front_page_options = front_page_options,
        posts_page_options = posts_page_options,
        posts_per_page = reading.posts_per_page,
        posts_per_rss = reading.posts_per_rss,
        search_checked = search_checked
    );

    render_admin_shell("reading", "Reading Settings", &body, settings)
}

// 4. Discussion Settings (/d-admin/options-discussion)
pub fn render_settings_discussion_view(
    settings: &DaypressSettingsResponse,
    discussion: &DiscussionSettings,
) -> String {
    let chk = |b: bool| if b { "checked" } else { "" };

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Discussion Settings</h1>
                <p class="page-subtitle">Configure comment moderation, registration rules, and author avatars</p>
            </div>
            <div>
                <button type="button" class="btn btn-primary" onclick="document.getElementById('discussionFormSubmit').click()">Save Changes</button>
            </div>
        </div>

        <form id="discussionForm" onsubmit="saveDiscussionSettings(event)">
            <button type="submit" id="discussionFormSubmit" style="display: none;"></button>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Default Article Settings</h2></div>
                <div class="day-card-body" style="display: flex; flex-direction: column; gap: 10px;">
                    <label hidden style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="default_ping_status" {ping_open}>
                        <span>Allow link notifications from other blogs (pingbacks and trackbacks) on new articles</span>
                    </label>
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="default_comment_status" {comm_open}>
                        <span>Allow people to submit comments on new posts</span>
                    </label>
                </div>
            </div>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Other Comment Settings</h2></div>
                <div class="day-card-body" style="display: flex; flex-direction: column; gap: 10px;">
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="require_name_email" {req_author}>
                        <span>Comment author must fill out name and email</span>
                    </label>
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="comment_registration" {req_reg}>
                        <span>Users must be registered and logged in to comment</span>
                    </label>
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="close_old" {close_old}>
                        <span>Automatically close comments on articles older than</span>
                        <input type="number" id="close_days" value="{close_days}" style="width: 60px; padding: 4px;" class="form-input">
                        <span>days</span>
                    </label>
                    <label hidden style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="thread_comments" {thread_comm}>
                        <span>Enable threaded (nested) comments</span>
                        <input type="number" id="thread_depth" value="{thread_depth}" style="width: 60px; padding: 4px;" class="form-input">
                        <span>levels deep</span>
                    </label>
                </div>
            </div>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Before a comment appears</h2></div>
                <div class="day-card-body" style="display: flex; flex-direction: column; gap: 10px;">
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="comment_moderation" {comm_mod}>
                        <span>Comment must be manually approved</span>
                    </label>
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="comment_previously_approved" {prev_app}>
                        <span>Comment author must have a previously approved comment</span>
                    </label>
                </div>
            </div>

            <div class="day-card" hidden>
                <div class="day-card-header"><h2 class="day-card-title">Avatars</h2></div>
                <div class="day-card-body">
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="show_avatars" {show_avatars}>
                        <span>Show Avatars from Gravatar</span>
                    </label>
                </div>
            </div>
        </form>

        <script>
            async function saveDiscussionSettings(e) {{
                e.preventDefault();
                const payload = {{
                    default_ping_status: document.getElementById('default_ping_status').checked ? 'open' : 'closed',
                    default_comment_status: document.getElementById('default_comment_status').checked ? 'open' : 'closed',
                    require_name_email: document.getElementById('require_name_email').checked,
                    comment_registration: document.getElementById('comment_registration').checked,
                    close_comments_for_old_posts: document.getElementById('close_old').checked,
                    close_comments_days_old: parseInt(document.getElementById('close_days').value, 10),
                    thread_comments: document.getElementById('thread_comments').checked,
                    thread_comments_depth: parseInt(document.getElementById('thread_depth').value, 10),
                    comment_moderation: document.getElementById('comment_moderation').checked,
                    comment_previously_approved: document.getElementById('comment_previously_approved').checked,
                    show_avatars: document.getElementById('show_avatars').checked
                }};

                const res = await fetch('/d-admin/api/options-discussion', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify(payload)
                }});

                if (res.ok) {{
                    showToast('✓ Discussion settings saved in SQLite!');
                }} else {{
                    showToast('Error saving discussion settings', true);
                }}
            }}
        </script>
        "##,
        ping_open = chk(discussion.default_ping_status == "open"),
        comm_open = chk(discussion.default_comment_status == "open"),
        req_author = chk(discussion.require_name_email),
        req_reg = chk(discussion.comment_registration),
        close_old = chk(discussion.close_comments_for_old_posts),
        close_days = discussion.close_comments_days_old,
        thread_comm = chk(discussion.thread_comments),
        thread_depth = discussion.thread_comments_depth,
        comm_mod = chk(discussion.comment_moderation),
        prev_app = chk(discussion.comment_previously_approved),
        show_avatars = chk(discussion.show_avatars)
    );

    render_admin_shell("discussion", "Discussion Settings", &body, settings)
}

// 5. Media Settings (/d-admin/options-media)
pub fn render_settings_media_view(
    settings: &DaypressSettingsResponse,
    media: &MediaSettings,
) -> String {
    let crop_checked = if media.thumbnail_crop { "checked" } else { "" };
    let month_checked = if media.uploads_use_yearmonth_folders {
        "checked"
    } else {
        ""
    };

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Media Settings</h1>
                <p class="page-subtitle">Configure image dimension thresholds, thumbnail crops, and folder hierarchy</p>
            </div>
            <div>

            </div>
        </div>

        <div class="day-card" style="margin-bottom: 20px;">
            <div class="day-card-header"><h2 class="day-card-title">Image Sizes</h2></div>
            <div class="day-card-body">
                <p style="font-size: 13.5px; color: var(--ink-muted); line-height: 1.6;">
                    Daypress generates image variants automatically: a 150&nbsp;px thumbnail, a 300&nbsp;px medium and a
                    1024&nbsp;px large size, plus a WebP copy. Other WordPress sizes (768, 1536 and 2048&nbsp;px) are created on demand.
                    Custom size settings are planned for a later release.
                </p>
            </div>
        </div>

        <div class="day-card" style="margin-bottom: 20px;">
            <div class="day-card-header" style="display: flex; align-items: center; justify-content: space-between;">
                <h2 class="day-card-title">Cloud Storage &amp; Replica Offload (S3 / Cloudflare R2)</h2>
                <span class="badge" id="s3ReplicaBadge" style="background: var(--paper-raised); color: var(--ink-muted); border: 1px solid var(--rule);">SigV4 Native</span>
            </div>
            <div class="day-card-body">
                <p style="font-size: 13.5px; color: var(--ink-muted); line-height: 1.6; margin-bottom: 16px;">
                    Offload <code>uploads/</code> media assets and stream Gzip-compressed <code>VACUUM INTO</code> SQLite snapshots to Cloudflare R2, Amazon S3, or MinIO using built-in AWS Signature Version 4 (<code>SigV4</code>).
                </p>
                <div style="display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 16px; margin-bottom: 14px;">
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="s3_provider">Provider</label>
                        <select id="s3_provider" class="form-select">
                            <option value="r2">Cloudflare R2</option>
                            <option value="s3">Amazon S3</option>
                            <option value="minio">MinIO / S3-Compatible</option>
                        </select>
                    </div>
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="s3_endpoint">Endpoint URL</label>
                        <input type="text" id="s3_endpoint" placeholder="https://&lt;account_id&gt;.r2.cloudflarestorage.com" class="form-input" style="font-family: var(--font-mono);">
                    </div>
                </div>
                <div style="display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 16px; margin-bottom: 14px;">
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="s3_bucket">Bucket Name</label>
                        <input type="text" id="s3_bucket" placeholder="daypress-prod" class="form-input" style="font-family: var(--font-mono);">
                    </div>
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="s3_region">Region</label>
                        <input type="text" id="s3_region" value="auto" placeholder="auto" class="form-input" style="font-family: var(--font-mono);">
                    </div>
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="s3_public_url_prefix">Public CDN URL Prefix</label>
                        <input type="text" id="s3_public_url_prefix" placeholder="https://cdn.example.com" class="form-input" style="font-family: var(--font-mono);">
                    </div>
                </div>
                <div style="display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 16px; margin-bottom: 16px;">
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="s3_access_key_id">Access Key ID</label>
                        <input type="text" id="s3_access_key_id" placeholder="AKIA..." class="form-input" style="font-family: var(--font-mono);">
                    </div>
                    <div class="form-group" style="margin-bottom: 0;">
                        <label class="form-label" for="s3_secret_access_key">Secret Access Key</label>
                        <input type="password" id="s3_secret_access_key" placeholder="••••••••" class="form-input" style="font-family: var(--font-mono);">
                    </div>
                </div>
                <div style="display: flex; flex-wrap: wrap; gap: 20px; margin-bottom: 18px;">
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="s3_media_offload_enabled">
                        <span>Automatic Media Offload</span>
                    </label>
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="s3_sqlite_replica_enabled">
                        <span>Continuous SQLite Replica Streaming</span>
                    </label>
                </div>
                <div style="display: flex; flex-wrap: wrap; gap: 10px; align-items: center;">
                    <button type="button" class="btn btn-primary" onclick="saveS3StorageConfig()">Save S3 / R2 Settings</button>
                    <button type="button" class="btn btn-secondary" onclick="syncMediaToS3Now()">Offload Media to R2/S3 Now</button>
                    <button type="button" class="btn btn-secondary" onclick="streamSqliteReplicaNow()">Stream SQLite Replica Snapshot Now</button>
                </div>
                <p id="s3StorageStatusResult" style="font-size: 13px; color: var(--ink-muted); margin-top: 12px;"></p>
            </div>
        </div>

        <!-- Custom image sizes and dated upload folders are not implemented in v0.1. -->
        <form id="mediaForm" onsubmit="saveMediaSettings(event)" hidden>
            <button type="submit" id="mediaFormSubmit" style="display: none;"></button>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Image Sizes</h2></div>
                <div class="day-card-body">
                    <p style="font-size: 13px; color: var(--ink-muted); margin-bottom: 20px;">The sizes listed below determine the maximum dimensions in pixels to use when inserting an image into the body of a post.</p>

                    <h4 style="font-size: 14px; font-weight: 600; color: var(--ink); margin-bottom: 8px;">Thumbnail size</h4>
                    <div style="display: flex; gap: 16px; align-items: center; margin-bottom: 8px;">
                        <label style="font-size: 13px;">Width <input type="number" id="thumbnail_size_w" value="{thumb_w}" class="form-input" style="width: 80px; display: inline-block; margin-left: 6px;"></label>
                        <label style="font-size: 13px;">Height <input type="number" id="thumbnail_size_h" value="{thumb_h}" class="form-input" style="width: 80px; display: inline-block; margin-left: 6px;"></label>
                    </div>
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; margin-bottom: 24px; cursor: pointer;">
                        <input type="checkbox" id="thumbnail_crop" {crop_checked}>
                        <span>Crop thumbnail to exact dimensions (normally thumbnails are proportional)</span>
                    </label>

                    <h4 style="font-size: 14px; font-weight: 600; color: var(--ink); margin-bottom: 8px;">Medium size</h4>
                    <div style="display: flex; gap: 16px; align-items: center; margin-bottom: 24px;">
                        <label style="font-size: 13px;">Max Width <input type="number" id="medium_size_w" value="{med_w}" class="form-input" style="width: 80px; display: inline-block; margin-left: 6px;"></label>
                        <label style="font-size: 13px;">Max Height <input type="number" id="medium_size_h" value="{med_h}" class="form-input" style="width: 80px; display: inline-block; margin-left: 6px;"></label>
                    </div>

                    <h4 style="font-size: 14px; font-weight: 600; color: var(--ink); margin-bottom: 8px;">Large size</h4>
                    <div style="display: flex; gap: 16px; align-items: center;">
                        <label style="font-size: 13px;">Max Width <input type="number" id="large_size_w" value="{large_w}" class="form-input" style="width: 80px; display: inline-block; margin-left: 6px;"></label>
                        <label style="font-size: 13px;">Max Height <input type="number" id="large_size_h" value="{large_h}" class="form-input" style="width: 80px; display: inline-block; margin-left: 6px;"></label>
                    </div>
                </div>
            </div>

            <div class="day-card">
                <div class="day-card-header"><h2 class="day-card-title">Uploading Files</h2></div>
                <div class="day-card-body">
                    <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                        <input type="checkbox" id="uploads_use_yearmonth_folders" {month_checked}>
                        <span>Organize my uploads into month- and year-based folders</span>
                    </label>
                </div>
            </div>
        </form>

        <script>
            async function loadS3StorageConfig() {{
                try {{
                    const res = await fetch('/wp-json/daypress/v1/storage/s3/config');
                    if (!res.ok) return;
                    const cfg = await res.json();
                    if (cfg.provider) document.getElementById('s3_provider').value = cfg.provider;
                    if (cfg.endpoint) document.getElementById('s3_endpoint').value = cfg.endpoint;
                    if (cfg.bucket) document.getElementById('s3_bucket').value = cfg.bucket;
                    if (cfg.region) document.getElementById('s3_region').value = cfg.region;
                    if (cfg.public_url_prefix) document.getElementById('s3_public_url_prefix').value = cfg.public_url_prefix;
                    if (cfg.access_key_id) document.getElementById('s3_access_key_id').value = cfg.access_key_id;
                    if (cfg.secret_access_key) document.getElementById('s3_secret_access_key').value = cfg.secret_access_key;
                    document.getElementById('s3_media_offload_enabled').checked = !!cfg.media_offload_enabled;
                    document.getElementById('s3_sqlite_replica_enabled').checked = !!cfg.sqlite_replica_enabled;
                    const badge = document.getElementById('s3ReplicaBadge');
                    if (badge && cfg.last_replica_at) {{
                        badge.textContent = 'Last Replica: ' + cfg.last_replica_at;
                    }}
                }} catch (_) {{}}
            }}

            async function saveS3StorageConfig() {{
                const out = document.getElementById('s3StorageStatusResult');
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Saving S3 / R2 settings...';
                const mediaOffload = document.getElementById('s3_media_offload_enabled').checked;
                const sqliteReplica = document.getElementById('s3_sqlite_replica_enabled').checked;
                const endpoint = document.getElementById('s3_endpoint').value.trim();
                const bucket = document.getElementById('s3_bucket').value.trim();
                const payload = {{
                    enabled: mediaOffload || sqliteReplica || (endpoint.length > 0 && bucket.length > 0),
                    provider: document.getElementById('s3_provider').value,
                    endpoint,
                    bucket,
                    region: document.getElementById('s3_region').value.trim() || 'auto',
                    public_url_prefix: document.getElementById('s3_public_url_prefix').value.trim(),
                    access_key_id: document.getElementById('s3_access_key_id').value.trim(),
                    secret_access_key: document.getElementById('s3_secret_access_key').value,
                    media_offload_enabled: mediaOffload,
                    sqlite_replica_enabled: sqliteReplica,
                    replica_interval_secs: 300
                }};
                const res = await fetch('/wp-json/daypress/v1/storage/s3/config', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || '' }},
                    body: JSON.stringify(payload)
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    out.style.color = '#059669';
                    out.textContent = '✓ S3 / Cloudflare R2 configuration persisted to SQLite.';
                    showToast('✓ S3 / Cloudflare R2 configuration saved!');
                }} else {{
                    out.style.color = '#dc2626';
                    out.textContent = data.message || 'Failed to save S3 / R2 settings.';
                    showToast('Error saving S3 / R2 settings', true);
                }}
            }}

            async function syncMediaToS3Now() {{
                const out = document.getElementById('s3StorageStatusResult');
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Offloading uploads/ media to R2/S3...';
                const res = await fetch('/wp-json/daypress/v1/storage/s3/sync-media', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || '' }},
                    body: JSON.stringify({{}})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    out.style.color = '#059669';
                    out.textContent = '✓ Media offload finished: ' + (data.files_scanned || 0) + ' scanned, ' + (data.files_uploaded || 0) + ' uploaded (' + (data.bytes_synced || 0) + ' bytes).';
                    showToast('✓ Media offload sync complete!');
                }} else {{
                    out.style.color = '#dc2626';
                    out.textContent = data.message || 'Media offload sync failed.';
                    showToast('Error running media offload', true);
                }}
            }}

            async function streamSqliteReplicaNow() {{
                const out = document.getElementById('s3StorageStatusResult');
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Creating Gzip VACUUM INTO SQLite replica snapshot...';
                const res = await fetch('/wp-json/daypress/v1/storage/s3/replicate-db', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || '' }},
                    body: JSON.stringify({{}})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    const badge = document.getElementById('s3ReplicaBadge');
                    if (badge && data.last_replica_at) badge.textContent = 'Last Replica: ' + data.last_replica_at;
                    out.style.color = '#059669';
                    out.textContent = '✓ SQLite replica snapshot ready: ' + (data.filename || 'daypress-latest.sqlite.gz') + ' (' + (data.size_bytes || 0) + ' bytes compressed).';
                    showToast('✓ SQLite replica snapshot created!');
                }} else {{
                    out.style.color = '#dc2626';
                    out.textContent = data.message || 'SQLite replica snapshot failed.';
                    showToast('Error creating SQLite replica', true);
                }}
            }}

            document.addEventListener('DOMContentLoaded', loadS3StorageConfig);

            async function saveMediaSettings(e) {{
                e.preventDefault();
                const payload = {{
                    thumbnail_size_w: parseInt(document.getElementById('thumbnail_size_w').value, 10),
                    thumbnail_size_h: parseInt(document.getElementById('thumbnail_size_h').value, 10),
                    thumbnail_crop: document.getElementById('thumbnail_crop').checked,
                    medium_size_w: parseInt(document.getElementById('medium_size_w').value, 10),
                    medium_size_h: parseInt(document.getElementById('medium_size_h').value, 10),
                    large_size_w: parseInt(document.getElementById('large_size_w').value, 10),
                    large_size_h: parseInt(document.getElementById('large_size_h').value, 10),
                    uploads_use_yearmonth_folders: document.getElementById('uploads_use_yearmonth_folders').checked
                }};

                const res = await fetch('/d-admin/api/options-media', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify(payload)
                }});

                if (res.ok) {{
                    showToast('✓ Media dimensions updated successfully in SQLite!');
                }} else {{
                    showToast('Error saving media settings', true);
                }}
            }}
        </script>
        "##,
        thumb_w = media.thumbnail_size_w,
        thumb_h = media.thumbnail_size_h,
        crop_checked = crop_checked,
        med_w = media.medium_size_w,
        med_h = media.medium_size_h,
        large_w = media.large_size_w,
        large_h = media.large_size_h,
        month_checked = month_checked
    );

    render_admin_shell("options-media", "Media Settings", &body, settings)
}

// 6. Permalinks Settings (/d-admin/options-permalink)
pub fn render_settings_permalink_view(
    settings: &DaypressSettingsResponse,
    permalinks: &PermalinkSettings,
) -> String {
    let str = &permalinks.permalink_structure;
    let plain_chk = if str.is_empty() { "checked" } else { "" };
    let day_chk = if str == "/%year%/%monthnum%/%day%/%postname%/" {
        "checked"
    } else {
        ""
    };
    let month_chk = if str == "/%year%/%monthnum%/%postname%/" {
        "checked"
    } else {
        ""
    };
    let num_chk = if str == "/archives/%post_id%" {
        "checked"
    } else {
        ""
    };
    let post_chk = if str == "/%postname%/" { "checked" } else { "" };
    let custom_val = str;

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Permalink Settings</h1>
                <p class="page-subtitle">Choose the URL structure for your permanent links and article archives</p>
            </div>
            <div>

            </div>
        </div>

        <div class="day-card" style="margin-bottom: 20px;">
            <div class="day-card-header"><h2 class="day-card-title">Permalink Structure</h2></div>
            <div class="day-card-body">
                <p style="font-size: 13.5px; color: var(--ink-muted); line-height: 1.6;">
                    Daypress uses <code>/%postname%/</code> for every post, page and custom post type
                    (child pages also resolve at <code>/parent/child/</code>). Categories, tags and authors live at
                    <code>/category/…</code>, <code>/tag/…</code> and <code>/author/…</code>.
                    Custom structures are planned for a later release; changed slugs get an automatic 301 redirect.
                </p>
            </div>
        </div>

        <!-- Custom permalink structures and term bases are not implemented in v0.1. -->
        <form id="permalinkForm" onsubmit="savePermalinkSettings(event)" hidden>
            <button type="submit" id="permalinkFormSubmit" style="display: none;"></button>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Common Settings</h2></div>
                <div class="day-card-body" style="display: flex; flex-direction: column; gap: 14px;">
                    <label style="display: flex; align-items: center; gap: 10px; cursor: pointer;">
                        <input type="radio" name="permalink_structure" value="" {plain_chk} onchange="setPermStructure('')">
                        <span style="font-weight: 600; width: 140px;">Plain</span>
                        <code style="font-family: var(--font-mono); font-size: 12.5px; color: var(--ink-muted);">{url}/?p=123</code>
                    </label>

                    <label style="display: flex; align-items: center; gap: 10px; cursor: pointer;">
                        <input type="radio" name="permalink_structure" value="/%year%/%monthnum%/%day%/%postname%/" {day_chk} onchange="setPermStructure('/%year%/%monthnum%/%day%/%postname%/')">
                        <span style="font-weight: 600; width: 140px;">Day and name</span>
                        <code style="font-family: var(--font-mono); font-size: 12.5px; color: var(--ink-muted);">{url}/2026/10/21/sample-post/</code>
                    </label>

                    <label style="display: flex; align-items: center; gap: 10px; cursor: pointer;">
                        <input type="radio" name="permalink_structure" value="/%year%/%monthnum%/%postname%/" {month_chk} onchange="setPermStructure('/%year%/%monthnum%/%postname%/')">
                        <span style="font-weight: 600; width: 140px;">Month and name</span>
                        <code style="font-family: var(--font-mono); font-size: 12.5px; color: var(--ink-muted);">{url}/2026/10/sample-post/</code>
                    </label>

                    <label style="display: flex; align-items: center; gap: 10px; cursor: pointer;">
                        <input type="radio" name="permalink_structure" value="/archives/%post_id%" {num_chk} onchange="setPermStructure('/archives/%post_id%')">
                        <span style="font-weight: 600; width: 140px;">Numeric</span>
                        <code style="font-family: var(--font-mono); font-size: 12.5px; color: var(--ink-muted);">{url}/archives/123</code>
                    </label>

                    <label style="display: flex; align-items: center; gap: 10px; cursor: pointer;">
                        <input type="radio" name="permalink_structure" value="/%postname%/" {post_chk} onchange="setPermStructure('/%postname%/')">
                        <span style="font-weight: 600; width: 140px;">Post name</span>
                        <code style="font-family: var(--font-mono); font-size: 12.5px; color: var(--moss); font-weight: 600;">{url}/sample-post/</code>
                    </label>

                    <div style="margin-top: 10px; padding-top: 14px; border-top: 1px solid var(--border-subtle);">
                        <label class="form-label" for="custom_structure">Custom Structure</label>
                        <input type="text" id="custom_structure" value="{custom_val}" class="form-input" style="max-width: 480px; font-family: var(--font-mono);">
                    </div>
                </div>
            </div>

            <div class="day-card">
                <div class="day-card-header"><h2 class="day-card-title">Optional Taxonomies Base</h2></div>
                <div class="day-card-body">
                    <div class="form-group">
                        <label class="form-label" for="category_base">Category Base</label>
                        <input type="text" id="category_base" value="{cat_base}" placeholder="category" class="form-input" style="max-width: 320px;">
                    </div>
                    <div class="form-group">
                        <label class="form-label" for="tag_base">Tag Base</label>
                        <input type="text" id="tag_base" value="{tag_base}" placeholder="tag" class="form-input" style="max-width: 320px;">
                    </div>
                </div>
            </div>
        </form>

        <script>
            function setPermStructure(val) {{
                document.getElementById('custom_structure').value = val;
            }}
            async function savePermalinkSettings(e) {{
                e.preventDefault();
                const permalink_structure = document.getElementById('custom_structure').value;
                const category_base = document.getElementById('category_base').value;
                const tag_base = document.getElementById('tag_base').value;

                const res = await fetch('/d-admin/api/options-permalink', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ permalink_structure, category_base, tag_base }})
                }});

                if (res.ok) {{
                    showToast('✓ Permalink rewrite rules updated in SQLite!');
                }} else {{
                    showToast('Error saving permalink settings', true);
                }}
            }}
        </script>
        "##,
        url = escape_html(&settings.url),
        plain_chk = plain_chk,
        day_chk = day_chk,
        month_chk = month_chk,
        num_chk = num_chk,
        post_chk = post_chk,
        custom_val = escape_html(custom_val),
        cat_base = escape_html(&permalinks.category_base),
        tag_base = escape_html(&permalinks.tag_base)
    );

    render_admin_shell("permalinks", "Permalink Settings", &body, settings)
}

// 7. Privacy Settings (/d-admin/options-privacy)
pub fn render_settings_privacy_view(
    settings: &DaypressSettingsResponse,
    privacy: &PrivacySettings,
    pages: &[DaypressPostResponse],
) -> String {
    render_settings_privacy_view_with_secrets(settings, privacy, pages, &[])
}

pub fn render_settings_privacy_view_with_secrets(
    settings: &DaypressSettingsResponse,
    privacy: &PrivacySettings,
    pages: &[DaypressPostResponse],
    secrets: &[crate::adapters::database::secrets_repo::SecretMetadata],
) -> String {
    let mut page_options = r#"<option value="0">&mdash; Select &mdash;</option>"#.to_string();
    for p in pages {
        let selected = if p.id == privacy.wp_page_for_privacy_policy {
            "selected"
        } else {
            ""
        };
        page_options.push_str(&format!(
            r#"<option value="{}" {}>{}</option>"#,
            p.id,
            selected,
            escape_html(&p.title.rendered)
        ));
    }

    let chk = |b: bool| if b { "checked" } else { "" };
    let banner_chk = chk(privacy.cookie_banner_enabled);
    let gate_chk = chk(privacy.gate_builtin_analytics);
    let pos_bottom = if privacy.cookie_banner_position == "bottom-bar"
        || privacy.cookie_banner_position.is_empty()
    {
        "selected"
    } else {
        ""
    };
    let pos_right = if privacy.cookie_banner_position == "floating-right" {
        "selected"
    } else {
        ""
    };
    let pos_left = if privacy.cookie_banner_position == "floating-left" {
        "selected"
    } else {
        ""
    };

    let cm_strict = if privacy.consent_mode == "strict_opt_in" || privacy.consent_mode.is_empty() {
        "selected"
    } else {
        ""
    };
    let cm_denied = if privacy.consent_mode == "consent_mode_default_denied" {
        "selected"
    } else {
        ""
    };
    let cm_granted = if privacy.consent_mode == "consent_mode_default_granted" {
        "selected"
    } else {
        ""
    };

    let w_cons_nec = if privacy.global_floating_widget_consent == "necessary"
        || privacy.global_floating_widget_consent.is_empty()
    {
        "selected"
    } else {
        ""
    };
    let w_cons_ana = if privacy.global_floating_widget_consent == "analytics" {
        "selected"
    } else {
        ""
    };
    let w_cons_mkt = if privacy.global_floating_widget_consent == "marketing" {
        "selected"
    } else {
        ""
    };

    let secret_meta = |key: &str| -> (String, String) {
        if let Some(m) = secrets.iter().find(|s| s.key == key && s.configured) {
            let preview = if m.masked_preview.is_empty() {
                "••••••••".to_string()
            } else {
                m.masked_preview.clone()
            };
            (
                format!(
                    r#"<span class="badge badge-published" data-secret-badge="{key}">Configured ({prev})</span>"#,
                    key = escape_html(key),
                    prev = escape_html(&preview),
                ),
                format!("Configured ({preview}) — leave blank to keep existing"),
            )
        } else {
            (
                format!(
                    r#"<span class="badge" data-secret-badge="{key}">Not configured</span>"#,
                    key = escape_html(key),
                ),
                "Not configured — enter value to encrypt & store".to_string(),
            )
        }
    };
    let (ghl_loc_badge, ghl_loc_ph) = secret_meta("ghl_location_id");
    let (ghl_tok_badge, ghl_tok_ph) = secret_meta("ghl_api_token");
    let (ghl_wh_badge, ghl_wh_ph) = secret_meta("ghl_webhook_signing_secret");
    let (monday_tok_badge, monday_tok_ph) = secret_meta("monday_api_token");

    let payment_origins_csv = escape_html(&privacy.permissions_policy_payment_origins.join(", "));

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Privacy, Tracking &amp; Integration Secrets</h1>
                <p class="page-subtitle">Configure GDPR Cookie Consent Mode v2, first-party tag &amp; conversion tracking, global widgets, and encrypted GoHighLevel &amp; Monday.com secrets</p>
            </div>
            <div>
                <button type="button" class="btn btn-primary" onclick="document.getElementById('privacyFormSubmit').click()">Save Changes</button>
            </div>
        </div>

        <form id="privacyForm" onsubmit="savePrivacySettings(event)">
            <button type="submit" id="privacyFormSubmit" style="display: none;"></button>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header">
                    <h2 class="day-card-title">Native Zero-Bloat GDPR / Cookie Consent Banner</h2>
                    <span class="badge badge-published">&lt;2 KB Inline</span>
                </div>
                <div class="day-card-body">
                    <p style="font-size: 13px; color: var(--ink-muted); line-height: 1.6; margin-bottom: 16px;">
                        Daypress's built-in analytics are 100% cookieless by default (daily rotating SHA-256 hash). Enable this banner if you want explicit visitor consent or use third-party Analytics / Marketing scripts that set cookies.
                    </p>
                    <div style="display: flex; flex-wrap: wrap; gap: 20px; margin-bottom: 16px;">
                        <label style="display: flex; align-items: center; gap: 8px; font-weight: 600; cursor: pointer;">
                            <input type="checkbox" id="cookie_banner_enabled" {banner_chk}>
                            <span>Enable GDPR / Privacy Cookie Consent Banner on public pages</span>
                        </label>
                        <label style="display: flex; align-items: center; gap: 8px; font-weight: 500; cursor: pointer;">
                            <input type="checkbox" id="gate_builtin_analytics" {gate_chk}>
                            <span>Also require Analytics consent before firing built-in cookieless beacon</span>
                        </label>
                    </div>

                    <div style="display: grid; grid-template-columns: 1fr 2fr; gap: 16px; margin-bottom: 16px;">
                        <div class="form-group" style="margin-bottom: 0;">
                            <label class="form-label" for="cookie_banner_position">Banner Layout Position</label>
                            <select id="cookie_banner_position" class="form-select">
                                <option value="bottom-bar" {pos_bottom}>Bottom Bar (Full Width)</option>
                                <option value="floating-right" {pos_right}>Floating Card (Bottom Right)</option>
                                <option value="floating-left" {pos_left}>Floating Card (Bottom Left)</option>
                            </select>
                        </div>
                        <div class="form-group" style="margin-bottom: 0;">
                            <label class="form-label" for="cookie_banner_title">Banner Heading</label>
                            <input type="text" id="cookie_banner_title" class="form-input" value="{banner_title}">
                        </div>
                    </div>

                    <div class="form-group" style="margin-bottom: 16px;">
                        <label class="form-label" for="cookie_banner_message">Consent Message Copy</label>
                        <textarea id="cookie_banner_message" class="form-textarea" rows="2">{banner_msg}</textarea>
                    </div>

                    <div style="display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin-bottom: 18px;">
                        <div class="form-group" style="margin-bottom: 0;">
                            <label class="form-label" for="cookie_accept_all_label">Accept All Button Label</label>
                            <input type="text" id="cookie_accept_all_label" class="form-input" value="{lbl_accept}">
                        </div>
                        <div class="form-group" style="margin-bottom: 0;">
                            <label class="form-label" for="cookie_reject_label">Essential Only Button Label</label>
                            <input type="text" id="cookie_reject_label" class="form-input" value="{lbl_reject}">
                        </div>
                        <div class="form-group" style="margin-bottom: 0;">
                            <label class="form-label" for="cookie_manage_label">Preferences Button Label</label>
                            <input type="text" id="cookie_manage_label" class="form-input" value="{lbl_manage}">
                        </div>
                    </div>

                    <div style="display: grid; grid-template-columns: 1fr 1fr; gap: 16px; padding-top: 14px; border-top: 1px solid var(--border-subtle);">
                        <div class="form-group" style="margin-bottom: 0;">
                            <label class="form-label" for="analytics_scripts_html">Third-Party Analytics Scripts (gated until <code>analytics</code> consent)</label>
                            <textarea id="analytics_scripts_html" class="form-textarea" rows="3" style="font-family: var(--font-mono); font-size: 12px;" placeholder="<!-- e.g. Google Analytics / Matomo script tags -->">{analytics_scripts}</textarea>
                        </div>
                        <div class="form-group" style="margin-bottom: 0;">
                            <label class="form-label" for="marketing_scripts_html">Marketing / Pixel Scripts (gated until <code>marketing</code> consent)</label>
                            <textarea id="marketing_scripts_html" class="form-textarea" rows="3" style="font-family: var(--font-mono); font-size: 12px;" placeholder="<!-- e.g. Meta Pixel / LinkedIn Insight script tags -->">{marketing_scripts}</textarea>
                        </div>
                    </div>
                </div>
            </div>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header" style="display:flex;align-items:center;justify-content:space-between;gap:12px;">
                    <h2 class="day-card-title">Tracking, Consent Mode v2 &amp; Global Widget</h2>
                    <span class="badge badge-draft">GTM / GA4 / Ads / Meta / CSP</span>
                </div>
                <div class="day-card-body">
                    <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:14px;margin-bottom:16px;">
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="gtm_id">Google Tag Manager ID</label>
                            <input type="text" id="gtm_id" class="form-input" style="font-family:var(--font-mono);" value="{gtm_id}" placeholder="GTM-XXXXXXX">
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="ga4_id">GA4 Measurement ID</label>
                            <input type="text" id="ga4_id" class="form-input" style="font-family:var(--font-mono);" value="{ga4_id}" placeholder="G-XXXXXXXXXX">
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="google_ads_id">Google Ads ID</label>
                            <input type="text" id="google_ads_id" class="form-input" style="font-family:var(--font-mono);" value="{google_ads_id}" placeholder="AW-1234567890">
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="meta_pixel_id">Meta Pixel ID</label>
                            <input type="text" id="meta_pixel_id" class="form-input" style="font-family:var(--font-mono);" value="{meta_pixel_id}" placeholder="1417953532975544">
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="hotjar_id">Hotjar Site ID</label>
                            <input type="text" id="hotjar_id" class="form-input" style="font-family:var(--font-mono);" value="{hotjar_id}" placeholder="3456789">
                        </div>
                    </div>

                    <div style="display:grid;grid-template-columns:1fr 2fr;gap:14px;align-items:end;margin-bottom:16px;">
                        <div style="display:flex;flex-direction:column;gap:8px;padding-bottom:6px;">
                            <label style="display:flex;align-items:center;gap:8px;font-weight:500;cursor:pointer;">
                                <input type="checkbox" id="google_ads_enhanced_conversions" {ads_enh_chk}>
                                <span>Google Ads Enhanced Conversions</span>
                            </label>
                            <label style="display:flex;align-items:center;gap:8px;font-weight:500;cursor:pointer;">
                                <input type="checkbox" id="adflow_tracker_enabled" {adflow_chk}>
                                <span>Enable AdFlow Attribution Tracker</span>
                            </label>
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="adflow_tracker_url">AdFlow Tracker Script URL</label>
                            <input type="text" id="adflow_tracker_url" class="form-input" style="font-family:var(--font-mono);" value="{adflow_url}" placeholder="https://go.adpagina.nl/tracker.js">
                        </div>
                    </div>

                    <div style="display:grid;grid-template-columns:2fr 1fr;gap:14px;padding-top:14px;border-top:1px solid var(--rule);margin-bottom:14px;">
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="consent_mode">Google Consent Mode v2 Strategy</label>
                            <select id="consent_mode" class="form-select">
                                <option value="strict_opt_in" {cm_strict}>Strict Opt-In (hold tags until consent)</option>
                                <option value="consent_mode_default_denied" {cm_denied}>Consent Mode v2 Default Denied (cookieless pings)</option>
                                <option value="consent_mode_default_granted" {cm_granted}>Consent Mode v2 Default Granted</option>
                            </select>
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="consent_wait_for_update_ms"><code>wait_for_update</code> (ms)</label>
                            <input type="number" id="consent_wait_for_update_ms" class="form-input" style="font-family:var(--font-mono);" min="100" max="10000" value="{wait_ms}">
                        </div>
                    </div>

                    <div style="display:flex;flex-wrap:wrap;gap:20px;margin-bottom:16px;">
                        <label style="display:flex;align-items:center;gap:8px;font-weight:500;cursor:pointer;">
                            <input type="checkbox" id="consent_url_passthrough" {url_pt_chk}>
                            <span><code>url_passthrough</code> (preserve GCLID across pages without cookies)</span>
                        </label>
                        <label style="display:flex;align-items:center;gap:8px;font-weight:500;cursor:pointer;">
                            <input type="checkbox" id="consent_ads_data_redaction" {ads_red_chk}>
                            <span><code>ads_data_redaction</code> when ad_storage is denied</span>
                        </label>
                        <label style="display:flex;align-items:center;gap:8px;font-weight:500;cursor:pointer;">
                            <input type="checkbox" id="attribution_capture_enabled" {attr_cap_chk}>
                            <span>Capture UTM / GCLID / FBCLID first-touch attribution</span>
                        </label>
                    </div>

                    <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:14px;padding-top:14px;border-top:1px solid var(--rule);margin-bottom:16px;">
                        <div style="border:1px solid var(--rule);padding:12px;background:var(--paper);">
                            <label style="display:flex;align-items:center;gap:8px;font-weight:600;cursor:pointer;margin-bottom:8px;">
                                <input type="checkbox" id="track_tel_clicks" {tel_chk}>
                                <span>Track <code>tel:</code> Clicks</span>
                            </label>
                            <input type="text" id="tel_conversion_label" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="{tel_lbl}" placeholder="AW-XXXX/tel_label">
                        </div>
                        <div style="border:1px solid var(--rule);padding:12px;background:var(--paper);">
                            <label style="display:flex;align-items:center;gap:8px;font-weight:600;cursor:pointer;margin-bottom:8px;">
                                <input type="checkbox" id="track_mailto_clicks" {mailto_chk}>
                                <span>Track <code>mailto:</code> Clicks</span>
                            </label>
                            <input type="text" id="mailto_conversion_label" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="{mailto_lbl}" placeholder="AW-XXXX/mailto_label">
                        </div>
                        <div style="border:1px solid var(--rule);padding:12px;background:var(--paper);">
                            <label style="display:flex;align-items:center;gap:8px;font-weight:600;cursor:pointer;margin-bottom:8px;">
                                <input type="checkbox" id="track_whatsapp_clicks" {wa_chk}>
                                <span>Track WhatsApp Clicks</span>
                            </label>
                            <input type="text" id="whatsapp_conversion_label" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="{wa_lbl}" placeholder="AW-XXXX/wa_label">
                        </div>
                    </div>

                    <div style="display:grid;grid-template-columns:2fr 1fr;gap:14px;padding-top:14px;border-top:1px solid var(--rule);margin-bottom:14px;">
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="global_floating_widget_html">Global Floating Widget HTML (e.g. chat / review badge)</label>
                            <textarea id="global_floating_widget_html" class="form-textarea" rows="3" style="font-family:var(--font-mono);font-size:12px;" placeholder="<!-- Safe widget snippet -->">{widget_html}</textarea>
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="global_floating_widget_consent">Widget Consent Category</label>
                            <select id="global_floating_widget_consent" class="form-select">
                                <option value="necessary" {w_cons_nec}>Necessary (always render)</option>
                                <option value="analytics" {w_cons_ana}>Analytics Consent</option>
                                <option value="marketing" {w_cons_mkt}>Marketing Consent</option>
                            </select>
                        </div>
                    </div>

                    <div style="display:grid;grid-template-columns:1fr 1fr;gap:14px;">
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="permissions_policy_payment_origins">Permissions-Policy <code>payment=()</code> Origins (CSV)</label>
                            <input type="text" id="permissions_policy_payment_origins" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="{payment_origins_csv}" placeholder="self, https://checkout.stripe.com">
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="extra_csp_directives">Extra CSP Directives</label>
                            <input type="text" id="extra_csp_directives" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="{extra_csp}" placeholder="frame-src 'self' https://www.youtube.com;">
                        </div>
                    </div>
                </div>
            </div>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header" style="display:flex;align-items:center;justify-content:space-between;gap:12px;">
                    <h2 class="day-card-title">GoHighLevel (LeadConnector v2) Secrets</h2>
                    <span class="badge badge-published">AEAD ChaCha20-Poly1305</span>
                </div>
                <div class="day-card-body">
                    <p style="font-size: 13px; color: var(--ink-muted); line-height: 1.6; margin-bottom: 16px;">
                        Write-only encrypted credential vault stored in SQLite (<code>daypress_site_secrets</code>). Plaintext values are never returned to the browser or exposed via REST/MCP. Leave any field blank to keep its existing value.
                    </p>
                    <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:14px;margin-bottom:16px;">
                        <div class="form-group" style="margin-bottom:0;">
                            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
                                <label class="form-label" for="secret_ghl_location_id" style="margin-bottom:0;">GHL Location ID</label>
                                {ghl_loc_badge}
                            </div>
                            <div style="display:flex;gap:6px;">
                                <input type="password" id="secret_ghl_location_id" class="form-input" style="font-family:var(--font-mono);" value="" autocomplete="new-password" placeholder="{ghl_loc_ph}">
                                <button type="button" class="btn btn-secondary" onclick="clearSingleSecret('ghl_location_id')" title="Clear stored secret">Clear</button>
                            </div>
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
                                <label class="form-label" for="secret_ghl_api_token" style="margin-bottom:0;">GHL Private Integration Token</label>
                                {ghl_tok_badge}
                            </div>
                            <div style="display:flex;gap:6px;">
                                <input type="password" id="secret_ghl_api_token" class="form-input" style="font-family:var(--font-mono);" value="" autocomplete="new-password" placeholder="{ghl_tok_ph}">
                                <button type="button" class="btn btn-secondary" onclick="clearSingleSecret('ghl_api_token')" title="Clear stored secret">Clear</button>
                            </div>
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
                                <label class="form-label" for="secret_ghl_webhook_signing_secret" style="margin-bottom:0;">GHL Webhook Signing Secret</label>
                                {ghl_wh_badge}
                            </div>
                            <div style="display:flex;gap:6px;">
                                <input type="password" id="secret_ghl_webhook_signing_secret" class="form-input" style="font-family:var(--font-mono);" value="" autocomplete="new-password" placeholder="{ghl_wh_ph}">
                                <button type="button" class="btn btn-secondary" onclick="clearSingleSecret('ghl_webhook_signing_secret')" title="Clear stored secret">Clear</button>
                            </div>
                        </div>
                    </div>
                    <div style="display:flex;flex-wrap:wrap;gap:10px;align-items:center;">
                        <button type="button" class="btn btn-primary" onclick="saveGhlSecrets()">Save GHL Secrets</button>
                        <button type="button" class="btn btn-secondary" onclick="testGhlConnection()">Test GHL Connection</button>
                        <span id="ghlSecretsResult" style="font-size:13px;color:var(--ink-muted);"></span>
                    </div>
                </div>
            </div>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header" style="display:flex;align-items:center;justify-content:space-between;gap:12px;">
                    <h2 class="day-card-title">Monday.com Board Integration Secret</h2>
                    <span class="badge badge-published">AEAD ChaCha20-Poly1305</span>
                </div>
                <div class="day-card-body">
                    <p style="font-size: 13px; color: var(--ink-muted); line-height: 1.6; margin-bottom: 16px;">
                        Store your Monday.com Personal or App API v2 Token (encrypted at rest in <code>daypress_site_secrets</code>) to push FormStudio submissions directly to Monday.com boards. Create a token in Monday.com under <strong>Avatar &rarr; Developers &rarr; My Access Tokens</strong>.
                    </p>
                    <div style="max-width: 540px; margin-bottom: 16px;">
                        <div class="form-group" style="margin-bottom:0;">
                            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
                                <label class="form-label" for="secret_monday_api_token" style="margin-bottom:0;">Monday.com API v2 Token</label>
                                {monday_tok_badge}
                            </div>
                            <div style="display:flex;gap:6px;">
                                <input type="password" id="secret_monday_api_token" class="form-input" style="font-family:var(--font-mono);" value="" autocomplete="new-password" placeholder="{monday_tok_ph}">
                                <button type="button" class="btn btn-secondary" onclick="clearSingleSecret('monday_api_token')" title="Clear stored secret">Clear</button>
                            </div>
                        </div>
                    </div>
                    <div style="display:flex;flex-wrap:wrap;gap:10px;align-items:center;">
                        <button type="button" class="btn btn-primary" onclick="saveMondaySecret()">Save Monday.com Token</button>
                        <button type="button" class="btn btn-secondary" onclick="testMondayConnection()">Test Monday.com Connection</button>
                        <span id="mondaySecretsResult" style="font-size:13px;color:var(--ink-muted);"></span>
                    </div>
                </div>
            </div>

            <div class="day-card" style="margin-bottom: 20px;">
                <div class="day-card-header"><h2 class="day-card-title">Change your Privacy Policy page</h2></div>
                <div class="day-card-body">
                    <p style="font-size: 13.5px; color: var(--ink-muted); line-height: 1.6; margin-bottom: 16px;">
                        As a website owner, you may need to comply with national or international privacy laws. For example, you may need to create and display a Privacy Policy.
                    </p>
                    <div class="form-group" style="display: flex; align-items: center; gap: 12px;">
                        <label class="form-label" for="privacy_page_id" style="margin-bottom: 0;">Select a Privacy Policy page:</label>
                        <select id="privacy_page_id" class="form-select" style="max-width: 320px;">
                            {page_options}
                        </select>
                        <button type="button" class="btn btn-secondary" onclick="createPrivacyPolicyPage()">Create New Page</button>
                    </div>
                </div>
            </div>

            <div class="day-card">
                <div class="day-card-header"><h2 class="day-card-title">Privacy Policy Guide &amp; Compliance</h2></div>
                <div class="day-card-body">
                    <p style="font-size: 13px; color: var(--ink-muted); line-height: 1.6;">
                        Need help putting together your new Privacy Policy page? Check out our suggested policy text below covering comments, media cookies, embedded content, analytics, and data retention in SQLite.
                    </p>
                    <div style="background: var(--paper-raised); border: 1px solid var(--rule); border-radius: 6px; padding: 16px; margin-top: 14px; font-size: 12.5px; color: var(--ink-muted);">
                        <strong>What personal data we collect and why:</strong>
                        <ul style="padding-left: 20px; margin-top: 6px;">
                            <li><strong>Comments:</strong> When visitors leave comments, we collect data shown in comments form and IP address.</li>
                            <li><strong>Media:</strong> If you upload images, avoid uploading images with embedded location data (EXIF GPS).</li>
                            <li><strong>Cookies:</strong> If you leave a comment, you may opt-in to saving your name and email in cookies.</li>
                        </ul>
                    </div>
                </div>
            </div>
        </form>

        <script>
            function applySecretMetadataBadges(keys) {{
                if (!Array.isArray(keys)) return;
                for (const item of keys) {{
                    const badge = document.querySelector('[data-secret-badge="' + item.key + '"]');
                    const input = document.getElementById('secret_' + item.key);
                    if (badge) {{
                        if (item.configured) {{
                            badge.className = 'badge badge-published';
                            badge.textContent = 'Configured (' + (item.masked_preview || '••••••••') + ')';
                        }} else {{
                            badge.className = 'badge';
                            badge.textContent = 'Not configured';
                        }}
                    }}
                    if (input) {{
                        input.value = '';
                        input.placeholder = item.configured
                            ? ('Configured (' + (item.masked_preview || '••••••••') + ') — leave blank to keep existing')
                            : 'Not configured — enter value to encrypt & store';
                    }}
                }}
            }}

            async function refreshSecretMetadata() {{
                try {{
                    const res = await fetch('/d-admin/api/secrets');
                    if (!res.ok) return;
                    const data = await res.json();
                    applySecretMetadataBadges(data.keys);
                }} catch (_) {{}}
            }}

            async function saveGhlSecrets() {{
                const out = document.getElementById('ghlSecretsResult');
                const secrets = {{}};
                for (const k of ['ghl_location_id', 'ghl_api_token', 'ghl_webhook_signing_secret']) {{
                    const el = document.getElementById('secret_' + k);
                    if (el && el.value.trim()) {{
                        secrets[k] = el.value.trim();
                    }}
                }}
                if (Object.keys(secrets).length === 0) {{
                    showToast('Enter at least one non-empty secret value to update');
                    return;
                }}
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Encrypting & storing secrets...';
                const res = await fetch('/d-admin/api/secrets', {{
                    method: 'POST',
                    headers: {{
                        'Content-Type': 'application/json',
                        'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || ''
                    }},
                    body: JSON.stringify({{ secrets }})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    applySecretMetadataBadges(data.keys);
                    out.style.color = 'var(--moss)';
                    out.textContent = '✓ Secrets encrypted and persisted in SQLite.';
                    showToast('✓ GHL secrets encrypted & saved!');
                }} else {{
                    out.style.color = 'var(--oxide)';
                    out.textContent = data.message || 'Failed to save secrets.';
                    showToast('Failed to save GHL secrets', true);
                }}
            }}

            async function clearSingleSecret(key) {{
                const out = document.getElementById(key === 'monday_api_token' ? 'mondaySecretsResult' : 'ghlSecretsResult');
                const res = await fetch('/d-admin/api/secrets', {{
                    method: 'POST',
                    headers: {{
                        'Content-Type': 'application/json',
                        'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || ''
                    }},
                    body: JSON.stringify({{ key, clear: true }})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    applySecretMetadataBadges(data.keys);
                    if (out) {{
                        out.style.color = 'var(--ink-muted)';
                        out.textContent = 'Cleared ' + key + '.';
                    }}
                    showToast('✓ Cleared ' + key);
                }} else {{
                    showToast('Failed to clear ' + key, true);
                }}
            }}

            async function testGhlConnection() {{
                const out = document.getElementById('ghlSecretsResult');
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Testing GoHighLevel LeadConnector v2 connection...';
                const res = await fetch('/wp-json/daypress/v1/integrations/ghl/test', {{
                    method: 'POST',
                    headers: {{
                        'Content-Type': 'application/json',
                        'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || ''
                    }},
                    body: JSON.stringify({{}})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok && data.connected) {{
                    out.style.color = 'var(--moss)';
                    out.textContent = '✓ ' + (data.message || 'Connected');
                    showToast('✓ GHL connection verified!');
                }} else {{
                    out.style.color = 'var(--oxide)';
                    out.textContent = data.message || 'GHL connection test failed.';
                    showToast('GHL connection failed', true);
                }}
            }}

            async function saveMondaySecret() {{
                const out = document.getElementById('mondaySecretsResult');
                const el = document.getElementById('secret_monday_api_token');
                const token = el ? el.value.trim() : '';
                if (!token) {{
                    showToast('Enter a Monday.com API token first');
                    return;
                }}
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Encrypting & storing Monday.com token...';
                const res = await fetch('/d-admin/api/secrets', {{
                    method: 'POST',
                    headers: {{
                        'Content-Type': 'application/json',
                        'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || ''
                    }},
                    body: JSON.stringify({{ secrets: {{ monday_api_token: token }} }})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    applySecretMetadataBadges(data.keys);
                    out.style.color = 'var(--moss)';
                    out.textContent = '✓ Monday.com token encrypted and persisted in SQLite.';
                    showToast('✓ Monday.com token encrypted & saved!');
                }} else {{
                    out.style.color = 'var(--oxide)';
                    out.textContent = data.message || 'Failed to save Monday.com token.';
                    showToast('Failed to save Monday.com token', true);
                }}
            }}

            async function testMondayConnection() {{
                const out = document.getElementById('mondaySecretsResult');
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Testing Monday.com GraphQL API v2 connection...';
                const res = await fetch('/wp-json/daypress/v1/integrations/monday/test', {{
                    method: 'POST',
                    headers: {{
                        'Content-Type': 'application/json',
                        'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || ''
                    }},
                    body: JSON.stringify({{}})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok && data.connected) {{
                    out.style.color = 'var(--moss)';
                    out.textContent = '✓ ' + (data.message || 'Connected');
                    showToast('✓ Monday.com connection verified!');
                }} else {{
                    out.style.color = 'var(--oxide)';
                    out.textContent = data.message || 'Monday.com connection test failed.';
                    showToast('Monday.com connection failed', true);
                }}
            }}

            document.addEventListener('DOMContentLoaded', refreshSecretMetadata);

            async function savePrivacySettings(e) {{
                e.preventDefault();
                const originsRaw = document.getElementById('permissions_policy_payment_origins').value;
                const paymentOrigins = originsRaw.split(',').map(s => s.trim()).filter(Boolean);
                const payload = {{
                    wp_page_for_privacy_policy: parseInt(document.getElementById('privacy_page_id').value, 10) || 0,
                    cookie_banner_enabled: document.getElementById('cookie_banner_enabled').checked,
                    cookie_banner_position: document.getElementById('cookie_banner_position').value,
                    cookie_banner_title: document.getElementById('cookie_banner_title').value,
                    cookie_banner_message: document.getElementById('cookie_banner_message').value,
                    cookie_accept_all_label: document.getElementById('cookie_accept_all_label').value,
                    cookie_reject_label: document.getElementById('cookie_reject_label').value,
                    cookie_manage_label: document.getElementById('cookie_manage_label').value,
                    gate_builtin_analytics: document.getElementById('gate_builtin_analytics').checked,
                    analytics_scripts_html: document.getElementById('analytics_scripts_html').value,
                    marketing_scripts_html: document.getElementById('marketing_scripts_html').value,
                    gtm_id: document.getElementById('gtm_id').value.trim(),
                    ga4_id: document.getElementById('ga4_id').value.trim(),
                    google_ads_id: document.getElementById('google_ads_id').value.trim(),
                    google_ads_enhanced_conversions: document.getElementById('google_ads_enhanced_conversions').checked,
                    meta_pixel_id: document.getElementById('meta_pixel_id').value.trim(),
                    hotjar_id: document.getElementById('hotjar_id').value.trim(),
                    adflow_tracker_enabled: document.getElementById('adflow_tracker_enabled').checked,
                    adflow_tracker_url: document.getElementById('adflow_tracker_url').value.trim(),
                    consent_mode: document.getElementById('consent_mode').value,
                    consent_url_passthrough: document.getElementById('consent_url_passthrough').checked,
                    consent_ads_data_redaction: document.getElementById('consent_ads_data_redaction').checked,
                    consent_wait_for_update_ms: parseInt(document.getElementById('consent_wait_for_update_ms').value, 10) || 500,
                    attribution_capture_enabled: document.getElementById('attribution_capture_enabled').checked,
                    track_tel_clicks: document.getElementById('track_tel_clicks').checked,
                    tel_conversion_label: document.getElementById('tel_conversion_label').value.trim(),
                    track_mailto_clicks: document.getElementById('track_mailto_clicks').checked,
                    mailto_conversion_label: document.getElementById('mailto_conversion_label').value.trim(),
                    track_whatsapp_clicks: document.getElementById('track_whatsapp_clicks').checked,
                    whatsapp_conversion_label: document.getElementById('whatsapp_conversion_label').value.trim(),
                    global_floating_widget_html: document.getElementById('global_floating_widget_html').value,
                    global_floating_widget_consent: document.getElementById('global_floating_widget_consent').value,
                    permissions_policy_payment_origins: paymentOrigins,
                    extra_csp_directives: document.getElementById('extra_csp_directives').value.trim()
                }};
                const res = await fetch('/d-admin/api/options-privacy', {{
                    method: 'POST',
                    headers: {{
                        'Content-Type': 'application/json',
                        'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || ''
                    }},
                    body: JSON.stringify(payload)
                }});
                if (res.ok) {{
                    showToast('✓ Privacy, Tracking & Consent settings saved to SQLite!');
                }} else {{
                    showToast('Error updating privacy settings', true);
                }}
            }}

            async function createPrivacyPolicyPage() {{
                try {{
                    const res = await fetch('/wp-json/wp/v2/posts', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        body: JSON.stringify({{
                            title: 'Privacy Policy',
                            content: '<h2>Who we are</h2><p>Our website address is: ' + window.location.origin + '</p><h2>Comments</h2><p>When visitors leave comments on the site we collect the data shown in the comments form.</p>',
                            status: 'draft',
                            post_type: 'page'
                        }})
                    }});
                    if (res.ok) {{
                        const page = await res.json();
                        showToast('✓ Privacy Policy draft page created! ID: ' + page.id);
                        setTimeout(() => window.location.reload(), 600);
                    }} else {{
                        showToast('Failed to create page', true);
                    }}
                }} catch (e) {{
                    showToast('Error creating draft page', true);
                }}
            }}
        </script>
        "##,
        page_options = page_options,
        banner_chk = banner_chk,
        gate_chk = gate_chk,
        pos_bottom = pos_bottom,
        pos_right = pos_right,
        pos_left = pos_left,
        banner_title = escape_html(&privacy.cookie_banner_title),
        banner_msg = escape_html(&privacy.cookie_banner_message),
        lbl_accept = escape_html(&privacy.cookie_accept_all_label),
        lbl_reject = escape_html(&privacy.cookie_reject_label),
        lbl_manage = escape_html(&privacy.cookie_manage_label),
        analytics_scripts = escape_html(&privacy.analytics_scripts_html),
        marketing_scripts = escape_html(&privacy.marketing_scripts_html),
        gtm_id = escape_html(&privacy.gtm_id),
        ga4_id = escape_html(&privacy.ga4_id),
        google_ads_id = escape_html(&privacy.google_ads_id),
        meta_pixel_id = escape_html(&privacy.meta_pixel_id),
        hotjar_id = escape_html(&privacy.hotjar_id),
        ads_enh_chk = chk(privacy.google_ads_enhanced_conversions),
        adflow_chk = chk(privacy.adflow_tracker_enabled),
        adflow_url = escape_html(&privacy.adflow_tracker_url),
        cm_strict = cm_strict,
        cm_denied = cm_denied,
        cm_granted = cm_granted,
        wait_ms = privacy.consent_wait_for_update_ms,
        url_pt_chk = chk(privacy.consent_url_passthrough),
        ads_red_chk = chk(privacy.consent_ads_data_redaction),
        attr_cap_chk = chk(privacy.attribution_capture_enabled),
        tel_chk = chk(privacy.track_tel_clicks),
        tel_lbl = escape_html(&privacy.tel_conversion_label),
        mailto_chk = chk(privacy.track_mailto_clicks),
        mailto_lbl = escape_html(&privacy.mailto_conversion_label),
        wa_chk = chk(privacy.track_whatsapp_clicks),
        wa_lbl = escape_html(&privacy.whatsapp_conversion_label),
        widget_html = escape_html(&privacy.global_floating_widget_html),
        w_cons_nec = w_cons_nec,
        w_cons_ana = w_cons_ana,
        w_cons_mkt = w_cons_mkt,
        payment_origins_csv = payment_origins_csv,
        extra_csp = escape_html(&privacy.extra_csp_directives),
        ghl_loc_badge = ghl_loc_badge,
        ghl_loc_ph = escape_html(&ghl_loc_ph),
        ghl_tok_badge = ghl_tok_badge,
        ghl_tok_ph = escape_html(&ghl_tok_ph),
        ghl_wh_badge = ghl_wh_badge,
        ghl_wh_ph = escape_html(&ghl_wh_ph),
        monday_tok_badge = monday_tok_badge,
        monday_tok_ph = escape_html(&monday_tok_ph),
    );

    render_admin_shell("privacy", "Privacy Settings", &body, settings)
}
