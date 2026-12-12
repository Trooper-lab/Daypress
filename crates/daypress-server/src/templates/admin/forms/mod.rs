//! Daypress Forms Admin Screens:
//! - `/d-admin/forms`: WordPress-native Forms Overview (`overview.rs`)
//! - `/d-admin/forms/new` & `/d-admin/forms/edit?id=X` & `/d-admin/forms?form_id=X`: Visual Form Builder Studio (`builder.rs`)
//! - `/d-admin/forms/entries`: WordPress-native Submissions Vault & CRM Sync Queue (`entries.rs`)

mod builder;
mod builder_script;
mod entries;
mod overview;
mod styles;

pub use builder::render_form_builder;
pub use entries::render_form_entries_view;
pub use overview::render_forms_overview;

/// Safely escapes serialized JSON for embedding inside an inline `<script>` block.
pub(crate) fn safe_inline_json(raw: &str) -> String {
    raw.replace("</", "<\\/")
        .replace("<!--", "<\\!--")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Percent-encodes a query parameter value for safe inclusion in URL query strings.
pub(crate) fn percent_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                use std::fmt::Write;
                let _ = write!(out, "%{other:02X}");
            }
        }
    }
    out
}

use crate::adapters::database::crm_sync::{CrmSyncJob, CrmSyncQueueSummary, FormEntryCrmInfo};
use crate::adapters::database::secrets_repo::SecretMetadata;
use crate::models::{DaypressForm, DaypressSettingsResponse, FormEntryItem};
use std::collections::HashMap;

/// Backward-compatible wrapper: renders the Builder when `selected_form_id` is provided,
/// or the WordPress-native Forms Overview otherwise.
pub fn render_forms_view(
    settings: &DaypressSettingsResponse,
    forms: &[(DaypressForm, i64)],
    entries: &[FormEntryItem],
    selected_form_id: Option<i64>,
) -> String {
    render_forms_view_with_filters(settings, forms, entries, selected_form_id, "all", "")
}

pub fn render_forms_view_with_filters(
    settings: &DaypressSettingsResponse,
    forms: &[(DaypressForm, i64)],
    entries: &[FormEntryItem],
    selected_form_id: Option<i64>,
    status_filter: &str,
    search_query: &str,
) -> String {
    let empty_crm = HashMap::new();
    let empty_jobs = Vec::new();
    let empty_summary = CrmSyncQueueSummary::default();
    let empty_secrets = Vec::new();
    render_forms_view_with_crm(
        settings,
        forms,
        entries,
        selected_form_id,
        status_filter,
        search_query,
        &empty_crm,
        &empty_jobs,
        &empty_summary,
        &empty_secrets,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_forms_view_with_crm(
    settings: &DaypressSettingsResponse,
    forms: &[(DaypressForm, i64)],
    _entries: &[FormEntryItem],
    selected_form_id: Option<i64>,
    _status_filter: &str,
    _search_query: &str,
    _entry_crm_map: &HashMap<i64, FormEntryCrmInfo>,
    crm_jobs: &[CrmSyncJob],
    crm_summary: &CrmSyncQueueSummary,
    secret_meta: &[SecretMetadata],
) -> String {
    if let Some(fid) = selected_form_id {
        let matched = forms.iter().find(|(f, _)| f.id == fid);
        let form_ref = matched.map(|(f, _)| f);
        let entry_count = matched.map(|(_, c)| *c).unwrap_or(0);
        return render_form_builder(
            settings,
            form_ref,
            None,
            None,
            None,
            entry_count,
            &[],
            &[],
            crm_jobs,
            crm_summary,
            secret_meta,
            None,
            false,
        );
    }
    let empty_unread = HashMap::new();
    let empty_places = HashMap::new();
    render_forms_overview(settings, forms, &empty_unread, &empty_places, &[], 0)
}
