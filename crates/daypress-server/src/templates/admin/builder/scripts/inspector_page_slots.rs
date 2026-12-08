//! Header & Footer slot override dropdowns and preview chrome sync (`scripts/inspector_page_slots.rs`).

pub const JS_INSPECTOR_PAGE_SLOTS: &str = r###"
(function() {
    function escSlotHtml(s) {
        return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    function updateSlotPreviewChrome(slot, mode, resolvedStatus, templates) {
        const state = window.DayStudioState;
        const el = document.getElementById(slot === "header" ? "daystudio-ssr-header" : "daystudio-ssr-footer");
        if (!el) return;
        const pageTpl = (state.pageAst && state.pageAst.root && state.pageAst.root.data && state.pageAst.root.data.page_template) || "";
        const isBlank = ["canvas", "page-template-blank.php", "elementor_canvas", "leeg.php", "page_templates/leeg.php"].includes(pageTpl);
        if (mode === "none" || isBlank) { el.style.display = "none"; return; }
        const wrapTag = slot === "header" ? "header" : "footer";
        const wrapCls = slot === "header" ? "dp-theme-header" : "dp-theme-footer";
        let tplId = mode && mode.startsWith("template:") ? Number(mode.slice(9)) : 0;
        if (!tplId && mode === "inherit" && resolvedStatus && resolvedStatus.template_id) tplId = Number(resolvedStatus.template_id);
        const tpl = tplId ? (templates || []).find(t => Number(t.id) === tplId) : null;
        if (tpl && tpl.rendered_html) {
            el.innerHTML = `<${wrapTag} class="${wrapCls}">${tpl.rendered_html}</${wrapTag}>`;
        } else if (mode === "inherit" && (slot === "header" ? state._initialHeaderHtml : state._initialFooterHtml)) {
            el.innerHTML = slot === "header" ? state._initialHeaderHtml : state._initialFooterHtml;
        } else {
            const label = tpl ? escSlotHtml(tpl.title) : (mode === "fallback" ? `Built-in Theme ${slot === "header" ? "Header" : "Footer"}` : `Site ${slot === "header" ? "Header" : "Footer"}`);
            el.innerHTML = `<div style="padding:10px 20px;text-align:center;font-size:12px;color:#64748b;border-${slot === "header" ? "bottom" : "top"}:1px dashed #cbd5e1;background:#f8fafc;">${label}</div>`;
        }
        el.style.display = "";
    }
    window.updateSlotPreviewChrome = updateSlotPreviewChrome;

    function resolvePostSlotModes(matrix, postId) {
        const state = window.DayStudioState;
        const row = ((matrix.pages || []).concat(matrix.posts || [])).find(r => Number(r.post_id) === Number(postId));
        const metaH = (state.pageMeta && state.pageMeta.header_override) ? String(state.pageMeta.header_override) : "inherit";
        const metaF = (state.pageMeta && state.pageMeta.footer_override) ? String(state.pageMeta.footer_override) : "inherit";
        const hCur = row ? ((row.header && row.header.mode) || "inherit") : metaH;
        const fCur = row ? ((row.footer && row.footer.mode) || "inherit") : metaF;
        return { row, hCur, fCur };
    }

    async function refreshPageSlotPreview(postId) {
        const pid = Number(postId || (window.DayStudioState && window.DayStudioState.postId) || 0);
        if (pid <= 0 || (window.isTemplateContext && window.isTemplateContext())) return;
        try {
            let matrix = window._daystudioTemplateMatrix;
            if (!matrix) {
                const res = await fetch("/wp-json/daypress/v1/templates/matrix", { credentials: "include" });
                if (!res.ok) return;
                matrix = await res.json();
                window._daystudioTemplateMatrix = matrix;
            }
            const { row, hCur, fCur } = resolvePostSlotModes(matrix, pid);
            updateSlotPreviewChrome("header", hCur, row && row.header, matrix.templates);
            updateSlotPreviewChrome("footer", fCur, row && row.footer, matrix.templates);
        } catch(_) {}
    }
    window.refreshPageSlotPreview = refreshPageSlotPreview;

    async function loadPageSlotOverrides(docPanel, postId) {
        const hSel = docPanel.querySelector("#body-slot-header");
        const fSel = docPanel.querySelector("#body-slot-footer");
        const sumEl = docPanel.querySelector("#body-slot-summary");
        if (!hSel || !fSel) return;
        const nonce = (window.wpApiSettings && window.wpApiSettings.nonce) || "";
        const buildOpts = (tpls, label, cur) => {
            let html = `<option value="inherit"${cur === "inherit" ? " selected" : ""}>Inherit Global Rules</option>`;
            if (tpls.length) {
                html += `<optgroup label="${label} Templates">` + tpls.map(t => `<option value="template:${t.id}"${cur === "template:" + t.id ? " selected" : ""}>Assign: ${escSlotHtml(t.title)} (#${t.id})</option>`).join("") + `</optgroup>`;
            }
            return html + `<optgroup label="System Overrides"><option value="fallback"${cur === "fallback" ? " selected" : ""}>Built-in Theme Fallback ${label}</option><option value="none"${cur === "none" ? " selected" : ""}>Hide / No ${label}</option></optgroup>`;
        };
        const renderSummary = (row, hCur, fCur) => {
            if (!sumEl) return;
            const hLabel = row && row.header ? row.header.display_name : hCur;
            const fLabel = row && row.footer ? row.footer.display_name : fCur;
            sumEl.textContent = `Active: Header = ${hLabel} · Footer = ${fLabel}`;
        };
        try {
            const res = await fetch("/wp-json/daypress/v1/templates/matrix", { credentials: "include" });
            if (!res.ok) return;
            const matrix = await res.json();
            window._daystudioTemplateMatrix = matrix;
            const state = window.DayStudioState;
            const { row, hCur, fCur } = resolvePostSlotModes(matrix, postId);
            const headers = (matrix.templates || []).filter(t => t.template_type === "header");
            const footers = (matrix.templates || []).filter(t => t.template_type === "footer");
            hSel.innerHTML = buildOpts(headers, "Header", hCur);
            fSel.innerHTML = buildOpts(footers, "Footer", fCur);
            renderSummary(row, hCur, fCur);
            const ssrH = document.getElementById("daystudio-ssr-header");
            const ssrF = document.getElementById("daystudio-ssr-footer");
            if (ssrH && !ssrH.innerHTML.trim()) updateSlotPreviewChrome("header", hCur, row && row.header, matrix.templates);
            if (ssrF && !ssrF.innerHTML.trim()) updateSlotPreviewChrome("footer", fCur, row && row.footer, matrix.templates);
            const saveSlots = async () => {
                const saveRes = await fetch("/wp-json/daypress/v1/templates/assign-page", {
                    method: "POST",
                    headers: { "Content-Type": "application/json", "X-WP-Nonce": nonce },
                    credentials: "include",
                    body: JSON.stringify({ post_id: postId, header: hSel.value, footer: fSel.value })
                });
                if (saveRes.ok) {
                    const updated = await saveRes.json();
                    window._daystudioTemplateMatrix = updated;
                    const uRow = ((updated.pages || []).concat(updated.posts || [])).find(r => Number(r.post_id) === Number(postId));
                    if (state.pageMeta) { state.pageMeta.header_override = hSel.value; state.pageMeta.footer_override = fSel.value; }
                    renderSummary(uRow, hSel.value, fSel.value);
                    updateSlotPreviewChrome("header", hSel.value, uRow && uRow.header, updated.templates);
                    updateSlotPreviewChrome("footer", fSel.value, uRow && uRow.footer, updated.templates);
                    if (window.showToast) window.showToast("Header & Footer slot assignment saved");
                }
            };
            hSel.onchange = saveSlots;
            fSel.onchange = saveSlots;
        } catch(_) {}
    }
    window.loadPageSlotOverrides = loadPageSlotOverrides;
})();
"###;
