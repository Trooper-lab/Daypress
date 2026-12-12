//! Live FormStudio picker helper for DayStudio Form widgets (`scripts/form_picker.rs`).

pub const JS_FORM_PICKER: &str = r###"
(function() {
    function esc(s) {
        return String(s == null ? "" : s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
    }

    function populate(sel, editLink, endpointInput, list, fid) {
        const items = Array.isArray(list) ? list : [];
        const currentVal = parseInt(sel.value, 10) || Number(fid) || 1;
        const hasCur = items.some(f => Number(f.id) === currentVal);
        let html = "";
        if (!items.length) {
            html = `<option value="${currentVal}">No forms yet (#${currentVal})</option>`;
        } else {
            if (!hasCur && currentVal) {
                html += `<option value="${currentVal}" selected>Form #${currentVal} (not found)</option>`;
            }
            html += items
                .map(f => `<option value="${f.id}" ${Number(f.id) === currentVal ? "selected" : ""}>${esc(f.title)} (#${f.id} &middot; ${f.field_count} ${Number(f.field_count) === 1 ? "field" : "fields"})</option>`)
                .join("");
        }
        sel.innerHTML = html;
        if (!sel.dataset.dpFormWired) {
            sel.dataset.dpFormWired = "1";
            sel.addEventListener("change", () => {
                const nextId = parseInt(sel.value, 10) || 1;
                if (editLink) {
                    editLink.href = "/d-admin/forms/edit?id=" + nextId;
                    editLink.innerHTML = "&#8599; Edit Form #" + nextId;
                }
                if (endpointInput) {
                    endpointInput.placeholder = "/wp-json/daypress/v1/forms/" + nextId + "/submit";
                }
            });
        }
    }

    window.enhanceDayStudioFormSelect = function(container, fid) {
        const sel = container && container.querySelector("#daystudio-form-picker-select");
        const editLink = container && container.querySelector("#daystudio-form-edit-link");
        const endpointInput = container && container.querySelector('input[data-key="endpoint"]');
        if (!sel) return;
        if (Array.isArray(window.__dpBuilderFormsCache)) {
            populate(sel, editLink, endpointInput, window.__dpBuilderFormsCache, fid);
        }
        fetch("/d-admin/api/forms/list", { credentials: "same-origin" })
            .then(r => (r.ok ? r.json() : null))
            .then(d => {
                if (!d || !Array.isArray(d.forms)) return;
                window.__dpBuilderFormsCache = d.forms;
                if (sel.isConnected) {
                    populate(sel, editLink, endpointInput, d.forms, fid);
                }
            })
            .catch(() => {
                if (!Array.isArray(window.__dpBuilderFormsCache) && sel.isConnected) {
                    populate(sel, editLink, endpointInput, [], fid);
                }
            });
    };
})();
"###;
