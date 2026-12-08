//! Visual builder ownership lock & Block Editor conversion runtime (`scripts/builder_lock.rs`).

pub fn render_builder_lock_script(has_visual_layout: bool) -> String {
    format!(
        r#"
            let isVisualLocked = {has_visual_layout};
            let currentEditorMode = (document.getElementById('postForm')?.getAttribute('data-editor-mode')) || (isVisualLocked ? 'daystudio' : 'blocks');

            async function switchToVisualBuilder(targetMode) {{
                const mode = targetMode || (currentEditorMode === 'canvas' ? 'canvas' : 'daystudio');
                const isCanvas = mode === 'canvas';
                const destPrefix = isCanvas ? '/d-admin/canvas?post=' : '/d-admin/builder?post=';
                if (activePostId && activePostId.length > 0) {{
                    if (isCanvas && currentEditorMode !== 'canvas') {{
                        try {{
                            await fetch('/wp-json/wp/v2/posts/' + activePostId, {{
                                method: 'PUT',
                                headers: {{ 'Content-Type': 'application/json' }},
                                credentials: 'same-origin',
                                body: JSON.stringify({{ editor_mode: 'canvas' }})
                            }});
                        }} catch (_) {{}}
                    }}
                    window.location.href = destPrefix + activePostId;
                    return;
                }}
                const formEl = document.getElementById('postForm');
                const pt = (formEl && formEl.getAttribute('data-post-type')) || 'page';
                const titleVal = (titleInput && titleInput.value.trim()) || (isCanvas ? 'New Canvas Page' : 'New Studio Page');
                const tplEl = document.getElementById('page_template') || document.getElementById('page-template-select');
                const template = tplEl ? tplEl.value : 'default';
                const btn = document.getElementById(isCanvas ? 'btnEditCanvasBuilder' : 'btnEditVisualBuilder');
                if (btn) {{ btn.disabled = true; btn.textContent = 'Opening...'; }}
                try {{
                    const endpoint = pt === 'page' ? '/wp-json/wp/v2/pages' : '/wp-json/wp/v2/posts';
                    const res = await fetch(endpoint, {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        credentials: 'same-origin',
                        body: JSON.stringify({{
                            title: titleVal,
                            type: pt,
                            status: 'draft',
                            content: '',
                            template: template,
                            editor_mode: mode
                        }})
                    }});
                    if (!res.ok) {{
                        showToast('Could not create draft before opening builder', true);
                        if (btn) {{ btn.disabled = false; btn.textContent = isCanvas ? 'Edit with DayCanvas' : 'Edit with DayStudio'; }}
                        return;
                    }}
                    const created = await res.json();
                    if (created && created.id) {{
                        isDirty = false;
                        window.location.href = destPrefix + created.id;
                    }}
                }} catch (e) {{
                    showToast('Network error: ' + e, true);
                    if (btn) {{ btn.disabled = false; btn.textContent = isCanvas ? 'Edit with DayCanvas' : 'Edit with DayStudio'; }}
                }}
            }}

            async function confirmSwitchToBlocks() {{
                if (!(await dayConfirm("Switch this page to the Block Editor?\n\nIts visual layout will be converted into Gutenberg blocks so edits here become authoritative on the live site.", {{ okText: 'Switch' }}))) {{
                    return;
                }}
                if (!activePostId) return;
                const btn = document.getElementById('btnSwitchToBlocks');
                if (btn) {{ btn.disabled = true; btn.textContent = 'Converting...'; }}
                try {{
                    const res = await fetch('/wp-json/daypress/v1/layout/' + activePostId + '/to-blocks', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }}
                    }});
                    if (res.ok) {{
                        const data = await res.json().catch(() => ({{}}));
                        const blocksHtml = typeof data.content === 'string' ? data.content : '';
                        isVisualLocked = false;
                        currentEditorMode = 'blocks';
                        const formEl = document.getElementById('postForm');
                        if (formEl) formEl.setAttribute('data-editor-mode', 'blocks');
                        const lockCard = document.getElementById('editorBuilderLockCard');
                        if (lockCard) lockCard.style.display = 'none';
                        const stdContainer = document.getElementById('standardEditorContainer');
                        if (stdContainer) stdContainer.style.display = 'block';
                        const topBtn = document.getElementById('topBuilderBtn');
                        if (topBtn) {{
                            topBtn.href = '/d-admin/builder?post=' + activePostId;
                            topBtn.textContent = 'Edit with DayStudio';
                        }}
                        contentArea.value = blocksHtml;
                        visualEditor.innerHTML = cleanWpContent(blocksHtml);
                        if (!visualEditor.innerHTML || visualEditor.innerHTML.trim() === '' || visualEditor.innerHTML === '<p></p>') {{
                            visualEditor.innerHTML = '<p><br></p>';
                        }}
                        currentMode = 'blocks';
                        const btnBlocks = document.getElementById('btnModeBlocks');
                        const btnVisual = document.getElementById('btnModeVisual');
                        const btnHtml = document.getElementById('btnModeHtml');
                        const toolbar = document.getElementById('editorToolbar');
                        const acfContainer = document.getElementById('acfBlocksContainer');
                        [btnBlocks, btnVisual, btnHtml].forEach(b => {{ if (b) b.classList.remove('is-active'); }});
                        if (btnBlocks) btnBlocks.classList.add('is-active');
                        if (acfContainer) acfContainer.style.display = 'block';
                        visualEditor.style.display = 'none';
                        contentArea.style.display = 'none';
                        if (toolbar) toolbar.style.display = 'none';
                        parseAndRenderAcfBlocks();
                        updateWordCount();
                        updateSerpPreview();
                        isDirty = false;
                        try {{
                            localStorage.removeItem('daypress_draft_' + activePostId);
                        }} catch (_) {{}}
                        showToast('✓ Visual layout converted to Gutenberg blocks. Block Editor is now active.');
                    }} else {{
                        if (btn) {{ btn.disabled = false; btn.textContent = 'Switch to Block Editor'; }}
                        showToast('Error switching to Block Editor', true);
                    }}
                }} catch(e) {{
                    if (btn) {{ btn.disabled = false; btn.textContent = 'Switch to Block Editor'; }}
                    showToast('Network error: ' + e, true);
                }}
            }}

            async function confirmSwitchToStandard() {{
                return confirmSwitchToBlocks();
            }}
        "#,
        has_visual_layout = has_visual_layout,
    )
}
