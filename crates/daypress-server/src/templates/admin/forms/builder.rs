//! Dedicated Form Builder Studio (`/d-admin/forms/new`, `/d-admin/forms/edit?id=X`, `/d-admin/forms?form_id=X`).
//! Features a 3-pane visual canvas + inspector, multi-step switcher, interactive live preview,
//! 1-click Embed & Link ("Koppelen"), visual Notifications & Conditional Routing, Settings & Anti-Spam,
//! and Integrations & GoHighLevel CRM Sync Queue.

use super::builder_script::render_builder_script;
use super::safe_inline_json;
use super::styles::FORMS_STYLES;
use crate::adapters::database::crm_sync::{CrmSyncJob, CrmSyncQueueSummary};
use crate::adapters::database::secrets_repo::SecretMetadata;
use crate::email::EmailStatusResponse;
use crate::models::{
    DaypressForm, DaypressSettingsResponse, FormAttachTarget, FormFieldSchema, FormPlacement,
    FormSettings,
};
use crate::templates::admin::layout::render_admin_shell;
use crate::templates::utils::escape_html;

#[allow(clippy::too_many_arguments)]
pub fn render_form_builder(
    settings: &DaypressSettingsResponse,
    form: Option<&DaypressForm>,
    initial_preset_title: Option<&str>,
    initial_preset_fields: Option<&[FormFieldSchema]>,
    initial_preset_settings: Option<&FormSettings>,
    entry_count: i64,
    placements: &[FormPlacement],
    attach_targets: &[FormAttachTarget],
    crm_jobs: &[CrmSyncJob],
    crm_summary: &CrmSyncQueueSummary,
    secret_meta: &[SecretMetadata],
    email_status: Option<&EmailStatusResponse>,
    is_new_nav: bool,
) -> String {
    let (edit_id, edit_title_raw, fields_vec, parsed_settings) = if let Some(f) = form {
        let parsed_fields: Vec<FormFieldSchema> =
            serde_json::from_str(&f.schema_json).unwrap_or_default();
        let mut ps: FormSettings = serde_json::from_str(&f.settings_json).unwrap_or_default();
        ps.captcha_secret_key.clear();
        (f.id, f.title.clone(), parsed_fields, ps)
    } else {
        let t = initial_preset_title
            .map(ToString::to_string)
            .unwrap_or_else(|| "Contact Form".to_string());
        let flds = initial_preset_fields
            .map(|s| s.to_vec())
            .unwrap_or_else(|| {
                crate::adapters::database::plugins_seo::starter_form_preset("contact").1
            });
        let mut ps = initial_preset_settings.cloned().unwrap_or_default();
        ps.captcha_secret_key.clear();
        (0, t, flds, ps)
    };

    let raw_legacy_secret_present = form
        .and_then(|f| serde_json::from_str::<FormSettings>(&f.settings_json).ok())
        .is_some_and(|s| !s.captcha_secret_key.trim().is_empty());

    let cap_secret_form_key = format!("captcha_secret_key:form:{}", edit_id);
    let cap_secret_meta = if edit_id > 0 {
        secret_meta
            .iter()
            .find(|m| m.key == cap_secret_form_key && m.configured)
            .or_else(|| {
                secret_meta
                    .iter()
                    .find(|m| m.key == "captcha_secret_key" && m.configured)
            })
    } else {
        secret_meta
            .iter()
            .find(|m| m.key == "captcha_secret_key" && m.configured)
    };
    let cap_secret_configured = cap_secret_meta.is_some() || raw_legacy_secret_present;
    let cap_secret_placeholder = if cap_secret_configured {
        "Configured (leave blank to keep existing)"
    } else {
        "Enter Captcha Secret Key"
    };
    let cap_secret_badge = if let Some(meta) = cap_secret_meta {
        let preview = if meta.masked_preview.trim().is_empty() {
            "encrypted"
        } else {
            meta.masked_preview.as_str()
        };
        format!(
            r#"<span class="badge badge-published" style="font-size:11px;">Encrypted ({})</span>"#,
            escape_html(preview)
        )
    } else if raw_legacy_secret_present {
        r#"<span class="badge badge-draft" style="font-size:11px;">Configured (Save to encrypt)</span>"#
            .to_string()
    } else {
        r#"<span class="badge" style="font-size:11px;">Not configured</span>"#.to_string()
    };

    let resolve_ghl_secret_badge = |base_key: &str| -> (bool, String) {
        let form_key = format!("{base_key}:form:{edit_id}");
        let found = if edit_id > 0 {
            secret_meta
                .iter()
                .find(|m| m.key == form_key && m.configured)
                .or_else(|| {
                    secret_meta
                        .iter()
                        .find(|m| m.key == base_key && m.configured)
                })
        } else {
            secret_meta
                .iter()
                .find(|m| m.key == base_key && m.configured)
        };
        if let Some(meta) = found {
            let preview = if meta.masked_preview.trim().is_empty() {
                "encrypted"
            } else {
                meta.masked_preview.as_str()
            };
            let scope_lbl = if meta.key.contains(":form:") {
                "Form override"
            } else {
                "Configured"
            };
            (
                true,
                format!(
                    r#"<span class="badge badge-published" data-ghl-secret-badge="{key}" style="font-size:11px;">{scope} ({prev})</span>"#,
                    key = escape_html(base_key),
                    scope = scope_lbl,
                    prev = escape_html(preview)
                ),
            )
        } else {
            (
                false,
                format!(
                    r#"<span class="badge" data-ghl-secret-badge="{key}" style="font-size:11px;">Not configured</span>"#,
                    key = escape_html(base_key)
                ),
            )
        }
    };
    let (ghl_token_ok, ghl_token_badge) = resolve_ghl_secret_badge("ghl_api_token");
    let (ghl_location_ok, ghl_location_badge) = resolve_ghl_secret_badge("ghl_location_id");
    let ghl_creds_ready = ghl_token_ok && ghl_location_ok;
    let ghl_creds_note_cls = if ghl_creds_ready {
        "dpf-ghl-creds-note is-ready"
    } else {
        "dpf-ghl-creds-note is-missing"
    };
    let ghl_creds_note_text = if ghl_creds_ready {
        "Site credentials are encrypted and ready for live LeadConnector v2 sync."
    } else {
        "Live CRM sync requires both ghl_api_token and ghl_location_id in Privacy &amp; Secrets (Dry-Run works without credentials)."
    };

    let (monday_token_ok, monday_token_badge) = resolve_ghl_secret_badge("monday_api_token");
    let monday_creds_note_cls = if monday_token_ok {
        "dpf-ghl-creds-note is-ready"
    } else {
        "dpf-ghl-creds-note is-missing"
    };
    let monday_creds_note_text = if monday_token_ok {
        "Encrypted Monday.com API v2 token is ready. Use Load Boards &amp; Columns to inspect your workspace."
    } else {
        "Live Monday.com sync requires monday_api_token in Privacy &amp; Secrets (Dry-Run works without credentials)."
    };

    let initial_fields_json =
        safe_inline_json(&serde_json::to_string(&fields_vec).unwrap_or_else(|_| "[]".to_string()));
    let initial_settings_json = safe_inline_json(
        &serde_json::to_string(&parsed_settings).unwrap_or_else(|_| "{}".to_string()),
    );
    let initial_placements_json =
        safe_inline_json(&serde_json::to_string(placements).unwrap_or_else(|_| "[]".to_string()));

    let mut target_options_html = String::new();
    for t in attach_targets {
        let mode_lbl = match t.editor_mode.as_str() {
            "daystudio" => "DayStudio",
            "canvas" => "Canvas",
            _ => "Blocks",
        };
        target_options_html.push_str(&format!(
            r#"<option value="{id}">[{ptype}] {title} ({mode}{st})</option>"#,
            id = t.id,
            ptype = escape_html(&t.post_type),
            title = escape_html(&t.title),
            mode = mode_lbl,
            st = if t.status != "publish" {
                format!(", {}", escape_html(&t.status))
            } else {
                String::new()
            }
        ));
    }
    if target_options_html.is_empty() {
        target_options_html = r#"<option value="">No pages or posts yet</option>"#.to_string();
    }

    // Build CRM queue rows (relevant jobs for this form first, or site-wide if new/empty)
    let scoped_jobs: Vec<&CrmSyncJob> = if edit_id > 0 {
        let own: Vec<&CrmSyncJob> = crm_jobs.iter().filter(|j| j.form_id == edit_id).collect();
        if own.is_empty() {
            crm_jobs.iter().take(25).collect()
        } else {
            own.into_iter().take(40).collect()
        }
    } else {
        crm_jobs.iter().take(25).collect()
    };

    let mut crm_queue_rows = String::new();
    for job in &scoped_jobs {
        let status_badge = match job.status.as_str() {
            "succeeded" => r#"<span class="badge badge-published">succeeded</span>"#,
            "dry_run" => r#"<span class="badge badge-draft">dry_run</span>"#,
            "dead_letter" => {
                r#"<span class="dpf-meta-pill dpf-meta-pill-danger" style="margin:0;">dead_letter</span>"#
            }
            "processing" => r#"<span class="badge badge-scheduled">processing</span>"#,
            _ => r#"<span class="badge">pending</span>"#,
        };
        let payload_preview: String = job.payload_json.chars().take(1200).collect();
        let err_short: String = job
            .last_error
            .as_deref()
            .unwrap_or("")
            .chars()
            .take(120)
            .collect();
        crm_queue_rows.push_str(&format!(
            r#"<tr>
                <td style="font-family:var(--font-mono);font-size:12px;">#{jid}</td>
                <td style="font-family:var(--font-mono);font-size:12px;">Entry #{eid} / Form #{fid}</td>
                <td style="font-family:var(--font-mono);font-size:12px;">{provider} / {action}</td>
                <td>{status_badge}<div style="font-size:11.5px;color:var(--ink-muted);font-family:var(--font-mono);margin-top:2px;">Attempts {attempts}/{max_attempts}</div></td>
                <td style="font-size:12px;">{contact_html}{err_html}<details style="margin-top:4px;"><summary style="cursor:pointer;font-size:11.5px;color:var(--press);font-family:var(--font-mono);">Payload Preview</summary><pre style="margin:4px 0 0 0;padding:6px 8px;background:var(--paper-sunk);font-size:11px;font-family:var(--font-mono);white-space:pre-wrap;word-break:break-word;">{payload}</pre></details></td>
                <td><button type="button" class="btn btn-secondary" style="min-height:26px;padding:3px 9px;font-size:12px;" onclick="retryCrmJob({jid})">Retry</button></td>
            </tr>"#,
            jid = job.id,
            eid = job.entry_id,
            fid = job.form_id,
            provider = escape_html(&job.provider),
            action = escape_html(&job.action),
            status_badge = status_badge,
            attempts = job.attempt_count,
            max_attempts = job.max_attempts,
            contact_html = job
                .contact_id
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|c| {
                    let lbl = if job.provider == "monday" { "Item" } else { "Contact" };
                    format!(r#"<div style="font-family:var(--font-mono);">{lbl}: {}</div>"#, escape_html(c))
                })
                .unwrap_or_default(),
            err_html = if err_short.is_empty() {
                String::new()
            } else {
                format!(r#"<div style="color:var(--danger);">{}</div>"#, escape_html(&err_short))
            },
            payload = escape_html(&payload_preview)
        ));
    }
    if crm_queue_rows.is_empty() {
        crm_queue_rows = r#"<tr><td colspan="6" style="text-align:center;color:var(--ink-muted);padding:18px;">No CRM / Monday.com sync jobs queued yet.</td></tr>"#.to_string();
    }

    let id_badge_text = if edit_id > 0 {
        format!("#{edit_id}")
    } else {
        "New".to_string()
    };
    let shortcode_val = if edit_id > 0 {
        format!(r#"[daypress_form id="{edit_id}"]"#)
    } else {
        "Save form to generate shortcode".to_string()
    };
    let endpoint_val = if edit_id > 0 {
        format!("/wp-json/daypress/v1/forms/{edit_id}/submit")
    } else {
        "/wp-json/daypress/v1/forms/{id}/submit".to_string()
    };
    let entries_link = if edit_id > 0 {
        format!(
            r#"<a id="dpfEntriesLink" href="/d-admin/forms/entries?form_id={edit_id}" class="btn btn-secondary">Entries ({entry_count})</a>"#
        )
    } else {
        r#"<a id="dpfEntriesLink" href="/d-admin/forms/entries" class="btn btn-secondary" style="display:none;">Entries (0)</a>"#.to_string()
    };

    let ghl_static_tags_csv = escape_html(&parsed_settings.ghl_static_tags.join(", "));
    let ghl_standard_map_json =
        serde_json::to_string_pretty(&parsed_settings.ghl_standard_field_map)
            .unwrap_or_else(|_| "{}".to_string());
    let ghl_attribution_map_json =
        serde_json::to_string_pretty(&parsed_settings.ghl_attribution_field_map)
            .unwrap_or_else(|_| "{}".to_string());
    let ghl_tag_rules_json = serde_json::to_string_pretty(&parsed_settings.ghl_tag_rules)
        .unwrap_or_else(|_| "[]".to_string());
    let monday_column_mappings_json =
        serde_json::to_string_pretty(&parsed_settings.monday_column_mappings)
            .unwrap_or_else(|_| "[]".to_string());
    let step_titles_csv = escape_html(&parsed_settings.step_titles.join(", "));

    let builder_js = render_builder_script(
        edit_id,
        &initial_fields_json,
        &initial_settings_json,
        &initial_placements_json,
    );

    let redir_is_prg =
        parsed_settings.redirect_mode == "prg_303" || parsed_settings.redirect_mode == "redirect";

    let email_status_banner_html = if let Some(es) = email_status {
        let prov = match es.effective_provider.as_str() {
            "postmark" => "Postmark",
            "resend" => "Resend",
            "ses" => "AWS SES",
            "smtp" => "SMTP",
            _ => "Not configured",
        };
        let src = match es.effective_source.as_str() {
            "agency" => "Agency Relay",
            "custom" => "Site Override",
            "env" => "Environment",
            _ => "Unconfigured",
        };
        let (mode_cls, mode_lbl, note_txt) = if !es.ready {
            (
                "dpf-meta-pill dpf-meta-pill-danger",
                "Not Configured",
                "Submissions are still saved to Lead Vault, but notification emails cannot send until you configure Email Delivery."
                    .to_string(),
            )
        } else {
            match es.delivery_mode.as_str() {
                "log_only" => (
                    "badge badge-draft",
                    "Log-Only",
                    "Safe preview/staging mode: form emails are recorded in the Delivery Log without sending externally."
                        .to_string(),
                ),
                "catch_all" => (
                    "badge badge-scheduled",
                    "Catch-All Intercept",
                    format!(
                        "All form emails are intercepted and rerouted to {}.",
                        if es.effective_catch_all_to.is_empty() {
                            "(no catch-all address set)"
                        } else {
                            es.effective_catch_all_to.as_str()
                        }
                    ),
                ),
                _ => (
                    "badge badge-published",
                    "Live Delivery",
                    format!(
                        "Ready to deliver via {prov} ({src}) from {}. Smart Reply-To automatically replies to the submitter.",
                        es.effective_from_email
                    ),
                ),
            }
        };
        format!(
            r#"<div id="dpfEmailStatusBanner" style="display:flex;align-items:center;justify-content:space-between;gap:14px;flex-wrap:wrap;padding:12px 16px;margin-bottom:16px;background:var(--paper-raised);border:1px solid var(--rule);border-left:3px solid {border_col};">
                <div style="display:flex;flex-direction:column;gap:4px;">
                    <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
                        <span style="font-family:var(--font-mono);font-size:11px;text-transform:uppercase;letter-spacing:0.06em;color:var(--ink-muted);">Site Email Delivery</span>
                        <span class="{mode_cls}" style="margin:0;font-size:11px;">{mode_lbl}</span>
                        <span style="font-family:var(--font-mono);font-size:11.5px;color:var(--ink);">{prov} &middot; {src}</span>
                    </div>
                    <div style="font-size:12.5px;color:var(--ink-muted);">{note}</div>
                </div>
                <a href="/d-admin/options-email" class="btn btn-secondary" style="min-height:28px;padding:4px 11px;font-size:12px;white-space:nowrap;">Configure Email Settings &rarr;</a>
            </div>"#,
            border_col = if !es.ready {
                "var(--oxide)"
            } else if es.delivery_mode == "live" {
                "var(--moss)"
            } else {
                "var(--ochre)"
            },
            mode_cls = mode_cls,
            mode_lbl = mode_lbl,
            prov = escape_html(prov),
            src = escape_html(src),
            note = escape_html(&note_txt),
        )
    } else {
        String::new()
    };

    let body = format!(
        r##"
        {FORMS_STYLES}
        <div class="dpf-studio-wrap">
            <!-- Sticky Top Studio Bar -->
            <div class="dpf-studio-topbar">
                <div class="dpf-studio-topbar-row">
                    <div class="dpf-studio-title-group">
                        <a href="/d-admin/forms" class="dpf-back-link">&larr; All Forms</a>
                        <h1 class="sr-only">Form Builder — {edit_title_esc}</h1>
                        <input type="text" id="dpfFormTitle" class="dpf-title-inline" value="{edit_title_esc}" placeholder="Form title" aria-label="Form title" oninput="dpfMarkDirty()" />
                        <span id="dpfFormIdChip" class="dpf-id-chip">{id_badge_text}</span>
                        <span id="dpfDirtyBadge" class="dpf-dirty-state">
                            <span class="dpf-dirty-dot"></span>
                            <span id="dpfDirtyLabel">{saved_lbl}</span>
                        </span>
                    </div>
                    <div class="dpf-studio-actions">
                        <button type="button" id="dpfPreviewToggleBtn" class="btn btn-secondary" onclick="dpfTogglePreview()">Live Preview</button>
                        <button type="button" class="btn btn-secondary" onclick="dpfOpenSchemaModal()">Schema JSON</button>
                        {entries_link}
                        <button type="button" id="dpfSaveBtn" class="btn btn-primary" onclick="dpfSaveForm()">Save Form</button>
                    </div>
                </div>
                <div class="dpf-studio-tabs" role="tablist" aria-label="Form Builder Sections">
                    <button type="button" class="dpf-studio-tab is-active" role="tab" aria-selected="true" data-tab="build" onclick="dpfSwitchTab('build', this)">Build <span id="dpfTabFieldsCount" class="dpf-tab-count">{field_count}</span></button>
                    <button type="button" class="dpf-studio-tab" role="tab" aria-selected="false" data-tab="embed" onclick="dpfSwitchTab('embed', this)">Embed &amp; Link <span id="dpfTabPlacesCount" class="dpf-tab-count">{placements_count}</span></button>
                    <button type="button" class="dpf-studio-tab" role="tab" aria-selected="false" data-tab="notifications" onclick="dpfSwitchTab('notifications', this)">Notifications</button>
                    <button type="button" class="dpf-studio-tab" role="tab" aria-selected="false" data-tab="settings" onclick="dpfSwitchTab('settings', this)">Settings &amp; Anti-Spam</button>
                    <button type="button" class="dpf-studio-tab" role="tab" aria-selected="false" data-tab="integrations" onclick="dpfSwitchTab('integrations', this)">Integrations &amp; CRM</button>
                </div>
            </div>

            <!-- TAB 1: 3-PANE VISUAL BUILDER -->
            <section id="dpf-panel-build" class="dpf-tab-panel is-active" role="tabpanel">
                <div class="dpf-builder-grid">
                    <!-- Left Palette -->
                    <aside class="dpf-palette-pane" aria-label="Field palette">
                        <div>
                            <div class="dpf-palette-group-title">Basic Fields</div>
                            <div class="dpf-palette-grid">
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'text')" onclick="dpfAddField('text')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="4 7 4 4 20 4 20 7"></polyline><line x1="9" y1="20" x2="15" y2="20"></line><line x1="12" y1="4" x2="12" y2="20"></line></svg>
                                    <span>Text</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'email')" onclick="dpfAddField('email')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 4h16c1.1 0 2 .9 2 2v12c0 1.1-.9 2-2 2H4c-1.1 0-2-.9-2-2V6c0-1.1.9-2 2-2z"></path><polyline points="22,6 12,13 2,6"></polyline></svg>
                                    <span>Email</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'tel')" onclick="dpfAddField('tel')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72c.127.96.361 1.903.7 2.81a2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45c.907.339 1.85.573 2.81.7A2 2 0 0 1 22 16.92z"></path></svg>
                                    <span>Phone</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'textarea')" onclick="dpfAddField('textarea')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="4" y1="6" x2="20" y2="6"></line><line x1="4" y1="12" x2="20" y2="12"></line><line x1="4" y1="18" x2="14" y2="18"></line></svg>
                                    <span>Paragraph</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'number')" onclick="dpfAddField('number')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="4" y1="9" x2="20" y2="9"></line><line x1="4" y1="15" x2="20" y2="15"></line><line x1="10" y1="3" x2="8" y2="21"></line><line x1="16" y1="3" x2="14" y2="21"></line></svg>
                                    <span>Number</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'url')" onclick="dpfAddField('url')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"></path><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"></path></svg>
                                    <span>Website</span>
                                </button>
                            </div>
                        </div>

                        <div>
                            <div class="dpf-palette-group-title">Choices &amp; Consent</div>
                            <div class="dpf-palette-grid">
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'select')" onclick="dpfAddField('select')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="5" width="18" height="14" rx="2"></rect><polyline points="9 11 12 14 15 11"></polyline></svg>
                                    <span>Dropdown</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'radio')" onclick="dpfAddField('radio')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"></circle><circle cx="12" cy="12" r="3" fill="currentColor"></circle></svg>
                                    <span>Radio</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'checkbox_group')" onclick="dpfAddField('checkbox_group')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="3" width="18" height="18" rx="2"></rect><polyline points="9 11 12 14 20 6"></polyline></svg>
                                    <span>Multi-Check</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'checkbox')" onclick="dpfAddField('checkbox')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="9 11 12 14 22 4"></polyline><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"></path></svg>
                                    <span>Checkbox</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" style="grid-column: span 2;" draggable="true" ondragstart="dpfPaletteDragStart(event, 'consent')" onclick="dpfAddField('consent')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"></path></svg>
                                    <span>GDPR Consent</span>
                                </button>
                            </div>
                        </div>

                        <div>
                            <div class="dpf-palette-group-title">Advanced &amp; Funnel</div>
                            <div class="dpf-palette-grid">
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'range')" onclick="dpfAddField('range')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="4" y1="12" x2="20" y2="12"></line><circle cx="14" cy="12" r="3" fill="var(--paper-raised)"></circle></svg>
                                    <span>Slider</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'dual_range')" onclick="dpfAddField('dual_range')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="4" y1="12" x2="20" y2="12"></line><circle cx="9" cy="12" r="2.5" fill="var(--paper-raised)"></circle><circle cx="16" cy="12" r="2.5" fill="var(--paper-raised)"></circle></svg>
                                    <span>Dual Range</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'file')" onclick="dpfAddField('file')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="17 8 12 3 7 8"></polyline><line x1="12" y1="3" x2="12" y2="15"></line></svg>
                                    <span>File Upload</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'date')" onclick="dpfAddField('date')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="4" width="18" height="18" rx="2"></rect><line x1="16" y1="2" x2="16" y2="6"></line><line x1="8" y1="2" x2="8" y2="6"></line><line x1="3" y1="10" x2="21" y2="10"></line></svg>
                                    <span>Date</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'time')" onclick="dpfAddField('time')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"></circle><polyline points="12 7 12 12 15 15"></polyline></svg>
                                    <span>Time</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" draggable="true" ondragstart="dpfPaletteDragStart(event, 'calculated')" onclick="dpfAddField('calculated')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="4" y="2" width="16" height="20" rx="2"></rect><line x1="8" y1="6" x2="16" y2="6"></line><line x1="8" y1="12" x2="10" y2="12"></line><line x1="14" y1="12" x2="16" y2="12"></line><line x1="8" y1="16" x2="10" y2="16"></line><line x1="14" y1="16" x2="16" y2="16"></line></svg>
                                    <span>Formula</span>
                                </button>
                                <button type="button" class="dpf-palette-btn" style="grid-column: span 2;" draggable="true" ondragstart="dpfPaletteDragStart(event, 'hidden')" onclick="dpfAddField('hidden')">
                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"></path><line x1="1" y1="1" x2="23" y2="23"></line></svg>
                                    <span>Hidden Field</span>
                                </button>
                            </div>
                        </div>

                        <div style="border-top: 1px solid var(--rule); padding-top: 12px;">
                            <div class="dpf-palette-group-title">Starter Presets</div>
                            <div class="dpf-preset-list">
                                <button type="button" class="dpf-preset-btn" onclick="dpfLoadPreset('contact')"><span>Contact Form</span><span style="color:var(--ink-muted);font-size:11px;">4 fields</span></button>
                                <button type="button" class="dpf-preset-btn" onclick="dpfLoadPreset('quote')"><span>Quote Funnel</span><span style="color:var(--ink-muted);font-size:11px;">2 steps</span></button>
                                <button type="button" class="dpf-preset-btn" onclick="dpfLoadPreset('callback')"><span>Callback Request</span><span style="color:var(--ink-muted);font-size:11px;">3 fields</span></button>
                                <button type="button" class="dpf-preset-btn" onclick="dpfLoadPreset('application')"><span>Document Upload</span><span style="color:var(--ink-muted);font-size:11px;">File + notes</span></button>
                            </div>
                        </div>
                    </aside>

                    <!-- Center Interactive Canvas -->
                    <div class="dpf-canvas-pane">
                        <div id="dpfPreviewBanner" class="dpf-preview-banner" style="display: none;">
                            <span>Interactive Preview Mode &mdash; test multi-step navigation, sliders, conditional visibility, and formulas without saving entries.</span>
                            <button type="button" class="btn btn-secondary" style="min-height: 28px; padding: 3px 10px; font-size: 12px;" onclick="dpfTogglePreview()">Back to Editor</button>
                        </div>

                        <div id="dpfStepBar" class="dpf-step-bar">
                            <div id="dpfStepPills" class="dpf-step-pills"></div>
                            <div style="display: flex; gap: 6px; align-items: center;">
                                <button type="button" class="btn btn-secondary" style="min-height: 28px; padding: 3px 10px; font-size: 12px;" onclick="dpfAddStep()">+ Add Step</button>
                            </div>
                        </div>

                        <div class="dpf-canvas-sheet" ondragover="dpfCanvasDragOver(event)" ondrop="dpfCanvasDrop(event)">
                            <div class="dpf-canvas-sheet-head" id="dpfCanvasHead">
                                <div style="flex: 1 1 240px;">
                                    <div id="dpfCanvasStepLabel" style="font-size: 12px; font-weight: 600; color: var(--ink-muted); margin-bottom: 4px;">Form Fields</div>
                                    <input type="text" id="dpfStepTitleInput" class="form-input" style="display: none; max-width: 340px; font-size: 13.5px; padding: 4px 8px;" placeholder="Step title (e.g. Contact Details)" oninput="dpfUpdateActiveStepTitle(this.value)" />
                                </div>
                                <span id="dpfCanvasFieldSummary" style="font-size: 12px; color: var(--ink-muted); font-variant-numeric: tabular-nums;"></span>
                            </div>

                            <div id="dpfCanvasEditorArea">
                                <div id="dpfCanvasGrid" class="dpf-canvas-grid"></div>
                                <div class="dpf-canvas-footer">
                                    <span style="font-size: 12px; color: var(--ink-muted);">Click any field to edit properties, or drag to reorder.</span>
                                    <button type="button" class="btn btn-primary" onclick="dpfSwitchTab('settings', document.querySelector('.dpf-studio-tab[data-tab=settings]'))">
                                        <span id="dpfCanvasSubmitPreview">{submit_lbl_esc}</span>
                                    </button>
                                </div>
                            </div>

                            <div id="dpfCanvasPreviewArea" style="display: none;"></div>
                        </div>
                    </div>

                    <!-- Right Contextual Field Inspector -->
                    <aside class="dpf-inspector-pane" aria-label="Field properties">
                        <div class="dpf-inspector-head">
                            <h3 id="dpfInspectorTitle">Field Settings</h3>
                            <span id="dpfInspectorTypeBadge" class="dpf-id-chip" style="display: none;"></span>
                        </div>
                        <div id="dpfInspectorBody"></div>
                    </aside>
                </div>
            </section>

            <!-- TAB 2: EMBED & LINK ("KOPPELEN") -->
            <section id="dpf-panel-embed" class="dpf-tab-panel" role="tabpanel">
                <div class="dpf-panel-container">
                    <div class="dpf-settings-grid">
                        <div class="day-card" style="margin-bottom: 0;">
                            <div class="day-card-header"><h2 class="day-card-title">Embed Codes &amp; Endpoint</h2></div>
                            <div class="day-card-body" style="display: flex; flex-direction: column; gap: 14px;">
                                <div>
                                    <label class="form-label" style="font-size: 13px;">WordPress / Daypress Shortcode</label>
                                    <div class="dpf-joined-input">
                                        <input type="text" id="dpfEmbedTabShortcode" class="form-input" readonly value="{shortcode_esc}" />
                                        <button type="button" class="btn btn-secondary" onclick="dpfCopyText(document.getElementById('dpfEmbedTabShortcode').value)">Copy</button>
                                    </div>
                                    <p class="form-hint">Use in Block Editor, Classic Editor, or DayStudio Shortcode / Form widgets.</p>
                                </div>
                                <div>
                                    <label class="form-label" style="font-size: 13px;">Direct REST Submit Endpoint</label>
                                    <div class="dpf-joined-input">
                                        <input type="text" id="dpfEmbedTabEndpoint" class="form-input" readonly value="{endpoint_esc}" />
                                        <button type="button" class="btn btn-secondary" onclick="dpfCopyText(document.getElementById('dpfEmbedTabEndpoint').value)">Copy</button>
                                    </div>
                                    <p class="form-hint">Accepts <code>application/json</code>, <code>application/x-www-form-urlencoded</code>, and <code>multipart/form-data</code>.</p>
                                </div>
                                <div>
                                    <label class="form-label" style="font-size: 13px;">AI / MCP Attach Snippet</label>
                                    <pre id="dpfMcpAttachSnippet" style="margin:0;padding:10px 12px;background:var(--paper-sunk);border:1px solid var(--rule);border-radius:3px;font-size:11.5px;overflow-x:auto;"></pre>
                                </div>
                            </div>
                        </div>

                        <div class="day-card" style="margin-bottom: 0;">
                            <div class="day-card-header"><h2 class="day-card-title">Link Form to a Page or Post</h2></div>
                            <div class="day-card-body" style="display: flex; flex-direction: column; gap: 14px;">
                                <div id="dpfEmbedSaveNotice" style="display: {unsaved_embed_disp}; padding: 10px 12px; background: var(--ochre-wash); border: 1px solid var(--ochre); border-radius: 3px; font-size: 12.5px; color: var(--ochre);">
                                    Save this form first to generate its ID before linking it to a page.
                                </div>
                                <div>
                                    <label class="form-label" style="font-size: 13px;">Attach to Existing Page / Post</label>
                                    <div style="display: grid; grid-template-columns: minmax(0, 1fr) 180px; gap: 8px; margin-bottom: 8px;">
                                        <select id="dpfBuilderAttachTarget" class="form-select">{target_options_html}</select>
                                        <select id="dpfBuilderAttachPos" class="form-select">
                                            <option value="append">Append to bottom</option>
                                            <option value="prepend">Prepend to top</option>
                                        </select>
                                    </div>
                                    <div style="display: flex; gap: 8px;">
                                        <input type="text" id="dpfBuilderAttachHeading" class="form-input" placeholder="Optional heading above the form" />
                                        <button type="button" id="dpfBuilderAttachBtn" class="btn btn-primary" style="white-space: nowrap;" onclick="dpfAttachCurrentForm(this)">Link to Page</button>
                                    </div>
                                </div>

                                <div style="border-top: 1px solid var(--rule); padding-top: 14px;">
                                    <label class="form-label" style="font-size: 13px;">Create a New Page with This Form</label>
                                    <div style="display: flex; gap: 8px;">
                                        <input type="text" id="dpfBuilderNewPageTitle" class="form-input" placeholder="Page title (e.g. Contact)" value="{edit_title_esc}" />
                                        <select id="dpfBuilderNewPageStatus" class="form-select" style="width: 132px; flex-shrink: 0;">
                                            <option value="publish">Published</option>
                                            <option value="draft">Draft</option>
                                        </select>
                                        <button type="button" id="dpfBuilderCreatePageBtn" class="btn btn-secondary" style="white-space: nowrap;" onclick="dpfCreatePageWithCurrentForm(this)">Create Page</button>
                                    </div>
                                </div>
                            </div>
                        </div>
                    </div>

                    <div class="day-card" style="margin-bottom: 0;">
                        <div class="day-card-header">
                            <h2 class="day-card-title">Where This Form Is Linked</h2>
                            <span id="dpfEmbedPlacementMeta" style="font-size: 12px; color: var(--ink-muted);"></span>
                        </div>
                        <div class="day-card-body">
                            <div id="dpfBuilderPlacementsList" style="display: flex; flex-direction: column; gap: 8px;"></div>
                        </div>
                    </div>
                </div>
            </section>

            <!-- TAB 3: NOTIFICATIONS & CONDITIONAL ROUTING -->
            <section id="dpf-panel-notifications" class="dpf-tab-panel" role="tabpanel">
                <div class="dpf-panel-container">
                    {email_status_banner_html}
                    <div class="dpf-settings-grid">
                        <div class="day-card" style="margin-bottom: 0;">
                            <div class="day-card-header"><h2 class="day-card-title">Admin Notification Email</h2></div>
                            <div class="day-card-body">
                                <div class="form-group">
                                    <label class="form-label" for="form_recipient_email">Recipient Email(s)</label>
                                    <input type="text" id="form_recipient_email" class="form-input" value="{edit_email}" placeholder="sales@company.com, info@company.com" oninput="dpfMarkDirty()" />
                                    <p class="form-hint">Comma-separated addresses notified on every valid submission.</p>
                                </div>
                                <div class="form-group" style="margin-bottom: 0;">
                                    <label class="form-label" for="form_email_subject">Subject Template</label>
                                    <input type="text" id="form_email_subject" class="form-input" value="{email_subj}" placeholder="[Daypress Form] New submission: {{{{form_title}}}}" oninput="dpfMarkDirty()" />
                                    <div id="dpfSubjectMergeTags" class="dpf-merge-bar"></div>
                                </div>
                            </div>
                        </div>

                        <div class="day-card" style="margin-bottom: 0;">
                            <div class="day-card-header">
                                <h2 class="day-card-title">Visitor Auto-Responder</h2>
                                <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; font-weight: 500; cursor: pointer;">
                                    <input type="checkbox" id="form_auto_resp_enabled" {auto_resp_checked} onchange="dpfMarkDirty(); dpfRenderAutoRespPreview();" />
                                    <span>Enabled</span>
                                </label>
                            </div>
                            <div class="day-card-body">
                                <div style="display: grid; grid-template-columns: 150px 1fr; gap: 10px;">
                                    <div class="form-group">
                                        <label class="form-label" for="form_auto_resp_field">Email Field Key</label>
                                        <input type="text" id="form_auto_resp_field" class="form-input" style="font-family: var(--font-mono);" value="{auto_resp_field}" placeholder="email" oninput="dpfMarkDirty()" />
                                    </div>
                                    <div class="form-group">
                                        <label class="form-label" for="form_auto_resp_subj">Confirmation Subject</label>
                                        <input type="text" id="form_auto_resp_subj" class="form-input" value="{auto_resp_subj}" placeholder="We received your message — {{{{form_title}}}}" oninput="dpfMarkDirty(); dpfRenderAutoRespPreview();" />
                                    </div>
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="form_auto_resp_body">Message Body</label>
                                    <textarea id="form_auto_resp_body" rows="4" class="form-textarea" placeholder="Hi {{{{name}}}}, thank you for contacting us..." oninput="dpfMarkDirty(); dpfRenderAutoRespPreview();">{auto_resp_body}</textarea>
                                    <div id="dpfAutoRespMergeTags" class="dpf-merge-bar"></div>
                                </div>
                                <div id="dpfAutoRespPreviewBox" style="padding: 10px 12px; background: var(--paper-sunk); border: 1px solid var(--rule); border-radius: 3px; font-size: 12.5px; color: var(--ink-muted);"></div>
                            </div>
                        </div>
                    </div>

                    <div class="day-card" style="margin-bottom: 0;">
                        <div class="day-card-header">
                            <h2 class="day-card-title">Conditional Email Routing</h2>
                            <button type="button" class="btn btn-secondary" style="min-height: 28px; padding: 3px 10px; font-size: 12px;" onclick="dpfAddCondRoute()">+ Add Route Rule</button>
                        </div>
                        <div class="day-card-body">
                            <p class="form-hint" style="margin: 0 0 12px 0;">Route submissions to additional recipients when a field matches a specific condition (e.g. send enterprise inquiries directly to sales@).</p>
                            <div id="dpfCondRoutesList" style="display: flex; flex-direction: column; gap: 8px;"></div>
                        </div>
                    </div>
                </div>
            </section>

            <!-- TAB 4: SETTINGS & ANTI-SPAM -->
            <section id="dpf-panel-settings" class="dpf-tab-panel" role="tabpanel">
                <div class="dpf-panel-container">
                    <div class="dpf-settings-grid">
                        <div class="day-card" style="margin-bottom: 0;">
                            <div class="day-card-header"><h2 class="day-card-title">Confirmation, Redirect &amp; Multi-Step</h2></div>
                            <div class="day-card-body">
                                <div class="form-group">
                                    <label class="form-label" for="form_submit_label">Submit Button Label</label>
                                    <input type="text" id="form_submit_label" class="form-input" value="{submit_lbl_esc}" oninput="dpfSyncSubmitPreview(); dpfMarkDirty();" />
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="form_success_msg">Inline Success Message</label>
                                    <input type="text" id="form_success_msg" class="form-input" value="{edit_success}" oninput="dpfMarkDirty()" />
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="form_redirect_url">Redirect URL after Submit (Optional)</label>
                                    <input type="text" id="form_redirect_url" class="form-input" value="{redirect_url}" placeholder="/thank-you/" oninput="dpfMarkDirty()" />
                                </div>
                                <div class="dpf-two-col-grid" style="margin-bottom: 14px;">
                                    <div class="form-group" style="margin: 0;">
                                        <label class="form-label" for="form_redirect_mode">Redirect Mode</label>
                                        <select id="form_redirect_mode" class="form-select" onchange="dpfMarkDirty()">
                                            <option value="ajax" {redir_ajax}>AJAX (Inline / JS Redirect)</option>
                                            <option value="prg_303" {redir_prg}>PRG 303 (Hard Redirect + Token)</option>
                                        </select>
                                    </div>
                                    <div style="display: flex; align-items: flex-end; padding-bottom: 6px;">
                                        <label style="display: inline-flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 500; cursor: pointer;">
                                            <input type="checkbox" id="form_thankyou_guard" {thankyou_guard_checked} onchange="dpfMarkDirty()" />
                                            <span>Thank-You Page Guard (<code>dp_lead</code>)</span>
                                        </label>
                                    </div>
                                </div>
                                <div class="form-group" style="margin-bottom: 10px;">
                                    <label class="form-label" for="form_step_titles">Multi-Step Titles (comma-separated)</label>
                                    <input type="text" id="form_step_titles" class="form-input" value="{step_titles_csv}" placeholder="Step 1: Project Scope, Step 2: Contact" oninput="dpfSyncStepTitlesFromInput(); dpfMarkDirty();" />
                                </div>
                                <label style="display: inline-flex; align-items: center; gap: 7px; font-size: 13px; cursor: pointer;">
                                    <input type="checkbox" id="form_show_progress_bar" {show_progress_checked} onchange="dpfMarkDirty()" />
                                    <span>Show progress bar on multi-step forms</span>
                                </label>
                            </div>
                        </div>

                        <div class="day-card" style="margin-bottom: 0;">
                            <div class="day-card-header"><h2 class="day-card-title">Anti-Spam &amp; Security</h2></div>
                            <div class="day-card-body">
                                <div style="margin-bottom: 14px;">
                                    <label style="display: inline-flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 500; cursor: pointer;">
                                        <input type="checkbox" id="form_enable_honeypot" {enable_honeypot_checked} onchange="dpfMarkDirty()" />
                                        <span>Enable invisible honeypot trap (quarantines bots to Spam)</span>
                                    </label>
                                </div>
                                <div class="dpf-two-col-grid" style="margin-bottom: 14px;">
                                    <div class="form-group" style="margin: 0;">
                                        <label class="form-label" for="form_min_sec">Min Submit Time (seconds)</label>
                                        <input type="number" id="form_min_sec" class="form-input" value="{min_sec}" min="0" max="60" oninput="dpfMarkDirty()" />
                                    </div>
                                    <div class="form-group" style="margin: 0;">
                                        <label class="form-label" for="form_rate_limit">Rate Limit (per IP / min)</label>
                                        <input type="number" id="form_rate_limit" class="form-input" value="{rate_limit}" min="1" max="500" oninput="dpfMarkDirty()" />
                                    </div>
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="form_captcha_provider">Captcha Provider</label>
                                    <select id="form_captcha_provider" class="form-select" onchange="dpfMarkDirty()">
                                        <option value="none" {cap_none}>None (Honeypot + Time Trap)</option>
                                        <option value="turnstile" {cap_turnstile}>Cloudflare Turnstile</option>
                                        <option value="hcaptcha" {cap_hcaptcha}>hCaptcha</option>
                                    </select>
                                </div>
                                <div class="form-group">
                                    <label class="form-label" for="form_captcha_site">Captcha Site Key</label>
                                    <input type="text" id="form_captcha_site" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{cap_site}" placeholder="0x..." oninput="dpfMarkDirty()" />
                                </div>
                                <div class="form-group" style="margin-bottom: 0;">
                                    <label class="form-label" for="form_captcha_secret" style="display: flex; justify-content: space-between; align-items: center;">
                                        <span>Captcha Secret Key</span>
                                        {cap_secret_badge}
                                    </label>
                                    <input type="password" id="form_captcha_secret" class="form-input" value="" placeholder="{cap_secret_placeholder}" autocomplete="new-password" oninput="dpfMarkDirty()" />
                                    <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--ink-muted); margin-top: 6px; cursor: pointer;">
                                        <input type="checkbox" id="form_clear_captcha_secret" onchange="dpfMarkDirty()" />
                                        <span>Clear stored encrypted captcha secret on save</span>
                                    </label>
                                </div>
                            </div>
                        </div>
                    </div>
                </div>
            </section>

            <!-- TAB 5: INTEGRATIONS, TRACKING & GOHIGHLEVEL CRM -->
            <section id="dpf-panel-integrations" class="dpf-tab-panel" role="tabpanel">
                <div class="dpf-panel-container">
                    <div class="dpf-settings-grid">
                        <div class="day-card" style="margin-bottom: 0;">
                            <div class="day-card-header"><h2 class="day-card-title">Lead Scoring, Conversion Tracking &amp; Webhook</h2></div>
                            <div class="day-card-body">
                                <div class="dpf-two-col-grid" style="margin-bottom: 14px;">
                                    <div style="display: flex; align-items: center;">
                                        <label style="display: inline-flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 500; cursor: pointer;">
                                            <input type="checkbox" id="form_lead_scoring_enabled" {lead_scoring_checked} onchange="dpfMarkDirty()" />
                                            <span>Enable Lead Scoring</span>
                                        </label>
                                    </div>
                                    <div class="form-group" style="margin: 0;">
                                        <label class="form-label" for="form_lead_score_formula">Score Formula</label>
                                        <select id="form_lead_score_formula" class="form-select" onchange="dpfMarkDirty()">
                                            <option value="sum_clamped_1_10" {score_clamped}>Sum Clamped (1–10)</option>
                                            <option value="raw_sum" {score_raw}>Raw Sum</option>
                                            <option value="offset_minus_2_1_10" {score_offset}>Offset -2 Clamped (1–10)</option>
                                        </select>
                                    </div>
                                </div>
                                <div class="dpf-two-col-grid">
                                    <div class="form-group">
                                        <label class="form-label" for="form_conversion_event_name">DataLayer Event Name</label>
                                        <input type="text" id="form_conversion_event_name" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{conversion_event_name}" placeholder="generate_lead" oninput="dpfMarkDirty()" />
                                    </div>
                                    <div class="form-group">
                                        <label class="form-label" for="form_gtag_send_to">Google Ads <code>gtag send_to</code></label>
                                        <input type="text" id="form_gtag_send_to" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{gtag_send_to}" placeholder="AW-123456789/AbCdEf" oninput="dpfMarkDirty()" />
                                    </div>
                                    <div class="form-group">
                                        <label class="form-label" for="form_fbq_event_name">Meta Pixel Event (<code>fbq</code>)</label>
                                        <input type="text" id="form_fbq_event_name" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{fbq_event_name}" placeholder="Lead" oninput="dpfMarkDirty()" />
                                    </div>
                                    <div class="form-group">
                                        <label class="form-label" for="form_adflow_lead_label">AdFlow Lead Label</label>
                                        <input type="text" id="form_adflow_lead_label" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{adflow_lead_label}" placeholder="consultation_quote" oninput="dpfMarkDirty()" />
                                    </div>
                                </div>
                                <div class="form-group" style="margin-bottom: 0;">
                                    <label class="form-label" for="form_webhook_url">Outbound Webhook URL (JSON POST)</label>
                                    <input type="url" id="form_webhook_url" class="form-input" value="{webhook_url}" placeholder="https://hooks.zapier.com/..." oninput="dpfMarkDirty()" />
                                    <p class="form-hint">Validated against SSRF rules before dispatch. Private/loopback URLs are rejected.</p>
                                </div>
                            </div>
                        </div>

                        <div class="day-card" style="margin-bottom: 0;">
                            <div class="day-card-header">
                                <h2 class="day-card-title">GoHighLevel (LeadConnector v2) CRM</h2>
                                <div style="display: flex; gap: 12px; align-items: center; flex-wrap: wrap;">
                                    <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; font-weight: 500; cursor: pointer;">
                                        <input type="checkbox" id="form_ghl_enabled" {ghl_enabled_checked} onchange="dpfMarkDirty()" />
                                        <span>Sync Leads</span>
                                    </label>
                                    <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; cursor: pointer;" title="Include native LeadConnector v2 attributionSource (UTMs, gclid, fbclid, url, referrer) in contact upserts">
                                        <input type="checkbox" id="form_ghl_send_attribution_source" {ghl_send_attribution_source_checked} onchange="dpfMarkDirty()" />
                                        <span>Attribution Source</span>
                                    </label>
                                    <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; cursor: pointer;">
                                        <input type="checkbox" id="form_ghl_dry_run" {ghl_dry_run_checked} onchange="dpfMarkDirty()" />
                                        <span>Dry-Run</span>
                                    </label>
                                </div>
                            </div>
                            <div class="day-card-body">
                                <div class="dpf-ghl-creds-bar" id="dpfGhlCredsBar">
                                    <div class="dpf-ghl-creds-items">
                                        <span class="dpf-ghl-cred-item">
                                            <span>API Token</span>
                                            <code>ghl_api_token</code>
                                            {ghl_token_badge}
                                        </span>
                                        <span class="dpf-ghl-cred-item">
                                            <span>Location ID</span>
                                            <code>ghl_location_id</code>
                                            {ghl_location_badge}
                                        </span>
                                    </div>
                                    <a href="/d-admin/options-privacy" class="btn btn-secondary" style="min-height: 26px; padding: 3px 9px; font-size: 12px;">Manage Credentials &rarr;</a>
                                    <div class="{ghl_creds_note_cls}">{ghl_creds_note_text}</div>
                                </div>
                                <div class="dpf-ghl-meta-row">
                                    <div class="form-group">
                                        <label class="form-label" for="form_ghl_api_version">API Version</label>
                                        <input type="text" id="form_ghl_api_version" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{ghl_api_version}" placeholder="2021-07-28" oninput="dpfMarkDirty()" />
                                    </div>
                                    <div class="form-group">
                                        <label class="form-label" for="form_ghl_static_tags">Static Contact Tags (CSV)</label>
                                        <input type="text" id="form_ghl_static_tags" class="form-input" value="{ghl_static_tags_csv}" placeholder="website-lead, daypress-form" oninput="dpfMarkDirty()" />
                                    </div>
                                </div>
                                <div class="form-group" style="margin-bottom: 0;">
                                    <label class="form-label" for="form_ghl_note_template">CRM Contact Note Template</label>
                                    <textarea id="form_ghl_note_template" rows="3" class="form-textarea" oninput="dpfMarkDirty()">{ghl_note_template}</textarea>
                                    <div id="dpfGhlMergeTags" class="dpf-merge-bar"></div>
                                </div>
                            </div>
                        </div>
                    </div>

                    <!-- GoHighLevel Field Mapping & Conditional Tag Rules (Visual Row Editors + 2-Way JSON) -->
                    <div class="day-card" style="margin-bottom: 0;">
                        <div class="day-card-header">
                            <h2 class="day-card-title">GoHighLevel Field Mapping &amp; Conditional Tag Rules</h2>
                            <span style="font-size: 12px; color: var(--ink-muted);">Visual rules sync 2-way with saved FormSettings</span>
                        </div>
                        <div class="day-card-body" style="display: flex; flex-direction: column; gap: 18px;">
                            <div class="dpf-ghl-maps-grid">
                                <div>
                                    <div class="dpf-ghl-section-head">
                                        <h3>Standard Field Map</h3>
                                        <button type="button" id="dpfAddGhlStdBtn" class="btn btn-secondary" style="min-height: 26px; padding: 3px 9px; font-size: 12px;" onclick="dpfAddGhlStandardRow()">+ Add Field Map</button>
                                    </div>
                                    <p class="form-hint" style="margin: 0 0 10px 0;">Map a form field to a GoHighLevel contact field (e.g. <code>email</code>, <code>phone</code>, <code>postalCode</code>) to override automatic matching.</p>
                                    <div id="dpfGhlStandardMapList" class="dpf-ghl-rows-list"></div>
                                </div>
                                <div>
                                    <div class="dpf-ghl-section-head">
                                        <h3>Attribution &amp; Lead Score Map</h3>
                                        <button type="button" id="dpfAddGhlAttrBtn" class="btn btn-secondary" style="min-height: 26px; padding: 3px 9px; font-size: 12px;" onclick="dpfAddGhlAttrRow()">+ Add Attribution Map</button>
                                    </div>
                                    <p class="form-hint" style="margin: 0 0 10px 0;">Send captured UTM / click IDs or <code>lead_score</code> into a GHL custom field key (e.g. <code>contact.gclid</code> or <code>id:cf_123</code>).</p>
                                    <div id="dpfGhlAttributionMapList" class="dpf-ghl-rows-list"></div>
                                </div>
                            </div>

                            <div style="border-top: 1px solid var(--rule); padding-top: 16px;">
                                <div class="dpf-ghl-section-head">
                                    <h3>Conditional CRM Tag Rules</h3>
                                    <button type="button" id="dpfAddGhlTagBtn" class="btn btn-secondary" style="min-height: 26px; padding: 3px 9px; font-size: 12px;" onclick="dpfAddGhlTagRule()">+ Add Tag Rule</button>
                                </div>
                                <p class="form-hint" style="margin: 0 0 10px 0;">Apply dynamic GoHighLevel contact tags when a field matches a value, by prefix, by source page slug, or when click IDs / lead scores are present.</p>
                                <div id="dpfGhlTagRulesList" class="dpf-ghl-rows-list"></div>
                            </div>

                            <details id="dpfGhlAdvancedJsonDetails" style="border-top: 1px solid var(--rule); padding-top: 12px;">
                                <summary style="cursor: pointer; font-size: 12.5px; font-weight: 600; color: var(--ink-muted);">Advanced JSON (2-Way Sync)</summary>
                                <div class="dpf-ghl-json-grid">
                                    <div>
                                        <label class="form-label" for="form_ghl_standard_map" style="font-size: 12px;">Standard Field Map JSON</label>
                                        <textarea id="form_ghl_standard_map" rows="4" class="form-textarea" style="font-family: var(--font-mono); font-size: 12px;" oninput="dpfOnGhlJsonInput('standard')">{ghl_standard_map_json}</textarea>
                                    </div>
                                    <div>
                                        <label class="form-label" for="form_ghl_attribution_map" style="font-size: 12px;">Attribution Field Map JSON</label>
                                        <textarea id="form_ghl_attribution_map" rows="4" class="form-textarea" style="font-family: var(--font-mono); font-size: 12px;" oninput="dpfOnGhlJsonInput('attribution')">{ghl_attribution_map_json}</textarea>
                                    </div>
                                    <div>
                                        <label class="form-label" for="form_ghl_tag_rules" style="font-size: 12px;">Tag Rules JSON</label>
                                        <textarea id="form_ghl_tag_rules" rows="4" class="form-textarea" style="font-family: var(--font-mono); font-size: 12px;" oninput="dpfOnGhlJsonInput('tagRules')">{ghl_tag_rules_json}</textarea>
                                    </div>
                                </div>
                                <div style="display: flex; justify-content: flex-end; margin-top: 10px;">
                                    <button type="button" class="btn btn-secondary" style="min-height: 28px; padding: 3px 10px; font-size: 12px;" onclick="dpfApplyGhlJsonToVisual(false)">Sync JSON to Visual Rows</button>
                                </div>
                            </details>
                        </div>
                    </div>

                    <!-- Monday.com Board Integration -->
                    <div class="day-card" style="margin-bottom: 0;">
                        <div class="day-card-header" style="flex-wrap: wrap;">
                            <h2 class="day-card-title">Monday.com Board Integration</h2>
                            <div style="display: flex; gap: 12px; align-items: center; flex-wrap: wrap;">
                                <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; font-weight: 500; cursor: pointer;">
                                    <input type="checkbox" id="form_monday_enabled" {monday_enabled_checked} onchange="dpfMarkDirty()" />
                                    <span>Sync to Board</span>
                                </label>
                                <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; cursor: pointer;" title="Post a follow-up item Update comment containing all submitted fields, attribution, and lead score">
                                    <input type="checkbox" id="form_monday_create_update_note" {monday_update_note_checked} onchange="dpfMarkDirty()" />
                                    <span>Post Item Update</span>
                                </label>
                                <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; cursor: pointer;" title="Automatically create missing Status or Dropdown labels on the board when permitted">
                                    <input type="checkbox" id="form_monday_create_labels" {monday_create_labels_checked} onchange="dpfMarkDirty()" />
                                    <span>Auto-Create Labels</span>
                                </label>
                                <label style="display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; cursor: pointer;">
                                    <input type="checkbox" id="form_monday_dry_run" {monday_dry_run_checked} onchange="dpfMarkDirty()" />
                                    <span>Dry-Run</span>
                                </label>
                            </div>
                        </div>
                        <div class="day-card-body" style="display: flex; flex-direction: column; gap: 16px;">
                            <div class="dpf-ghl-creds-bar" id="dpfMondayCredsBar">
                                <div class="dpf-ghl-creds-items">
                                    <span class="dpf-ghl-cred-item">
                                        <span>API Token</span>
                                        <code>monday_api_token</code>
                                        {monday_token_badge}
                                    </span>
                                </div>
                                <div style="display: flex; gap: 6px; align-items: center; flex-wrap: wrap;">
                                    <button type="button" id="dpfLoadMondayBoardsBtn" class="btn btn-secondary" style="min-height: 26px; padding: 3px 9px; font-size: 12px;" onclick="dpfLoadMondayBoards()">Load Boards &amp; Columns</button>
                                    <a href="/d-admin/options-privacy" class="btn btn-secondary" style="min-height: 26px; padding: 3px 9px; font-size: 12px;">Manage Credentials &rarr;</a>
                                </div>
                                <div class="{monday_creds_note_cls}" id="dpfMondayStatusNote">{monday_creds_note_text}</div>
                            </div>

                            <div class="dpf-two-col-grid">
                                <div class="form-group" style="margin-bottom: 0;">
                                    <label class="form-label" for="form_monday_board_id">Board ID (numeric)</label>
                                    <div style="display: flex; gap: 6px;">
                                        <input type="text" id="form_monday_board_id" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{monday_board_id}" placeholder="1234567890" oninput="dpfMarkDirty()" />
                                        <button type="button" id="dpfInspectMondayBoardBtn" class="btn btn-secondary" style="white-space: nowrap; font-size: 12px;" onclick="dpfLoadMondayBoardDetails()">Inspect Board</button>
                                    </div>
                                    <select id="dpfMondayBoardPicker" class="form-select" style="display: none; margin-top: 6px; font-size: 12.5px;" onchange="dpfSelectMondayBoard(this.value)"></select>
                                    <p class="form-hint">Found in the Monday.com board URL (<code>/boards/1234567890</code>), or click <strong>Load Boards &amp; Columns</strong>.</p>
                                </div>
                                <div class="form-group" style="margin-bottom: 0;">
                                    <label class="form-label" for="form_monday_group_id">Group ID (optional)</label>
                                    <input type="text" id="form_monday_group_id" list="dpfMondayGroupsList" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{monday_group_id}" placeholder="topics (blank = top group)" oninput="dpfMarkDirty()" />
                                    <datalist id="dpfMondayGroupsList"></datalist>
                                    <p class="form-hint">Leave blank to create items in the board's default top group.</p>
                                </div>
                                <div class="form-group" style="margin-bottom: 0;">
                                    <label class="form-label" for="form_monday_item_name_template">Item Name Template</label>
                                    <input type="text" id="form_monday_item_name_template" class="form-input" value="{monday_item_name_template}" placeholder="{{{{name}}}} — {{{{company}}}}" oninput="dpfMarkDirty()" />
                                    <div id="dpfMondayItemNameMergeTags" class="dpf-merge-bar"></div>
                                </div>
                                <div class="form-group" style="margin-bottom: 0;">
                                    <label class="form-label" for="form_monday_api_version">API Version Header</label>
                                    <input type="text" id="form_monday_api_version" class="form-input" style="font-family: var(--font-mono); font-size: 12.5px;" value="{monday_api_version}" placeholder="current" oninput="dpfMarkDirty()" />
                                    <p class="form-hint">Use <code>current</code> (recommended) or a pinned quarterly version such as <code>2026-10</code>.</p>
                                </div>
                            </div>

                            <div class="form-group" style="margin-bottom: 0;">
                                <label class="form-label" for="form_monday_update_template">Item Update Note Template (optional)</label>
                                <textarea id="form_monday_update_template" rows="3" class="form-textarea" placeholder="Leave blank for an automatic structured overview of all fields, attribution, and lead score." oninput="dpfMarkDirty()">{monday_update_template}</textarea>
                                <div id="dpfMondayUpdateMergeTags" class="dpf-merge-bar"></div>
                            </div>

                            <div style="border-top: 1px solid var(--rule); padding-top: 16px;">
                                <div class="dpf-ghl-section-head">
                                    <h3>Board Column Mappings</h3>
                                    <button type="button" id="dpfAddMondayColBtn" class="btn btn-secondary" style="min-height: 26px; padding: 3px 9px; font-size: 12px;" onclick="dpfAddMondayMapping()">+ Add Column Mapping</button>
                                </div>
                                <p class="form-hint" style="margin: 0 0 10px 0;">Map form fields, UTM/attribution metadata, <code>lead_score</code>, or static values (e.g. Status = <code>New Lead</code>) to Monday.com column IDs. Columns auto-format by type and safely fall back to the Update Note if rejected.</p>
                                <datalist id="dpfMondayColumnsList"></datalist>
                                <div id="dpfMondayColumnMappingsList" class="dpf-ghl-rows-list"></div>
                            </div>

                            <details id="dpfMondayAdvancedJsonDetails" style="border-top: 1px solid var(--rule); padding-top: 12px;">
                                <summary style="cursor: pointer; font-size: 12.5px; font-weight: 600; color: var(--ink-muted);">Advanced Monday.com Column Mappings JSON (2-Way Sync)</summary>
                                <div style="margin-top: 8px;">
                                    <label class="form-label" for="form_monday_column_mappings" style="font-size: 12px;">Column Mappings JSON</label>
                                    <textarea id="form_monday_column_mappings" rows="5" class="form-textarea" style="font-family: var(--font-mono); font-size: 12px;" oninput="dpfOnMondayJsonInput()">{monday_column_mappings_json}</textarea>
                                </div>
                                <div style="display: flex; justify-content: flex-end; margin-top: 10px;">
                                    <button type="button" class="btn btn-secondary" style="min-height: 28px; padding: 3px 10px; font-size: 12px;" onclick="dpfApplyMondayJsonToVisual(false)">Sync JSON to Visual Rows</button>
                                </div>
                            </details>
                        </div>
                    </div>

                    <!-- GoHighLevel CRM Sync Queue -->
                    <div class="day-card" style="margin-bottom: 0;">
                        <div class="day-card-header" style="flex-wrap: wrap;">
                            <h2 class="day-card-title">GoHighLevel CRM Sync Queue &amp; Monday.com</h2>
                            <div style="display: flex; gap: 6px; flex-wrap: wrap; font-family: var(--font-mono); font-size: 11.5px;">
                                <span class="badge">Pending: {crm_pending}</span>
                                <span class="badge badge-scheduled">Processing: {crm_processing}</span>
                                <span class="badge badge-published">Succeeded: {crm_succeeded}</span>
                                <span class="badge badge-draft">Dry-Run: {crm_dry_run}</span>
                                <span class="dpf-meta-pill dpf-meta-pill-danger" style="margin:0;">Dead Letter: {crm_dead_letter}</span>
                            </div>
                        </div>
                        <div class="day-table-wrapper" style="border: 0; box-shadow: none;">
                            <table class="day-table">
                                <thead>
                                    <tr>
                                        <th style="width: 72px;">Job</th>
                                        <th style="width: 140px;">Submission</th>
                                        <th style="width: 130px;">Provider / Action</th>
                                        <th style="width: 128px;">Status</th>
                                        <th>Contact / Error / Payload</th>
                                        <th style="width: 84px;">Retry</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {crm_queue_rows}
                                </tbody>
                            </table>
                        </div>
                    </div>
                </div>
            </section>
        </div>

        <!-- Schema JSON Modal (2-way sync for power users & AI/MCP debugging) -->
        <div id="dpfSchemaModal" class="dpf-modal-backdrop" onclick="if(event.target===this) dpfCloseSchemaModal()">
            <div class="dpf-modal dpf-modal-wide" role="dialog" aria-modal="true" aria-labelledby="dpfSchemaModalTitle">
                <div class="dpf-modal-header">
                    <h2 id="dpfSchemaModalTitle">Form Schema JSON (MCP-Compatible)</h2>
                    <button type="button" class="dpf-modal-close" onclick="dpfCloseSchemaModal()" aria-label="Close">&times;</button>
                </div>
                <div class="dpf-modal-body">
                    <p style="margin: 0; font-size: 13px; color: var(--ink-muted);">Direct JSON view of <code>fields</code> (compatible with MCP <code>daypress_create_form</code> and <code>daypress_update_form</code>). Advanced properties like <code>option_meta</code> and <code>threshold_rule</code> are preserved automatically.</p>
                    <div>
                        <label class="form-label" style="font-size: 12.5px;">Fields Array JSON</label>
                        <textarea id="dpfSchemaFieldsJson" rows="16" class="form-textarea" style="font-family: var(--font-mono); font-size: 12px;"></textarea>
                    </div>
                </div>
                <div class="dpf-modal-footer">
                    <button type="button" class="btn btn-secondary" onclick="dpfCopyText(document.getElementById('dpfSchemaFieldsJson').value)">Copy JSON</button>
                    <button type="button" class="btn btn-secondary" onclick="dpfCloseSchemaModal()">Cancel</button>
                    <button type="button" class="btn btn-primary" onclick="dpfApplySchemaModal()">Apply to Builder</button>
                </div>
            </div>
        </div>

        {builder_js}
        "##,
        FORMS_STYLES = FORMS_STYLES,
        edit_title_esc = escape_html(&edit_title_raw),
        id_badge_text = id_badge_text,
        saved_lbl = if edit_id > 0 {
            "Saved"
        } else {
            "Unsaved draft"
        },
        entries_link = entries_link,
        field_count = fields_vec.len(),
        placements_count = placements.len(),
        submit_lbl_esc = escape_html(&parsed_settings.submit_label),
        shortcode_esc = escape_html(&shortcode_val),
        endpoint_esc = escape_html(&endpoint_val),
        unsaved_embed_disp = if edit_id > 0 { "none" } else { "block" },
        target_options_html = target_options_html,
        edit_email = escape_html(&parsed_settings.recipient_email),
        email_subj = escape_html(&parsed_settings.email_subject_template),
        auto_resp_checked = if parsed_settings.auto_responder_enabled {
            "checked"
        } else {
            ""
        },
        auto_resp_field = escape_html(&parsed_settings.auto_responder_email_field),
        auto_resp_subj = escape_html(&parsed_settings.auto_responder_subject),
        auto_resp_body = escape_html(&parsed_settings.auto_responder_body),
        edit_success = escape_html(&parsed_settings.success_message),
        redirect_url = escape_html(&parsed_settings.redirect_url),
        redir_ajax = if redir_is_prg { "" } else { "selected" },
        redir_prg = if redir_is_prg { "selected" } else { "" },
        thankyou_guard_checked = if parsed_settings.thankyou_guard_enabled {
            "checked"
        } else {
            ""
        },
        step_titles_csv = step_titles_csv,
        show_progress_checked = if parsed_settings.show_progress_bar {
            "checked"
        } else {
            ""
        },
        enable_honeypot_checked = if parsed_settings.enable_honeypot {
            "checked"
        } else {
            ""
        },
        min_sec = parsed_settings.min_submit_seconds,
        rate_limit = parsed_settings.rate_limit_per_minute,
        cap_none = if parsed_settings.captcha_provider == "none" {
            "selected"
        } else {
            ""
        },
        cap_turnstile = if parsed_settings.captcha_provider == "turnstile" {
            "selected"
        } else {
            ""
        },
        cap_hcaptcha = if parsed_settings.captcha_provider == "hcaptcha" {
            "selected"
        } else {
            ""
        },
        cap_site = escape_html(&parsed_settings.captcha_site_key),
        cap_secret_badge = cap_secret_badge,
        cap_secret_placeholder = escape_html(cap_secret_placeholder),
        lead_scoring_checked = if parsed_settings.lead_scoring_enabled {
            "checked"
        } else {
            ""
        },
        score_clamped = if parsed_settings.lead_score_formula == "raw_sum"
            || parsed_settings.lead_score_formula == "offset_minus_2_1_10"
        {
            ""
        } else {
            "selected"
        },
        score_raw = if parsed_settings.lead_score_formula == "raw_sum" {
            "selected"
        } else {
            ""
        },
        score_offset = if parsed_settings.lead_score_formula == "offset_minus_2_1_10" {
            "selected"
        } else {
            ""
        },
        conversion_event_name = escape_html(&parsed_settings.conversion_event_name),
        gtag_send_to = escape_html(&parsed_settings.gtag_send_to),
        fbq_event_name = escape_html(&parsed_settings.fbq_event_name),
        adflow_lead_label = escape_html(&parsed_settings.adflow_lead_label),
        webhook_url = escape_html(&parsed_settings.webhook_url),
        ghl_token_badge = ghl_token_badge,
        ghl_location_badge = ghl_location_badge,
        ghl_creds_note_cls = ghl_creds_note_cls,
        ghl_creds_note_text = ghl_creds_note_text,
        ghl_enabled_checked = if parsed_settings.ghl_enabled {
            "checked"
        } else {
            ""
        },
        ghl_send_attribution_source_checked = if parsed_settings.ghl_send_attribution_source {
            "checked"
        } else {
            ""
        },
        ghl_dry_run_checked = if parsed_settings.ghl_dry_run {
            "checked"
        } else {
            ""
        },
        ghl_api_version = escape_html(&parsed_settings.ghl_api_version),
        ghl_static_tags_csv = ghl_static_tags_csv,
        ghl_note_template = escape_html(&parsed_settings.ghl_note_template),
        ghl_standard_map_json = escape_html(&ghl_standard_map_json),
        ghl_attribution_map_json = escape_html(&ghl_attribution_map_json),
        ghl_tag_rules_json = escape_html(&ghl_tag_rules_json),
        monday_token_badge = monday_token_badge,
        monday_creds_note_cls = monday_creds_note_cls,
        monday_creds_note_text = monday_creds_note_text,
        monday_enabled_checked = if parsed_settings.monday_enabled {
            "checked"
        } else {
            ""
        },
        monday_update_note_checked = if parsed_settings.monday_create_update_note {
            "checked"
        } else {
            ""
        },
        monday_create_labels_checked = if parsed_settings.monday_create_labels_if_missing {
            "checked"
        } else {
            ""
        },
        monday_dry_run_checked = if parsed_settings.monday_dry_run {
            "checked"
        } else {
            ""
        },
        monday_board_id = escape_html(&parsed_settings.monday_board_id),
        monday_group_id = escape_html(&parsed_settings.monday_group_id),
        monday_item_name_template = escape_html(&parsed_settings.monday_item_name_template),
        monday_api_version = escape_html(&parsed_settings.monday_api_version),
        monday_update_template = escape_html(&parsed_settings.monday_update_template),
        monday_column_mappings_json = escape_html(&monday_column_mappings_json),
        crm_pending = crm_summary.pending,
        crm_processing = crm_summary.processing,
        crm_succeeded = crm_summary.succeeded,
        crm_dry_run = crm_summary.dry_run,
        crm_dead_letter = crm_summary.dead_letter,
        crm_queue_rows = crm_queue_rows,
        email_status_banner_html = email_status_banner_html,
        builder_js = builder_js,
    );

    let nav_tab = if is_new_nav {
        "forms-new"
    } else {
        "forms-edit"
    };
    let page_title = if edit_id > 0 {
        format!("Edit Form: {}", edit_title_raw)
    } else {
        "Add New Form".to_string()
    };

    render_admin_shell(nav_tab, &page_title, &body, settings)
}
