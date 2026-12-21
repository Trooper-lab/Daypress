//! WordPress-native Form Entries Vault & GoHighLevel CRM Sync Queue (`/d-admin/forms/entries`).

use super::percent_encode_query;
use super::styles::FORMS_STYLES;
use crate::adapters::database::crm_sync::{CrmSyncJob, CrmSyncQueueSummary, FormEntryCrmInfo};
use crate::models::{DaypressForm, DaypressSettingsResponse, FormEntryItem};
use crate::templates::admin::layout::render_admin_shell;
use crate::templates::utils::escape_html;
use std::collections::HashMap;

#[allow(clippy::too_many_arguments)]
pub fn render_form_entries_view(
    settings: &DaypressSettingsResponse,
    forms: &[(DaypressForm, i64)],
    entries: &[FormEntryItem],
    selected_form_id: Option<i64>,
    status_filter: &str,
    search_query: &str,
    entry_crm_map: &HashMap<i64, FormEntryCrmInfo>,
    crm_jobs: &[CrmSyncJob],
    crm_summary: &CrmSyncQueueSummary,
) -> String {
    let mut latest_job_by_entry: HashMap<i64, &CrmSyncJob> = HashMap::new();
    for job in crm_jobs {
        latest_job_by_entry
            .entry(job.entry_id)
            .and_modify(|existing| {
                if job.id > existing.id {
                    *existing = job;
                }
            })
            .or_insert(job);
    }

    let selected_form_title = selected_form_id.and_then(|fid| {
        forms
            .iter()
            .find(|(f, _)| f.id == fid)
            .map(|(f, _)| f.title.clone())
    });

    let mut form_select_opts = format!(
        r#"<option value="" {}>All Forms</option>"#,
        if selected_form_id.is_none() {
            "selected"
        } else {
            ""
        }
    );
    for (f, cnt) in forms {
        let sel = if selected_form_id == Some(f.id) {
            "selected"
        } else {
            ""
        };
        form_select_opts.push_str(&format!(
            r#"<option value="{id}" {sel}>{title} ({cnt})</option>"#,
            id = f.id,
            sel = sel,
            title = escape_html(&f.title),
            cnt = cnt
        ));
    }

    let mut entries_rows = String::new();
    for e in entries {
        let mut pairs = Vec::new();
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&e.data_json) {
            if let Some(obj) = val.as_object() {
                for (k, v) in obj {
                    if k.starts_with("_utm_") || k.starts_with("_gclid") || k == "_source_url" {
                        continue;
                    }
                    let val_str = v
                        .as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| v.to_string());
                    pairs.push(format!(
                        "<span><strong>{}:</strong> {}</span>",
                        escape_html(k),
                        escape_html(&val_str)
                    ));
                }
            }
        }
        let mut summary_html = if pairs.is_empty() {
            escape_html(&e.data_json)
        } else {
            pairs.join(" &middot; ")
        };

        if !e.attachments.is_empty() {
            let mut att_links = Vec::new();
            for att in &e.attachments {
                let fn_esc = escape_html(&att.filename);
                att_links.push(format!(
                    r#"<a href="/d-admin/forms/attachment/{eid}/{fn_esc}" target="_blank" rel="noopener" class="dpf-placement-chip"><span>Attachment: {fn_esc}</span></a>"#,
                    eid = e.id,
                    fn_esc = fn_esc
                ));
            }
            summary_html.push_str(&format!(
                r#"<div style="margin-top:6px;display:flex;gap:6px;flex-wrap:wrap;">{}</div>"#,
                att_links.join("")
            ));
        }

        let crm_info = entry_crm_map.get(&e.id);
        let latest_job = latest_job_by_entry.get(&e.id).copied();

        if let Some(info) = crm_info {
            let attr_trimmed = info.attribution_json.trim();
            if !attr_trimmed.is_empty() && attr_trimmed != "{}" {
                let attr_preview: String = attr_trimmed.chars().take(600).collect();
                summary_html.push_str(&format!(
                    r#"<details style="margin-top:6px;"><summary style="cursor:pointer;font-size:11.5px;color:var(--ink-muted);font-family:var(--font-mono);">Attribution JSON</summary><pre style="margin:4px 0 0 0;padding:6px 8px;background:var(--paper-sunk);font-size:11px;font-family:var(--font-mono);white-space:pre-wrap;word-break:break-word;">{}</pre></details>"#,
                    escape_html(&attr_preview)
                ));
            }
        }
        if let Some(job) = latest_job {
            let payload_preview: String = job.payload_json.chars().take(1200).collect();
            let dry_label = if job.dry_run { " (Dry-Run)" } else { "" };
            summary_html.push_str(&format!(
                r#"<details style="margin-top:4px;"><summary style="cursor:pointer;font-size:11.5px;color:var(--press);font-family:var(--font-mono);">GHL Job #{jid} Payload{dry_label}</summary><pre style="margin:4px 0 0 0;padding:6px 8px;background:var(--paper-sunk);font-size:11px;font-family:var(--font-mono);white-space:pre-wrap;word-break:break-word;">{payload}</pre></details>"#,
                jid = job.id,
                dry_label = dry_label,
                payload = escape_html(&payload_preview)
            ));
        }

        let star_char = if e.is_starred { "&#9733;" } else { "&#9734;" };
        let star_color = if e.is_starred {
            "#b45309"
        } else {
            "var(--ink-muted)"
        };

        let status_badge = match e.status.as_str() {
            "unread" => r#"<span class="badge badge-scheduled">Unread</span>"#,
            "spam" => {
                r#"<span class="dpf-meta-pill dpf-meta-pill-danger" style="margin:0;">Spam</span>"#
            }
            "trash" => r#"<span class="badge badge-draft">Trash</span>"#,
            _ => r#"<span class="badge badge-published">Read</span>"#,
        };

        let email_badge = match e.email_status.as_str() {
            "sent" => r#"<span class="badge badge-published">Sent</span>"#.to_string(),
            "intercepted" => {
                r#"<span class="badge badge-scheduled" title="Intercepted by Catch-All mode">Catch-All</span>"#
                    .to_string()
            }
            "logged_only" => {
                r#"<span class="badge badge-draft" title="Recorded in Log-Only mode (no external send)">Log-Only</span>"#
                    .to_string()
            }
            "failed" => format!(
                r#"<span class="dpf-meta-pill dpf-meta-pill-danger" style="margin:0;" title="{}">Failed</span>"#,
                escape_html(e.email_error.as_deref().unwrap_or(""))
            ),
            "queued" => r#"<span class="badge badge-draft">Queued</span>"#.to_string(),
            _ => {
                r#"<span style="font-size:12px;color:var(--ink-muted);">&mdash;</span>"#.to_string()
            }
        };

        let crm_cell_html = {
            let mut parts = Vec::new();
            if let Some(info) = crm_info {
                if let Some(score) = info.lead_score {
                    parts.push(format!(
                        r#"<div><span class="badge" style="font-family:var(--font-mono);font-size:11px;">Score {score}/10</span></div>"#
                    ));
                }
                let st_badge = match info.crm_status.as_str() {
                    "synced" | "succeeded" => {
                        r#"<span class="badge badge-published" style="font-size:11px;">Synced</span>"#
                    }
                    "dry_run" => {
                        r#"<span class="badge badge-draft" style="font-size:11px;">Dry-Run</span>"#
                    }
                    "pending" | "queued" | "processing" => {
                        r#"<span class="badge badge-scheduled" style="font-size:11px;">Pending</span>"#
                    }
                    "failed" | "dead_letter" => {
                        r#"<span class="dpf-meta-pill dpf-meta-pill-danger" style="margin:0;">Failed</span>"#
                    }
                    _ => r#"<span style="font-size:12px;color:var(--ink-muted);">&mdash;</span>"#,
                };
                parts.push(format!(r#"<div style="margin-top:3px;">{st_badge}</div>"#));
                if let Some(cid) = info.crm_contact_id.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!(
                        r#"<div style="font-size:11px;font-family:var(--font-mono);color:var(--ink-muted);margin-top:2px;">{}</div>"#,
                        escape_html(cid)
                    ));
                }
                if let Some(err) = info.crm_error.as_deref().filter(|s| !s.is_empty()) {
                    let err_short: String = err.chars().take(90).collect();
                    parts.push(format!(
                        r#"<div style="font-size:11px;color:var(--danger);margin-top:2px;" title="{}">{}</div>"#,
                        escape_html(err),
                        escape_html(&err_short)
                    ));
                }
            }
            if parts.is_empty() {
                r#"<span style="font-size:12px;color:var(--ink-muted);">&mdash;</span>"#.to_string()
            } else {
                parts.join("")
            }
        };

        let retry_crm_action = if let Some(job) = latest_job {
            format!(
                r#" | <button type="button" class="row-action-btn" onclick="retryCrmJob({jid})">Retry CRM</button>"#,
                jid = job.id
            )
        } else {
            String::new()
        };

        let next_read_status = if e.status == "unread" {
            "read"
        } else {
            "unread"
        };
        let next_read_label = if e.status == "unread" {
            "Mark Read"
        } else {
            "Mark Unread"
        };

        entries_rows.push_str(&format!(
            r#"<tr id="entry-row-{id}">
                <td style="width: 32px;"><input type="checkbox" name="entry[]" value="{id}" aria-label="Select entry #{id}" /></td>
                <td style="width: 34px; text-align: center;">
                    <button type="button" onclick="toggleEntryStar({id})" style="background:none;border:none;cursor:pointer;font-size:15px;color:{star_color};" title="Toggle star">{star_char}</button>
                </td>
                <td style="width: 135px;">
                    <div style="font-family:var(--font-mono);font-size:12px;font-weight:600;color:var(--ink);">#{id}</div>
                    <div style="font-size:12px;color:var(--ink-muted);"><a href="/d-admin/forms/edit?id={form_id}" style="text-decoration:none;">{form_title}</a></div>
                </td>
                <td class="table-title-cell">
                    <div style="font-size:13px;line-height:1.5;color:var(--ink);">{summary_html}</div>
                    <div class="table-actions">
                        <button type="button" class="row-action-btn" onclick="updateEntryStatus({id}, '{next_read_status}')">{next_read_label}</button> |
                        <button type="button" class="row-action-btn" onclick="retryEntryEmail({id})">Retry Email</button>{retry_crm_action} |
                        <button type="button" class="row-action-btn" onclick="updateEntryStatus({id}, 'spam')">Spam</button> |
                        <button type="button" class="row-action-btn trash-action" onclick="deleteFormEntry({id})">Delete</button>
                    </div>
                </td>
                <td style="width: 82px;">{status_badge}</td>
                <td style="width: 120px;">{crm_cell_html}</td>
                <td style="width: 88px;">{email_badge}</td>
                <td style="width: 144px; font-size: 12px; color: var(--ink-muted); font-variant-numeric: tabular-nums;">{created_at}</td>
            </tr>"#,
            id = e.id,
            form_id = e.form_id,
            form_title = escape_html(&e.form_title),
            star_color = star_color,
            star_char = star_char,
            summary_html = summary_html,
            next_read_status = next_read_status,
            next_read_label = next_read_label,
            retry_crm_action = retry_crm_action,
            status_badge = status_badge,
            crm_cell_html = crm_cell_html,
            email_badge = email_badge,
            created_at = escape_html(&e.created_at),
        ));
    }

    if entries.is_empty() {
        entries_rows = r#"<tr><td colspan="8" style="text-align:center;color:var(--ink-muted);padding:28px;">No form submissions match this filter.</td></tr>"#.to_string();
    }

    let mut crm_queue_rows = String::new();
    for job in crm_jobs.iter().take(50) {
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
    if crm_jobs.is_empty() {
        crm_queue_rows = r#"<tr><td colspan="6" style="text-align:center;color:var(--ink-muted);padding:20px;">No CRM / Monday.com sync jobs queued yet.</td></tr>"#.to_string();
    }

    let fid_q = selected_form_id
        .map(|id| format!("form_id={id}&"))
        .unwrap_or_default();
    let search_q = if search_query.trim().is_empty() {
        String::new()
    } else {
        format!("&s={}", percent_encode_query(search_query.trim()))
    };
    let export_q = {
        let mut qs = Vec::new();
        if let Some(id) = selected_form_id {
            qs.push(format!("form_id={id}"));
        }
        if !status_filter.is_empty() && status_filter != "all" {
            qs.push(format!("status={}", percent_encode_query(status_filter)));
        }
        if !search_query.trim().is_empty() {
            qs.push(format!("s={}", percent_encode_query(search_query.trim())));
        }
        if qs.is_empty() {
            String::new()
        } else {
            format!("?{}", qs.join("&"))
        }
    };

    let tab_link = |st: &str, label: &str| -> String {
        let cls = if status_filter == st { "current" } else { "" };
        format!(
            r#"<a href="/d-admin/forms/entries?{fid_q}status={st}{search_q}" class="{cls}">{label}</a>"#
        )
    };
    let status_tabs_html = [
        tab_link("all", "Inbox"),
        tab_link("unread", "Unread"),
        tab_link("starred", "Starred"),
        tab_link("failed_email", "Failed Email"),
        tab_link("spam", "Spam"),
        tab_link("trash", "Trash"),
    ]
    .join(r#" <span class="subsubsub-sep">|</span> "#);

    let edit_this_form_btn = selected_form_id
        .map(|fid| {
            format!(
                r#"<a href="/d-admin/forms/edit?id={fid}" class="page-title-action">Edit Form</a>"#
            )
        })
        .unwrap_or_default();

    let heading_text = match selected_form_title {
        Some(ref t) => format!("Entries &mdash; {}", escape_html(t)),
        None => "Form Entries".to_string(),
    };

    let body = format!(
        r##"
        {FORMS_STYLES}
        <div class="page-header">
            <div>
                <h1 class="page-title">{heading_text}</h1>
                <a href="/d-admin/forms" class="page-title-action" style="color: var(--ink) !important; border-color: var(--rule-strong);">&larr; All Forms</a>
                {edit_this_form_btn}
            </div>
            <div class="topbar-actions">
                <a href="/d-admin/api/forms/export-csv{export_q}" class="btn btn-secondary">Export CSV</a>
                <a href="/d-admin/api/forms/export-json{export_q}" class="btn btn-secondary">Export JSON</a>
            </div>
        </div>

        <div class="wp-subsubsub-row">
            <div class="subsubsub">{status_tabs_html}</div>
            <form method="GET" action="/d-admin/forms/entries" style="display: flex; gap: 6px; align-items: center; flex-wrap: wrap;">
                <input type="hidden" name="status" value="{status_filter}" />
                <select name="form_id" class="form-select" style="width: auto; min-height: 30px; padding: 4px 28px 4px 8px; font-size: 13px;" onchange="this.form.submit()">
                    {form_select_opts}
                </select>
                <input type="search" name="s" value="{search_query}" placeholder="Search entries..." class="form-input" style="width: 195px; padding: 4px 10px; min-height: 30px; font-size: 13px;" />
                <button type="submit" class="btn btn-secondary" style="padding: 4px 10px; min-height: 30px; font-size: 13px;">Search</button>
            </form>
        </div>

        <div class="tablenav top">
            <div class="tablenav-actions">
                <select id="bulkEntriesAction" class="form-input" style="width: auto; padding: 4px 28px 4px 8px; min-height: 30px; font-size: 13px;">
                    <option value="">Bulk actions</option>
                    <option value="read">Mark as Read</option>
                    <option value="unread">Mark as Unread</option>
                    <option value="spam">Move to Spam</option>
                    <option value="trash">Move to Trash</option>
                    <option value="delete">Delete Permanently</option>
                </select>
                <button type="button" class="btn btn-secondary" style="padding: 4px 10px; min-height: 30px; font-size: 13px;" onclick="applyBulkEntries()">Apply</button>
            </div>
            <div class="tablenav-pages">
                <span>{entry_count} {entry_items_noun}</span>
            </div>
        </div>

        <div class="day-table-wrapper" style="margin-bottom: 24px;">
            <table class="day-table" id="entriesTable">
                <thead>
                    <tr>
                        <th style="width: 32px;"><input type="checkbox" id="selectAllEntries" onchange="toggleAllEntries(this)" aria-label="Select all entries" /></th>
                        <th style="width: 34px; text-align: center;">&#9733;</th>
                        <th style="width: 135px;">Entry / Form</th>
                        <th>Submitted Data &amp; Attachments</th>
                        <th style="width: 82px;">Status</th>
                        <th style="width: 120px;">Score &amp; CRM</th>
                        <th style="width: 88px;">Email</th>
                        <th style="width: 144px;">Submitted</th>
                    </tr>
                </thead>
                <tbody>
                    {entries_rows}
                </tbody>
            </table>
        </div>

        <!-- GoHighLevel CRM Sync Queue -->
        <div class="day-card">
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

        <script>
            function toggleAllEntries(master) {{
                document.querySelectorAll('#entriesTable tbody input[name="entry[]"]').forEach(cb => {{
                    cb.checked = master.checked;
                }});
            }}

            async function applyBulkEntries() {{
                const status = document.getElementById('bulkEntriesAction')?.value || '';
                if (!status) return;
                const ids = Array.from(document.querySelectorAll('#entriesTable tbody input[name="entry[]"]:checked'))
                    .map(cb => parseInt(cb.value, 10))
                    .filter(n => Number.isFinite(n) && n > 0);
                if (!ids.length) {{
                    showToast('Select at least one entry first', true);
                    return;
                }}
                if (status === 'delete') {{
                    const ok = await dayConfirm('Permanently delete ' + ids.length + ' selected submission(s)?', {{ danger: true, okText: 'Delete' }});
                    if (!ok) return;
                }}
                const res = await fetch('/d-admin/api/forms', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'bulk_entries', ids, status }})
                }});
                if (res.ok) {{
                    showToast('Updated ' + ids.length + ' submission(s)');
                    setTimeout(() => location.reload(), 300);
                }} else {{
                    showToast('Bulk update failed', true);
                }}
            }}

            async function toggleEntryStar(id) {{
                const res = await fetch('/d-admin/api/forms', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'toggle_entry_star', id }})
                }});
                if (res.ok) location.reload();
            }}

            async function updateEntryStatus(id, status) {{
                if (!status) return;
                const res = await fetch('/d-admin/api/forms', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'update_entry_status', id, status }})
                }});
                if (res.ok) {{
                    showToast('Entry moved to ' + status);
                    setTimeout(() => location.reload(), 300);
                }}
            }}

            async function retryEntryEmail(id) {{
                showToast('Dispatching notification email for entry #' + id + '...');
                const res = await fetch('/d-admin/api/forms', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'retry_email', id }})
                }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok && data.email_status === 'sent') {{
                    showToast('Notification email sent');
                }} else {{
                    showToast('Email status: ' + (data.email_status || 'failed') + (data.email_error ? ' (' + data.email_error + ')' : ''), true);
                }}
                setTimeout(() => location.reload(), 450);
            }}

            async function deleteFormEntry(id) {{
                const ok = await dayConfirm('Delete submission #' + id + ' permanently?', {{ danger: true, okText: 'Delete' }});
                if (!ok) return;
                const res = await fetch('/d-admin/api/forms', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'delete_entry', id }})
                }});
                if (res.ok) {{
                    document.getElementById('entry-row-' + id)?.remove();
                    showToast('Submission deleted');
                }}
            }}

            async function retryCrmJob(jobId) {{
                showToast('Retrying CRM sync job #' + jobId + '...');
                const res = await fetch('/wp-json/daypress/v1/integrations/ghl/retry/' + jobId, {{ method: 'POST' }});
                const data = await res.json().catch(() => ({{}}));
                if (res.ok && data.success) {{
                    showToast('CRM sync job #' + jobId + ' queued/dispatched (' + (data.status || 'updated') + ')');
                    setTimeout(() => location.reload(), 450);
                }} else {{
                    showToast(data.message || 'CRM retry failed', true);
                }}
            }}
        </script>
        "##,
        FORMS_STYLES = FORMS_STYLES,
        heading_text = heading_text,
        edit_this_form_btn = edit_this_form_btn,
        export_q = export_q,
        status_tabs_html = status_tabs_html,
        status_filter = escape_html(status_filter),
        form_select_opts = form_select_opts,
        search_query = escape_html(search_query),
        entry_count = entries.len(),
        entry_items_noun = if entries.len() == 1 { "item" } else { "items" },
        entries_rows = entries_rows,
        crm_pending = crm_summary.pending,
        crm_processing = crm_summary.processing,
        crm_succeeded = crm_summary.succeeded,
        crm_dry_run = crm_summary.dry_run,
        crm_dead_letter = crm_summary.dead_letter,
        crm_queue_rows = crm_queue_rows,
    );

    render_admin_shell("forms-entries", "Form Entries", &body, settings)
}
