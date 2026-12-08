//! Repeater structured field renderer (`markup/repeater.rs`).

use crate::models::{DaypressPostResponse, StructuredFieldSchema};
use crate::templates::utils::escape_html;

pub(super) fn render_repeater_field(
    existing: Option<&DaypressPostResponse>,
    field: &StructuredFieldSchema,
) -> String {
    let f_name = escape_html(&field.name);
    let subfields: Vec<StructuredFieldSchema> = if field.sub_fields.is_empty() {
        vec![
            StructuredFieldSchema {
                key: format!("field_{}_label", field.name),
                name: "label".to_string(),
                label: "Label".to_string(),
                field_type: "text".to_string(),
                required: false,
                default_value: String::new(),
                placeholder: String::new(),
                instructions: String::new(),
                choices: Vec::new(),
                target_post_type: None,
                sub_fields: Vec::new(),
                show_in_collection_card: false,
            },
            StructuredFieldSchema {
                key: format!("field_{}_value", field.name),
                name: "value".to_string(),
                label: "Value".to_string(),
                field_type: "text".to_string(),
                required: false,
                default_value: String::new(),
                placeholder: String::new(),
                instructions: String::new(),
                choices: Vec::new(),
                target_post_type: None,
                sub_fields: Vec::new(),
                show_in_collection_card: false,
            },
        ]
    } else {
        field.sub_fields.clone()
    };

    let subfields_json =
        escape_html(&serde_json::to_string(&subfields).unwrap_or_else(|_| "[]".to_string()));

    let rows: Vec<serde_json::Map<String, serde_json::Value>> = existing
        .and_then(|post| {
            post.acf
                .as_object()
                .and_then(|acf| acf.get(&field.name))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| item.as_object().cloned())
                        .collect()
                })
        })
        .unwrap_or_default();

    let mut rows_html = String::new();
    for row in &rows {
        let mut cells_html = String::new();
        for sf in &subfields {
            let sf_name = escape_html(&sf.name);
            let sf_label = escape_html(&sf.label);
            let val = row
                .get(&sf.name)
                .and_then(|v| v.as_str())
                .map(escape_html)
                .unwrap_or_default();
            cells_html.push_str(&format!(
                r#"<div style="flex:1;min-width:140px;">
                    <label style="display:block;font-size:10.5px;color:var(--ink-muted);margin-bottom:3px;font-family:var(--font-mono);">{sf_label} ({sf_name})</label>
                    <input type="text" class="form-input acf-repeater-subinput" data-sub-key="{sf_name}" value="{val}" oninput="onAcfFieldChange()" style="height:30px;font-size:12px;" />
                </div>"#
            ));
        }
        rows_html.push_str(&format!(
            r#"<div class="acf-repeater-row" style="display:flex;gap:10px;align-items:flex-end;background:var(--paper-raised);border:1px solid var(--rule);border-radius:4px;padding:10px;margin-bottom:8px;">
                {cells_html}
                <button type="button" class="btn btn-secondary" onclick="this.closest('.acf-repeater-row').remove();onAcfFieldChange();" style="height:30px;padding:0 8px;color:var(--oxide);border-color:var(--oxide);" title="Remove Row">✕</button>
            </div>"#
        ));
    }

    format!(
        r#"<div class="acf-repeater-container" data-repeater-key="{f_name}" data-subfields="{subfields_json}" style="background:var(--paper-sunk);border:1px solid var(--rule);border-radius:4px;padding:12px;">
            <div class="acf-repeater-rows">{rows_html}</div>
            <button type="button" class="btn btn-secondary" onclick="addAcfRepeaterRow(this)" style="height:28px;font-size:11.5px;padding:0 10px;">+ Add {label} Row</button>
        </div>"#,
        f_name = f_name,
        subfields_json = subfields_json,
        rows_html = rows_html,
        label = escape_html(&field.label)
    )
}
