use super::layout::render_admin_shell;
use crate::models::{
    BackupSnapshotItem, DaypressSettingsResponse, GlobalSeoSettings, InstalledPluginRecord,
    NotFoundLogEntry, RedirectRule,
};
use crate::templates::utils::escape_html;

// 1. Installed Plugins (/d-admin/plugins)
pub fn render_plugins_view(
    settings: &DaypressSettingsResponse,
    installed: &[InstalledPluginRecord],
) -> String {
    let total_count = installed.len();
    let active_count = installed.iter().filter(|p| p.active).count();
    let inactive_count = total_count.saturating_sub(active_count);
    let builtin_count = installed.iter().filter(|p| p.manifest.is_builtin).count();
    let custom_count = total_count.saturating_sub(builtin_count);

    let mut rows_html = String::new();
    for record in installed {
        let slug = escape_html(&record.manifest.slug);
        let name = escape_html(&record.manifest.name);
        let desc = escape_html(&record.manifest.description);
        let version = escape_html(&record.manifest.version);
        let author = escape_html(&record.manifest.author);
        let is_active = record.active;

        let category_label = if record.manifest.is_builtin {
            "Official Extension"
        } else {
            "Community Extension"
        };

        let badge_html = if is_active {
            r#"<span class="badge badge-published" style="font-size:11px;">Active</span>"#
        } else {
            r#"<span class="badge badge-draft" style="font-size:11px;">Inactive</span>"#
        };

        let origin_badge = if record.manifest.is_builtin {
            ""
        } else {
            r#"<span style="font-size:10.5px; background:var(--press-wash); color:var(--press); border:1px solid var(--press); padding:1px 6px; border-radius:4px; margin-left:6px; font-weight:600;">Community Extension</span>"#
        };

        let toggle_action = if is_active {
            format!(
                r#"<a href="javascript:void(0)" onclick="togglePlugin(this, '{slug}', false)" style="color:var(--ink); font-weight:600;">Deactivate</a>"#,
                slug = slug
            )
        } else {
            format!(
                r#"<a href="javascript:void(0)" onclick="togglePlugin(this, '{slug}', true)" style="color:var(--moss); font-weight:600;">Activate</a>"#,
                slug = slug
            )
        };

        let (settings_url, settings_label) = match record.manifest.slug.as_str() {
            "daypress-forms" => ("/d-admin/forms", "FormStudio & Vault"),
            "daypress-newsletters" => ("/d-admin/newsletters", "Newsletters"),
            "daypress-webhooks" => ("/d-admin/webhooks", "Shortlinks & Webhooks"),
            "daypress-ab-testing" => ("/d-admin/ab-testing", "A/B Testing & Vitals"),
            "whatsapp-chat" => (
                "/d-admin/plugin-settings?plugin=whatsapp-chat",
                "Configure Chat",
            ),
            "code-snippets" => (
                "/d-admin/plugin-settings?plugin=code-snippets",
                "Configure Snippets",
            ),
            _ => {
                if let Some(ref custom_url) = record.manifest.settings_url {
                    if !custom_url.is_empty() {
                        (custom_url.as_str(), "Settings")
                    } else {
                        ("/d-admin/plugins", "Settings")
                    }
                } else {
                    ("/d-admin/plugins", "Settings")
                }
            }
        };

        let custom_actions = if !record.manifest.is_builtin {
            format!(
                r#"| <a href="/d-admin/plugin-editor?plugin={slug}">Edit Code</a> | <a href="javascript:void(0)" onclick="uninstallCustomPlugin('{slug}')" class="trash-action">Delete</a>"#,
                slug = slug
            )
        } else {
            String::new()
        };

        let shortcode_hint = if !record.manifest.hooks.shortcode.is_empty() {
            format!(
                r#"<span style="font-family:var(--font-mono);font-size:11px;background:var(--paper-sunk);color:var(--ink);padding:1px 6px;border-radius:4px;margin-left:6px;">[{}]</span>"#,
                escape_html(&record.manifest.hooks.shortcode)
            )
        } else {
            String::new()
        };

        let row_status = if is_active { "active" } else { "inactive" };
        let row_kind = if record.manifest.is_builtin {
            "builtin"
        } else {
            "community"
        };
        let row_bg = if is_active {
            "background: var(--oxide-wash);"
        } else {
            ""
        };
        let active_left_border = if is_active {
            "border-left: 4px solid var(--oxide);"
        } else {
            "border-left: 4px solid transparent;"
        };

        rows_html.push_str(&format!(
            r##"
            <tr id="plugin-row-{slug}" data-status="{row_status}" data-kind="{row_kind}" style="{row_bg}">
                <td style="width: 32px; {active_left_border}"><input type="checkbox" name="checked_plugins[]" value="{slug}" onchange="updateBulkSelection()"></td>
                <td style="width: 300px;">
                    <div style="display:flex;align-items:center;flex-wrap:wrap;gap:2px;">
                        <strong style="color: var(--ink); font-size: 14px;">{name}</strong>
                        {origin_badge}
                    </div>
                    <div class="table-actions" style="margin-top:6px;">
                        {toggle_action} | <a href="{settings_url}">{settings_label}</a> {custom_actions}
                    </div>
                </td>
                <td>
                    <div style="color:var(--ink);line-height:1.5;">{desc}{shortcode_hint}</div>
                    <div style="font-size: 12px; color: var(--ink-muted); margin-top: 6px;">
                        Version {version} | By {author} | {category_label}
                    </div>
                </td>
                <td style="width: 120px;">{badge_html}</td>
            </tr>
            "##,
            slug = slug,
            name = name,
            origin_badge = origin_badge,
            toggle_action = toggle_action,
            settings_url = settings_url,
            settings_label = settings_label,
            custom_actions = custom_actions,
            desc = desc,
            shortcode_hint = shortcode_hint,
            version = version,
            author = author,
            category_label = category_label,
            badge_html = badge_html,
            row_status = row_status,
            row_kind = row_kind,
            row_bg = row_bg,
            active_left_border = active_left_border,
        ));
    }

    if rows_html.is_empty() {
        rows_html = r#"<tr><td colspan="4" style="text-align:center; padding:36px; color:var(--ink-muted);">No plugins found matching this view.</td></tr>"#.to_string();
    }

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Plugins</h1>
                <a href="/d-admin/plugin-install" class="page-title-action">+ Add New / Install Extension</a>
                <a href="/d-admin/api/plugin-sdk-template" class="page-title-action">Download Starter SDK (.json)</a>
            </div>
        </div>

        <div class="wp-subsubsub-row">
            <div class="subsubsub" id="pluginFilterTabs">
                <button type="button" class="plug-tab status-tab active" data-filter="all" onclick="filterPluginsByTab('all', this)">All ({total_count})</button>
                <span class="subsubsub-sep">|</span>
                <button type="button" class="plug-tab status-tab" data-filter="active" onclick="filterPluginsByTab('active', this)">Active ({active_count})</button>
                <span class="subsubsub-sep">|</span>
                <button type="button" class="plug-tab status-tab" data-filter="inactive" onclick="filterPluginsByTab('inactive', this)">Inactive ({inactive_count})</button>
                <span class="subsubsub-sep">|</span>
                <button type="button" class="plug-tab status-tab" data-filter="builtin" onclick="filterPluginsByTab('builtin', this)">Official ({builtin_count})</button>
                <span class="subsubsub-sep">|</span>
                <button type="button" class="plug-tab status-tab" data-filter="community" onclick="filterPluginsByTab('community', this)">Community ({custom_count})</button>
            </div>
            <div style="display: flex; gap: 6px; align-items: center;">
                <input type="search" id="pluginSearchInput" placeholder="Search installed plugins..." class="form-input" style="width: 220px; padding: 4px 10px; min-height: 30px; font-size: 13px;" oninput="filterPluginsList(this.value)" />
            </div>
        </div>

        <div class="tablenav top">
            <div class="tablenav-actions">
                <select id="bulkPluginAction" class="form-input" style="width: auto; padding: 4px 28px 4px 8px; min-height: 30px; font-size: 13px;">
                    <option value="">Bulk actions</option>
                    <option value="activate">Activate</option>
                    <option value="deactivate">Deactivate</option>
                </select>
                <button type="button" class="btn btn-secondary" style="padding: 4px 10px; min-height: 30px; font-size: 13px;" onclick="applyBulkPluginAction()">Apply</button>
            </div>
            <div class="tablenav-pages">
                <span>{total_count} items</span>
            </div>
        </div>

        <div class="day-table-wrapper">
            <table class="day-table" id="pluginsTable">
                <thead>
                    <tr>
                        <th style="width: 32px;"><input type="checkbox" id="selectAllPlugins" onchange="toggleSelectAllPlugins(this)"></th>
                        <th style="width: 300px;">Plugin</th>
                        <th>Description</th>
                        <th style="width: 120px;">Status</th>
                    </tr>
                </thead>
                <tbody>
                    {rows_html}
                </tbody>
                <tfoot>
                    <tr>
                        <th style="width: 32px;"><input type="checkbox" onchange="toggleSelectAllPlugins(this)"></th>
                        <th style="width: 300px;">Plugin</th>
                        <th>Description</th>
                        <th style="width: 120px;">Status</th>
                    </tr>
                </tfoot>
            </table>
        </div>

        <script>
            let activePluginFilter = 'all';

            function toggleSelectAllPlugins(master) {{
                document.querySelectorAll('#pluginsTable tbody input[name="checked_plugins[]"]').forEach(cb => {{
                    const row = cb.closest('tr');
                    if (row && row.style.display !== 'none') {{
                        cb.checked = master.checked;
                    }}
                }});
            }}

            function updateBulkSelection() {{
                // helper if needed
            }}

            function filterPluginsByTab(filter, btn) {{
                activePluginFilter = filter;
                document.querySelectorAll('#pluginFilterTabs .plug-tab').forEach(b => {{
                    b.classList.remove('active');
                }});
                if (btn) {{
                    btn.classList.add('active');
                }}
                const master = document.getElementById('selectAllPlugins');
                if (master) master.checked = false;
                const q = document.getElementById('pluginSearchInput') ? document.getElementById('pluginSearchInput').value : '';
                filterPluginsList(q);
            }}

            function filterPluginsList(q) {{
                const filter = (q || '').toLowerCase();
                const rows = document.querySelectorAll('#pluginsTable tbody tr[data-status]');
                rows.forEach(r => {{
                    const text = r.textContent.toLowerCase();
                    const rowStatus = r.getAttribute('data-status');
                    const rowKind = r.getAttribute('data-kind');
                    let tabMatch = true;
                    if (activePluginFilter === 'active') tabMatch = (rowStatus === 'active');
                    else if (activePluginFilter === 'inactive') tabMatch = (rowStatus === 'inactive');
                    else if (activePluginFilter === 'builtin') tabMatch = (rowKind === 'builtin');
                    else if (activePluginFilter === 'community') tabMatch = (rowKind === 'community');

                    const searchMatch = !filter || text.includes(filter);
                    r.style.display = (tabMatch && searchMatch) ? '' : 'none';
                }});
            }}

            async function togglePlugin(btn, plugin, activate) {{
                const nonce = (window.wpApiSettings && window.wpApiSettings.nonce) || '';
                try {{
                    const res = await fetch('/d-admin/api/plugins', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': nonce }},
                        body: JSON.stringify({{ plugin, active: activate }})
                    }});
                    if (res.ok) {{
                        showToast('âœ“ ' + plugin + (activate ? ' activated!' : ' deactivated!'));
                        setTimeout(() => window.location.reload(), 450);
                    }} else {{
                        showToast('Failed to update plugin state', true);
                    }}
                }} catch (e) {{
                    showToast('Network error: ' + e, true);
                }}
            }}

            async function applyBulkPluginAction() {{
                const action = document.getElementById('bulkPluginAction').value;
                if (!action) {{
                    showToast('Please select a bulk action', true);
                    return;
                }}
                const checked = Array.from(document.querySelectorAll('#pluginsTable tbody input[name="checked_plugins[]"]:checked'));
                if (!checked.length) {{
                    showToast('No plugins selected', true);
                    return;
                }}
                const activate = (action === 'activate');
                const nonce = (window.wpApiSettings && window.wpApiSettings.nonce) || '';
                showToast('Updating ' + checked.length + ' plugin(s)...');
                for (const cb of checked) {{
                    const plugin = cb.value;
                    try {{
                        await fetch('/d-admin/api/plugins', {{
                            method: 'POST',
                            headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': nonce }},
                            body: JSON.stringify({{ plugin, active: activate }})
                        }});
                    }} catch (e) {{}}
                }}
                showToast('âœ“ Bulk update completed');
                setTimeout(() => window.location.reload(), 500);
            }}

            async function uninstallCustomPlugin(slug) {{
                if (!(await dayConfirm('Uninstall custom plugin "' + slug + '" from SQLite?', {{ danger: true, okText: 'Uninstall' }}))) return;
                const nonce = (window.wpApiSettings && window.wpApiSettings.nonce) || '';
                try {{
                    const res = await fetch('/d-admin/api/plugin-install', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': nonce }},
                        body: JSON.stringify({{ action: 'uninstall', slug }})
                    }});
                    if (res.ok) {{
                        showToast('âœ“ Uninstalled ' + slug);
                        const row = document.getElementById('plugin-row-' + slug);
                        if (row) row.remove();
                    }} else {{
                        showToast('Failed to uninstall plugin', true);
                    }}
                }} catch (e) {{
                    showToast('Network error: ' + e, true);
                }}
            }}
        </script>
        "##,
        total_count = total_count,
        builtin_count = builtin_count,
        custom_count = custom_count,
        active_count = active_count,
        inactive_count = inactive_count,
        rows_html = rows_html
    );

    render_admin_shell("plugins", "Plugins", &body, settings)
}

// 2. Add New Plugin & Community SDK Installer (/d-admin/plugin-install)
pub fn render_plugin_install_view(settings: &DaypressSettingsResponse) -> String {
    let sdk_json = serde_json::to_string_pretty(&crate::plugins::starter_plugin_sdk_template())
        .unwrap_or_else(|_| "{}".to_string());
    let sdk_sample = escape_html(&sdk_json);
    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Add Plugins &amp; Community Extensions</h1>
                <p class="page-subtitle">Install curated extensions, upload manifest bundles, or develop custom plugins using declarative hooks and schemas</p>
            </div>
            <div style="display: flex; gap: 10px;">
                <a href="/d-admin/api/plugin-sdk-template" class="btn btn-secondary">â¬‡ Download Starter SDK (.json)</a>
                <button type="button" class="btn btn-primary" onclick="document.getElementById('pluginManifestFile').click()">Upload Manifest (.json)</button>
                <input type="file" id="pluginManifestFile" accept=".json,application/json" style="display: none;" onchange="handleManifestFileUpload(this)">
            </div>
        </div>

        <!-- Featured Community Extensions -->
        <div style="margin-bottom: 32px;">
            <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 14px;">
                <h3 style="font-size: 16px; font-weight: 700; color: var(--ink); margin: 0;">Featured 1-Click Community Extensions</h3>
                <span style="font-size: 12px; color: var(--ink-muted);">Ready to install directly into SQLite</span>
            </div>
            <div id="pluginCatalogGrid" style="display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 20px;">
                <div class="day-card" style="padding: 22px; display: flex; flex-direction: column; justify-content: space-between;">
                    <div>
                        <div style="display: flex; justify-content: space-between; align-items: flex-start;">
                            <h3 style="font-size: 15px; font-weight: 700; color: var(--ink);">Top Promo Announcement Bar</h3>
                            <span style="font-size: 11px; background: var(--moss-wash); color: var(--moss); padding: 2px 6px; border-radius: 4px; font-weight: 600;">Community SDK</span>
                        </div>
                        <p style="font-size: 13px; color: var(--ink-muted); margin: 8px 0 14px 0; line-height: 1.5;">
                            Sticky top banner with customizable colors, link button, and <code>[promo_cta]</code> shortcode for marketing campaigns.
                        </p>
                    </div>
                    <div style="display: flex; justify-content: space-between; align-items: center; padding-top: 14px; border-top: 1px solid var(--border-subtle);">
                        <span style="font-size: 12px; color: var(--ink-muted);">Hooks: body_top + shortcode</span>
                        <button class="btn btn-primary" style="font-size: 12px;" onclick="quickInstallPlugin('promo-announcement-bar')">Install Now</button>
                    </div>
                </div>

                <div class="day-card" style="padding: 22px; display: flex; flex-direction: column; justify-content: space-between;">
                    <div>
                        <div style="display: flex; justify-content: space-between; align-items: flex-start;">
                            <h3 style="font-size: 15px; font-weight: 700; color: var(--ink);">Back-to-Top Floating Button</h3>
                            <span style="font-size: 11px; background: var(--press-wash); color: var(--press); padding: 2px 6px; border-radius: 4px; font-weight: 600;">UX Utility</span>
                        </div>
                        <p style="font-size: 13px; color: var(--ink-muted); margin: 8px 0 14px 0; line-height: 1.5;">
                            Smooth-scroll floating button that fades in after scrolling down long pages, with customizable accent color and label.
                        </p>
                    </div>
                    <div style="display: flex; justify-content: space-between; align-items: center; padding-top: 14px; border-top: 1px solid var(--border-subtle);">
                        <span style="font-size: 12px; color: var(--ink-muted);">Hooks: footer</span>
                        <button class="btn btn-primary" style="font-size: 12px;" onclick="quickInstallPlugin('back-to-top-button')">Install Now</button>
                    </div>
                </div>

                <div class="day-card" style="padding: 22px; display: flex; flex-direction: column; justify-content: space-between;">
                    <div>
                        <div style="display: flex; justify-content: space-between; align-items: flex-start;">
                            <h3 style="font-size: 15px; font-weight: 700; color: var(--ink);">Scroll Reading Progress Bar</h3>
                            <span style="font-size: 11px; background: var(--press-wash); color: var(--press); padding: 2px 6px; border-radius: 4px; font-weight: 600;">Editorial</span>
                        </div>
                        <p style="font-size: 13px; color: var(--ink-muted); margin: 8px 0 14px 0; line-height: 1.5;">
                            Renders a smooth progress bar at the very top of articles that dynamically fills as the reader scrolls down.
                        </p>
                    </div>
                    <div style="display: flex; justify-content: space-between; align-items: center; padding-top: 14px; border-top: 1px solid var(--border-subtle);">
                        <span style="font-size: 12px; color: var(--ink-muted);">Hooks: body_top</span>
                        <button class="btn btn-primary" style="font-size: 12px;" onclick="quickInstallPlugin('reading-progress-bar')">Install Now</button>
                    </div>
                </div>
            </div>
        </div>

        <!-- Community Plugin Manifest Installer -->
        <div class="day-card" style="padding: 24px; margin-bottom: 24px;">
            <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 12px;">
                <div>
                    <h3 style="font-size: 16px; font-weight: 700; color: var(--ink); margin: 0;">Community Plugin Manifest Developer (<code>daypress-plugin.json</code>)</h3>
                    <p style="font-size: 13px; color: var(--ink-muted); margin-top: 4px;">
                        Paste or edit custom JSON schemas (<code>settings_schema</code>) and HTML/CSS/JS hook templates (<code>head_html</code>, <code>body_top_html</code>, <code>content_before_html</code>, <code>footer_html</code>, <code>shortcode</code>). Daypress will validate and register the plugin.
                    </p>
                </div>
            </div>
            <textarea id="manifestJsonInput" rows="10" class="day-html-textarea" style="min-height: 200px; font-size: 12.5px; margin-bottom: 14px;">{sdk_sample}</textarea>
            <div style="display: flex; justify-content: space-between; align-items: center;">
                <button type="button" class="btn btn-primary" onclick="installManifestFromTextarea()">Validate &amp; Install Plugin &rarr;</button>
                <a href="/d-admin/plugins" style="font-size: 13px; color: var(--press); text-decoration: none; font-weight: 600;">&larr; Return to Installed Plugins</a>
            </div>
        </div>

        <script>
            const CURATED_EXTENSIONS = {{
                "promo-announcement-bar": {{
                    "slug": "promo-announcement-bar",
                    "name": "Top Promo Announcement Bar",
                    "version": "1.0.0",
                    "author": "Community Developer",
                    "description": "Displays a customizable sticky announcement banner at the top of every public page and provides a [promo_cta] shortcode.",
                    "settings_url": "/d-admin/plugin-settings?plugin=promo-announcement-bar",
                    "is_builtin": false,
                    "settings_schema": [
                        {{ "key": "banner_text", "label": "Announcement Text", "field_type": "text", "default_value": "Fast 1-Click Migrations with Daypress CMS!", "description": "Banner message displayed across the top.", "options": [] }},
                        {{ "key": "bg_color", "label": "Background Color", "field_type": "color", "default_value": "#1e293b", "description": "Hex color code.", "options": [] }},
                        {{ "key": "text_color", "label": "Text Color", "field_type": "color", "default_value": "#f8fafc", "description": "Hex text color.", "options": [] }},
                        {{ "key": "cta_link", "label": "Call-to-Action Link URL", "field_type": "text", "default_value": "/contact/", "description": "Optional link URL for the banner button.", "options": [] }},
                        {{ "key": "cta_label", "label": "Button Label", "field_type": "text", "default_value": "Learn More â†’", "description": "Button text.", "options": [] }}
                    ],
                    "hooks": {{
                        "head_html": "<style>#dp-promo-bar {{ position: relative; z-index: 9998; padding: 10px 16px; text-align: center; font-size: 13px; font-weight: 500; display: flex; align-items: center; justify-content: center; gap: 12px; }} #dp-promo-bar a {{ text-decoration: underline; font-weight: 600; color: inherit; }}</style>",
                        "body_top_html": "<div id=\"dp-promo-bar\" style=\"background: {{{{bg_color}}}}; color: {{{{text_color}}}};\"><span>{{{{banner_text}}}}</span><a href=\"{{{{cta_link}}}}\">{{{{cta_label}}}}</a></div>",
                        "shortcode": "promo_cta",
                        "shortcode_html": "<div style=\"padding: 16px 20px; background: {{{{bg_color}}}}; color: {{{{text_color}}}}; border-radius: 8px; text-align: center; margin: 16px 0;\"><p style=\"margin: 0 0 10px 0; font-size: 15px; font-weight: 600;\">{{{{banner_text}}}}</p><a href=\"{{{{cta_link}}}}\" style=\"display: inline-block; padding: 6px 16px; background: #ffffff; color: #0f172a; border-radius: 4px; font-weight: 600; text-decoration: none;\">{{{{cta_label}}}}</a></div>"
                    }}
                }},
                "back-to-top-button": {{
                    "slug": "back-to-top-button",
                    "name": "Back-to-Top Floating Button",
                    "version": "1.0.0",
                    "author": "UX Studio",
                    "description": "Smooth-scroll floating button that fades in after scrolling down long pages, with customizable accent color and label.",
                    "settings_url": "/d-admin/plugin-settings?plugin=back-to-top-button",
                    "is_builtin": false,
                    "settings_schema": [
                        {{ "key": "button_label", "label": "Button Label", "field_type": "text", "default_value": "â†‘ Top", "description": "Button text.", "options": [] }},
                        {{ "key": "accent_color", "label": "Accent Color", "field_type": "color", "default_value": "#2563eb", "description": "Floating button background color.", "options": [] }}
                    ],
                    "hooks": {{
                        "footer_html": "<button id=\"dp-back-to-top\" type=\"button\" onclick=\"window.scrollTo({{top:0,behavior:'smooth'}})\" style=\"position:fixed;bottom:24px;right:24px;padding:10px 14px;background:{{{{accent_color}}}};color:#fff;border:none;border-radius:999px;font-weight:600;font-size:13px;cursor:pointer;box-shadow:0 8px 20px rgba(0,0,0,0.2);opacity:0;pointer-events:none;transition:opacity 0.2s ease;z-index:9997;\">{{{{button_label}}}}</button><script>window.addEventListener('scroll',()=>{{const b=document.getElementById('dp-back-to-top');if(!b)return;const show=window.scrollY>320;b.style.opacity=show?'1':'0';b.style.pointerEvents=show?'auto':'none';}});</script>"
                    }}
                }},
                "reading-progress-bar": {{
                    "slug": "reading-progress-bar",
                    "name": "Scroll Reading Progress Bar",
                    "version": "1.0.0",
                    "author": "Editorial Studio",
                    "description": "Renders a smooth progress bar at the very top of articles that fills as the reader scrolls down.",
                    "settings_url": "/d-admin/plugin-settings?plugin=reading-progress-bar",
                    "is_builtin": false,
                    "settings_schema": [
                        {{ "key": "bar_color", "label": "Progress Bar Color", "field_type": "color", "default_value": "#2563eb", "description": "Color of the reading bar.", "options": [] }},
                        {{ "key": "bar_height", "label": "Height (px)", "field_type": "text", "default_value": "4", "description": "Thickness of the progress bar.", "options": [] }}
                    ],
                    "hooks": {{
                        "body_top_html": "<div id=\"dp-reading-bar\" style=\"position: fixed; top: 0; left: 0; width: 0%; height: {{{{bar_height}}}}px; background: {{{{bar_color}}}}; z-index: 99999; transition: width 0.1s linear;\"></div><script>window.addEventListener('scroll', () => {{ const h = document.documentElement.scrollHeight - window.innerHeight; const pct = h > 0 ? (window.scrollY / h) * 100 : 0; const el = document.getElementById('dp-reading-bar'); if (el) el.style.width = Math.min(100, Math.max(0, pct)) + '%'; }});</script>"
                    }}
                }}
            }};

            async function quickInstallPlugin(slug) {{
                const manifest = CURATED_EXTENSIONS[slug];
                if (!manifest) return;
                showToast('Installing ' + manifest.name + '...');
                try {{
                    const res = await fetch('/d-admin/api/plugin-install', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        body: JSON.stringify({{ manifest }})
                    }});
                    const data = await res.json();
                    if (res.ok && data.success) {{
                        showToast('âœ“ ' + manifest.name + ' installed & activated!');
                        setTimeout(() => {{
                            window.location.href = '/d-admin/plugin-settings?plugin=' + encodeURIComponent(manifest.slug);
                        }}, 600);
                    }} else {{
                        showToast('Install error: ' + (data.error || 'Unknown error'), true);
                    }}
                }} catch (e) {{
                    showToast('Network error: ' + e, true);
                }}
            }}

            async function handleManifestFileUpload(input) {{
                if (!input.files || !input.files[0]) return;
                try {{
                    const text = await input.files[0].text();
                    document.getElementById('manifestJsonInput').value = text;
                    await installManifestFromTextarea();
                }} catch (e) {{
                    showToast('Failed to read manifest file: ' + e, true);
                }}
            }}

            async function installManifestFromTextarea() {{
                const raw = document.getElementById('manifestJsonInput').value.trim();
                if (!raw) {{
                    showToast('Please paste a plugin manifest JSON first', true);
                    return;
                }}
                let manifest;
                try {{
                    manifest = JSON.parse(raw);
                }} catch (e) {{
                    showToast('Invalid JSON syntax: ' + e.message, true);
                    return;
                }}
                try {{
                    const res = await fetch('/d-admin/api/plugin-install', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        body: JSON.stringify({{ manifest }})
                    }});
                    const data = await res.json();
                    if (res.ok && data.success) {{
                        showToast('âœ“ Plugin "' + manifest.name + '" installed & activated!');
                        setTimeout(() => {{
                            window.location.href = '/d-admin/plugin-settings?plugin=' + encodeURIComponent(manifest.slug);
                        }}, 600);
                    }} else {{
                        showToast('Install error: ' + (data.error || 'Unknown error'), true);
                    }}
                }} catch (e) {{
                    showToast('Network error: ' + e, true);
                }}
            }}
        </script>
        "##,
        sdk_sample = sdk_sample
    );

    render_admin_shell("plugin-install", "Add Plugins", &body, settings)
}

// 3. Plugin File Editor (/d-admin/plugin-editor)
pub fn render_plugin_editor_view(settings: &DaypressSettingsResponse) -> String {
    let body = r##"
        <div class="page-header">
            <div>
                <h1 class="page-title">Plugin File Editor</h1>
                <p class="page-subtitle">View and customize plugin module logic with strict memory-safety isolation</p>
            </div>
            <div>
                <button type="button" class="btn btn-primary" onclick="savePluginFile()">Update File</button>
            </div>
        </div>

        <div style="display: grid; grid-template-columns: 1fr 260px; gap: 20px;">
            <div class="day-card" style="padding: 20px;">
                <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 12px;">
                    <span id="activePluginFileName" style="font-family: var(--font-mono); font-size: 13px; font-weight: 600; color: var(--ink);">daypress-optimizer.rs (Active Plugin)</span>
                    <span style="font-size: 12px; color: var(--moss); font-weight: 600;">âœ“ Safe Sandbox</span>
                </div>
                <textarea id="pluginFileContent" class="day-html-textarea" style="min-height: 500px;">// Daypress WAL Optimizer Plugin
// Version: 1.0.0
// Description: Automated Write-Ahead-Log checkpointing

pub struct WalOptimizer {
    interval_seconds: u64,
}

impl WalOptimizer {
    pub fn new() -> Self {
        Self {
            interval_seconds: 300,
        }
    }

    pub fn run_checkpoint(&self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}
</textarea>
            </div>

            <div class="day-card" style="padding: 20px; height: fit-content;">
                <h4 style="font-size: 13.5px; font-weight: 700; color: var(--ink); margin-bottom: 12px;">Plugin Files</h4>
                <div style="display: flex; flex-direction: column; gap: 6px;">
                    <a href="javascript:void(0)" onclick="loadPluginFile('daypress-optimizer.rs')" style="padding: 6px 10px; border-radius: 4px; background: var(--press-wash); color: var(--press); font-weight: 600; font-size: 12.5px; text-decoration: none;">daypress-optimizer.rs</a>
                    <a href="javascript:void(0)" onclick="loadPluginFile('webp-engine.rs')" style="padding: 6px 10px; border-radius: 4px; color: var(--ink-muted); font-size: 12.5px; text-decoration: none;">webp-engine.rs</a>
                    <a href="javascript:void(0)" onclick="loadPluginFile('wxr-stream.rs')" style="padding: 6px 10px; border-radius: 4px; color: var(--ink-muted); font-size: 12.5px; text-decoration: none;">wxr-stream.rs</a>
                </div>
                <div style="margin-top: 20px; padding-top: 14px; border-top: 1px solid var(--border-subtle); font-size: 11.5px; color: var(--ink-muted);">
                    <strong>Security:</strong> Direct execution is sandboxed against root filesystem writes.
                </div>
            </div>
        </div>

        <script>
            let currentPluginFile = 'daypress-optimizer.rs';
            async function loadPluginFile(name) {
                currentPluginFile = name;
                document.getElementById('activePluginFileName').textContent = name + ' (Plugin File)';
                try {
                    const res = await fetch('/d-admin/api/theme-file?file=' + encodeURIComponent(name));
                    if (res.ok) {
                        const data = await res.json();
                        if (data.content && data.content.trim().length > 0) {
                            document.getElementById('pluginFileContent').value = data.content;
                        }
                        showToast('Loaded ' + name);
                    }
                } catch (e) {
                    showToast('Failed to load ' + name, true);
                }
            }
            async function savePluginFile() {
                const content = document.getElementById('pluginFileContent').value;
                try {
                    const res = await fetch('/d-admin/api/theme-file', {
                        method: 'POST',
                        headers: { 'Content-Type': 'application/json' },
                        body: JSON.stringify({ file: currentPluginFile, content })
                    });
                    if (res.ok) {
                        showToast('âœ“ Plugin module validated and saved in SQLite!');
                    } else {
                        showToast('Failed to save plugin file', true);
                    }
                } catch (e) {
                    showToast('Network error: ' + e, true);
                }
            }
        </script>
    "##;

    render_admin_shell("plugin-editor", "Plugin File Editor", body, settings)
}

// 4. Dynamic Plugin Settings Page (/d-admin/plugin-settings?plugin=<slug>)
pub fn render_plugin_settings_view(
    settings: &DaypressSettingsResponse,
    plugin: Option<&InstalledPluginRecord>,
) -> String {
    let Some(record) = plugin else {
        let not_found = r#"<div class="day-card" style="padding: 32px; text-align: center;">
            <h2>Plugin Not Found</h2>
            <p style="color:var(--ink-muted);margin:8px 0 16px 0;">The requested plugin is not installed in SQLite.</p>
            <a href="/d-admin/plugins" class="btn btn-primary">&larr; Back to Plugins</a>
        </div>"#;
        return render_admin_shell("plugin-settings", "Plugin Settings", not_found, settings);
    };

    let slug = escape_html(&record.manifest.slug);
    let name = escape_html(&record.manifest.name);
    let desc = escape_html(&record.manifest.description);
    let active_badge = if record.active {
        r#"<span class="badge badge-published">Active</span>"#
    } else {
        r#"<span class="badge badge-draft">Inactive</span>"#
    };
    let toggle_btn = if record.active {
        format!(
            r#"<button type="button" class="btn btn-secondary" onclick="togglePluginActiveState('{slug}', false)">Deactivate Module</button>"#,
            slug = slug
        )
    } else {
        format!(
            r#"<button type="button" class="btn btn-secondary" style="border-color:var(--moss);color:var(--moss);font-weight:700;" onclick="togglePluginActiveState('{slug}', true)">Activate Module</button>"#,
            slug = slug
        )
    };
    let nav_tab = match record.manifest.slug.as_str() {
        "whatsapp-chat" => "whatsapp-chat",
        "code-snippets" => "code-snippets",
        _ => "plugin-settings",
    };

    let mut fields_html = String::new();
    for field in &record.manifest.settings_schema {
        let key = escape_html(&field.key);
        let label = escape_html(&field.label);
        let current_val = record
            .config
            .get(&field.key)
            .cloned()
            .unwrap_or_else(|| field.default_value.clone());
        let val_esc = escape_html(&current_val);

        let input_control = match field.field_type.as_str() {
            "textarea" => format!(
                r#"<textarea class="form-textarea plugin-cfg-field" data-key="{key}" rows="5" style="font-family:var(--font-mono);font-size:12.5px;">{val_esc}</textarea>"#
            ),
            "color" => format!(
                r#"<input type="color" class="form-input plugin-cfg-field" data-key="{key}" value="{val_esc}" style="width:90px;height:38px;padding:3px;" />"#
            ),
            "select" => {
                let mut opts = String::new();
                for opt in &field.options {
                    let opt_esc = escape_html(opt);
                    let sel = if opt == &current_val { "selected" } else { "" };
                    opts.push_str(&format!(
                        r#"<option value="{opt_esc}" {sel}>{opt_esc}</option>"#
                    ));
                }
                format!(
                    r#"<select class="form-select plugin-cfg-field" data-key="{key}">{opts}</select>"#
                )
            }
            "boolean" => {
                let checked = if current_val == "true" || current_val == "1" {
                    "checked"
                } else {
                    ""
                };
                format!(
                    r#"<label style="display:flex;align-items:center;gap:8px;cursor:pointer;">
                        <input type="checkbox" class="plugin-cfg-field" data-key="{key}" data-type="boolean" {checked} />
                        <span>Enable {label}</span>
                    </label>"#
                )
            }
            _ => format!(
                r#"<input type="text" class="form-input plugin-cfg-field" data-key="{key}" value="{val_esc}" />"#
            ),
        };

        fields_html.push_str(&format!(
            r#"<div class="form-group">
                <label class="form-label">{label} <span style="font-family:var(--font-mono);font-size:11px;color:var(--ink-muted);font-weight:400;">({{{{{key}}}}})</span></label>
                {input_control}
            </div>"#
        ));
    }

    if fields_html.is_empty() {
        fields_html = r#"<p style="color:var(--ink-muted);">This plugin does not declare any custom settings fields.</p>"#.to_string();
    }

    let shortcode_info = if !record.manifest.hooks.shortcode.is_empty() {
        format!(
            r#"<div class="day-card" style="padding:18px 24px;margin-bottom:20px;background:var(--paper-raised);">
                <strong>Shortcode Available:</strong> Embed <code style="background:var(--paper-sunk);padding:2px 8px;border-radius:4px;font-family:var(--font-mono);">[{}]</code> inside any post or page.
            </div>"#,
            escape_html(&record.manifest.hooks.shortcode)
        )
    } else {
        String::new()
    };

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <div style="display:flex;align-items:center;gap:10px;">
                    <h1 class="page-title">{name}</h1>
                    {active_badge}
                </div>
                <p class="page-subtitle">{desc}</p>
            </div>
            <div style="display:flex;gap:10px;">
                <a href="/d-admin/plugins" class="btn btn-secondary">&larr; All Plugins</a>
                {toggle_btn}
                <button type="button" class="btn btn-primary" onclick="savePluginSettings('{slug}')">Save Settings to SQLite</button>
            </div>
        </div>

        {shortcode_info}

        <div class="day-card" style="padding: 24px; max-width: 780px;">
            {fields_html}
            <div style="padding-top:16px;border-top:1px solid var(--border-subtle);display:flex;justify-content:flex-end;">
                <button type="button" class="btn btn-primary" onclick="savePluginSettings('{slug}')">Save Settings</button>
            </div>
        </div>

        <script>
            async function togglePluginActiveState(plugin, activate) {{
                const nonce = (window.wpApiSettings && window.wpApiSettings.nonce) || '';
                try {{
                    const res = await fetch('/d-admin/api/plugins', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': nonce }},
                        body: JSON.stringify({{ plugin, active: activate }})
                    }});
                    if (res.ok) {{
                        showToast('âœ“ ' + plugin + (activate ? ' activated!' : ' deactivated!'));
                        setTimeout(() => window.location.reload(), 350);
                    }} else {{
                        showToast('Failed to update module state', true);
                    }}
                }} catch (e) {{
                    showToast('Network error: ' + e, true);
                }}
            }}

            async function savePluginSettings(slug) {{
                const nonce = (window.wpApiSettings && window.wpApiSettings.nonce) || '';
                const config = {{}};
                document.querySelectorAll('.plugin-cfg-field').forEach(el => {{
                    const key = el.getAttribute('data-key');
                    if (!key) return;
                    if (el.getAttribute('data-type') === 'boolean') {{
                        config[key] = el.checked ? 'true' : 'false';
                    }} else {{
                        config[key] = el.value;
                    }}
                }});
                try {{
                    const res = await fetch('/d-admin/api/plugin-settings', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json', 'X-WP-Nonce': nonce }},
                        body: JSON.stringify({{ slug, config }})
                    }});
                    if (res.ok) {{
                        showToast('âœ“ Settings persisted to SQLite!');
                    }} else {{
                        showToast('Failed to save plugin settings', true);
                    }}
                }} catch (e) {{
                    showToast('Network error: ' + e, true);
                }}
            }}
        </script>
        "##,
        name = name,
        active_badge = active_badge,
        toggle_btn = toggle_btn,
        desc = desc,
        slug = slug,
        shortcode_info = shortcode_info,
        fields_html = fields_html
    );

    render_admin_shell(nav_tab, &name, &body, settings)
}

// 5. Full SEO Toolkit & Redirection Suite (/d-admin/seo)
pub fn render_seo_view(
    settings: &DaypressSettingsResponse,
    seo: &GlobalSeoSettings,
    redirects: &[RedirectRule],
    logs_404: &[NotFoundLogEntry],
) -> String {
    let breadcrumbs_checked = if seo.enable_breadcrumbs {
        "checked"
    } else {
        ""
    };
    let auto_redir_checked = if seo.auto_redirect_slug_changes {
        "checked"
    } else {
        ""
    };

    let mut redirect_rows = String::new();
    for r in redirects {
        let src_esc = escape_html(&r.source_path);
        let dst_esc = escape_html(&r.target_url);
        let match_esc = escape_html(&r.match_type);
        let qm_esc = escape_html(&r.query_match);
        let act_esc = escape_html(&r.action_type);
        let preserve_label = if r.preserve_query {
            "Keep QS"
        } else {
            "Drop QS"
        };
        let rule_json = serde_json::json!({
            "id": r.id,
            "source_path": r.source_path,
            "target_url": r.target_url,
            "status_code": r.status_code,
            "match_type": r.match_type,
            "query_match": r.query_match,
            "preserve_query": r.preserve_query,
            "action_type": r.action_type
        });
        let rule_attr = escape_html(&rule_json.to_string());
        let qm_badge = if r.query_match.trim().is_empty() {
            String::new()
        } else {
            format!(
                r#"<div style="font-size:11px;color:var(--ink-muted);margin-top:2px;">Query: <code>?{qm_esc}</code></div>"#
            )
        };
        let type_badge = if r.action_type == "rewrite_200" {
            r#"<span class="badge badge-draft">200 Rewrite</span>"#.to_string()
        } else {
            format!(
                r#"<span class="badge badge-published">{}</span>"#,
                r.status_code
            )
        };
        redirect_rows.push_str(&format!(
            r#"<tr id="redir-row-{id}">
                <td style="font-family:var(--font-mono);font-weight:600;color:var(--ink);">
                    {src_esc}
                    <div style="font-size:11px;color:var(--ink-muted);margin-top:2px;">
                        <span class="badge" style="font-size:10.5px;">{match_esc}</span>
                        <span style="margin-left:4px;">{preserve_label}</span>
                    </div>
                    {qm_badge}
                </td>
                <td style="font-family:var(--font-mono);color:var(--press);">{dst_esc}</td>
                <td>{type_badge} <div style="font-size:10.5px;color:var(--ink-muted);margin-top:2px;">{act_esc}</div></td>
                <td style="font-family:var(--font-mono);">{hits}</td>
                <td style="display:flex;gap:4px;">
                    <button type="button" class="btn btn-secondary" style="padding:3px 8px;font-size:11.5px;" data-rule="{rule_attr}" onclick="editRedirectRule(this)">Edit</button>
                    <button type="button" class="btn btn-danger" style="padding:3px 8px;font-size:11.5px;" onclick="deleteRedirect({id})">Delete</button>
                </td>
            </tr>"#,
            id = r.id,
            hits = r.hits
        ));
    }
    if redirects.is_empty() {
        redirect_rows = r#"<tr><td colspan="5" style="text-align:center;color:var(--ink-muted);padding:20px;">No 301/302 redirect or 200 rewrite rules configured yet. Changing a published post's slug automatically registers a 301 redirect here.</td></tr>"#.to_string();
    }

    let mut log_404_rows = String::new();
    for entry in logs_404 {
        let path_esc = escape_html(&entry.path);
        log_404_rows.push_str(&format!(
            r#"<tr>
                <td style="font-family:var(--font-mono);color:var(--oxide);font-weight:600;">{path}</td>
                <td style="font-weight:700;">{hits}</td>
                <td style="font-size:12px;color:var(--ink-muted);">{last_seen}</td>
                <td>
                    <button type="button" class="btn btn-secondary" style="padding:3px 8px;font-size:11.5px;" onclick="prefillRedirect('{path}')">+ 301 Redirect</button>
                </td>
            </tr>"#,
            path = path_esc,
            hits = entry.hits,
            last_seen = escape_html(&entry.last_seen)
        ));
    }
    if logs_404.is_empty() {
        log_404_rows = r#"<tr><td colspan="4" style="text-align:center;color:var(--ink-muted);padding:20px;">Zero 404 Not Found hits recorded.</td></tr>"#.to_string();
    }

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <div style="display:flex;align-items:center;gap:10px;">
                    <h1 class="page-title">SEO Toolkit &amp; Redirection Suite</h1>
                    <span class="badge badge-published">Yoast + RankMath + Redirection Parity</span>
                </div>
                <p class="page-subtitle">Global Schema.org JSON-LD, OpenGraph, XML Sitemaps, 301/302 Redirect Manager, and 404 Telemetry</p>
            </div>
            <div style="display:flex;gap:10px;">
                <a href="/sitemap.xml" target="_blank" class="btn btn-secondary">XML Sitemap â†—</a>
                <a href="/robots.txt" target="_blank" class="btn btn-secondary">robots.txt â†—</a>
                <button type="button" class="btn btn-primary" onclick="saveGlobalSeo()">Save Global SEO</button>
            </div>
        </div>

        <div style="display:grid;grid-template-columns:1fr 1fr;gap:24px;">
            <!-- Left Column: Global SEO & Schema.org -->
            <div class="day-card" style="padding:24px;">
                <h3 style="font-size:16px;font-weight:700;color:var(--ink);margin-bottom:16px;">Global SEO &amp; Schema.org Knowledge Graph</h3>

                <div style="display:grid;grid-template-columns:120px 1fr;gap:14px;">
                    <div class="form-group">
                        <label class="form-label">Title Separator</label>
                        <input type="text" id="seo_sep" class="form-input" value="{sep}" />
                    </div>
                    <div class="form-group">
                        <label class="form-label">Twitter / X Handle</label>
                        <input type="text" id="seo_twitter" class="form-input" value="{twitter}" placeholder="@daypress" />
                    </div>
                </div>

                <div class="form-group">
                    <label class="form-label">Organization / Publisher Name</label>
                    <input type="text" id="seo_org_name" class="form-input" value="{org_name}" placeholder="Daypress Inc." />
                </div>

                <div class="form-group">
                    <label class="form-label">Organization Logo URL</label>
                    <input type="text" id="seo_org_logo" class="form-input" value="{org_logo}" placeholder="/uploads/logo.png" />
                </div>

                <div class="form-group">
                    <label class="form-label">Default OpenGraph Social Image URL</label>
                    <input type="text" id="seo_default_og" class="form-input" value="{default_og}" placeholder="/uploads/default-og.webp" />
                </div>

                <div class="form-group">
                    <label class="form-label">Custom <code>robots.txt</code> Rules <span style="font-weight:400;color:var(--ink-muted);">(Leave blank for dynamic default)</span></label>
                    <textarea id="seo_robots" rows="4" class="form-textarea" style="font-family:var(--font-mono);font-size:12px;" placeholder="User-agent: *&#10;Allow: /">{robots}</textarea>
                </div>

                <label style="display:flex;align-items:center;gap:8px;font-size:13px;cursor:pointer;margin-bottom:10px;">
                    <input type="checkbox" id="seo_breadcrumbs" {breadcrumbs_checked} />
                    <span>Enable Schema.org <code>BreadcrumbList</code> structured data</span>
                </label>

                <label style="display:flex;align-items:center;gap:8px;font-size:13px;cursor:pointer;margin-bottom:16px;">
                    <input type="checkbox" id="seo_auto_redir" {auto_redir_checked} />
                    <span>Automatically create a 301 redirect when a published post's slug changes</span>
                </label>

                <button type="button" class="btn btn-primary" onclick="saveGlobalSeo()">Save Global SEO Settings</button>
            </div>

            <!-- Right Column: 301/302 Redirect Manager & 404 Monitor -->
            <div style="display:flex;flex-direction:column;gap:24px;">
                <div class="day-card" style="padding:24px;">
                    <h3 style="font-size:16px;font-weight:700;color:var(--ink);margin-bottom:6px;">Redirect &amp; Internal 200 Rewrite Manager</h3>
                    <p style="font-size:12.5px;color:var(--ink-muted);margin-bottom:14px;">Zero-latency SQLite path, prefix, regex &amp; query-param matching executed before route resolution.</p>

                    <input type="hidden" id="editingRedirId" value="" />
                    <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;margin-bottom:8px;">
                        <input type="text" id="newRedirSource" class="form-input" style="font-family:var(--font-mono);" placeholder="/old-url-slug (or ^/legacy/(.*)$)" />
                        <input type="text" id="newRedirTarget" class="form-input" style="font-family:var(--font-mono);" placeholder="/new-url-slug/ (or /target/$1)" />
                    </div>
                    <div style="display:grid;grid-template-columns:110px 1fr 130px 90px auto;gap:8px;margin-bottom:16px;align-items:center;">
                        <select id="newRedirMatchType" class="form-select" title="Match Type">
                            <option value="exact">Exact</option>
                            <option value="prefix">Prefix</option>
                            <option value="regex">Regex</option>
                        </select>
                        <input type="text" id="newRedirQueryMatch" class="form-input" style="font-family:var(--font-mono);" placeholder="Query match (e.g. thema=onderzoek)" />
                        <select id="newRedirActionType" class="form-select" title="Action Type">
                            <option value="redirect">HTTP Redirect</option>
                            <option value="rewrite_200">200 Rewrite</option>
                        </select>
                        <select id="newRedirCode" class="form-select" title="HTTP Status">
                            <option value="301">301</option>
                            <option value="302">302</option>
                            <option value="307">307</option>
                            <option value="308">308</option>
                        </select>
                        <div style="display:flex;gap:6px;align-items:center;">
                            <label style="font-size:11.5px;display:flex;align-items:center;gap:4px;white-space:nowrap;cursor:pointer;" title="Forward unmatched query string params">
                                <input type="checkbox" id="newRedirPreserveQuery" checked />
                                <span>Preserve QS</span>
                            </label>
                            <button type="button" id="saveRedirBtn" class="btn btn-primary" onclick="addRedirectRule()">+ Save</button>
                            <button type="button" id="cancelRedirEditBtn" class="btn btn-secondary" style="display:none;" onclick="resetRedirectForm()">Cancel</button>
                        </div>
                    </div>

                    <div class="day-table-wrapper">
                        <table class="day-table">
                            <thead>
                                <tr>
                                    <th>Source &amp; Match</th>
                                    <th>Target URL</th>
                                    <th>Action</th>
                                    <th>Hits</th>
                                    <th></th>
                                </tr>
                            </thead>
                            <tbody>
                                {redirect_rows}
                            </tbody>
                        </table>
                    </div>
                </div>

                <!-- 404 Not Found Monitor -->
                <div class="day-card" style="padding:24px;">
                    <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:12px;">
                        <div>
                            <h3 style="font-size:16px;font-weight:700;color:var(--ink);margin:0;">404 Not Found Monitor</h3>
                            <p style="font-size:12.5px;color:var(--ink-muted);margin-top:2px;">Broken inbound links captured automatically in SQLite.</p>
                        </div>
                        <button type="button" class="btn btn-secondary" style="font-size:12px;" onclick="clear404Logs()">Clear Log</button>
                    </div>

                    <div class="day-table-wrapper">
                        <table class="day-table">
                            <thead>
                                <tr>
                                    <th>Missing Path</th>
                                    <th>Hits</th>
                                    <th>Last Seen</th>
                                    <th>Action</th>
                                </tr>
                            </thead>
                            <tbody>
                                {log_404_rows}
                            </tbody>
                        </table>
                    </div>
                </div>
            </div>
        </div>

        <script>
            async function saveGlobalSeo() {{
                const payload = {{
                    title_separator: document.getElementById('seo_sep').value || 'â€“',
                    org_name: document.getElementById('seo_org_name').value.trim(),
                    org_logo_url: document.getElementById('seo_org_logo').value.trim(),
                    default_og_image: document.getElementById('seo_default_og').value.trim(),
                    twitter_site: document.getElementById('seo_twitter').value.trim(),
                    enable_breadcrumbs: document.getElementById('seo_breadcrumbs').checked,
                    auto_redirect_slug_changes: document.getElementById('seo_auto_redir').checked,
                    custom_robots_txt: document.getElementById('seo_robots').value
                }};
                try {{
                    const res = await fetch('/d-admin/api/seo', {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        body: JSON.stringify(payload)
                    }});
                    if (res.ok) {{
                        showToast('âœ“ Global SEO settings saved to SQLite!');
                    }} else {{
                        showToast('Failed to save SEO settings', true);
                    }}
                }} catch (e) {{
                    showToast('Network error: ' + e, true);
                }}
            }}

            function editRedirectRule(btn) {{
                try {{
                    const rule = JSON.parse(btn.getAttribute('data-rule') || '{{}}');
                    document.getElementById('editingRedirId').value = rule.id || '';
                    document.getElementById('newRedirSource').value = rule.source_path || '';
                    document.getElementById('newRedirTarget').value = rule.target_url || '';
                    document.getElementById('newRedirMatchType').value = rule.match_type || 'exact';
                    document.getElementById('newRedirQueryMatch').value = rule.query_match || '';
                    document.getElementById('newRedirActionType').value = rule.action_type || 'redirect';
                    document.getElementById('newRedirCode').value = String(rule.status_code || 301);
                    document.getElementById('newRedirPreserveQuery').checked = rule.preserve_query !== false;
                    document.getElementById('saveRedirBtn').textContent = 'Update';
                    document.getElementById('cancelRedirEditBtn').style.display = 'inline-flex';
                    document.getElementById('newRedirSource').focus();
                }} catch (_) {{}}
            }}

            function resetRedirectForm() {{
                document.getElementById('editingRedirId').value = '';
                document.getElementById('newRedirSource').value = '';
                document.getElementById('newRedirTarget').value = '';
                document.getElementById('newRedirMatchType').value = 'exact';
                document.getElementById('newRedirQueryMatch').value = '';
                document.getElementById('newRedirActionType').value = 'redirect';
                document.getElementById('newRedirCode').value = '301';
                document.getElementById('newRedirPreserveQuery').checked = true;
                document.getElementById('saveRedirBtn').textContent = '+ Save';
                document.getElementById('cancelRedirEditBtn').style.display = 'none';
            }}

            async function addRedirectRule() {{
                const idVal = parseInt(document.getElementById('editingRedirId').value, 10);
                const source_path = document.getElementById('newRedirSource').value.trim();
                const target_url = document.getElementById('newRedirTarget').value.trim();
                const match_type = document.getElementById('newRedirMatchType').value || 'exact';
                const query_match = document.getElementById('newRedirQueryMatch').value.trim();
                const action_type = document.getElementById('newRedirActionType').value || 'redirect';
                const status_code = parseInt(document.getElementById('newRedirCode').value, 10) || 301;
                const preserve_query = document.getElementById('newRedirPreserveQuery').checked;
                if (!source_path || !target_url) {{
                    showToast('Enter both source path and target URL', true);
                    return;
                }}
                const payload = {{
                    action: idVal > 0 ? 'update' : 'create',
                    id: idVal > 0 ? idVal : undefined,
                    source_path,
                    target_url,
                    status_code,
                    match_type,
                    query_match,
                    preserve_query,
                    action_type
                }};
                const res = await fetch('/d-admin/api/redirects', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify(payload)
                }});
                if (res.ok) {{
                    showToast('âœ“ Redirect / rewrite rule saved!');
                    setTimeout(() => location.reload(), 400);
                }} else {{
                    showToast('Failed to save redirect rule', true);
                }}
            }}

            async function deleteRedirect(id) {{
                const res = await fetch('/d-admin/api/redirects', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'delete', id }})
                }});
                if (res.ok) {{
                    const row = document.getElementById('redir-row-' + id);
                    if (row) row.remove();
                    showToast('âœ“ Redirect deleted');
                }}
            }}

            function prefillRedirect(path) {{
                document.getElementById('newRedirSource').value = path;
                document.getElementById('newRedirTarget').focus();
                showToast('Enter destination URL for ' + path);
            }}

            async function clear404Logs() {{
                const res = await fetch('/d-admin/api/redirects', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'clear_404' }})
                }});
                if (res.ok) {{
                    showToast('âœ“ 404 log cleared');
                    setTimeout(() => location.reload(), 400);
                }}
            }}
        </script>
        "##,
        sep = escape_html(&seo.title_separator),
        twitter = escape_html(&seo.twitter_site),
        org_name = escape_html(&seo.org_name),
        org_logo = escape_html(&seo.org_logo_url),
        default_og = escape_html(&seo.default_og_image),
        robots = escape_html(&seo.custom_robots_txt),
        breadcrumbs_checked = breadcrumbs_checked,
        auto_redir_checked = auto_redir_checked,
        redirect_rows = redirect_rows,
        log_404_rows = log_404_rows
    );

    render_admin_shell("seo", "SEO & Redirects", &body, settings)
}

// 7. Snapshot & Hot Backup Manager (/d-admin/backups)
pub fn render_backups_view(
    settings: &DaypressSettingsResponse,
    snapshots: &[BackupSnapshotItem],
) -> String {
    let mut rows_html = String::new();
    for s in snapshots {
        let fname = escape_html(&s.filename);
        let size_kb = (s.size_bytes / 1024).max(1);
        rows_html.push_str(&format!(
            r#"<tr id="snap-row-{fname}">
                <td style="font-family:var(--font-mono);font-weight:600;color:var(--ink);">{fname}</td>
                <td>{size_kb} KB</td>
                <td style="color:var(--ink-muted);">{created_at}</td>
                <td style="display:flex;gap:8px;">
                    <a href="/d-admin/backups/download/{fname}" class="btn btn-secondary" style="padding:4px 10px;font-size:12px;">â¬‡ Download</a>
                    <button type="button" class="btn btn-secondary" style="padding:4px 10px;font-size:12px;color:var(--press);" onclick="restoreSnapshot('{fname}')">â†º Restore</button>
                    <button type="button" class="btn btn-danger" style="padding:4px 10px;font-size:12px;" onclick="deleteSnapshot('{fname}')">Delete</button>
                </td>
            </tr>"#,
            fname = fname,
            size_kb = size_kb,
            created_at = escape_html(&s.created_at)
        ));
    }

    if snapshots.is_empty() {
        rows_html = r#"<tr><td colspan="4" style="text-align:center;color:var(--ink-muted);padding:28px;">No SQLite snapshots created yet. Click <strong>Create Hot Snapshot</strong> above to run a zero-downtime <code>VACUUM INTO</code> backup.</td></tr>"#.to_string();
    }

    let body = format!(
        r##"
        <div class="page-header">
            <div>
                <div style="display:flex;align-items:center;gap:10px;">
                    <h1 class="page-title">Snapshot &amp; Hot Backup Manager</h1>
                    <span class="badge badge-published">UpdraftPlus / All-in-One Migration Parity</span>
                </div>
                <p class="page-subtitle">Zero-downtime SQLite <code>VACUUM INTO</code> point-in-time snapshots, 1-click restores, and portable archives</p>
            </div>
            <div style="display:flex;gap:10px;">
                <a href="/d-admin/export-json" class="btn btn-secondary">â¬‡ JSON Bundle</a>
                <a href="/d-admin/export-wxr" class="btn btn-secondary">â¬‡ WXR XML</a>
            </div>
        </div>

        <div class="day-card" style="padding:24px;margin-bottom:24px;display:flex;justify-content:space-between;align-items:center;">
            <div>
                <h3 style="font-size:16px;font-weight:700;color:var(--ink);margin:0;">Create Atomic SQLite Snapshot</h3>
                <p style="font-size:13px;color:var(--ink-muted);margin-top:4px;">Executes an online <code>VACUUM INTO</code> snapshot without locking public readers.</p>
            </div>
            <div style="display:flex;gap:10px;align-items:center;">
                <input type="text" id="snapshotLabel" class="form-input" placeholder="Optional label (e.g. pre-migration)" style="width:240px;" />
                <button type="button" class="btn btn-primary" onclick="createSnapshot()">Create Hot Snapshot</button>
            </div>
        </div>

        <div class="day-table-wrapper">
            <table class="day-table">
                <thead>
                    <tr>
                        <th>Snapshot Filename</th>
                        <th style="width:120px;">Size</th>
                        <th style="width:200px;">Created (UTC)</th>
                        <th style="width:280px;">Actions</th>
                    </tr>
                </thead>
                <tbody>
                    {rows_html}
                </tbody>
            </table>
        </div>

        <script>
            async function createSnapshot() {{
                const label = document.getElementById('snapshotLabel').value.trim();
                showToast('Creating hot SQLite snapshot...');
                const res = await fetch('/d-admin/api/backups', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'create', label: label || undefined }})
                }});
                if (res.ok) {{
                    showToast('âœ“ Hot SQLite snapshot created!');
                    setTimeout(() => location.reload(), 450);
                }} else {{
                    showToast('Failed to create snapshot', true);
                }}
            }}

            async function restoreSnapshot(filename) {{
                if (!(await dayConfirm('Restore "' + filename + '" into the live SQLite database? Current state will be replaced by this point-in-time snapshot.', {{ danger: true, okText: 'Restore' }}))) return;
                const res = await fetch('/d-admin/api/backups', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'restore', filename }})
                }});
                if (res.ok) {{
                    showToast('âœ“ Restored snapshot ' + filename + '!');
                    setTimeout(() => location.reload(), 600);
                }} else {{
                    showToast('Failed to restore snapshot', true);
                }}
            }}

            async function deleteSnapshot(filename) {{
                if (!(await dayConfirm('Delete snapshot "' + filename + '"?', {{ danger: true, okText: 'Delete' }}))) return;
                const res = await fetch('/d-admin/api/backups', {{
                    method: 'POST',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify({{ action: 'delete', filename }})
                }});
                if (res.ok) {{
                    showToast('âœ“ Snapshot deleted');
                    setTimeout(() => location.reload(), 350);
                }} else {{
                    showToast('Failed to delete snapshot', true);
                }}
            }}
        </script>
        "##,
        rows_html = rows_html
    );

    render_admin_shell("backups", "Backups", &body, settings)
}
