//! WordPress-native Forms Overview screen (`/d-admin/forms`).
//! Matches `posts.rs` conventions: `.page-header` + `.page-title-action`, 4-column divided `.kpi-grid`,
//! `.wp-subsubsub-row` filters, `.tablenav.top` bulk actions, `table.day-table` with row actions,
//! live placement ("Used On") chips, and an inline Embed & Link ("Koppelen") modal.

use super::safe_inline_json;
use super::styles::FORMS_STYLES;
use crate::models::{
    DaypressForm, DaypressSettingsResponse, FormAttachTarget, FormFieldSchema, FormPlacement,
    FormSettings,
};
use crate::templates::admin::layout::render_admin_shell;
use crate::templates::utils::escape_html;
use std::collections::HashMap;

#[allow(clippy::too_many_arguments)]
pub fn render_forms_overview(
    settings: &DaypressSettingsResponse,
    forms: &[(DaypressForm, i64)],
    unread_counts: &HashMap<i64, i64>,
    placements: &HashMap<i64, Vec<FormPlacement>>,
    attach_targets: &[FormAttachTarget],
    failed_email_count: i64,
) -> String {
    let total_forms = forms.len();
    let total_entries: i64 = forms.iter().map(|(_, c)| *c).sum();
    let total_unread: i64 = unread_counts.values().sum();
    let mut multi_step_count = 0usize;
    let mut crm_synced_count = 0usize;
    let mut unlinked_count = 0usize;
    let mut total_placements = 0usize;

    let mut rows_html = String::new();
    let mut placements_json_map: HashMap<i64, Vec<FormPlacement>> = HashMap::new();

    for (f, entry_count) in forms {
        let fields: Vec<FormFieldSchema> = serde_json::from_str(&f.schema_json).unwrap_or_default();
        let fsettings: FormSettings = serde_json::from_str(&f.settings_json).unwrap_or_default();
        let max_step = fields.iter().map(|fld| fld.step.max(1)).max().unwrap_or(1);
        let is_multistep = max_step > 1;
        let is_crm = fsettings.ghl_enabled || fsettings.monday_enabled;
        let form_places = placements.get(&f.id).cloned().unwrap_or_default();
        let is_unlinked = form_places.is_empty();

        if is_multistep {
            multi_step_count += 1;
        }
        if is_crm {
            crm_synced_count += 1;
        }
        if is_unlinked {
            unlinked_count += 1;
        }
        total_placements += form_places.len();
        placements_json_map.insert(f.id, form_places.clone());

        let unread_for_form = *unread_counts.get(&f.id).unwrap_or(&0);
        let updated_short: String = if f.updated_at.trim().is_empty() {
            f.created_at.chars().take(10).collect()
        } else {
            f.updated_at.chars().take(10).collect()
        };

        let mut pills = String::new();
        if is_multistep {
            pills.push_str(&format!(
                r#"<span class="dpf-meta-pill dpf-meta-pill-blue">{} Steps</span>"#,
                max_step
            ));
        }
        if fsettings.lead_scoring_enabled {
            pills.push_str(r#"<span class="dpf-meta-pill dpf-meta-pill-amber">Scoring</span>"#);
        }
        if fsettings.ghl_enabled {
            let label = if fsettings.ghl_dry_run {
                "GHL Dry-Run"
            } else {
                "GHL Sync"
            };
            pills.push_str(&format!(
                r#"<span class="dpf-meta-pill dpf-meta-pill-green">{label}</span>"#
            ));
        }
        if fsettings.monday_enabled {
            let label = if fsettings.monday_dry_run {
                "Monday Dry-Run"
            } else {
                "Monday Sync"
            };
            pills.push_str(&format!(
                r#"<span class="dpf-meta-pill dpf-meta-pill-green">{label}</span>"#
            ));
        }

        let placements_cell = if form_places.is_empty() {
            format!(
                r#"<button type="button" class="dpf-link-inline-btn" onclick="openEmbedModal({id})">+ Link to page</button>"#,
                id = f.id
            )
        } else {
            let mut chips = String::new();
            for pl in form_places.iter().take(3) {
                let kind_label = match pl.placement_kind.as_str() {
                    "popup" => "Popup",
                    "template" => "Template",
                    _ if pl.target_type == "page" => "Page",
                    _ if pl.target_type == "post" => "Post",
                    _ => "Content",
                };
                chips.push_str(&format!(
                    r#"<a href="{edit}" class="dpf-placement-chip" title="Open {title} ({mode})"><span class="dpf-placement-chip-kind">{kind}</span><span class="dpf-placement-chip-title">{title}</span></a>"#,
                    edit = escape_html(&pl.edit_url),
                    kind = escape_html(kind_label),
                    title = escape_html(&pl.title),
                    mode = escape_html(&pl.editor_mode),
                ));
            }
            if form_places.len() > 3 {
                chips.push_str(&format!(
                    r#"<button type="button" class="dpf-link-inline-btn" onclick="openEmbedModal({id})">+{} more</button>"#,
                    form_places.len() - 3,
                    id = f.id
                ));
            }
            format!(r#"<div class="dpf-placement-list">{chips}</div>"#)
        };

        let unread_chip = if unread_for_form > 0 {
            format!(
                r#" <span class="dpf-meta-pill dpf-meta-pill-blue" title="{unread_for_form} unread entries">{unread_for_form} new</span>"#
            )
        } else {
            String::new()
        };

        let title_esc = escape_html(&f.title);
        let shortcode = format!(r#"[daypress_form id="{}"]"#, f.id);
        let shortcode_esc = escape_html(&shortcode);

        let pills_html = if pills.is_empty() {
            String::new()
        } else {
            format!(r#"<div class="dpf-meta-pill-row">{pills}</div>"#)
        };

        rows_html.push_str(&format!(
            r##"
            <tr id="form-row-{id}" data-id="{id}" data-title="{title_esc}" data-multistep="{is_ms}" data-crm="{is_crm_attr}" data-unlinked="{is_unlinked_attr}">
                <td style="width: 32px;"><input type="checkbox" name="form[]" value="{id}" aria-label="Select {title_esc}" /></td>
                <td class="table-title-cell">
                    <strong><a href="/d-admin/forms/edit?id={id}">{title_esc}</a></strong>{pills_html}
                    <div class="table-actions">
                        <a href="/d-admin/forms/edit?id={id}" style="font-weight: 500;">Edit</a> |
                        <a href="/d-admin/forms/entries?form_id={id}">Entries ({entries})</a> |
                        <button type="button" class="row-action-btn" onclick="openEmbedModal({id})">Embed &amp; Link</button> |
                        <button type="button" class="row-action-btn" onclick="duplicateFormRow({id})">Duplicate</button> |
                        <button type="button" class="row-action-btn trash-action" onclick="deleteFormRow({id})">Delete</button>
                    </div>
                </td>
                <td style="width: 225px;">
                    <button type="button" class="dpf-shortcode-btn" onclick="copyShortcode('{id}')" title="Copy shortcode to clipboard">
                        <span>{shortcode_esc}</span>
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path></svg>
                    </button>
                </td>
                <td class="col-linked">{placements_cell}</td>
                <td class="dpf-num col-fields" style="width: 78px;">{field_count}</td>
                <td class="dpf-num col-entries" style="width: 120px;">
                    <a href="/d-admin/forms/entries?form_id={id}" style="font-weight: 600; text-decoration: none; color: var(--ink);">{entries}</a>{unread_chip}
                </td>
                <td class="col-date" style="width: 112px; color: var(--ink-muted); font-size: 12.5px;">{updated}</td>
            </tr>
            "##,
            id = f.id,
            title_esc = title_esc,
            is_ms = if is_multistep { "1" } else { "0" },
            is_crm_attr = if is_crm { "1" } else { "0" },
            is_unlinked_attr = if is_unlinked { "1" } else { "0" },
            pills_html = pills_html,
            entries = entry_count,
            shortcode_esc = shortcode_esc,
            placements_cell = placements_cell,
            field_count = fields.len(),
            unread_chip = unread_chip,
            updated = escape_html(&updated_short),
        ));
    }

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
        target_options_html =
            r#"<option value="">No pages or posts yet — create one below</option>"#.to_string();
    }

    let forms_meta_json = safe_inline_json(
        &serde_json::to_string(
            &forms
                .iter()
                .map(|(f, cnt)| {
                    serde_json::json!({
                        "id": f.id,
                        "title": f.title,
                        "entry_count": cnt,
                        "placements": placements_json_map.get(&f.id).cloned().unwrap_or_default()
                    })
                })
                .collect::<Vec<_>>(),
        )
        .unwrap_or_else(|_| "[]".to_string()),
    );

    let delivery_kpi_sub = if failed_email_count > 0 {
        format!(
            r#"<a href="/d-admin/forms/entries?status=failed_email" style="color: var(--danger); font-weight: 500;">{failed_email_count} failed email(s) need retry</a>"#
        )
    } else if crm_synced_count > 0 {
        format!("{crm_synced_count} form(s) synced to CRM / Monday.com")
    } else {
        "All form deliveries healthy".to_string()
    };

    let delivery_kpi_val = if failed_email_count > 0 {
        format!(
            r#"<span style="color: var(--danger); font-size: inherit !important; font-weight: inherit !important; margin: 0;">{failed_email_count}</span><span style="margin-left: 6px;">failed</span>"#
        )
    } else {
        format!(r#"{crm_synced_count}<span style="margin-left: 6px;">CRM active</span>"#)
    };

    let main_list_section = if forms.is_empty() {
        r##"
        <div class="dpf-empty-shell">
            <div class="dpf-empty-head">
                <div>
                    <h2>Create your first form</h2>
                    <p>Start from a ready-made template or a blank canvas. Every form saves submissions to SQLite and can be linked to any page in one click.</p>
                </div>
                <a href="/d-admin/forms/new?template=blank" class="btn btn-primary">Blank Form</a>
            </div>
            <div class="dpf-starter-grid">
                <a href="/d-admin/forms/new?template=contact" class="dpf-starter-card">
                    <div>
                        <strong>Contact Form</strong>
                        <span>Name, email, phone, and message with spam protection.</span>
                    </div>
                    <div class="dpf-starter-card-foot">Use template &rarr;</div>
                </a>
                <a href="/d-admin/forms/new?template=quote" class="dpf-starter-card">
                    <div>
                        <strong>Quote Request Funnel</strong>
                        <span>2-step wizard with auto-advance radio cards, budget slider, postcode validation, and lead scoring.</span>
                    </div>
                    <div class="dpf-starter-card-foot">Use template &rarr;</div>
                </a>
                <a href="/d-admin/forms/new?template=callback" class="dpf-starter-card">
                    <div>
                        <strong>Callback Request</strong>
                        <span>Fast conversion form with preferred callback time slot.</span>
                    </div>
                    <div class="dpf-starter-card-foot">Use template &rarr;</div>
                </a>
                <a href="/d-admin/forms/new?template=application" class="dpf-starter-card">
                    <div>
                        <strong>Document Upload</strong>
                        <span>Collect applicant details with private PDF/DOCX file uploads.</span>
                    </div>
                    <div class="dpf-starter-card-foot">Use template &rarr;</div>
                </a>
            </div>
        </div>
        "##
        .to_string()
    } else {
        format!(
            r##"
            <div class="wp-subsubsub-row">
                <div class="subsubsub" id="formsFilterTabs">
                    <button type="button" class="status-tab active" data-filter="all" onclick="filterFormsByTab('all', this)">All <span class="count">({total_forms})</span></button>
                    <span class="subsubsub-sep">|</span>
                    <button type="button" class="status-tab" data-filter="multistep" onclick="filterFormsByTab('multistep', this)">Multi-Step <span class="count">({multi_step_count})</span></button>
                    <span class="subsubsub-sep">|</span>
                    <button type="button" class="status-tab" data-filter="crm" onclick="filterFormsByTab('crm', this)">CRM Synced <span class="count">({crm_synced_count})</span></button>
                    <span class="subsubsub-sep">|</span>
                    <button type="button" class="status-tab" data-filter="unlinked" onclick="filterFormsByTab('unlinked', this)">Unlinked <span class="count">({unlinked_count})</span></button>
                </div>
                <div style="display: flex; gap: 6px; align-items: center;">
                    <input type="search" id="formsSearchInput" placeholder="Search forms..." class="form-input" style="width: 210px; max-width: 100%; padding: 4px 10px; min-height: 30px; font-size: 13px;" oninput="filterFormsTable()" />
                    <button type="button" class="btn btn-secondary" style="padding: 4px 10px; min-height: 30px; font-size: 13px;" onclick="filterFormsTable()">Search Forms</button>
                </div>
            </div>

            <div class="tablenav top">
                <div class="tablenav-actions">
                    <select id="bulkFormsAction" class="form-input" style="width: auto; padding: 4px 28px 4px 8px; min-height: 30px; font-size: 13px;">
                        <option value="">Bulk actions</option>
                        <option value="duplicate">Duplicate</option>
                        <option value="delete">Delete Permanently</option>
                    </select>
                    <button type="button" class="btn btn-secondary" style="padding: 4px 10px; min-height: 30px; font-size: 13px;" onclick="applyFormsBulkAction()">Apply</button>
                </div>
                <div class="tablenav-pages">
                    <span id="formsVisibleCount">{total_forms} {items_noun}</span>
                </div>
            </div>

            <div class="day-table-wrapper">
                <table class="day-table" id="formsOverviewTable">
                    <thead>
                        <tr>
                            <th style="width: 32px;"><input type="checkbox" id="selectAllForms" onchange="toggleAllForms(this)" aria-label="Select all forms" /></th>
                            <th>Form</th>
                            <th style="width: 225px;">Shortcode</th>
                            <th class="col-linked">Linked On</th>
                            <th class="dpf-num col-fields" style="width: 78px;">Fields</th>
                            <th class="dpf-num col-entries" style="width: 120px;">Entries</th>
                            <th class="col-date" style="width: 112px;">Updated</th>
                        </tr>
                    </thead>
                    <tbody>
                        {rows_html}
                    </tbody>
                    <tfoot>
                        <tr>
                            <th style="width: 32px;"><input type="checkbox" onchange="toggleAllForms(this)" aria-label="Select all forms" /></th>
                            <th>Form</th>
                            <th>Shortcode</th>
                            <th class="col-linked">Linked On</th>
                            <th class="dpf-num col-fields">Fields</th>
                            <th class="dpf-num col-entries">Entries</th>
                            <th class="col-date">Updated</th>
                        </tr>
                    </tfoot>
                </table>
            </div>
            "##,
            total_forms = total_forms,
            items_noun = if total_forms == 1 { "item" } else { "items" },
            multi_step_count = multi_step_count,
            crm_synced_count = crm_synced_count,
            unlinked_count = unlinked_count,
            rows_html = rows_html,
        )
    };

    let body = format!(
        r##"
        {FORMS_STYLES}
        <div class="page-header">
            <div>
                <h1 class="page-title">Forms</h1>
                <a href="/d-admin/forms/new" class="page-title-action">Add New Form</a>
                <a href="/d-admin/forms/entries" class="page-title-action" style="color: var(--ink) !important; border-color: var(--rule-strong);">View Entries ({total_entries})</a>
            </div>
        </div>

        <div class="kpi-grid">
            <div class="kpi-card">
                <div class="kpi-label">Active Forms</div>
                <div class="kpi-value">{total_forms}</div>
                <div class="kpi-subtext">{multi_step_count} multi-step funnel(s)</div>
            </div>
            <div class="kpi-card">
                <div class="kpi-label">Submissions</div>
                <div class="kpi-value">{total_entries}</div>
                <div class="kpi-subtext"><a href="/d-admin/forms/entries?status=unread">{total_unread} unread in vault</a></div>
            </div>
            <div class="kpi-card">
                <div class="kpi-label">Linked Placements</div>
                <div class="kpi-value">{total_placements}</div>
                <div class="kpi-subtext">{unlinked_count} form(s) not linked yet</div>
            </div>
            <div class="kpi-card">
                <div class="kpi-label">Delivery &amp; CRM</div>
                <div class="kpi-value">{delivery_kpi_val}</div>
                <div class="kpi-subtext">{delivery_kpi_sub}</div>
            </div>
        </div>

        {main_list_section}

        <!-- Embed & Link ("Koppelen") Modal -->
        <div id="dpfEmbedModal" class="dpf-modal-backdrop" onclick="if(event.target===this) closeEmbedModal()">
            <div class="dpf-modal" role="dialog" aria-modal="true" aria-labelledby="dpfEmbedModalTitle">
                <div class="dpf-modal-header">
                    <h2 id="dpfEmbedModalTitle">Embed &amp; Link Form</h2>
                    <button type="button" class="dpf-modal-close" onclick="closeEmbedModal()" aria-label="Close">&times;</button>
                </div>
                <div class="dpf-modal-body">
                    <input type="hidden" id="dpfEmbedFormId" value="" />

                    <div>
                        <label class="form-label" style="font-size: 13px;">Shortcode</label>
                        <div class="dpf-joined-input">
                            <input type="text" id="dpfEmbedShortcode" class="form-input" readonly value="" />
                            <button type="button" class="btn btn-secondary" onclick="copyEmbedShortcode()">Copy</button>
                        </div>
                        <p class="form-hint">Paste into any page, post, or DayStudio Shortcode block. Works identically in Block Editor, DayStudio, and DayCanvas.</p>
                    </div>

                    <div style="border-top: 1px solid var(--rule); padding-top: 14px;">
                        <label class="form-label" style="font-size: 13px;">Current Placements</label>
                        <div id="dpfEmbedPlacementsList" style="display: flex; flex-direction: column; gap: 6px;"></div>
                    </div>

                    <div style="border-top: 1px solid var(--rule); padding-top: 14px;">
                        <label class="form-label" style="font-size: 13px;">Link to an Existing Page or Post</label>
                        <div style="display: grid; grid-template-columns: minmax(0, 1fr) 180px; gap: 8px; margin-bottom: 8px;">
                            <select id="dpfAttachTargetPost" class="form-select">{target_options_html}</select>
                            <select id="dpfAttachPosition" class="form-select">
                                <option value="append">Append to bottom</option>
                                <option value="prepend">Prepend to top</option>
                            </select>
                        </div>
                        <div style="display: flex; gap: 8px; align-items: center;">
                            <input type="text" id="dpfAttachHeading" class="form-input" placeholder="Optional section heading (leave blank for none)" />
                            <button type="button" id="dpfAttachSubmitBtn" class="btn btn-primary" style="white-space: nowrap;" onclick="submitAttachFormToPost(this)">Link to Page</button>
                        </div>
                    </div>

                    <div style="border-top: 1px solid var(--rule); padding-top: 14px;">
                        <label class="form-label" style="font-size: 13px;">Or Create a New Page with This Form</label>
                        <div style="display: flex; gap: 8px; align-items: center;">
                            <input type="text" id="dpfNewPageTitle" class="form-input" placeholder="e.g. Contact Us or Request a Quote" />
                            <select id="dpfNewPageStatus" class="form-select" style="width: 132px; flex-shrink: 0;">
                                <option value="publish">Published</option>
                                <option value="draft">Draft</option>
                            </select>
                            <button type="button" id="dpfCreatePageSubmitBtn" class="btn btn-secondary" style="white-space: nowrap;" onclick="submitCreatePageWithForm(this)">Create Page</button>
                        </div>
                    </div>
                </div>
                <div class="dpf-modal-footer">
                    <a id="dpfEmbedEditLink" href="/d-admin/forms" class="btn btn-secondary">Open in Form Builder</a>
                    <button type="button" class="btn btn-primary" onclick="closeEmbedModal()">Done</button>
                </div>
            </div>
        </div>

        <script>
            const DPF_FORMS_META = {forms_meta_json};
            let dpfActiveTab = 'all';

            function toggleAllForms(master) {{
                document.querySelectorAll('#formsOverviewTable thead input[type="checkbox"], #formsOverviewTable tfoot input[type="checkbox"]').forEach(cb => {{
                    cb.checked = master.checked;
                }});
                document.querySelectorAll('#formsOverviewTable tbody input[name="form[]"]').forEach(cb => {{
                    const row = cb.closest('tr');
                    if (row && row.style.display !== 'none') cb.checked = master.checked;
                }});
            }}

            function filterFormsByTab(tab, btn) {{
                dpfActiveTab = tab;
                document.querySelectorAll('#formsFilterTabs .status-tab').forEach(b => b.classList.remove('active'));
                if (btn) btn.classList.add('active');
                filterFormsTable();
            }}

            function filterFormsTable() {{
                const q = (document.getElementById('formsSearchInput')?.value || '').trim().toLowerCase();
                let visible = 0;
                document.querySelectorAll('#formsOverviewTable tbody tr[data-id]').forEach(row => {{
                    const title = (row.dataset.title || '').toLowerCase();
                    const id = String(row.dataset.id || '');
                    const matchQ = !q || title.includes(q) || ('#' + id).includes(q) || row.textContent.toLowerCase().includes(q);
                    let matchTab = true;
                    if (dpfActiveTab === 'multistep') matchTab = row.dataset.multistep === '1';
                    else if (dpfActiveTab === 'crm') matchTab = row.dataset.crm === '1';
                    else if (dpfActiveTab === 'unlinked') matchTab = row.dataset.unlinked === '1';
                    const show = matchQ && matchTab;
                    row.style.display = show ? '' : 'none';
                    if (show) visible++;
                }});
                const lbl = document.getElementById('formsVisibleCount');
                if (lbl) lbl.textContent = visible + (visible === 1 ? ' item' : ' items');
            }}

            async function copyShortcode(id) {{
                const code = '[daypress_form id="' + id + '"]';
                try {{
                    await navigator.clipboard.writeText(code);
                    showToast('Copied ' + code);
                }} catch (_) {{
                    window.prompt('Copy shortcode:', code);
                }}
            }}

            async function duplicateFormRow(id) {{
                const res = await fetch('/d-admin/api/forms', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'duplicate_form', id }})
                }});
                if (res.ok) {{
                    showToast('Form duplicated');
                    setTimeout(() => location.reload(), 300);
                }} else {{
                    showToast('Failed to duplicate form', true);
                }}
            }}

            async function deleteFormRow(id) {{
                const info = DPF_FORMS_META.find(f => Number(f.id) === Number(id));
                const title = (info && info.title) || document.getElementById('form-row-' + id)?.dataset.title || ('Form #' + id);
                const ok = await dayConfirm('Delete "' + title + '" (#' + id + ') and all its submissions permanently?', {{ danger: true, okText: 'Delete' }});
                if (!ok) return;
                const res = await fetch('/d-admin/api/forms', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'delete_form', id }})
                }});
                if (res.ok) {{
                    showToast('Form deleted');
                    setTimeout(() => location.reload(), 300);
                }} else {{
                    showToast('Failed to delete form', true);
                }}
            }}

            async function applyFormsBulkAction() {{
                const action = document.getElementById('bulkFormsAction')?.value || '';
                if (!action) return;
                const ids = Array.from(document.querySelectorAll('#formsOverviewTable tbody input[name="form[]"]:checked'))
                    .filter(cb => {{
                        const row = cb.closest('tr');
                        return row && row.style.display !== 'none';
                    }})
                    .map(cb => parseInt(cb.value, 10))
                    .filter(n => Number.isFinite(n) && n > 0);
                if (!ids.length) {{
                    showToast('Select at least one form first', true);
                    return;
                }}
                if (action === 'delete') {{
                    const ok = await dayConfirm('Permanently delete ' + ids.length + ' selected form(s) and all their submissions?', {{ danger: true, okText: 'Delete' }});
                    if (!ok) return;
                }}
                const res = await fetch('/d-admin/api/forms', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'bulk_forms', ids, status: action }})
                }});
                if (res.ok) {{
                    showToast('Bulk action applied to ' + ids.length + ' form(s)');
                    setTimeout(() => location.reload(), 350);
                }} else {{
                    showToast('Bulk action failed', true);
                }}
            }}

            function escHtml(s) {{
                return String(s == null ? '' : s).replace(/[&<>"']/g, c => ({{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}}[c]));
            }}

            function openEmbedModal(formId) {{
                const info = DPF_FORMS_META.find(f => Number(f.id) === Number(formId));
                document.getElementById('dpfEmbedFormId').value = String(formId);
                document.getElementById('dpfEmbedModalTitle').textContent = 'Embed & Link — ' + (info ? info.title : ('Form #' + formId));
                document.getElementById('dpfEmbedShortcode').value = '[daypress_form id="' + formId + '"]';
                document.getElementById('dpfEmbedEditLink').href = '/d-admin/forms/edit?id=' + formId;
                document.getElementById('dpfNewPageTitle').value = info ? info.title : '';
                const listEl = document.getElementById('dpfEmbedPlacementsList');
                const places = (info && Array.isArray(info.placements)) ? info.placements : [];
                if (!places.length) {{
                    listEl.innerHTML = '<div style="font-size:12.5px;color:var(--ink-muted);padding:10px 12px;border:1px dashed var(--rule-strong);border-radius:3px;">Not embedded on any page, post, or template yet.</div>';
                }} else {{
                    listEl.innerHTML = places.map(p => `
                        <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;padding:7px 10px;background:var(--paper-sunk);border:1px solid var(--rule);border-radius:3px;">
                            <div>
                                <strong style="font-size:13px;color:var(--ink);">${{escHtml(p.title)}}</strong>
                                <span style="font-size:11.5px;color:var(--ink-muted);margin-left:6px;">${{escHtml(p.target_type)}} &middot; ${{escHtml(p.editor_mode)}}</span>
                            </div>
                            <div style="display:flex;gap:8px;font-size:12px;">
                                <a href="${{escHtml(p.edit_url)}}" style="text-decoration:none;font-weight:500;">Edit</a>
                                ${{p.view_url ? `<a href="${{escHtml(p.view_url)}}" target="_blank" rel="noopener" style="text-decoration:none;">View</a>` : ''}}
                            </div>
                        </div>
                    `).join('');
                }}
                document.getElementById('dpfEmbedModal').classList.add('is-open');
            }}

            function closeEmbedModal() {{
                document.getElementById('dpfEmbedModal').classList.remove('is-open');
            }}

            async function copyEmbedShortcode() {{
                const v = document.getElementById('dpfEmbedShortcode').value;
                try {{
                    await navigator.clipboard.writeText(v);
                    showToast('Copied ' + v);
                }} catch (_) {{
                    window.prompt('Copy shortcode:', v);
                }}
            }}

            async function submitAttachFormToPost(btn) {{
                const formId = parseInt(document.getElementById('dpfEmbedFormId').value, 10);
                const postId = parseInt(document.getElementById('dpfAttachTargetPost').value, 10);
                const position = document.getElementById('dpfAttachPosition').value || 'append';
                const heading = document.getElementById('dpfAttachHeading').value.trim();
                if (!formId || !postId) {{
                    showToast('Select a target page or post first', true);
                    return;
                }}
                const submitBtn = btn || document.getElementById('dpfAttachSubmitBtn');
                if (submitBtn) submitBtn.disabled = true;
                try {{
                    const res = await fetch('/d-admin/api/forms', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        body: JSON.stringify({{
                            action: 'attach_to_post',
                            id: formId,
                            post_id: postId,
                            position,
                            title: heading || undefined
                        }})
                    }});
                    const data = await res.json().catch(() => ({{}}));
                    if (res.ok && data.success) {{
                        showToast('Form linked to "' + (data.placement?.title || 'page') + '"');
                        setTimeout(() => location.reload(), 400);
                    }} else {{
                        showToast(data.error || 'Failed to link form to page', true);
                        if (submitBtn) submitBtn.disabled = false;
                    }}
                }} catch (_) {{
                    showToast('Network error while linking form', true);
                    if (submitBtn) submitBtn.disabled = false;
                }}
            }}

            async function submitCreatePageWithForm(btn) {{
                const formId = parseInt(document.getElementById('dpfEmbedFormId').value, 10);
                const pageTitle = document.getElementById('dpfNewPageTitle').value.trim();
                const status = document.getElementById('dpfNewPageStatus').value || 'publish';
                if (!formId || !pageTitle) {{
                    showToast('Enter a title for the new page', true);
                    return;
                }}
                const submitBtn = btn || document.getElementById('dpfCreatePageSubmitBtn');
                if (submitBtn) submitBtn.disabled = true;
                try {{
                    const res = await fetch('/d-admin/api/forms', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        body: JSON.stringify({{
                            action: 'create_page_with_form',
                            id: formId,
                            title: pageTitle,
                            status
                        }})
                    }});
                    const data = await res.json().catch(() => ({{}}));
                    if (res.ok && data.success) {{
                        showToast('Created page "' + pageTitle + '" with form embedded');
                        setTimeout(() => location.reload(), 450);
                    }} else {{
                        showToast(data.error || 'Failed to create page', true);
                        if (submitBtn) submitBtn.disabled = false;
                    }}
                }} catch (_) {{
                    showToast('Network error while creating page', true);
                    if (submitBtn) submitBtn.disabled = false;
                }}
            }}
        </script>
        "##,
        FORMS_STYLES = FORMS_STYLES,
        total_forms = total_forms,
        multi_step_count = multi_step_count,
        total_entries = total_entries,
        total_unread = total_unread,
        total_placements = total_placements,
        unlinked_count = unlinked_count,
        delivery_kpi_val = delivery_kpi_val,
        delivery_kpi_sub = delivery_kpi_sub,
        main_list_section = main_list_section,
        target_options_html = target_options_html,
        forms_meta_json = forms_meta_json,
    );

    render_admin_shell("forms", "Forms", &body, settings)
}
