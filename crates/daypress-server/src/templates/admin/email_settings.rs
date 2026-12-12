//! Settings -> Email (`/d-admin/options-email`):
//! Hybrid 2-tier Email Delivery Settings (Agency-Inherited vs. Custom Per-Site Override),
//! 4 Native Transports (Postmark, Resend, AWS SES, Generic SMTP) with AEAD-encrypted secrets,
//! 3 Delivery Safety Modes (Live, Catch-All, Log-Only), Synchronous Test Email,
//! Persistent 6x Retry Queue, and AVG/GDPR Metadata-Only Delivery Log (30d retention).

use super::layout::render_admin_shell;
use crate::email::{
    EmailStatusResponse, EMAIL_SECRET_POSTMARK_TOKEN, EMAIL_SECRET_RESEND_API_KEY,
    EMAIL_SECRET_SES_ACCESS_KEY_ID, EMAIL_SECRET_SES_SECRET_ACCESS_KEY,
    EMAIL_SECRET_SES_SMTP_PASSWORD, EMAIL_SECRET_SMTP_PASSWORD,
};
use crate::models::{DaypressSettingsResponse, EmailLogEntry, EmailQueueEntry};
use crate::templates::utils::escape_html;

fn secret_badge(status: &EmailStatusResponse, key: &str) -> (bool, String) {
    if let Some(meta) = status.secrets.iter().find(|s| s.key == key && s.configured) {
        let preview = if meta.masked_preview.trim().is_empty() {
            "encrypted"
        } else {
            meta.masked_preview.as_str()
        };
        (
            true,
            format!(
                r#"<span class="badge badge-published" style="font-size:11px;">AEAD Encrypted ({prev})</span> <button type="button" class="btn btn-secondary" style="padding:1px 6px;font-size:10.5px;min-height:auto;color:var(--oxide);" onclick="dpEmailClearSecret('{slot}')">Clear</button>"#,
                prev = escape_html(preview),
                slot = escape_html(key),
            ),
        )
    } else {
        (
            false,
            r#"<span class="badge" style="font-size:11px;">Not set</span>"#.to_string(),
        )
    }
}

pub fn render_settings_email_view(
    settings: &DaypressSettingsResponse,
    status: &EmailStatusResponse,
    queue: &[EmailQueueEntry],
    logs: &[EmailLogEntry],
) -> String {
    let cfg = &status.site_settings;
    let agency = &status.agency_relay;

    let provider_label = match status.effective_provider.as_str() {
        "postmark" => "Postmark",
        "resend" => "Resend",
        "ses" => "AWS SES",
        "smtp" => "SMTP",
        _ => "Not configured",
    };
    let source_label = match status.effective_source.as_str() {
        "agency" => "Agency Relay",
        "custom" => "Site Custom",
        "env" => "Environment",
        _ => "Unconfigured",
    };
    let mode_label = match status.delivery_mode.as_str() {
        "live" => "Live",
        "catch_all" => "Catch-All",
        "log_only" => "Log-Only",
        other => other,
    };
    let mode_badge_cls = match status.delivery_mode.as_str() {
        "live" if status.ready => "badge-published",
        "catch_all" => "badge-scheduled",
        "log_only" => "badge-draft",
        _ => "badge-trash",
    };

    let staging_banner = if status.staging_guard {
        r#"<div style="padding:12px 16px;margin-bottom:20px;background:var(--paper-raised);border:1px solid var(--ochre);border-left:4px solid var(--ochre);font-size:13px;">
            <strong style="color:var(--ink);">Automatic Staging Log-Only Guard Active</strong> &mdash;
            This staging clone is locked to <code>log_only</code> by Daypress Pro so staging tests can never send real emails to clients. Change delivery mode from Daypress Pro Site Settings if needed.
        </div>"#.to_string()
    } else if agency.available && agency.delivery_mode != "live" {
        format!(
            r#"<div style="padding:12px 16px;margin-bottom:20px;background:var(--paper-raised);border:1px solid var(--ochre);border-left:4px solid var(--ochre);font-size:13px;">
            <strong style="color:var(--ink);">Daypress Pro Safety Ceiling Active ({mode})</strong> &mdash;
            Your agency control plane currently caps this site at <code>{mode}</code>. You may tighten delivery mode here, or raise it to <code>live</code> from Daypress Pro Site Settings.
        </div>"#,
            mode = escape_html(&agency.delivery_mode)
        )
    } else {
        String::new()
    };

    let agency_info_html = if agency.available {
        format!(
            r#"<div style="padding:12px 14px;background:var(--paper);border:1px solid var(--rule);font-size:12.5px;line-height:1.6;">
                <div style="font-family:var(--font-mono);font-size:11px;text-transform:uppercase;letter-spacing:0.06em;color:var(--moss);margin-bottom:4px;">Daypress Pro Agency Relay Connected</div>
                <div>Provider: <code>{prov}</code> &middot; Default Mode: <code>{mode}</code> &middot; Default From: <code>{from}</code></div>
                {ca}
            </div>"#,
            prov = escape_html(&agency.provider),
            mode = escape_html(&agency.delivery_mode),
            from = escape_html(&agency.from_email),
            ca = if agency.catch_all_to.trim().is_empty() {
                String::new()
            } else {
                format!(
                    r#"<div>Agency Catch-All Inbox: <code>{}</code></div>"#,
                    escape_html(&agency.catch_all_to)
                )
            }
        )
    } else {
        r#"<div style="padding:12px 14px;background:var(--paper);border:1px solid var(--rule);font-size:12.5px;color:var(--ink-muted);">
            No Daypress Pro Agency Relay environment variables detected on this instance. Choose <strong>Custom Override</strong> below to configure Postmark, Resend, AWS SES, or SMTP directly on this site, or set <code>log_only</code> mode for safe local testing.
        </div>"#
            .to_string()
    };

    let (_, pm_badge) = secret_badge(status, EMAIL_SECRET_POSTMARK_TOKEN);
    let (_, rs_badge) = secret_badge(status, EMAIL_SECRET_RESEND_API_KEY);
    let (_, ses_ak_badge) = secret_badge(status, EMAIL_SECRET_SES_ACCESS_KEY_ID);
    let (_, ses_sk_badge) = secret_badge(status, EMAIL_SECRET_SES_SECRET_ACCESS_KEY);
    let (_, ses_pw_badge) = secret_badge(status, EMAIL_SECRET_SES_SMTP_PASSWORD);
    let (_, smtp_pw_badge) = secret_badge(status, EMAIL_SECRET_SMTP_PASSWORD);

    let src_agency_chk = if cfg.source != "custom" {
        "checked"
    } else {
        ""
    };
    let src_custom_chk = if cfg.source == "custom" {
        "checked"
    } else {
        ""
    };

    let prov_sel = |p: &str| if cfg.provider == p { "selected" } else { "" };
    let mode_sel = |m: &str| {
        if cfg.delivery_mode == m {
            "selected"
        } else {
            ""
        }
    };
    let sec_sel = |s: &str| {
        if cfg.smtp_security == s {
            "selected"
        } else {
            ""
        }
    };
    let ses_mode_sel = |m: &str| {
        if cfg.ses_auth_mode == m {
            "selected"
        } else {
            ""
        }
    };

    let mut queue_rows = String::new();
    for q in queue {
        let q_badge = match q.status.as_str() {
            "sent" => r#"<span class="badge badge-published">sent</span>"#,
            "pending" => r#"<span class="badge badge-scheduled">retrying</span>"#,
            "processing" => r#"<span class="badge badge-scheduled">processing</span>"#,
            "dead_letter" => r#"<span class="badge badge-trash">dead_letter</span>"#,
            _ => r#"<span class="badge badge-draft">cancelled</span>"#,
        };
        let wiped_tag = if q.body_wiped {
            r#"<span style="font-family:var(--font-mono);font-size:11px;color:var(--moss);">body wiped</span>"#
        } else {
            r#"<span style="font-family:var(--font-mono);font-size:11px;color:var(--ink-muted);">queued body</span>"#
        };
        let err_html = q
            .last_error
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|e| {
                let short: String = e.chars().take(120).collect();
                format!(
                    r#"<div style="font-size:11.5px;color:var(--oxide);margin-top:2px;">{}</div>"#,
                    escape_html(&short)
                )
            })
            .unwrap_or_default();
        let actions_html = if matches!(q.status.as_str(), "pending" | "dead_letter")
            && !q.body_wiped
        {
            format!(
                r#"<button type="button" class="btn btn-secondary" style="padding:3px 8px;font-size:11.5px;" onclick="dpEmailRetryJob({})">Retry</button>
                   <button type="button" class="btn btn-secondary" style="padding:3px 8px;font-size:11.5px;color:var(--oxide);" onclick="dpEmailCancelJob({})">Cancel</button>"#,
                q.id, q.id
            )
        } else {
            r#"<span style="font-size:11.5px;color:var(--ink-muted);">&mdash;</span>"#.to_string()
        };
        queue_rows.push_str(&format!(
            r#"<tr>
                <td style="font-family:var(--font-mono);font-size:12px;">#{id}</td>
                <td><strong>{subj}</strong><div style="font-family:var(--font-mono);font-size:11.5px;color:var(--ink-muted);">{rcpt} &middot; {cat}</div>{err_html}</td>
                <td>{q_badge}<div style="font-family:var(--font-mono);font-size:11px;color:var(--ink-muted);margin-top:2px;">{att}/{max} attempts</div></td>
                <td>{wiped_tag}<div style="font-family:var(--font-mono);font-size:11px;color:var(--ink-muted);">{retry_at}</div></td>
                <td style="text-align:right;white-space:nowrap;">{actions_html}</td>
            </tr>"#,
            id = q.id,
            subj = escape_html(&q.subject),
            rcpt = escape_html(&q.recipient),
            cat = escape_html(&q.category),
            att = q.attempts,
            max = q.max_attempts,
            retry_at = escape_html(q.sent_at.as_deref().unwrap_or(&q.next_retry_at)),
        ));
    }
    if queue_rows.is_empty() {
        queue_rows = r#"<tr><td colspan="5" style="text-align:center;padding:20px;color:var(--ink-muted);">Email retry queue is empty.</td></tr>"#.to_string();
    }

    let mut log_rows = String::new();
    for l in logs {
        let st_badge = match l.status.as_str() {
            "delivered" => r#"<span class="badge badge-published">delivered</span>"#,
            "intercepted" => r#"<span class="badge badge-scheduled">intercepted</span>"#,
            "logged_only" => r#"<span class="badge badge-draft">log_only</span>"#,
            "retrying" => r#"<span class="badge badge-scheduled">retrying</span>"#,
            "not_sent" => r#"<span class="badge badge-draft">not_sent</span>"#,
            _ => r#"<span class="badge badge-trash">failed</span>"#,
        };
        let eff_line = if !l.effective_recipient.trim().is_empty()
            && !l.effective_recipient.eq_ignore_ascii_case(&l.recipient)
        {
            format!(
                r#"<div style="font-family:var(--font-mono);font-size:11px;color:var(--ochre);">&rarr; {}</div>"#,
                escape_html(&l.effective_recipient)
            )
        } else {
            String::new()
        };
        let detail_html = if let Some(ref err) = l.error_message {
            let short: String = err.chars().take(120).collect();
            format!(
                r#"<div style="font-size:11.5px;color:var(--oxide);">{}</div>"#,
                escape_html(&short)
            )
        } else if let Some(ref mid) = l.provider_message_id {
            let short: String = mid.chars().take(40).collect();
            format!(
                r#"<div style="font-family:var(--font-mono);font-size:11px;color:var(--ink-muted);">ID: {}</div>"#,
                escape_html(&short)
            )
        } else {
            String::new()
        };
        log_rows.push_str(&format!(
            r#"<tr>
                <td style="font-family:var(--font-mono);font-size:11.5px;color:var(--ink-muted);white-space:nowrap;">{ts}</td>
                <td><span style="font-family:var(--font-mono);font-size:11px;text-transform:uppercase;color:var(--ink-muted);">{cat}</span></td>
                <td><div style="font-family:var(--font-mono);font-size:12px;">{rcpt}</div>{eff_line}</td>
                <td><strong>{subj}</strong>{detail_html}</td>
                <td style="font-family:var(--font-mono);font-size:11.5px;">{tr} <span style="color:var(--ink-muted);">({src} / {mode})</span></td>
                <td>{st_badge}<div style="font-family:var(--font-mono);font-size:11px;color:var(--ink-muted);">{lat} ms</div></td>
            </tr>"#,
            ts = escape_html(&l.created_at.chars().take(19).collect::<String>()),
            cat = escape_html(&l.category),
            rcpt = escape_html(&l.recipient),
            subj = escape_html(&l.subject),
            tr = escape_html(&l.transport),
            src = escape_html(&l.source),
            mode = escape_html(&l.delivery_mode),
            lat = l.latency_ms,
        ));
    }
    if log_rows.is_empty() {
        log_rows = r#"<tr><td colspan="6" style="text-align:center;padding:20px;color:var(--ink-muted);">No outbound email events logged yet.</td></tr>"#.to_string();
    }

    let default_test_to = if settings.email.eq_ignore_ascii_case("admin@example.com") {
        ""
    } else {
        settings.email.as_str()
    };

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Email Delivery &amp; Relay</h1>
                <p class="page-subtitle">Hybrid 2-tier email engine: Agency Relay default + per-site override (Postmark, Resend, AWS SES, SMTP), safety modes, 6&times; retry queue &amp; GDPR metadata log</p>
            </div>
            <div class="topbar-actions" style="display:flex;gap:8px;align-items:center;">
                <button type="button" class="btn btn-secondary" onclick="dpEmailProcessQueue()">Process Queue</button>
                <button type="button" class="btn btn-primary" onclick="dpEmailSaveSettings()">Save Email Settings</button>
            </div>
        </div>

        {staging_banner}

        <div class="kpi-grid" style="margin-bottom:24px;">
            <div class="kpi-card">
                <div class="kpi-label">Active Transport</div>
                <div class="kpi-value" style="font-size:32px;line-height:1.15;">{provider_label}</div>
                <div class="kpi-sub">Source: <code>{source_label}</code></div>
            </div>
            <div class="kpi-card">
                <div class="kpi-label">Delivery Mode</div>
                <div class="kpi-value" style="font-size:32px;line-height:1.15;">{mode_label}</div>
                <div class="kpi-sub"><span class="badge {mode_badge_cls}">{mode_raw}</span></div>
            </div>
            <div class="kpi-card">
                <div class="kpi-label">Retry Queue</div>
                <div class="kpi-value">{q_pending}</div>
                <div class="kpi-sub">{q_dead} dead-letter &middot; {q_sent} sent</div>
            </div>
            <div class="kpi-card">
                <div class="kpi-label">Delivered ({ret_days}d)</div>
                <div class="kpi-value">{st_ok}</div>
                <div class="kpi-sub">{st_log} log-only &middot; {st_fail} failed</div>
            </div>
        </div>

        <div style="display:grid;grid-template-columns:1.55fr 1fr;gap:24px;align-items:start;">
            <div class="day-card">
                <div class="day-card-header">
                    <h2 class="day-card-title">Transport &amp; Sender Configuration</h2>
                    <span style="font-family:var(--font-mono);font-size:11.5px;color:var(--ink-muted);">Secrets encrypted via ChaCha20-Poly1305 AEAD</span>
                </div>
                <div class="day-card-body">
                    <div class="form-group">
                        <label class="form-label">Relay Ownership</label>
                        <div style="display:flex;gap:18px;flex-wrap:wrap;margin-bottom:10px;">
                            <label style="display:inline-flex;align-items:center;gap:7px;cursor:pointer;font-size:13.5px;">
                                <input type="radio" name="dpEmailSource" value="agency" {src_agency_chk} onchange="dpEmailTogglePanels()" />
                                <span><strong>Agency Relay (Inherited)</strong> &mdash; Use Daypress Pro central relay</span>
                            </label>
                            <label style="display:inline-flex;align-items:center;gap:7px;cursor:pointer;font-size:13.5px;">
                                <input type="radio" name="dpEmailSource" value="custom" {src_custom_chk} onchange="dpEmailTogglePanels()" />
                                <span><strong>Custom Override</strong> &mdash; Configure dedicated site provider</span>
                            </label>
                        </div>
                        {agency_info_html}
                    </div>

                    <div id="dpEmailCustomProviderBox" style="padding:16px;background:var(--paper-raised);border:1px solid var(--rule);margin-bottom:16px;">
                        <div class="form-group">
                            <label class="form-label" for="dpEmailProvider">Native Email Provider</label>
                            <select id="dpEmailProvider" class="form-select" onchange="dpEmailTogglePanels()">
                                <option value="none" {prov_none}>None / Disabled</option>
                                <option value="postmark" {prov_postmark}>Postmark (Native HTTP API)</option>
                                <option value="resend" {prov_resend}>Resend (Native HTTP API)</option>
                                <option value="ses" {prov_ses}>Amazon SES (Native SigV4 API or SMTP)</option>
                                <option value="smtp" {prov_smtp}>Generic SMTP (STARTTLS / TLS)</option>
                            </select>
                        </div>

                        <div id="dpEmailFieldsPostmark" style="display:none;">
                            <div style="display:grid;grid-template-columns:1.4fr 1fr;gap:12px;">
                                <div class="form-group">
                                    <label class="form-label" for="dpPmToken">Postmark Server Token {pm_badge}</label>
                                    <input type="password" id="dpPmToken" class="form-input" placeholder="Leave blank to keep encrypted token" autocomplete="new-password" />
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="dpPmStream">Message Stream</label>
                                    <input type="text" id="dpPmStream" class="form-input" style="font-family:var(--font-mono);" value="{pm_stream}" placeholder="outbound" />
                                </div>
                            </div>
                        </div>

                        <div id="dpEmailFieldsResend" style="display:none;">
                            <div class="form-group">
                                <label class="form-label" for="dpResendKey">Resend API Key {rs_badge}</label>
                                <input type="password" id="dpResendKey" class="form-input" placeholder="re_... (leave blank to keep encrypted key)" autocomplete="new-password" />
                            </div>
                        </div>

                        <div id="dpEmailFieldsSes" style="display:none;">
                            <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
                                <div class="form-group">
                                    <label class="form-label" for="dpSesRegion">AWS Region</label>
                                    <input type="text" id="dpSesRegion" class="form-input" style="font-family:var(--font-mono);" value="{ses_region}" placeholder="eu-west-1" />
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="dpSesAuthMode">SES Auth Mode</label>
                                    <select id="dpSesAuthMode" class="form-select" onchange="dpEmailTogglePanels()">
                                        <option value="sigv4" {ses_sigv4}>Native SES v2 HTTP API (IAM SigV4)</option>
                                        <option value="smtp" {ses_smtp}>SES SMTP Relay (STARTTLS :587)</option>
                                    </select>
                                </div>
                            </div>
                            <div id="dpEmailSesSigv4" style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
                                <div class="form-group">
                                    <label class="form-label" for="dpSesAccessKey">IAM Access Key ID {ses_ak_badge}</label>
                                    <input type="password" id="dpSesAccessKey" class="form-input" placeholder="AKIA... (leave blank to keep)" autocomplete="new-password" />
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="dpSesSecretKey">IAM Secret Access Key {ses_sk_badge}</label>
                                    <input type="password" id="dpSesSecretKey" class="form-input" placeholder="Leave blank to keep encrypted secret" autocomplete="new-password" />
                                </div>
                            </div>
                            <div id="dpEmailSesSmtp" style="display:none;grid-template-columns:1fr 1fr;gap:12px;">
                                <div class="form-group">
                                    <label class="form-label" for="dpSesSmtpUser">SES SMTP Username</label>
                                    <input type="text" id="dpSesSmtpUser" class="form-input" style="font-family:var(--font-mono);" value="{ses_smtp_user}" />
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="dpSesSmtpPass">SES SMTP Password {ses_pw_badge}</label>
                                    <input type="password" id="dpSesSmtpPass" class="form-input" placeholder="Leave blank to keep encrypted password" autocomplete="new-password" />
                                </div>
                            </div>
                        </div>

                        <div id="dpEmailFieldsSmtp" style="display:none;">
                            <div style="display:grid;grid-template-columns:2fr 100px 140px;gap:10px;">
                                <div class="form-group">
                                    <label class="form-label" for="dpSmtpHost">SMTP Host</label>
                                    <input type="text" id="dpSmtpHost" class="form-input" style="font-family:var(--font-mono);" value="{smtp_host}" placeholder="smtp.postmarkapp.com" />
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="dpSmtpPort">Port</label>
                                    <input type="number" id="dpSmtpPort" class="form-input" style="font-family:var(--font-mono);" value="{smtp_port}" min="1" max="65535" />
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="dpSmtpSecurity">Security</label>
                                    <select id="dpSmtpSecurity" class="form-select">
                                        <option value="starttls" {sec_starttls}>STARTTLS</option>
                                        <option value="tls" {sec_tls}>TLS / SSL</option>
                                        <option value="none" {sec_none}>None</option>
                                    </select>
                                </div>
                            </div>
                            <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
                                <div class="form-group" style="margin-bottom:0;">
                                    <label class="form-label" for="dpSmtpUser">SMTP Username</label>
                                    <input type="text" id="dpSmtpUser" class="form-input" value="{smtp_user}" />
                                </div>
                                <div class="form-group" style="margin-bottom:0;">
                                    <label class="form-label" for="dpSmtpPass">SMTP Password {smtp_pw_badge}</label>
                                    <input type="password" id="dpSmtpPass" class="form-input" placeholder="Leave blank to keep encrypted password" autocomplete="new-password" />
                                </div>
                            </div>
                        </div>
                    </div>

                    <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
                        <div class="form-group">
                            <label class="form-label" for="dpDeliveryMode">Delivery Safety Mode</label>
                            <select id="dpDeliveryMode" class="form-select" onchange="dpEmailTogglePanels()">
                                <option value="inherit" {mode_inherit}>Inherit Agency Default ({agency_mode})</option>
                                <option value="live" {mode_live}>Live &mdash; Deliver to real recipients</option>
                                <option value="catch_all" {mode_catch_all}>Catch-All &mdash; Intercept to internal test inbox</option>
                                <option value="log_only" {mode_log_only}>Log-Only &mdash; Record in Delivery Log without sending</option>
                            </select>
                        </div>
                        <div class="form-group" id="dpCatchAllGroup">
                            <label class="form-label" for="dpCatchAllTo">Catch-All Intercept Address</label>
                            <input type="email" id="dpCatchAllTo" class="form-input" value="{catch_all_to}" placeholder="qa@onlyforward.nl" />
                        </div>
                    </div>

                    <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
                        <div class="form-group">
                            <label class="form-label" for="dpFromEmail">Custom From Email <span style="font-weight:400;color:var(--ink-muted);">(Optional)</span></label>
                            <input type="email" id="dpFromEmail" class="form-input" style="font-family:var(--font-mono);" value="{from_email}" placeholder="{eff_from}" />
                            <p class="form-hint">Verify SPF/DKIM/DMARC in Daypress Pro before setting a custom client domain.</p>
                        </div>
                        <div class="form-group">
                            <label class="form-label" for="dpFromName">Custom From Name <span style="font-weight:400;color:var(--ink-muted);">(Optional)</span></label>
                            <input type="text" id="dpFromName" class="form-input" value="{from_name}" placeholder="{eff_from_name}" />
                        </div>
                    </div>

                    <div style="display:grid;grid-template-columns:1.4fr 1fr;gap:12px;">
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="dpReplyTo">Default Reply-To <span style="font-weight:400;color:var(--ink-muted);">(Smart Reply-To overrides on forms)</span></label>
                            <input type="email" id="dpReplyTo" class="form-input" style="font-family:var(--font-mono);" value="{reply_to}" placeholder="{eff_reply_to}" />
                        </div>
                        <div class="form-group" style="margin-bottom:0;">
                            <label class="form-label" for="dpRetentionDays">Log Retention (Days, GDPR)</label>
                            <input type="number" id="dpRetentionDays" class="form-input" style="font-family:var(--font-mono);" value="{ret_days}" min="1" max="365" />
                        </div>
                    </div>
                </div>
            </div>

            <div class="day-card">
                <div class="day-card-header">
                    <h2 class="day-card-title">Synchronous Test Email</h2>
                    <span class="badge {mode_badge_cls}">{mode_label}</span>
                </div>
                <div class="day-card-body">
                    <p style="font-size:13px;color:var(--ink-muted);line-height:1.55;margin-top:0;">
                        Tests your active configuration synchronously (bypasses the retry queue) and returns immediate provider diagnostics. Respects <code>log_only</code> and <code>catch_all</code> safety guards.
                    </p>
                    <div class="form-group">
                        <label class="form-label" for="dpTestEmailTo">Recipient Email Address</label>
                        <input type="email" id="dpTestEmailTo" class="form-input" value="{default_test_to}" placeholder="you@agency.nl" />
                    </div>
                    <div class="form-group">
                        <label class="form-label" for="dpTestEmailSubject">Subject (Optional)</label>
                        <input type="text" id="dpTestEmailSubject" class="form-input" placeholder="[{site_title_esc}] Daypress test email" />
                    </div>
                    <button type="button" id="dpBtnSendTestEmail" class="btn btn-primary" style="width:100%;" onclick="dpEmailSendTest()">Send Test Email Now &rarr;</button>
                    <div id="dpTestEmailOutput" style="margin-top:12px;font-size:12.5px;font-family:var(--font-mono);white-space:pre-wrap;word-break:break-word;"></div>
                </div>
            </div>
        </div>

        <div class="day-card" style="margin-top:24px;">
            <div class="day-card-header">
                <h2 class="day-card-title">Persistent Retry Queue (6&times; Exponential Backoff)</h2>
                <button type="button" class="btn btn-secondary" style="font-size:12px;padding:4px 10px;" onclick="dpEmailProcessQueue()">Process Due Jobs Now</button>
            </div>
            <div class="day-card-body" style="padding:0;overflow-x:auto;">
                <table class="day-table">
                    <thead>
                        <tr>
                            <th>ID</th>
                            <th>Message</th>
                            <th>Status / Attempts</th>
                            <th>Privacy / Schedule</th>
                            <th style="text-align:right;">Actions</th>
                        </tr>
                    </thead>
                    <tbody>{queue_rows}</tbody>
                </table>
            </div>
        </div>

        <div class="day-card" style="margin-top:24px;">
            <div class="day-card-header">
                <div>
                    <h2 class="day-card-title">Metadata-Only Delivery Log (AVG / GDPR)</h2>
                    <div style="font-size:12px;color:var(--ink-muted);margin-top:2px;">Stores delivery metadata only &middot; {ret_days}-day automatic retention &middot; message bodies are never logged and are wiped from the queue immediately upon send</div>
                </div>
                <button type="button" class="btn btn-secondary" style="font-size:12px;padding:4px 10px;" onclick="dpEmailPruneLogs()">Prune Expired Logs</button>
            </div>
            <div class="day-card-body" style="padding:0;overflow-x:auto;">
                <table class="day-table">
                    <thead>
                        <tr>
                            <th>Timestamp</th>
                            <th>Category</th>
                            <th>Recipient</th>
                            <th>Subject / Diagnostics</th>
                            <th>Transport</th>
                            <th>Outcome</th>
                        </tr>
                    </thead>
                    <tbody>{log_rows}</tbody>
                </table>
            </div>
        </div>

        <script>
            function dpEmailTogglePanels() {{
                const srcEl = document.querySelector('input[name="dpEmailSource"]:checked');
                const isCustom = srcEl && srcEl.value === 'custom';
                const customBox = document.getElementById('dpEmailCustomProviderBox');
                if (customBox) customBox.style.display = isCustom ? 'block' : 'none';

                const prov = document.getElementById('dpEmailProvider').value;
                document.getElementById('dpEmailFieldsPostmark').style.display = prov === 'postmark' ? 'block' : 'none';
                document.getElementById('dpEmailFieldsResend').style.display = prov === 'resend' ? 'block' : 'none';
                document.getElementById('dpEmailFieldsSes').style.display = prov === 'ses' ? 'block' : 'none';
                document.getElementById('dpEmailFieldsSmtp').style.display = prov === 'smtp' ? 'block' : 'none';

                const sesMode = document.getElementById('dpSesAuthMode').value;
                document.getElementById('dpEmailSesSigv4').style.display = sesMode === 'sigv4' ? 'grid' : 'none';
                document.getElementById('dpEmailSesSmtp').style.display = sesMode === 'smtp' ? 'grid' : 'none';

                const mode = document.getElementById('dpDeliveryMode').value;
                const caGroup = document.getElementById('dpCatchAllGroup');
                if (caGroup) caGroup.style.opacity = mode === 'catch_all' ? '1' : '0.65';
            }}

            async function dpEmailSaveSettings() {{
                const srcEl = document.querySelector('input[name="dpEmailSource"]:checked');
                const payload = {{
                    source: srcEl ? srcEl.value : 'agency',
                    provider: document.getElementById('dpEmailProvider').value,
                    delivery_mode: document.getElementById('dpDeliveryMode').value,
                    catch_all_to: document.getElementById('dpCatchAllTo').value.trim(),
                    from_email: document.getElementById('dpFromEmail').value.trim(),
                    from_name: document.getElementById('dpFromName').value.trim(),
                    reply_to: document.getElementById('dpReplyTo').value.trim(),
                    postmark_stream: document.getElementById('dpPmStream').value.trim() || 'outbound',
                    ses_region: document.getElementById('dpSesRegion').value.trim() || 'eu-west-1',
                    ses_auth_mode: document.getElementById('dpSesAuthMode').value,
                    ses_smtp_user: document.getElementById('dpSesSmtpUser').value.trim(),
                    smtp_host: document.getElementById('dpSmtpHost').value.trim(),
                    smtp_port: parseInt(document.getElementById('dpSmtpPort').value, 10) || 587,
                    smtp_security: document.getElementById('dpSmtpSecurity').value,
                    smtp_user: document.getElementById('dpSmtpUser').value.trim(),
                    retention_days: parseInt(document.getElementById('dpRetentionDays').value, 10) || 30,
                }};
                const optSecret = (id, field) => {{
                    const v = (document.getElementById(id)?.value || '').trim();
                    if (v) payload[field] = v;
                }};
                optSecret('dpPmToken', 'postmark_token');
                optSecret('dpResendKey', 'resend_api_key');
                optSecret('dpSesAccessKey', 'ses_access_key_id');
                optSecret('dpSesSecretKey', 'ses_secret_access_key');
                optSecret('dpSesSmtpPass', 'ses_smtp_password');
                optSecret('dpSmtpPass', 'smtp_password');

                const res = await fetch('/wp-json/daypress/v1/email/settings', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify(payload)
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    showToast('Email settings & encrypted secrets saved');
                    setTimeout(() => window.location.reload(), 450);
                }} else {{
                    showToast(data.message || data.error || 'Failed to save email settings', true);
                }}
            }}

            async function dpEmailClearSecret(slot) {{
                const res = await fetch('/wp-json/daypress/v1/email/settings', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ clear_secrets: [slot] }})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    showToast('Cleared encrypted secret: ' + slot);
                    setTimeout(() => window.location.reload(), 350);
                }} else {{
                    showToast(data.message || data.error || 'Failed to clear secret', true);
                }}
            }}

            async function dpEmailSendTest() {{
                const to = document.getElementById('dpTestEmailTo').value.trim();
                const subject = document.getElementById('dpTestEmailSubject').value.trim();
                const out = document.getElementById('dpTestEmailOutput');
                const btn = document.getElementById('dpBtnSendTestEmail');
                if (!to) {{ showToast('Please enter a recipient email address', true); return; }}
                btn.disabled = true;
                out.style.color = 'var(--ink-muted)';
                out.textContent = 'Sending synchronous test email...';
                try {{
                    const res = await fetch('/wp-json/daypress/v1/email/test', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        body: JSON.stringify({{ to, subject: subject || undefined }})
                    }});
                    const data = await res.json().catch(() => ({{}}));
                    if (res.ok && data.success) {{
                        out.style.color = 'var(--moss)';
                        const eff = data.effective_recipient ? ' -> ' + data.effective_recipient : '';
                        const mid = data.provider_message_id ? ' (ID: ' + data.provider_message_id + ')' : '';
                        out.textContent = 'OK [' + data.status + '] via ' + data.transport + ' (' + data.source + ', mode=' + data.delivery_mode + ', ' + data.latency_ms + 'ms)' + eff + mid;
                        showToast('Test email completed (' + data.status + ')');
                        setTimeout(() => window.location.reload(), 900);
                    }} else {{
                        out.style.color = 'var(--oxide)';
                        out.textContent = 'FAILED: ' + (data.error || data.message || ('HTTP ' + res.status));
                        showToast('Test email failed', true);
                    }}
                }} finally {{
                    btn.disabled = false;
                }}
            }}

            async function dpEmailProcessQueue() {{
                const res = await fetch('/wp-json/daypress/v1/email/queue/process', {{ method: 'POST' }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    showToast('Processed ' + (data.processed || 0) + ' due email job(s)');
                    setTimeout(() => window.location.reload(), 400);
                }} else {{
                    showToast('Failed to process queue', true);
                }}
            }}

            async function dpEmailRetryJob(id) {{
                const res = await fetch('/wp-json/daypress/v1/email/queue/' + id + '/retry', {{ method: 'POST' }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    showToast('Retried job #' + id + ' (' + (data.status || 'done') + ')');
                    setTimeout(() => window.location.reload(), 450);
                }} else {{
                    showToast(data.message || data.error || 'Retry failed', true);
                }}
            }}

            async function dpEmailCancelJob(id) {{
                const res = await fetch('/wp-json/daypress/v1/email/queue/' + id + '/cancel', {{ method: 'POST' }});
                if (res.ok) {{
                    showToast('Cancelled job #' + id + ' and wiped body');
                    setTimeout(() => window.location.reload(), 350);
                }} else {{
                    showToast('Failed to cancel job', true);
                }}
            }}

            async function dpEmailPruneLogs() {{
                const res = await fetch('/wp-json/daypress/v1/email/logs/prune', {{ method: 'POST' }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok) {{
                    showToast('Pruned ' + (data.pruned_logs || 0) + ' log(s) and ' + (data.pruned_queue || 0) + ' queue item(s)');
                    setTimeout(() => window.location.reload(), 400);
                }}
            }}

            document.addEventListener('DOMContentLoaded', dpEmailTogglePanels);
        </script>
        "##,
        staging_banner = staging_banner,
        provider_label = escape_html(provider_label),
        source_label = escape_html(source_label),
        mode_label = escape_html(mode_label),
        mode_badge_cls = mode_badge_cls,
        mode_raw = escape_html(&status.delivery_mode),
        q_pending = status.queue_summary.pending + status.queue_summary.processing,
        q_dead = status.queue_summary.dead_letter,
        q_sent = status.queue_summary.sent,
        ret_days = status.retention_days,
        st_ok = status.stats_30d.delivered + status.stats_30d.intercepted,
        st_log = status.stats_30d.logged_only,
        st_fail = status.stats_30d.failed,
        src_agency_chk = src_agency_chk,
        src_custom_chk = src_custom_chk,
        agency_info_html = agency_info_html,
        prov_none = prov_sel("none"),
        prov_postmark = prov_sel("postmark"),
        prov_resend = prov_sel("resend"),
        prov_ses = prov_sel("ses"),
        prov_smtp = prov_sel("smtp"),
        pm_badge = pm_badge,
        pm_stream = escape_html(&cfg.postmark_stream),
        rs_badge = rs_badge,
        ses_region = escape_html(&cfg.ses_region),
        ses_sigv4 = ses_mode_sel("sigv4"),
        ses_smtp = ses_mode_sel("smtp"),
        ses_ak_badge = ses_ak_badge,
        ses_sk_badge = ses_sk_badge,
        ses_smtp_user = escape_html(&cfg.ses_smtp_user),
        ses_pw_badge = ses_pw_badge,
        smtp_host = escape_html(&cfg.smtp_host),
        smtp_port = cfg.smtp_port,
        sec_starttls = sec_sel("starttls"),
        sec_tls = sec_sel("tls"),
        sec_none = sec_sel("none"),
        smtp_user = escape_html(&cfg.smtp_user),
        smtp_pw_badge = smtp_pw_badge,
        mode_inherit = mode_sel("inherit"),
        mode_live = mode_sel("live"),
        mode_catch_all = mode_sel("catch_all"),
        mode_log_only = mode_sel("log_only"),
        agency_mode = escape_html(&agency.delivery_mode),
        catch_all_to = escape_html(&cfg.catch_all_to),
        from_email = escape_html(&cfg.from_email),
        eff_from = escape_html(&status.effective_from_email),
        from_name = escape_html(&cfg.from_name),
        eff_from_name = escape_html(&status.effective_from_name),
        reply_to = escape_html(&cfg.reply_to),
        eff_reply_to = escape_html(&status.effective_reply_to),
        default_test_to = escape_html(default_test_to),
        site_title_esc = escape_html(&settings.title),
        queue_rows = queue_rows,
        log_rows = log_rows,
    );

    render_admin_shell("email", "Email Delivery", &body, settings)
}
