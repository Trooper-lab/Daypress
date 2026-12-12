//! Formatting toolbar actions and HTML manipulations (`scripts/toolbar.rs`).

pub const JS_TOOLBAR: &str = r###"
            function formatBlockType(tag) {
                if (!tag) return;
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    document.execCommand('formatBlock', false, tag);
                    syncVisualToTextarea();
                } else {
                    wrapSelectionInTextarea(tag);
                }
                markDirty();
            }

            function execStyle(cmd) {
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    document.execCommand(cmd, false, null);
                    syncVisualToTextarea();
                } else {
                    const map = { 'bold': 'strong', 'italic': 'em', 'underline': 'u', 'strikeThrough': 's' };
                    wrapSelectionInTextarea(map[cmd] || cmd);
                }
                markDirty();
            }

            function wrapSelectionInTextarea(tag) {
                const start = contentArea.selectionStart;
                const end = contentArea.selectionEnd;
                const sel = contentArea.value.substring(start, end);
                const before = contentArea.value.substring(0, start);
                const after = contentArea.value.substring(end);
                const replacement = '<' + tag + '>' + (sel || 'text') + '</' + tag + '>';
                contentArea.value = before + replacement + after;
                contentArea.focus();
                contentArea.selectionStart = start + tag.length + 2;
                contentArea.selectionEnd = start + tag.length + 2 + (sel || 'text').length;
                updateWordCount();
                markDirty();
            }

            function insertInlineCode() {
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    const sel = window.getSelection();
                    const text = sel ? sel.toString() : '';
                    document.execCommand('insertHTML', false, '<code>' + (text || 'code') + '</code>');
                    syncVisualToTextarea();
                } else {
                    wrapSelectionInTextarea('code');
                }
                markDirty();
            }

            function insertList(type) {
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    if (type === 'ul') {
                        document.execCommand('insertUnorderedList', false, null);
                    } else {
                        document.execCommand('insertOrderedList', false, null);
                    }
                    syncVisualToTextarea();
                } else {
                    const text = '\n<' + type + '>\n  <li>List item 1</li>\n  <li>List item 2</li>\n</' + type + '>\n';
                    insertRaw(text);
                }
                markDirty();
            }

            function insertQuote() {
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    document.execCommand('formatBlock', false, '<blockquote>');
                    syncVisualToTextarea();
                } else {
                    wrapSelectionInTextarea('blockquote');
                }
                markDirty();
            }

            async function insertLinkPrompt() {
                let savedRange = null;
                if (currentMode === 'visual') {
                    const selObj = window.getSelection();
                    if (selObj && selObj.rangeCount > 0) savedRange = selObj.getRangeAt(0).cloneRange();
                }
                const url = await dayPrompt("Enter URL destination (e.g. https://... or /about-us/):", "https://", { okText: 'Insert' });
                if (!url) return;
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    if (savedRange) {
                        const selObj = window.getSelection();
                        selObj.removeAllRanges();
                        selObj.addRange(savedRange);
                    }
                    document.execCommand('createLink', false, url);
                    syncVisualToTextarea();
                } else {
                    const start = contentArea.selectionStart;
                    const end = contentArea.selectionEnd;
                    const sel = contentArea.value.substring(start, end) || url;
                    const replace = '<a href="' + url + '">' + sel + '</a>';
                    contentArea.value = contentArea.value.substring(0, start) + replace + contentArea.value.substring(end);
                    contentArea.focus();
                    updateWordCount();
                }
                markDirty();
            }

            function clearFormatting() {
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    document.execCommand('removeFormat', false, null);
                    syncVisualToTextarea();
                }
                markDirty();
            }

            function insertTable() {
                const tableHtml = '\n<table class="day-table" style="width: 100%; border-collapse: collapse; margin: 16px 0;">\n  <thead>\n    <tr style="background: var(--paper-raised);">\n      <th style="border: 1px solid var(--rule-strong); padding: 8px 12px; text-align: left;">Header 1</th>\n      <th style="border: 1px solid var(--rule-strong); padding: 8px 12px; text-align: left;">Header 2</th>\n      <th style="border: 1px solid var(--rule-strong); padding: 8px 12px; text-align: left;">Header 3</th>\n    </tr>\n  </thead>\n  <tbody>\n    <tr>\n      <td style="border: 1px solid var(--rule-strong); padding: 8px 12px;">Data A1</td>\n      <td style="border: 1px solid var(--rule-strong); padding: 8px 12px;">Data A2</td>\n      <td style="border: 1px solid var(--rule-strong); padding: 8px 12px;">Data A3</td>\n    </tr>\n    <tr>\n      <td style="border: 1px solid var(--rule-strong); padding: 8px 12px;">Data B1</td>\n      <td style="border: 1px solid var(--rule-strong); padding: 8px 12px;">Data B2</td>\n      <td style="border: 1px solid var(--rule-strong); padding: 8px 12px;">Data B3</td>\n    </tr>\n  </tbody>\n</table>\n<p></p>\n';
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    document.execCommand('insertHTML', false, tableHtml);
                    syncVisualToTextarea();
                } else {
                    insertRaw(tableHtml);
                }
                markDirty();
            }

            function insertCallout() {
                const calloutHtml = '\n<div style="background: var(--press-wash); border-left: 4px solid var(--press); padding: 14px 18px; border-radius: 6px; margin: 16px 0; font-size: 14px; color: var(--press);">\n    <strong>Note:</strong> Add important highlighted details or tips here.\n</div>\n<p></p>\n';
                if (currentMode === 'visual') {
                    visualEditor.focus();
                    document.execCommand('insertHTML', false, calloutHtml);
                    syncVisualToTextarea();
                } else {
                    insertRaw(calloutHtml);
                }
                markDirty();
            }

            function insertRaw(text) {
                const start = contentArea.selectionStart;
                const end = contentArea.selectionEnd;
                contentArea.value = contentArea.value.substring(0, start) + text + contentArea.value.substring(end);
                contentArea.focus();
                updateWordCount();
                markDirty();
            }

            let __editorFormsCache = [];
            let __editorSavedFormRange = null;
            async function openFormPicker() {
                const modal = document.getElementById('formPickerModal');
                const list = document.getElementById('formPickerList');
                if (!modal || !list) return;
                __editorSavedFormRange = null;
                if (currentMode === 'visual' && visualEditor) {
                    const selObj = window.getSelection();
                    if (selObj && selObj.rangeCount > 0) {
                        const r = selObj.getRangeAt(0);
                        if (visualEditor.contains(r.commonAncestorContainer)) {
                            __editorSavedFormRange = r.cloneRange();
                        }
                    }
                }
                modal.style.display = 'flex';
                list.innerHTML = '<div style="font-size:13px;color:var(--ink-muted);padding:12px;">Loading forms...</div>';
                try {
                    const res = await fetch('/d-admin/api/forms/list', { credentials: 'same-origin' });
                    const data = res.ok ? await res.json() : { forms: [] };
                    __editorFormsCache = Array.isArray(data && data.forms) ? data.forms : [];
                } catch (_) {
                    __editorFormsCache = [];
                }
                const q = document.getElementById('formPickerSearch');
                if (q) q.value = '';
                renderFormPickerItems('');
            }

            function closeFormPicker() {
                const modal = document.getElementById('formPickerModal');
                if (modal) modal.style.display = 'none';
            }

            function renderFormPickerItems(query) {
                const list = document.getElementById('formPickerList');
                if (!list) return;
                const q = String(query || '').trim().toLowerCase();
                const items = __editorFormsCache.filter(f => !q || String(f.title || '').toLowerCase().includes(q) || String(f.id).includes(q));
                if (!items.length) {
                    list.innerHTML = '<div style="padding:18px;border:1px dashed var(--rule-strong);border-radius:3px;text-align:center;font-size:13px;color:var(--ink-muted);">No forms found. Click <strong>+ New Form</strong> above to create one first.</div>';
                    return;
                }
                const esc = s => String(s == null ? '' : s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
                list.innerHTML = items.map(f => `
                    <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;padding:10px 12px;border:1px solid var(--rule);border-radius:3px;background:var(--paper-sunk);">
                        <div style="min-width:0;">
                            <div style="font-size:13.5px;font-weight:600;color:var(--ink);">${esc(f.title)}</div>
                            <div style="font-size:12px;color:var(--ink-muted);font-family:var(--font-mono);margin-top:2px;">[daypress_form id="${f.id}"] &middot; ${f.field_count} ${Number(f.field_count) === 1 ? 'field' : 'fields'}</div>
                        </div>
                        <button type="button" class="btn btn-primary" style="min-height:28px;padding:4px 12px;font-size:12.5px;" onclick="insertSelectedFormShortcode(${f.id})">Insert</button>
                    </div>
                `).join('');
            }

            function insertSelectedFormShortcode(formId) {
                const shortcode = '[daypress_form id="' + formId + '"]';
                const blockHtml = '<!-- wp:shortcode -->\n' + shortcode + '\n<!-- /wp:shortcode -->';
                if (currentMode === 'visual' && visualEditor) {
                    visualEditor.focus();
                    if (__editorSavedFormRange && visualEditor.contains(__editorSavedFormRange.commonAncestorContainer)) {
                        const selObj = window.getSelection();
                        selObj.removeAllRanges();
                        selObj.addRange(__editorSavedFormRange);
                        document.execCommand('insertHTML', false, '<p>' + shortcode + '</p>');
                    } else {
                        const p = document.createElement('p');
                        p.textContent = shortcode;
                        visualEditor.appendChild(p);
                    }
                    __editorSavedFormRange = null;
                    syncVisualToTextarea();
                    updateWordCount();
                } else if (currentMode === 'blocks') {
                    const existing = (contentArea.value || '').trim();
                    contentArea.value = existing ? (existing + '\n\n' + blockHtml) : blockHtml;
                    if (typeof parseAndRenderAcfBlocks === 'function') {
                        parseAndRenderAcfBlocks();
                    }
                    updateWordCount();
                } else {
                    insertRaw('\n' + blockHtml + '\n');
                }
                markDirty();
                closeFormPicker();
                showToast('Inserted ' + shortcode);
            }
"###;
