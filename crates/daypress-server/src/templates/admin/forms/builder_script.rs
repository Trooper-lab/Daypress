//! Client-side interactive state & rendering engine for the Daypress Form Builder Studio.

pub fn render_builder_script(
    edit_id: i64,
    initial_fields_json: &str,
    initial_settings_json: &str,
    initial_placements_json: &str,
) -> String {
    let body = r###"
    const FIELD_TYPES = [
        ['text', 'Text Input'],
        ['email', 'Email Address'],
        ['tel', 'Phone Number'],
        ['textarea', 'Paragraph Text'],
        ['number', 'Number'],
        ['url', 'Website URL'],
        ['select', 'Dropdown Select'],
        ['radio', 'Radio Choices'],
        ['checkbox_group', 'Multiple Checkboxes'],
        ['checkbox', 'Single Checkbox'],
        ['consent', 'GDPR Consent'],
        ['range', 'Range Slider'],
        ['dual_range', 'Dual Range Slider'],
        ['file', 'File Upload'],
        ['date', 'Date Picker'],
        ['time', 'Time Picker'],
        ['calculated', 'Calculated Formula'],
        ['hidden', 'Hidden Field']
    ];

    const VALIDATOR_PRESETS = [
        ['', 'None (default)'],
        ['email', 'Email address'],
        ['nl_postcode', 'NL Postcode (1012 AB)'],
        ['nl_phone', 'NL Phone (+31 / 0...)'],
        ['nl_mobile_06_suffix', 'NL Mobile 06 Suffix (8 digits)']
    ];

    const STARTER_PRESETS = {
        contact: {
            title: 'Contact Form',
            submit_label: 'Send Message',
            step_titles: [],
            fields: [
                { name: 'name', label: 'Full Name', field_type: 'text', required: true, placeholder: 'Your full name', width: 'half', step: 1, options: [] },
                { name: 'email', label: 'Email Address', field_type: 'email', required: true, placeholder: 'name@company.com', validator_preset: 'email', width: 'half', step: 1, options: [] },
                { name: 'phone', label: 'Phone (Optional)', field_type: 'tel', required: false, placeholder: '+31 6 12345678', width: 'full', step: 1, options: [] },
                { name: 'message', label: 'Message', field_type: 'textarea', required: true, placeholder: 'How can we help?', width: 'full', step: 1, options: [] }
            ]
        },
        quote: {
            title: 'Quote Request Funnel',
            submit_label: 'Request Quote',
            success_message: 'Thank you! We received your request and will reply within one business day.',
            conversion_event_name: 'generate_lead',
            step_titles: ['Project Scope', 'Budget & Contact'],
            lead_scoring_enabled: true,
            fields: [
                { name: 'project_type', label: 'What can we help you with?', field_type: 'radio', required: true, options: ['New Website', 'Redesign', 'Lead Generation'], auto_advance: true, width: 'full', step: 1 },
                { name: 'timeline', label: 'Target timeline', field_type: 'radio', required: true, options: ['Within 30 days', '1–3 months', 'Just exploring'], option_scores: { 'Within 30 days': 6, '1–3 months': 4, 'Just exploring': 1 }, width: 'full', step: 1 },
                { name: 'budget', label: 'Estimated budget', field_type: 'range', min: 1500, max: 25000, step_increment: 500, default_value: '5000', unit_prefix: '€', width: 'full', step: 2, options: [] },
                { name: 'full_name', label: 'Full Name', field_type: 'text', required: true, placeholder: 'Alex van Dijk', width: 'half', step: 2, options: [] },
                { name: 'email', label: 'Work Email', field_type: 'email', required: true, placeholder: 'alex@company.nl', validator_preset: 'email', width: 'half', step: 2, options: [] },
                { name: 'postcode', label: 'Postcode', field_type: 'text', placeholder: '1012 AB', validator_preset: 'nl_postcode', width: 'half', step: 2, options: [] },
                { name: 'phone', label: 'Phone Number', field_type: 'tel', placeholder: '+31 6 12345678', width: 'half', step: 2, options: [] },
                { name: 'privacy_consent', label: 'I agree that my details may be used to prepare this quote.', field_type: 'consent', required: true, width: 'full', step: 2, options: [] }
            ]
        },
        callback: {
            title: 'Callback Request',
            submit_label: 'Call Me Back',
            step_titles: [],
            fields: [
                { name: 'name', label: 'Your Name', field_type: 'text', required: true, width: 'half', step: 1, options: [] },
                { name: 'phone', label: 'Phone Number', field_type: 'tel', required: true, placeholder: '06 12345678', width: 'half', step: 1, options: [] },
                { name: 'preferred_time', label: 'Best time to call', field_type: 'select', options: ['Morning (09:00–12:00)', 'Afternoon (12:00–17:00)', 'Any time today'], width: 'full', step: 1 }
            ]
        },
        application: {
            title: 'Application & Document Upload',
            submit_label: 'Submit Application',
            step_titles: [],
            fields: [
                { name: 'full_name', label: 'Full Name', field_type: 'text', required: true, width: 'half', step: 1, options: [] },
                { name: 'email', label: 'Email Address', field_type: 'email', required: true, validator_preset: 'email', width: 'half', step: 1, options: [] },
                { name: 'attachment', label: 'Upload Resume / Document', field_type: 'file', required: true, accept_extensions: '.pdf,.doc,.docx', max_file_size_mb: 10, width: 'full', step: 1, options: [] },
                { name: 'notes', label: 'Short Motivation', field_type: 'textarea', width: 'full', step: 1, options: [] }
            ]
        }
    };

    const GHL_STANDARD_FIELDS = [
        ['email', 'Email (email)'],
        ['phone', 'Phone (phone)'],
        ['name', 'Full Name (name)'],
        ['firstName', 'First Name (firstName)'],
        ['lastName', 'Last Name (lastName)'],
        ['companyName', 'Company (companyName)'],
        ['address1', 'Address (address1)'],
        ['city', 'City (city)'],
        ['postalCode', 'Postal Code (postalCode)'],
        ['country', 'Country (country)'],
        ['website', 'Website (website)'],
        ['source', 'Source (source)']
    ];

    const GHL_STANDARD_KEY_SET = new Set(GHL_STANDARD_FIELDS.map(([k]) => k));

    const GHL_ATTRIBUTION_KEYS = [
        ['lead_score', 'Lead Score (lead_score)'],
        ['_gclid', 'Google Click ID (_gclid)'],
        ['_fbclid', 'Meta Click ID (_fbclid)'],
        ['_utm_source', 'UTM Source (_utm_source)'],
        ['_utm_medium', 'UTM Medium (_utm_medium)'],
        ['_utm_campaign', 'UTM Campaign (_utm_campaign)'],
        ['_utm_term', 'UTM Term (_utm_term)'],
        ['_utm_content', 'UTM Content (_utm_content)'],
        ['_wbraid', 'Google WBRAID (_wbraid)'],
        ['_gbraid', 'Google GBRAID (_gbraid)'],
        ['_msclkid', 'Microsoft Click ID (_msclkid)'],
        ['_ttclid', 'TikTok Click ID (_ttclid)'],
        ['_attribution_channel', 'Attribution Channel (_attribution_channel)'],
        ['_landing_url', 'Landing URL (_landing_url)'],
        ['_source_url', 'Source Page URL (_source_url)'],
        ['_referrer', 'HTTP Referrer (_referrer)']
    ];

    const GHL_TAG_RULE_TYPES = [
        ['field_value', 'Field Matches Value'],
        ['field_tag_prefix', 'Dynamic Field Prefix'],
        ['source_page_slug', 'Source Page Slug'],
        ['has_gclid', 'Has GCLID'],
        ['has_fbclid', 'Has FBCLID'],
        ['lead_score', 'Lead Score Tag'],
        ['attribution_channel', 'Attribution Channel'],
        ['utm_campaign', 'UTM Campaign']
    ];

    const MONDAY_COLUMN_TYPES = [
        ['auto', 'Auto (by field type)'],
        ['text', 'Text'],
        ['long_text', 'Long Text'],
        ['email', 'Email'],
        ['phone', 'Phone'],
        ['numbers', 'Numbers'],
        ['status', 'Status Label'],
        ['dropdown', 'Dropdown Labels'],
        ['date', 'Date (YYYY-MM-DD)'],
        ['link', 'Link (URL)'],
        ['checkbox', 'Checkbox'],
        ['country', 'Country'],
        ['raw_json', 'Raw JSON']
    ];

    const MONDAY_SPECIAL_SOURCES = [
        ['__static__', 'Static Value...'],
        ['_lead_score', 'Lead Score (_lead_score)'],
        ['_source_url', 'Source Page URL (_source_url)'],
        ['_submitted_at', 'Submission Date (_submitted_at)'],
        ['_utm_source', 'UTM Source (_utm_source)'],
        ['_utm_medium', 'UTM Medium (_utm_medium)'],
        ['_utm_campaign', 'UTM Campaign (_utm_campaign)'],
        ['_utm_term', 'UTM Term (_utm_term)'],
        ['_utm_content', 'UTM Content (_utm_content)'],
        ['_gclid', 'Google Click ID (_gclid)'],
        ['_fbclid', 'Meta Click ID (_fbclid)'],
        ['_attribution_channel', 'Attribution Channel (_attribution_channel)'],
        ['_landing_url', 'Landing URL (_landing_url)'],
        ['_referrer', 'HTTP Referrer (_referrer)']
    ];

    function normalizeMondayMapping(raw) {
        const r = Object.assign({}, raw || {});
        return {
            source_field: r.source_field != null ? String(r.source_field) : '',
            column_id: r.column_id != null ? String(r.column_id) : '',
            column_type: r.column_type != null && String(r.column_type).trim() ? String(r.column_type).trim() : 'auto',
            static_value: r.static_value != null ? String(r.static_value) : ''
        };
    }

    function normalizeGhlStdKey(raw) {
        const norm = String(raw || '').trim().toLowerCase().replace(/[_\-\s]+/g, '');
        const table = {
            firstname: 'firstName', voornaam: 'firstName',
            lastname: 'lastName', achternaam: 'lastName',
            name: 'name', naam: 'name', fullname: 'name',
            email: 'email', emailaddress: 'email',
            phone: 'phone', telefoon: 'phone', telefoonnummer: 'phone', tel: 'phone', mobile: 'phone', mobiel: 'phone', phonenumber: 'phone',
            companyname: 'companyName', company: 'companyName', bedrijf: 'companyName', bedrijfsnaam: 'companyName',
            address1: 'address1', address: 'address1', adres: 'address1', locatie: 'address1', straat: 'address1',
            city: 'city', plaats: 'city', woonplaats: 'city', stad: 'city',
            postalcode: 'postalCode', postcode: 'postalCode', zip: 'postalCode',
            country: 'country', land: 'country',
            website: 'website', websiteurl: 'website', url: 'website',
            source: 'source', bron: 'source'
        };
        return table[norm] || '';
    }

    function parseGhlStandardMapToRows(mapObj) {
        if (!mapObj || typeof mapObj !== 'object' || Array.isArray(mapObj)) return [];
        return Object.entries(mapObj).map(([k, v]) => {
            const ks = String(k || '').trim();
            const vs = String(v == null ? '' : v).trim();
            if (GHL_STANDARD_KEY_SET.has(ks) && !GHL_STANDARD_KEY_SET.has(vs)) {
                return { formField: vs, ghlField: ks };
            }
            if (GHL_STANDARD_KEY_SET.has(vs) && !GHL_STANDARD_KEY_SET.has(ks)) {
                return { formField: ks, ghlField: vs };
            }
            if (GHL_STANDARD_KEY_SET.has(ks)) {
                return { formField: vs, ghlField: ks };
            }
            const nk = normalizeGhlStdKey(ks);
            if (nk) return { formField: vs, ghlField: nk };
            const nv = normalizeGhlStdKey(vs);
            if (nv) return { formField: ks, ghlField: nv };
            return { formField: vs, ghlField: ks };
        });
    }

    function parseGhlAttrMapToRows(mapObj) {
        if (!mapObj || typeof mapObj !== 'object' || Array.isArray(mapObj)) return [];
        return Object.entries(mapObj).map(([k, v]) => ({
            attrKey: String(k || '').trim(),
            target: String(v == null ? '' : v).trim()
        }));
    }

    function normalizeGhlTagRule(raw) {
        const r = Object.assign({}, raw || {});
        let rt = String(r.rule_type || '').trim().toLowerCase();
        if (!rt) {
            if (r.source_page_slug && String(r.source_page_slug).trim()) rt = 'source_page_slug';
            else if (r.field_tag_prefix && String(r.field_tag_prefix).length > 0) rt = 'field_tag_prefix';
            else rt = 'field_value';
        }
        return {
            rule_type: rt,
            source_page_slug: r.source_page_slug != null ? String(r.source_page_slug) : '',
            field_name: r.field_name != null ? String(r.field_name) : '',
            field_value: r.field_value != null ? String(r.field_value) : '',
            field_tag_prefix: r.field_tag_prefix != null ? String(r.field_tag_prefix) : '',
            tag: r.tag != null ? String(r.tag) : ''
        };
    }

    const state = {
        formId: Number(INITIAL_FORM_ID) || 0,
        fields: Array.isArray(INITIAL_FIELDS) ? INITIAL_FIELDS.map(normalizeField) : [],
        baseSettings: Object.assign({}, INITIAL_SETTINGS || {}),
        stepTitles: Array.isArray(INITIAL_SETTINGS && INITIAL_SETTINGS.step_titles) ? [...INITIAL_SETTINGS.step_titles] : [],
        condRoutes: Array.isArray(INITIAL_SETTINGS && INITIAL_SETTINGS.conditional_routes) ? INITIAL_SETTINGS.conditional_routes.map(r => Object.assign({}, r)) : [],
        ghlStandardRows: parseGhlStandardMapToRows(INITIAL_SETTINGS && INITIAL_SETTINGS.ghl_standard_field_map),
        ghlAttrRows: parseGhlAttrMapToRows(INITIAL_SETTINGS && INITIAL_SETTINGS.ghl_attribution_field_map),
        ghlTagRules: Array.isArray(INITIAL_SETTINGS && INITIAL_SETTINGS.ghl_tag_rules) ? INITIAL_SETTINGS.ghl_tag_rules.map(normalizeGhlTagRule) : [],
        ghlJsonDirty: { standard: false, attribution: false, tagRules: false },
        mondayMappings: Array.isArray(INITIAL_SETTINGS && INITIAL_SETTINGS.monday_column_mappings) ? INITIAL_SETTINGS.monday_column_mappings.map(normalizeMondayMapping) : [],
        mondayJsonDirty: false,
        mondayBoards: [],
        mondayActiveColumns: [],
        mondayActiveGroups: [],
        placements: Array.isArray(INITIAL_PLACEMENTS) ? [...INITIAL_PLACEMENTS] : [],
        selectedIdx: -1,
        activeStep: 0, // 0 = All Steps, 1..N = specific step
        maxStepOverride: 1,
        previewMode: false,
        previewStep: 1,
        previewValues: {},
        isDirty: Number(INITIAL_FORM_ID) <= 0,
        dragSourceIdx: -1,
        dragPaletteType: null
    };

    function normalizeField(raw) {
        const f = Object.assign({}, raw || {});
        if (!f.name) f.name = 'field_' + Math.floor(Math.random() * 1000);
        if (f.label === undefined || f.label === null) f.label = f.name;
        if (!f.field_type) f.field_type = 'text';
        if (!f.width) f.width = 'full';
        f.step = Math.max(1, parseInt(f.step, 10) || 1);
        if (!Array.isArray(f.options)) f.options = [];
        if (!f.option_scores || typeof f.option_scores !== 'object' || Array.isArray(f.option_scores)) {
            f.option_scores = {};
        }
        return f;
    }

    function esc(s) {
        return String(s == null ? '' : s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
    }

    function slugifyKey(label) {
        return String(label || '')
            .toLowerCase()
            .replace(/[^a-z0-9]+/g, '_')
            .replace(/^_+|_+$/g, '')
            .slice(0, 40) || 'field';
    }

    function getMaxStep() {
        let m = Math.max(1, state.maxStepOverride, state.stepTitles.length);
        for (const f of state.fields) {
            if ((f.step || 1) > m) m = f.step;
        }
        return m;
    }

    function dpfMarkDirty() {
        state.isDirty = true;
        const badge = document.getElementById('dpfDirtyBadge');
        const lbl = document.getElementById('dpfDirtyLabel');
        if (badge) badge.classList.add('is-dirty');
        if (lbl) lbl.textContent = 'Unsaved changes';
    }
    window.dpfMarkDirty = dpfMarkDirty;

    function clearDirty() {
        state.isDirty = false;
        const badge = document.getElementById('dpfDirtyBadge');
        const lbl = document.getElementById('dpfDirtyLabel');
        if (badge) badge.classList.remove('is-dirty');
        if (lbl) lbl.textContent = 'Saved';
    }

    window.dpfSwitchTab = function(tabName, btn) {
        document.querySelectorAll('.dpf-studio-tab').forEach(t => {
            const active = t.dataset.tab === tabName;
            t.classList.toggle('is-active', active);
            t.setAttribute('aria-selected', active ? 'true' : 'false');
        });
        document.querySelectorAll('.dpf-tab-panel').forEach(p => {
            p.classList.toggle('is-active', p.id === 'dpf-panel-' + tabName);
        });
        if (tabName === 'embed') renderEmbedTab();
        if (tabName === 'notifications') {
            renderMergeTagBars();
            renderCondRoutes();
            window.dpfRenderAutoRespPreview();
        }
        if (tabName === 'integrations') {
            renderMergeTagBars();
            renderGhlEditors();
        }
    };

    // ==================== STEPS & CANVAS ====================
    function renderStepBar() {
        const maxStep = getMaxStep();
        const pills = document.getElementById('dpfStepPills');
        if (!pills) return;
        let html = `<button type="button" class="dpf-step-pill ${state.activeStep === 0 ? 'is-active' : ''}" onclick="dpfSelectStep(0)">All Steps (${state.fields.length})</button>`;
        for (let s = 1; s <= maxStep; s++) {
            const cnt = state.fields.filter(f => (f.step || 1) === s).length;
            const title = (state.stepTitles[s - 1] || '').trim();
            const label = title ? `Step ${s}: ${title}` : `Step ${s}`;
            html += `<button type="button" class="dpf-step-pill ${state.activeStep === s ? 'is-active' : ''}" onclick="dpfSelectStep(${s})">${esc(label)} (${cnt})</button>`;
        }
        pills.innerHTML = html;

        const stepLabelEl = document.getElementById('dpfCanvasStepLabel');
        const stepTitleInput = document.getElementById('dpfStepTitleInput');
        if (state.activeStep > 0) {
            if (stepLabelEl) stepLabelEl.textContent = `Step ${state.activeStep} of ${maxStep}`;
            if (stepTitleInput) {
                stepTitleInput.style.display = 'block';
                stepTitleInput.value = state.stepTitles[state.activeStep - 1] || '';
            }
        } else {
            if (stepLabelEl) stepLabelEl.textContent = maxStep > 1 ? `All Fields (${maxStep} Steps)` : 'Form Fields';
            if (stepTitleInput) stepTitleInput.style.display = 'none';
        }
        const summaryEl = document.getElementById('dpfCanvasFieldSummary');
        if (summaryEl) {
            const visCount = state.activeStep === 0 ? state.fields.length : state.fields.filter(f => (f.step || 1) === state.activeStep).length;
            summaryEl.textContent = visCount + (visCount === 1 ? ' field' : ' fields');
        }
        const tabBadge = document.getElementById('dpfTabFieldsCount');
        if (tabBadge) tabBadge.textContent = String(state.fields.length);
    }

    window.dpfSelectStep = function(stepNum) {
        state.activeStep = stepNum;
        renderStepBar();
        renderCanvas();
    };

    window.dpfAddStep = function() {
        const next = getMaxStep() + 1;
        state.maxStepOverride = next;
        while (state.stepTitles.length < next) {
            state.stepTitles.push('Step ' + (state.stepTitles.length + 1));
        }
        syncStepTitlesToInput();
        state.activeStep = next;
        dpfMarkDirty();
        renderStepBar();
        renderCanvas();
        if (state.selectedIdx >= 0) renderInspector();
    };

    window.dpfUpdateActiveStepTitle = function(val) {
        if (state.activeStep <= 0) return;
        while (state.stepTitles.length < state.activeStep) state.stepTitles.push('');
        state.stepTitles[state.activeStep - 1] = val;
        syncStepTitlesToInput();
        dpfMarkDirty();
        renderStepBar();
    };

    function syncStepTitlesToInput() {
        const inp = document.getElementById('form_step_titles');
        if (inp) inp.value = state.stepTitles.join(', ');
    }

    function trimTrailingEmpty(arr) {
        const out = arr.slice();
        while (out.length && !out[out.length - 1]) out.pop();
        return out;
    }

    window.dpfSyncStepTitlesFromInput = function() {
        const raw = document.getElementById('form_step_titles')?.value || '';
        state.stepTitles = trimTrailingEmpty(raw.split(',').map(s => s.trim()));
        renderStepBar();
    };

    function renderFieldMockBody(f) {
        const ph = esc(f.placeholder || ('Enter ' + (f.label || f.name).toLowerCase()));
        switch (f.field_type) {
            case 'textarea':
                return `<div class="dpf-mock-input dpf-mock-textarea">${ph}</div>`;
            case 'select': {
                const firstOpt = (f.options && f.options[0]) ? esc(f.options[0]) : 'Select an option...';
                return `<div class="dpf-mock-input" style="display:flex;justify-content:space-between;align-items:center;"><span>${firstOpt}</span><span>&#9662;</span></div>`;
            }
            case 'radio':
            case 'checkbox_group': {
                const opts = (f.options && f.options.length) ? f.options : ['Option 1', 'Option 2'];
                const mark = f.field_type === 'radio' ? '&#9675;' : '&#9744;';
                return `<div class="dpf-mock-choices">${opts.slice(0, 6).map(o => `<span class="dpf-mock-choice"><span>${mark}</span><span>${esc(o)}</span></span>`).join('')}</div>`;
            }
            case 'checkbox':
            case 'consent':
                return `<div style="display:flex;align-items:center;gap:8px;font-size:13px;color:var(--ink);"><span>&#9744;</span><span>${esc(f.label || 'I agree')}</span></div>`;
            case 'range':
            case 'dual_range': {
                const min = f.min != null ? f.min : 0;
                const max = f.max != null ? f.max : 100;
                const pre = esc(f.unit_prefix || '');
                const suf = esc(f.unit_suffix || '');
                return `<div style="padding:4px 0;"><div style="display:flex;justify-content:space-between;font-size:11.5px;color:var(--ink-muted);margin-bottom:4px;"><span>${pre}${min}${suf}</span><span>${f.field_type === 'dual_range' ? 'Dual Range' : (pre + (f.default_value || min) + suf)}</span><span>${pre}${max}${suf}</span></div><div style="height:5px;background:var(--rule);border-radius:999px;position:relative;"><div style="width:45%;height:100%;background:var(--oxide);border-radius:999px;"></div></div></div>`;
            }
            case 'file':
                return `<div class="dpf-mock-input" style="border-style:dashed;text-align:center;">Drop file here (${esc(f.accept_extensions || '.pdf,.png,.jpg')} &middot; max ${f.max_file_size_mb || 10} MB)</div>`;
            case 'calculated':
                return `<div class="dpf-mock-input" style="font-family:var(--font-mono);background:var(--paper-sunk);">= ${esc(f.calculation_formula || '{qty} * 10')}</div>`;
            case 'hidden':
                return `<div class="dpf-mock-input" style="font-family:var(--font-mono);background:var(--paper-sunk);">Hidden value: ${esc(f.default_value || '(dynamic)')}</div>`;
            default: {
                const pre = f.prefix_addon ? `<span style="padding-right:6px;margin-right:6px;border-right:1px solid var(--rule);color:var(--ink);font-weight:500;">${esc(f.prefix_addon)}</span>` : '';
                return `<div class="dpf-mock-input">${pre}${ph}</div>`;
            }
        }
    }

    function renderCanvas() {
        const grid = document.getElementById('dpfCanvasGrid');
        if (!grid) return;
        const visible = [];
        state.fields.forEach((f, idx) => {
            if (state.activeStep === 0 || (f.step || 1) === state.activeStep) {
                visible.push({ f, idx });
            }
        });
        if (!visible.length) {
            grid.innerHTML = `<div class="dpf-canvas-empty">
                <strong style="display:block;color:var(--ink);margin-bottom:4px;">No fields in this ${state.activeStep > 0 ? 'step' : 'form'} yet</strong>
                <span style="font-size:13px;">Click or drag any field from the palette on the left to add it here.</span>
            </div>`;
            return;
        }
        const multiStep = getMaxStep() > 1;
        grid.innerHTML = visible.map(({ f, idx }) => {
            const colCls = 'dpf-col-' + (['full', 'half', 'third', 'two_thirds'].includes(f.width) ? f.width : 'full');
            const selCls = idx === state.selectedIdx ? 'is-selected' : '';
            const showLabelTop = !['checkbox', 'consent'].includes(f.field_type);
            let chips = `<span class="dpf-field-chip">${esc(f.name)}</span><span class="dpf-field-chip">${esc(f.field_type)}</span>`;
            if (multiStep && state.activeStep === 0) {
                chips += `<span class="dpf-field-chip">Step ${f.step || 1}</span>`;
            }
            if (f.validator_preset) {
                chips += `<span class="dpf-field-chip">${esc(f.validator_preset)}</span>`;
            }
            if (f.condition && f.condition.field) {
                chips += `<span class="dpf-field-chip dpf-field-chip-cond">If ${esc(f.condition.field)} ${esc(f.condition.operator || '=')} ${esc(f.condition.value || '')}</span>`;
            }
            if (f.ghl_custom_field_key || f.ghl_custom_field_id) {
                chips += `<span class="dpf-field-chip dpf-field-chip-crm">GHL: ${esc(f.ghl_custom_field_key || f.ghl_custom_field_id)}</span>`;
            }
            if (f.monday_column_id) {
                chips += `<span class="dpf-field-chip dpf-field-chip-crm">Monday: ${esc(f.monday_column_id)}</span>`;
            }
            return `
            <div class="dpf-field-card ${colCls} ${selCls}" data-idx="${idx}" draggable="true"
                 onclick="dpfSelectField(${idx})"
                 ondragstart="dpfFieldDragStart(event, ${idx})"
                 ondragover="dpfFieldDragOver(event, ${idx})"
                 ondragleave="dpfFieldDragLeave(event)"
                 ondrop="dpfFieldDrop(event, ${idx})">
                <div class="dpf-field-card-top">
                    <div class="dpf-field-label-line">
                        <span class="dpf-drag-handle" title="Drag to reorder" aria-hidden="true">
                            <svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor"><circle cx="9" cy="6" r="1.8"/><circle cx="15" cy="6" r="1.8"/><circle cx="9" cy="12" r="1.8"/><circle cx="15" cy="12" r="1.8"/><circle cx="9" cy="18" r="1.8"/><circle cx="15" cy="18" r="1.8"/></svg>
                        </span>
                        ${showLabelTop ? `<span class="dpf-field-label-txt">${esc(f.label || f.name)}</span>${f.required ? '<span class="dpf-req-star">*</span>' : ''}` : `<span class="dpf-field-label-txt" style="font-weight:500;color:var(--ink-muted);">${esc(f.field_type === 'consent' ? 'GDPR Consent' : 'Checkbox')}</span>${f.required ? '<span class="dpf-req-star">*</span>' : ''}`}
                    </div>
                    <div class="dpf-field-toolbar" onclick="event.stopPropagation()">
                        <button type="button" class="dpf-mini-btn" title="Move up" onclick="dpfMoveField(${idx}, -1)">&uarr;</button>
                        <button type="button" class="dpf-mini-btn" title="Move down" onclick="dpfMoveField(${idx}, 1)">&darr;</button>
                        <button type="button" class="dpf-mini-btn" title="Duplicate field" onclick="dpfDuplicateField(${idx})">Copy</button>
                        <button type="button" class="dpf-mini-btn dpf-mini-btn-danger" title="Remove field" onclick="dpfRemoveField(${idx})">&times;</button>
                    </div>
                </div>
                ${renderFieldMockBody(f)}
                ${f.help_text ? `<div style="font-size:11.5px;color:var(--ink-muted);margin-top:5px;">${esc(f.help_text)}</div>` : ''}
                <div class="dpf-field-badges">${chips}</div>
            </div>`;
        }).join('');
    }

    // ==================== DRAG & DROP ====================
    window.dpfPaletteDragStart = function(ev, fieldType) {
        state.dragPaletteType = fieldType;
        state.dragSourceIdx = -1;
        if (ev.dataTransfer) {
            ev.dataTransfer.effectAllowed = 'copy';
            ev.dataTransfer.setData('text/plain', 'palette:' + fieldType);
        }
    };

    window.dpfFieldDragStart = function(ev, idx) {
        state.dragSourceIdx = idx;
        state.dragPaletteType = null;
        if (ev.dataTransfer) {
            ev.dataTransfer.effectAllowed = 'move';
            ev.dataTransfer.setData('text/plain', 'field:' + idx);
        }
    };

    window.dpfFieldDragOver = function(ev, idx) {
        ev.preventDefault();
        if (ev.currentTarget) ev.currentTarget.classList.add('is-drag-over');
    };

    window.dpfFieldDragLeave = function(ev) {
        if (ev.currentTarget) ev.currentTarget.classList.remove('is-drag-over');
    };

    window.dpfFieldDrop = function(ev, targetIdx) {
        ev.preventDefault();
        ev.stopPropagation();
        if (ev.currentTarget) ev.currentTarget.classList.remove('is-drag-over');
        if (state.dragPaletteType) {
            const targetStep = state.activeStep > 0
                ? state.activeStep
                : (state.fields[targetIdx]?.step || 1);
            dpfAddField(state.dragPaletteType, targetIdx, targetStep);
            state.dragPaletteType = null;
            return;
        }
        const fromIdx = state.dragSourceIdx;
        state.dragSourceIdx = -1;
        if (fromIdx < 0 || fromIdx === targetIdx || fromIdx >= state.fields.length) return;
        const [moved] = state.fields.splice(fromIdx, 1);
        const insertAt = Math.min(targetIdx, state.fields.length);
        state.fields.splice(insertAt, 0, moved);
        state.selectedIdx = insertAt;
        dpfMarkDirty();
        renderStepBar();
        renderCanvas();
        renderInspector();
    };

    window.dpfCanvasDragOver = function(ev) {
        if (state.dragPaletteType || state.dragSourceIdx >= 0) ev.preventDefault();
    };

    window.dpfCanvasDrop = function(ev) {
        if (!state.dragPaletteType) return;
        ev.preventDefault();
        const t = state.dragPaletteType;
        state.dragPaletteType = null;
        dpfAddField(t);
    };

    // ==================== FIELD MUTATIONS ====================
    function uniqueFieldName(base) {
        const clean = String(base || 'field').trim() || 'field';
        if (!state.fields.some(f => f.name === clean)) return clean;
        let i = 2;
        while (state.fields.some(f => f.name === (clean + '_' + i))) i++;
        return clean + '_' + i;
    }

    function makeNewField(type, explicitStep) {
        const n = state.fields.length + 1;
        const step = explicitStep || (state.activeStep > 0 ? state.activeStep : 1);
        const labels = {
            text: 'Text Field', email: 'Email Address', tel: 'Phone Number', textarea: 'Message',
            number: 'Number', url: 'Website URL', select: 'Select Option', radio: 'Choose One',
            checkbox_group: 'Select All That Apply', checkbox: 'Confirm Option', consent: 'I agree to the privacy policy',
            range: 'Slider Range', dual_range: 'Min / Max Range', file: 'Upload File', date: 'Preferred Date',
            time: 'Preferred Time', calculated: 'Estimated Total', hidden: 'Hidden Metadata'
        };
        const baseName = type === 'email' ? 'email' : type === 'tel' ? 'phone' : type === 'textarea' ? 'message' : (type + '_' + n);
        const uniqueName = uniqueFieldName(baseName);
        const isRange = type === 'range' || type === 'dual_range';
        return normalizeField({
            name: uniqueName,
            label: labels[type] || ('Field ' + n),
            field_type: type,
            required: type === 'email' || type === 'consent',
            placeholder: '',
            options: ['select', 'radio', 'checkbox_group'].includes(type) ? ['Option 1', 'Option 2'] : [],
            width: ['text', 'email', 'tel', 'number', 'date', 'time'].includes(type) ? 'half' : 'full',
            step,
            default_value: isRange ? '50' : '',
            help_text: '',
            min: isRange ? 0 : null,
            max: isRange ? 100 : null,
            step_increment: isRange ? 5 : null,
            max_name: type === 'dual_range' ? uniqueFieldName(uniqueName + '_max') : null,
            default_max_value: type === 'dual_range' ? '80' : null,
            unit_prefix: '',
            unit_suffix: '',
            prefix_addon: '',
            auto_advance: false,
            pattern_regex: '',
            pattern_error: '',
            min_length: null,
            max_length: null,
            validator_preset: type === 'email' ? 'email' : '',
            option_scores: {},
            ghl_custom_field_key: '',
            ghl_custom_field_id: '',
            monday_column_id: '',
            monday_column_type: '',
            accept_extensions: type === 'file' ? '.pdf,.doc,.docx,.png,.jpg' : '',
            max_file_size_mb: 10,
            calculation_formula: type === 'calculated' ? '{quantity} * 10' : null,
            condition: null
        });
    }

    window.dpfAddField = function(type, insertAt, explicitStep) {
        const fld = makeNewField(type, explicitStep);
        if (typeof insertAt === 'number' && insertAt >= 0 && insertAt <= state.fields.length) {
            state.fields.splice(insertAt, 0, fld);
            state.selectedIdx = insertAt;
        } else {
            state.fields.push(fld);
            state.selectedIdx = state.fields.length - 1;
        }
        dpfMarkDirty();
        renderStepBar();
        renderCanvas();
        renderInspector();
    };

    window.dpfSelectField = function(idx) {
        state.selectedIdx = idx;
        renderCanvas();
        renderInspector();
    };

    window.dpfMoveField = function(idx, delta) {
        const visibleIndices = [];
        state.fields.forEach((f, i) => {
            if (state.activeStep === 0 || (f.step || 1) === state.activeStep) {
                visibleIndices.push(i);
            }
        });
        const pos = visibleIndices.indexOf(idx);
        const nextPos = pos + delta;
        if (pos < 0 || nextPos < 0 || nextPos >= visibleIndices.length) return;
        const target = visibleIndices[nextPos];
        const tmp = state.fields[idx];
        state.fields[idx] = state.fields[target];
        state.fields[target] = tmp;
        state.selectedIdx = target;
        dpfMarkDirty();
        renderCanvas();
        renderInspector();
    };

    window.dpfDuplicateField = function(idx) {
        const orig = state.fields[idx];
        if (!orig) return;
        const copy = JSON.parse(JSON.stringify(orig));
        copy.name = uniqueFieldName(orig.name + '_copy');
        if (copy.field_type === 'dual_range' && copy.max_name) {
            copy.max_name = uniqueFieldName(copy.name + '_max');
        }
        copy.label = (orig.label || orig.name) + ' (Copy)';
        state.fields.splice(idx + 1, 0, normalizeField(copy));
        state.selectedIdx = idx + 1;
        dpfMarkDirty();
        renderStepBar();
        renderCanvas();
        renderInspector();
    };

    window.dpfRemoveField = function(idx) {
        state.fields.splice(idx, 1);
        if (state.selectedIdx === idx) state.selectedIdx = Math.min(idx, state.fields.length - 1);
        else if (state.selectedIdx > idx) state.selectedIdx--;
        dpfMarkDirty();
        renderStepBar();
        renderCanvas();
        renderInspector();
    };

    window.dpfLoadPreset = async function(presetKey) {
        const preset = STARTER_PRESETS[presetKey];
        if (!preset) return;
        if (state.fields.length > 0) {
            const ok = await dayConfirm('Replace current fields with the "' + preset.title + '" preset?', { okText: 'Load Preset' });
            if (!ok) return;
        }
        state.fields = preset.fields.map(normalizeField);
        state.selectedIdx = state.fields.length > 0 ? 0 : -1;
        state.activeStep = 0;
        state.stepTitles = Array.isArray(preset.step_titles) ? [...preset.step_titles] : [];
        state.maxStepOverride = Math.max(1, state.stepTitles.length);
        syncStepTitlesToInput();
        const titleInp = document.getElementById('dpfFormTitle');
        if (titleInp && (!state.formId || !titleInp.value.trim() || titleInp.value.trim() === 'Untitled Form')) {
            titleInp.value = preset.title;
        }
        if (preset.submit_label) {
            const subInp = document.getElementById('form_submit_label');
            if (subInp) subInp.value = preset.submit_label;
            window.dpfSyncSubmitPreview();
        }
        if (preset.success_message) {
            const smInp = document.getElementById('form_success_msg');
            if (smInp) smInp.value = preset.success_message;
        }
        const ls = document.getElementById('form_lead_scoring_enabled');
        if (ls) ls.checked = !!preset.lead_scoring_enabled;
        if (preset.conversion_event_name !== undefined) {
            const ce = document.getElementById('form_conversion_event_name');
            if (ce) ce.value = preset.conversion_event_name;
        }
        dpfMarkDirty();
        renderStepBar();
        renderCanvas();
        renderInspector();
        showToast('Loaded "' + preset.title + '" preset');
    };

    // ==================== RIGHT CONTEXTUAL INSPECTOR ====================
    function renderInspector() {
        const body = document.getElementById('dpfInspectorBody');
        const titleEl = document.getElementById('dpfInspectorTitle');
        const badgeEl = document.getElementById('dpfInspectorTypeBadge');
        if (!body) return;

        const idx = state.selectedIdx;
        const f = state.fields[idx];
        if (!f) {
            if (titleEl) titleEl.textContent = 'Field Settings';
            if (badgeEl) badgeEl.style.display = 'none';
            body.innerHTML = `<div style="padding:18px 12px;border:1px dashed var(--rule-strong);border-radius:3px;text-align:center;font-size:13px;color:var(--ink-muted);">
                Select any field on the canvas to edit its label, layout width, choices, validation, conditional visibility, or CRM mapping.
            </div>`;
            return;
        }

        if (titleEl) titleEl.textContent = f.label || f.name || 'Field';
        if (badgeEl) {
            badgeEl.textContent = f.field_type;
            badgeEl.style.display = 'inline-block';
        }

        const maxStep = getMaxStep();
        let stepOptions = '';
        for (let s = 1; s <= maxStep; s++) {
            const st = state.stepTitles[s - 1] ? ` (${state.stepTitles[s - 1]})` : '';
            stepOptions += `<option value="${s}" ${(f.step || 1) === s ? 'selected' : ''}>Step ${s}${esc(st)}</option>`;
        }

        const showOpts = ['select', 'radio', 'checkbox_group'].includes(f.field_type);
        const showRange = ['range', 'dual_range', 'number'].includes(f.field_type);
        const showDual = f.field_type === 'dual_range';
        const showFile = f.field_type === 'file';
        const showCalc = f.field_type === 'calculated';
        const showTextConstraints = ['text', 'email', 'tel', 'url', 'textarea'].includes(f.field_type);

        let optionsHtml = '';
        if (showOpts) {
            const opts = Array.isArray(f.options) ? f.options : [];
            const scores = f.option_scores || {};
            optionsHtml = `
            <div class="dpf-insp-section">
                <div style="display:flex;justify-content:space-between;align-items:center;">
                    <span class="dpf-insp-section-title">Choices &amp; Lead Scores</span>
                    <button type="button" class="dpf-mini-btn" onclick="dpfAddFieldOption(${idx})">+ Option</button>
                </div>
                <div style="display:flex;flex-direction:column;gap:6px;">
                    ${opts.map((opt, oi) => `
                        <div class="dpf-option-row">
                            <input type="text" class="form-input" style="padding:4px 7px;font-size:12.5px;" value="${esc(opt)}" onchange="dpfUpdateFieldOption(${idx}, ${oi}, this.value)" placeholder="Option label" />
                            <input type="number" class="form-input" style="padding:4px 6px;font-size:12px;" value="${scores[opt] !== undefined ? scores[opt] : ''}" placeholder="Pts" title="Optional lead score points" onchange="dpfUpdateOptionScore(${idx}, ${oi}, this.value)" />
                            <button type="button" class="dpf-mini-btn dpf-mini-btn-danger" onclick="dpfRemoveFieldOption(${idx}, ${oi})">&times;</button>
                        </div>
                    `).join('')}
                </div>
                ${f.field_type === 'radio' ? `<label style="display:inline-flex;align-items:center;gap:6px;font-size:12.5px;cursor:pointer;"><input type="checkbox" ${f.auto_advance ? 'checked' : ''} onchange="dpfUpdateField(${idx}, 'auto_advance', this.checked)" /> Auto-advance multi-step on click</label>` : ''}
            </div>`;
        }

        let rangeHtml = '';
        if (showRange) {
            rangeHtml = `
            <div class="dpf-insp-section">
                <span class="dpf-insp-section-title">Numeric / Slider Bounds</span>
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field"><label>Min</label><input type="number" step="any" class="form-input" value="${f.min ?? ''}" onchange="dpfUpdateNumField(${idx}, 'min', this.value)" /></div>
                    <div class="dpf-insp-field"><label>Max</label><input type="number" step="any" class="form-input" value="${f.max ?? ''}" onchange="dpfUpdateNumField(${idx}, 'max', this.value)" /></div>
                </div>
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field"><label>Step Increment</label><input type="number" step="any" class="form-input" value="${f.step_increment ?? ''}" onchange="dpfUpdateNumField(${idx}, 'step_increment', this.value)" /></div>
                    <div class="dpf-insp-field"><label>Default Value</label><input type="text" class="form-input" value="${esc(f.default_value || '')}" oninput="dpfUpdateField(${idx}, 'default_value', this.value, true)" /></div>
                </div>
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field"><label>Unit Prefix</label><input type="text" class="form-input" value="${esc(f.unit_prefix || '')}" placeholder="€" oninput="dpfUpdateField(${idx}, 'unit_prefix', this.value, true)" /></div>
                    <div class="dpf-insp-field"><label>Unit Suffix</label><input type="text" class="form-input" value="${esc(f.unit_suffix || '')}" placeholder="m² / mo" oninput="dpfUpdateField(${idx}, 'unit_suffix', this.value, true)" /></div>
                </div>
                ${showDual ? `
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field"><label>Max Field Key</label><input type="text" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="${esc(f.max_name || '')}" placeholder="${esc(f.name)}_max" oninput="dpfUpdateField(${idx}, 'max_name', this.value || null, true)" /></div>
                    <div class="dpf-insp-field"><label>Default Max</label><input type="text" class="form-input" value="${esc(f.default_max_value || '')}" placeholder="80" oninput="dpfUpdateField(${idx}, 'default_max_value', this.value || null, true)" /></div>
                </div>` : ''}
            </div>`;
        }

        let fileHtml = '';
        if (showFile) {
            fileHtml = `
            <div class="dpf-insp-section">
                <span class="dpf-insp-section-title">File Upload Rules</span>
                <div class="dpf-insp-field"><label>Allowed Extensions</label><input type="text" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="${esc(f.accept_extensions || '.pdf,.png,.jpg')}" oninput="dpfUpdateField(${idx}, 'accept_extensions', this.value, true)" /></div>
                <div class="dpf-insp-field"><label>Max File Size (MB)</label><input type="number" min="1" max="25" class="form-input" value="${f.max_file_size_mb || 10}" onchange="dpfUpdateField(${idx}, 'max_file_size_mb', parseInt(this.value, 10) || 10)" /></div>
            </div>`;
        }

        let calcHtml = '';
        if (showCalc) {
            const otherKeys = state.fields.filter((_, i) => i !== idx).map(o => o.name);
            calcHtml = `
            <div class="dpf-insp-section">
                <span class="dpf-insp-section-title">Calculation Formula</span>
                <div class="dpf-insp-field">
                    <label>Expression</label>
                    <input type="text" id="dpfInspFormula" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="${esc(f.calculation_formula || '')}" placeholder="{seats} * 29" oninput="dpfUpdateField(${idx}, 'calculation_formula', this.value || null, true)" />
                    <div class="dpf-merge-bar">${otherKeys.map(k => `<button type="button" class="dpf-merge-chip" data-target="dpfInspFormula" data-token="{${esc(k)}}" data-formula-idx="${idx}" onclick="dpfInsertChip(this)">{${esc(k)}}</button>`).join('')}</div>
                </div>
            </div>`;
        }

        const otherFields = state.fields.filter((_, i) => i !== idx);
        const condField = (f.condition && f.condition.field) || '';
        const condOp = (f.condition && f.condition.operator) || 'equals';
        const condVal = (f.condition && f.condition.value) || '';

        body.innerHTML = `
            <div class="dpf-insp-section">
                <div class="dpf-insp-field">
                    <label>Field Label</label>
                    <input type="text" class="form-input" value="${esc(f.label || '')}" oninput="dpfUpdateField(${idx}, 'label', this.value, true)" />
                </div>
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field">
                        <label>Field Key (<code>name</code>)</label>
                        <input type="text" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="${esc(f.name || '')}" oninput="dpfUpdateField(${idx}, 'name', this.value, true)" />
                    </div>
                    <div class="dpf-insp-field">
                        <label>Field Type</label>
                        <select class="form-select" onchange="dpfUpdateField(${idx}, 'field_type', this.value)">
                            ${FIELD_TYPES.map(([val, lbl]) => `<option value="${val}" ${f.field_type === val ? 'selected' : ''}>${lbl}</option>`).join('')}
                        </select>
                    </div>
                </div>
                ${!['checkbox', 'consent', 'radio', 'checkbox_group', 'file', 'hidden'].includes(f.field_type) ? `
                <div class="dpf-insp-field">
                    <label>Placeholder</label>
                    <input type="text" class="form-input" value="${esc(f.placeholder || '')}" oninput="dpfUpdateField(${idx}, 'placeholder', this.value, true)" />
                </div>` : ''}
                ${!showRange ? `
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field">
                        <label>Default Value</label>
                        <input type="text" class="form-input" value="${esc(f.default_value || '')}" oninput="dpfUpdateField(${idx}, 'default_value', this.value, true)" />
                    </div>
                    <div class="dpf-insp-field">
                        <label>Input Prefix Addon</label>
                        <input type="text" class="form-input" value="${esc(f.prefix_addon || '')}" placeholder="+31" oninput="dpfUpdateField(${idx}, 'prefix_addon', this.value, true)" />
                    </div>
                </div>` : ''}
                <div class="dpf-insp-field">
                    <label>Help Text</label>
                    <input type="text" class="form-input" value="${esc(f.help_text || '')}" placeholder="Shown underneath the input" oninput="dpfUpdateField(${idx}, 'help_text', this.value, true)" />
                </div>
                <label style="display:inline-flex;align-items:center;gap:7px;font-size:13px;font-weight:500;cursor:pointer;">
                    <input type="checkbox" ${f.required ? 'checked' : ''} onchange="dpfUpdateField(${idx}, 'required', this.checked)" />
                    <span>Required field</span>
                </label>
            </div>

            <div class="dpf-insp-section">
                <span class="dpf-insp-section-title">Layout &amp; Multi-Step</span>
                <div class="dpf-insp-field">
                    <label>Column Width</label>
                    <div class="dpf-width-seg">
                        ${[['full', 'Full'], ['half', '1/2'], ['third', '1/3'], ['two_thirds', '2/3']].map(([w, lbl]) => `
                            <button type="button" class="${(f.width || 'full') === w ? 'is-active' : ''}" onclick="dpfUpdateField(${idx}, 'width', '${w}')">${lbl}</button>
                        `).join('')}
                    </div>
                </div>
                <div class="dpf-insp-field">
                    <label>Wizard Step</label>
                    <select class="form-select" onchange="dpfUpdateField(${idx}, 'step', parseInt(this.value, 10) || 1)">${stepOptions}</select>
                </div>
            </div>

            ${optionsHtml}
            ${rangeHtml}
            ${fileHtml}
            ${calcHtml}

            <div class="dpf-insp-section">
                <span class="dpf-insp-section-title">Validation</span>
                <div class="dpf-insp-field">
                    <label>Validator Preset</label>
                    <select class="form-select" onchange="dpfUpdateField(${idx}, 'validator_preset', this.value)">
                        ${VALIDATOR_PRESETS.map(([v, lbl]) => `<option value="${v}" ${(f.validator_preset || '') === v ? 'selected' : ''}>${lbl}</option>`).join('')}
                    </select>
                </div>
                ${showTextConstraints ? `
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field"><label>Min Length</label><input type="number" min="0" class="form-input" value="${f.min_length ?? ''}" onchange="dpfUpdateIntField(${idx}, 'min_length', this.value)" /></div>
                    <div class="dpf-insp-field"><label>Max Length</label><input type="number" min="0" class="form-input" value="${f.max_length ?? ''}" onchange="dpfUpdateIntField(${idx}, 'max_length', this.value)" /></div>
                </div>` : ''}
                <div class="dpf-insp-field">
                    <label>Custom Regex Pattern</label>
                    <input type="text" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="${esc(f.pattern_regex || '')}" placeholder="^[0-9]{4}[A-Za-z]{2}$" oninput="dpfUpdateField(${idx}, 'pattern_regex', this.value, true)" />
                </div>
                <div class="dpf-insp-field">
                    <label>Custom Error Message</label>
                    <input type="text" class="form-input" value="${esc(f.pattern_error || '')}" placeholder="Invalid format." oninput="dpfUpdateField(${idx}, 'pattern_error', this.value, true)" />
                </div>
            </div>

            <div class="dpf-insp-section">
                <span class="dpf-insp-section-title">Conditional Visibility</span>
                <div class="dpf-insp-field">
                    <label>Show this field only if</label>
                    <select class="form-select" id="dpfCondFieldSel" onchange="dpfUpdateFieldCond(${idx})">
                        <option value="">Always visible</option>
                        ${otherFields.map(of => `<option value="${esc(of.name)}" ${condField === of.name ? 'selected' : ''}>${esc(of.label || of.name)} (${esc(of.name)})</option>`).join('')}
                    </select>
                </div>
                ${condField ? `
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field">
                        <label>Operator</label>
                        <select class="form-select" id="dpfCondOpSel" onchange="dpfUpdateFieldCond(${idx})">
                            ${[['equals', 'equals'], ['not_equals', 'does not equal'], ['contains', 'contains'], ['not_empty', 'is not empty'], ['empty', 'is empty']].map(([op, lbl]) => `<option value="${op}" ${condOp === op ? 'selected' : ''}>${lbl}</option>`).join('')}
                        </select>
                    </div>
                    <div class="dpf-insp-field">
                        <label>Value</label>
                        <input type="text" class="form-input" id="dpfCondValInp" value="${esc(condVal)}" placeholder="Match value" oninput="dpfUpdateFieldCond(${idx}, true)" />
                    </div>
                </div>` : ''}
            </div>

            <div class="dpf-insp-section">
                <span class="dpf-insp-section-title">GoHighLevel CRM Field Mapping</span>
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field"><label>Custom Field Key</label><input type="text" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="${esc(f.ghl_custom_field_key || '')}" placeholder="contact.cf_key" oninput="dpfUpdateField(${idx}, 'ghl_custom_field_key', this.value, true)" /></div>
                    <div class="dpf-insp-field"><label>Custom Field ID</label><input type="text" class="form-input" style="font-family:var(--font-mono);font-size:12px;" value="${esc(f.ghl_custom_field_id || '')}" placeholder="cf_id" oninput="dpfUpdateField(${idx}, 'ghl_custom_field_id', this.value, true)" /></div>
                </div>
            </div>

            <div class="dpf-insp-section">
                <span class="dpf-insp-section-title">Monday.com Board Column Mapping</span>
                <div class="dpf-insp-row-2">
                    <div class="dpf-insp-field"><label>Column ID</label><input type="text" class="form-input" list="dpfMondayColumnsList" style="font-family:var(--font-mono);font-size:12px;" value="${esc(f.monday_column_id || '')}" placeholder="e.g. email_mk1" oninput="dpfUpdateField(${idx}, 'monday_column_id', this.value, true)" /></div>
                    <div class="dpf-insp-field">
                        <label>Column Type</label>
                        <select class="form-select" style="font-size:12px;" onchange="dpfUpdateField(${idx}, 'monday_column_type', this.value, true)">
                            ${MONDAY_COLUMN_TYPES.map(([k, lbl]) => `<option value="${esc(k === 'auto' ? '' : k)}" ${(f.monday_column_type || '') === (k === 'auto' ? '' : k) ? 'selected' : ''}>${esc(lbl)}</option>`).join('')}
                        </select>
                    </div>
                </div>
            </div>
        `;
    }

    window.dpfUpdateField = function(idx, key, val, keepFocus) {
        const f = state.fields[idx];
        if (!f) return;
        f[key] = val;
        dpfMarkDirty();
        if (key === 'step') renderStepBar();
        renderCanvas();
        if (!keepFocus) renderInspector();
        else if (key === 'label') {
            const t = document.getElementById('dpfInspectorTitle');
            if (t) t.textContent = val || f.name || 'Field';
        }
    };

    window.dpfUpdateNumField = function(idx, key, raw) {
        const f = state.fields[idx];
        if (!f) return;
        const trimmed = String(raw || '').trim();
        f[key] = trimmed === '' ? null : (Number.isFinite(parseFloat(trimmed)) ? parseFloat(trimmed) : null);
        dpfMarkDirty();
        renderCanvas();
    };

    window.dpfUpdateIntField = function(idx, key, raw) {
        const f = state.fields[idx];
        if (!f) return;
        const trimmed = String(raw || '').trim();
        f[key] = trimmed === '' ? null : (Number.isFinite(parseInt(trimmed, 10)) ? parseInt(trimmed, 10) : null);
        dpfMarkDirty();
    };

    window.dpfAddFieldOption = function(idx) {
        const f = state.fields[idx];
        if (!f) return;
        if (!Array.isArray(f.options)) f.options = [];
        f.options.push('Option ' + (f.options.length + 1));
        dpfMarkDirty();
        renderCanvas();
        renderInspector();
    };

    window.dpfUpdateFieldOption = function(idx, optIdx, newVal) {
        const f = state.fields[idx];
        if (!f || !Array.isArray(f.options)) return;
        const prev = f.options[optIdx];
        const clean = String(newVal || '').trim() || ('Option ' + (optIdx + 1));
        f.options[optIdx] = clean;
        if (prev && prev !== clean && f.option_scores && Object.prototype.hasOwnProperty.call(f.option_scores, prev)) {
            f.option_scores[clean] = f.option_scores[prev];
            delete f.option_scores[prev];
        }
        dpfMarkDirty();
        renderCanvas();
    };

    window.dpfUpdateOptionScore = function(idx, optIdx, rawScore) {
        const f = state.fields[idx];
        if (!f || !Array.isArray(f.options)) return;
        const label = f.options[optIdx];
        if (!label) return;
        if (!f.option_scores || typeof f.option_scores !== 'object') f.option_scores = {};
        const trimmed = String(rawScore || '').trim();
        if (trimmed === '') delete f.option_scores[label];
        else {
            const parsed = parseInt(trimmed, 10);
            if (Number.isFinite(parsed)) f.option_scores[label] = parsed;
        }
        dpfMarkDirty();
    };

    window.dpfRemoveFieldOption = function(idx, optIdx) {
        const f = state.fields[idx];
        if (!f || !Array.isArray(f.options)) return;
        const [removed] = f.options.splice(optIdx, 1);
        if (removed && f.option_scores) delete f.option_scores[removed];
        dpfMarkDirty();
        renderCanvas();
        renderInspector();
    };

    window.dpfUpdateFieldCond = function(idx, keepFocus) {
        const f = state.fields[idx];
        if (!f) return;
        const field = document.getElementById('dpfCondFieldSel')?.value || '';
        if (!field) {
            f.condition = null;
        } else {
            const operator = document.getElementById('dpfCondOpSel')?.value || 'equals';
            const value = document.getElementById('dpfCondValInp')?.value || '';
            f.condition = { field, operator, value };
        }
        dpfMarkDirty();
        renderCanvas();
        if (!keepFocus) renderInspector();
    };

    // ==================== LIVE INTERACTIVE PREVIEW ====================
    window.dpfTogglePreview = function() {
        state.previewMode = !state.previewMode;
        const btn = document.getElementById('dpfPreviewToggleBtn');
        const banner = document.getElementById('dpfPreviewBanner');
        const stepBar = document.getElementById('dpfStepBar');
        const edArea = document.getElementById('dpfCanvasEditorArea');
        const pvArea = document.getElementById('dpfCanvasPreviewArea');
        const head = document.getElementById('dpfCanvasHead');

        if (state.previewMode) {
            state.previewStep = 1;
            state.previewValues = {};
            state.fields.forEach(f => {
                if (f.default_value) state.previewValues[f.name] = f.default_value;
                if (f.field_type === 'dual_range' && f.max_name && f.default_max_value) {
                    state.previewValues[f.max_name] = f.default_max_value;
                }
            });
            if (btn) btn.textContent = 'Exit Preview';
            if (banner) banner.style.display = 'flex';
            if (stepBar) stepBar.style.display = 'none';
            if (head) head.style.display = 'none';
            if (edArea) edArea.style.display = 'none';
            if (pvArea) pvArea.style.display = 'block';
            renderInteractivePreview();
        } else {
            if (btn) btn.textContent = 'Live Preview';
            if (banner) banner.style.display = 'none';
            if (stepBar) stepBar.style.display = 'flex';
            if (head) head.style.display = 'flex';
            if (edArea) edArea.style.display = 'block';
            if (pvArea) pvArea.style.display = 'none';
        }
    };

    function evalCondition(cond) {
        if (!cond || !cond.field) return true;
        const raw = state.previewValues[cond.field];
        const actual = String(raw == null ? '' : raw).trim().toLowerCase();
        const expected = String(cond.value == null ? '' : cond.value).trim().toLowerCase();
        switch (cond.operator || 'equals') {
            case 'not_equals': case '!=': return actual !== expected;
            case 'contains': return actual.includes(expected);
            case 'not_empty': return actual.length > 0;
            case 'empty': return actual.length === 0;
            default: return actual === expected;
        }
    }

    function evalFormula(formula) {
        if (!formula) return '0';
        const expr = String(formula).replace(/\{\{?([a-zA-Z0-9_]+)\}?\}/g, (_, k) => {
            const v = parseFloat(state.previewValues[k]);
            return Number.isFinite(v) ? String(v) : '0';
        });
        if (!/^[0-9+\-*/().\s]+$/.test(expr)) return '0';
        try {
            const res = Function('"use strict"; return (' + expr + ');')();
            return Number.isFinite(res) ? String(Math.round(res * 100) / 100) : '0';
        } catch (_) {
            return '0';
        }
    }

    function syncInteractivePreviewState() {
        const pv = document.getElementById('dpfCanvasPreviewArea');
        if (!pv) return;
        pv.querySelectorAll('[data-pv-wrap-idx]').forEach(wrap => {
            const idx = parseInt(wrap.getAttribute('data-pv-wrap-idx'), 10);
            const f = state.fields[idx];
            if (!f) return;
            wrap.style.display = evalCondition(f.condition) ? '' : 'none';
        });
        pv.querySelectorAll('input[data-pv-calc-idx]').forEach(inp => {
            const idx = parseInt(inp.getAttribute('data-pv-calc-idx'), 10);
            const f = state.fields[idx];
            if (f) inp.value = evalFormula(f.calculation_formula);
        });
        pv.querySelectorAll('[data-pv-range-val]').forEach(el => {
            const idx = parseInt(el.getAttribute('data-pv-range-val'), 10);
            const f = state.fields[idx];
            if (!f) return;
            const pre = f.unit_prefix || '';
            const suf = f.unit_suffix || '';
            const min = f.min ?? 0;
            const max = f.max ?? 100;
            if (f.field_type === 'dual_range') {
                const maxKey = f.max_name || (f.name + '_max');
                const vMin = state.previewValues[f.name] ?? f.default_value ?? min;
                const vMax = state.previewValues[maxKey] ?? f.default_max_value ?? max;
                el.textContent = `${pre}${vMin}${suf} \u2013 ${pre}${vMax}${suf}`;
            } else {
                const cur = state.previewValues[f.name] ?? f.default_value ?? min;
                el.textContent = `${pre}${cur}${suf}`;
            }
        });
    }

    function renderInteractivePreview() {
        const pv = document.getElementById('dpfCanvasPreviewArea');
        if (!pv) return;
        const maxStep = getMaxStep();
        const curStep = Math.min(Math.max(1, state.previewStep), maxStep);
        const stepTitle = state.stepTitles[curStep - 1] || '';
        const pct = Math.round((curStep / maxStep) * 100);
        const submitLbl = document.getElementById('form_submit_label')?.value || 'Send Message';
        const showProg = document.getElementById('form_show_progress_bar')?.checked !== false;
        const stepItems = [];
        state.fields.forEach((f, idx) => {
            if ((f.step || 1) === curStep && f.field_type !== 'hidden') {
                stepItems.push({ f, idx });
            }
        });

        let html = `<h2 style="margin:0 0 12px 0;font-size:18px;font-weight:600;color:var(--ink);">${esc(document.getElementById('dpfFormTitle')?.value || 'Form')}</h2>`;
        if (maxStep > 1) {
            html += `<div style="font-size:12.5px;font-weight:600;color:var(--ink-muted);margin-bottom:6px;">Step ${curStep} of ${maxStep}${stepTitle ? ': ' + esc(stepTitle) : ''}</div>`;
            if (showProg) {
                html += `<div class="dpf-preview-progress"><div class="dpf-preview-progress-bar" style="width:${pct}%;"></div></div>`;
            }
        }
        html += `<div class="dpf-canvas-grid" style="margin-bottom:18px;">`;
        for (const { f, idx } of stepItems) {
            const visible = evalCondition(f.condition);
            const colCls = 'dpf-col-' + (['full', 'half', 'third', 'two_thirds'].includes(f.width) ? f.width : 'full');
            const val = state.previewValues[f.name] ?? f.default_value ?? '';
            const reqMark = f.required ? ' <span class="dpf-req-star">*</span>' : '';
            let ctrl = '';
            if (f.field_type === 'textarea') {
                ctrl = `<textarea class="form-textarea" rows="3" placeholder="${esc(f.placeholder || '')}" oninput="dpfPvFieldInput(${idx}, this.value)">${esc(val)}</textarea>`;
            } else if (f.field_type === 'select') {
                ctrl = `<select class="form-select" onchange="dpfPvFieldInput(${idx}, this.value)"><option value="">${esc(f.placeholder || 'Choose...')}</option>${(f.options || []).map(o => `<option value="${esc(o)}" ${val === o ? 'selected' : ''}>${esc(o)}</option>`).join('')}</select>`;
            } else if (f.field_type === 'radio') {
                ctrl = `<div class="dpf-mock-choices">${(f.options || []).map((o, oi) => `<label class="dpf-mock-choice" style="cursor:pointer;"><input type="radio" name="pv_f_${idx}" value="${esc(o)}" ${val === o ? 'checked' : ''} onchange="dpfPvRadio(${idx}, ${oi})" /><span>${esc(o)}</span></label>`).join('')}</div>`;
            } else if (f.field_type === 'checkbox_group') {
                const chosen = String(val).split(',').map(s => s.trim()).filter(Boolean);
                ctrl = `<div class="dpf-mock-choices">${(f.options || []).map((o, oi) => `<label class="dpf-mock-choice" style="cursor:pointer;"><input type="checkbox" ${chosen.includes(o) ? 'checked' : ''} onchange="dpfPvMultiCheck(${idx}, ${oi}, this.checked)" /><span>${esc(o)}</span></label>`).join('')}</div>`;
            } else if (f.field_type === 'checkbox' || f.field_type === 'consent') {
                ctrl = `<label style="display:flex;align-items:flex-start;gap:8px;font-size:13.5px;cursor:pointer;"><input type="checkbox" ${val === 'yes' ? 'checked' : ''} onchange="dpfPvFieldInput(${idx}, this.checked ? 'yes' : '')" style="margin-top:3px;" /><span>${esc(f.label)}${reqMark}</span></label>`;
            } else if (f.field_type === 'range') {
                const min = f.min ?? 0, max = f.max ?? 100, step = f.step_increment ?? 1;
                const cur = val !== '' ? val : min;
                ctrl = `<div><div style="display:flex;justify-content:space-between;font-size:12px;margin-bottom:4px;"><span style="color:var(--ink-muted);">${esc(f.unit_prefix || '')}${min}${esc(f.unit_suffix || '')} &ndash; ${esc(f.unit_prefix || '')}${max}${esc(f.unit_suffix || '')}</span><strong data-pv-range-val="${idx}">${esc(f.unit_prefix || '')}${esc(cur)}${esc(f.unit_suffix || '')}</strong></div><input type="range" min="${min}" max="${max}" step="${step}" value="${esc(cur)}" style="width:100%;" oninput="dpfPvFieldInput(${idx}, this.value)" /></div>`;
            } else if (f.field_type === 'dual_range') {
                const min = f.min ?? 0, max = f.max ?? 100, step = f.step_increment ?? 1;
                const maxKey = f.max_name || (f.name + '_max');
                const vMin = val !== '' ? val : min;
                const vMax = state.previewValues[maxKey] ?? f.default_max_value ?? max;
                ctrl = `<div><div style="display:flex;justify-content:space-between;font-size:12px;margin-bottom:4px;"><span style="color:var(--ink-muted);">Range</span><strong data-pv-range-val="${idx}">${esc(f.unit_prefix || '')}${esc(vMin)}${esc(f.unit_suffix || '')} &ndash; ${esc(f.unit_prefix || '')}${esc(vMax)}${esc(f.unit_suffix || '')}</strong></div><div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;"><input type="range" min="${min}" max="${max}" step="${step}" value="${esc(vMin)}" oninput="dpfPvDualRange(${idx}, 0, this.value)" /><input type="range" min="${min}" max="${max}" step="${step}" value="${esc(vMax)}" oninput="dpfPvDualRange(${idx}, 1, this.value)" /></div></div>`;
            } else if (f.field_type === 'file') {
                ctrl = `<input type="file" class="form-input" accept="${esc(f.accept_extensions || '')}" />`;
            } else if (f.field_type === 'calculated') {
                ctrl = `<input type="text" class="form-input" readonly data-pv-calc-idx="${idx}" style="font-family:var(--font-mono);background:var(--paper-sunk);" value="${esc(evalFormula(f.calculation_formula))}" />`;
            } else {
                const t = ['email', 'tel', 'url', 'number', 'date', 'time'].includes(f.field_type) ? f.field_type : 'text';
                ctrl = `<input type="${t}" class="form-input" placeholder="${esc(f.placeholder || '')}" value="${esc(val)}" oninput="dpfPvFieldInput(${idx}, this.value)" />`;
            }
            const showLbl = !['checkbox', 'consent'].includes(f.field_type);
            html += `<div class="${colCls}" data-pv-wrap-idx="${idx}" style="${visible ? '' : 'display:none;'}">
                ${showLbl ? `<label class="form-label" style="font-size:13px;">${esc(f.label || f.name)}${reqMark}</label>` : ''}
                ${ctrl}
                ${f.help_text ? `<div class="form-hint">${esc(f.help_text)}</div>` : ''}
            </div>`;
        }
        html += `</div>`;
        html += `<div style="display:flex;justify-content:space-between;align-items:center;padding-top:12px;border-top:1px solid var(--rule);">
            <div>${curStep > 1 ? `<button type="button" class="btn btn-secondary" onclick="dpfPvStep(-1)">&larr; Back</button>` : ''}</div>
            <div>${curStep < maxStep
                ? `<button type="button" class="btn btn-primary" onclick="dpfPvStep(1)">Next Step &rarr;</button>`
                : `<button type="button" class="btn btn-primary" onclick="showToast('Preview submitted! (Test only — no database entry created)')">${esc(submitLbl)}</button>`}
            </div>
        </div>`;
        pv.innerHTML = html;
    }

    window.dpfPvFieldInput = function(fieldIdx, val) {
        const f = state.fields[fieldIdx];
        if (!f) return;
        state.previewValues[f.name] = val;
        syncInteractivePreviewState();
    };
    window.dpfPvDualRange = function(fieldIdx, isMax, val) {
        const f = state.fields[fieldIdx];
        if (!f) return;
        const key = isMax ? (f.max_name || (f.name + '_max')) : f.name;
        state.previewValues[key] = val;
        syncInteractivePreviewState();
    };
    window.dpfPvRadio = function(fieldIdx, optIdx) {
        const f = state.fields[fieldIdx];
        if (!f || !Array.isArray(f.options)) return;
        state.previewValues[f.name] = f.options[optIdx] ?? '';
        if (f.auto_advance && state.previewStep < getMaxStep()) {
            state.previewStep++;
            renderInteractivePreview();
        } else {
            syncInteractivePreviewState();
        }
    };
    window.dpfPvMultiCheck = function(fieldIdx, optIdx, checked) {
        const f = state.fields[fieldIdx];
        if (!f || !Array.isArray(f.options)) return;
        const opt = f.options[optIdx];
        if (opt === undefined) return;
        const cur = new Set(String(state.previewValues[f.name] || '').split(',').map(s => s.trim()).filter(Boolean));
        if (checked) cur.add(opt); else cur.delete(opt);
        state.previewValues[f.name] = Array.from(cur).join(', ');
        syncInteractivePreviewState();
    };
    window.dpfPvStep = function(delta) {
        state.previewStep = Math.min(Math.max(1, state.previewStep + delta), getMaxStep());
        renderInteractivePreview();
    };

    // ==================== NOTIFICATIONS & MERGE TAGS ====================
    function renderMergeTagBars() {
        const fieldKeys = state.fields.map(f => f.name).filter(Boolean);
        const common = ['form_title', 'entry_id', 'source_url'].concat(fieldKeys);
        const makeChips = (targetId, extra) => {
            const tags = extra ? common.concat(extra) : common;
            return tags.map(t => `<button type="button" class="dpf-merge-chip" data-target="${targetId}" data-token="{{${esc(t)}}}" onclick="dpfInsertChip(this)">{{${esc(t)}}}</button>`).join('');
        };
        const subjBar = document.getElementById('dpfSubjectMergeTags');
        if (subjBar) subjBar.innerHTML = makeChips('form_email_subject');
        const autoBar = document.getElementById('dpfAutoRespMergeTags');
        if (autoBar) autoBar.innerHTML = makeChips('form_auto_resp_body');
        const ghlBar = document.getElementById('dpfGhlMergeTags');
        if (ghlBar) ghlBar.innerHTML = makeChips('form_ghl_note_template', ['lead_score']);
        const mondayItemBar = document.getElementById('dpfMondayItemNameMergeTags');
        if (mondayItemBar) mondayItemBar.innerHTML = makeChips('form_monday_item_name_template', ['lead_score']);
        const mondayUpdBar = document.getElementById('dpfMondayUpdateMergeTags');
        if (mondayUpdBar) mondayUpdBar.innerHTML = makeChips('form_monday_update_template', ['lead_score', 'submitted_at']);
    }

    window.dpfInsertChip = function(btn) {
        if (!btn) return;
        const targetId = btn.getAttribute('data-target') || '';
        const token = btn.getAttribute('data-token') || '';
        const formulaIdxAttr = btn.getAttribute('data-formula-idx');
        window.dpfInsertIntoInput(targetId, token, () => {
            if (formulaIdxAttr !== null && formulaIdxAttr !== '') {
                const idx = parseInt(formulaIdxAttr, 10);
                const el = document.getElementById(targetId);
                if (Number.isFinite(idx) && el) {
                    window.dpfUpdateField(idx, 'calculation_formula', el.value || null, true);
                }
            }
        });
    };

    window.dpfInsertIntoInput = function(inputId, token, cb) {
        const el = document.getElementById(inputId);
        if (!el) return;
        const start = typeof el.selectionStart === 'number' ? el.selectionStart : el.value.length;
        const end = typeof el.selectionEnd === 'number' ? el.selectionEnd : el.value.length;
        el.value = el.value.slice(0, start) + token + el.value.slice(end);
        el.focus();
        if (typeof el.setSelectionRange === 'function') {
            el.setSelectionRange(start + token.length, start + token.length);
        }
        dpfMarkDirty();
        if (typeof cb === 'function') cb();
        if (inputId === 'form_auto_resp_body') window.dpfRenderAutoRespPreview();
    };

    window.dpfRenderAutoRespPreview = function() {
        const box = document.getElementById('dpfAutoRespPreviewBox');
        if (!box) return;
        const enabled = document.getElementById('form_auto_resp_enabled')?.checked;
        if (!enabled) {
            box.innerHTML = 'Auto-responder is currently turned off. Enable above to send a confirmation email to visitors.';
            return;
        }
        const formTitle = document.getElementById('dpfFormTitle')?.value || 'Contact Form';
        const sampleMap = {
            form_title: formTitle,
            entry_id: '42',
            source_url: window.location.origin + '/contact/'
        };
        state.fields.forEach(f => {
            if (!f.name) return;
            const ph = (f.placeholder || '').trim();
            if (ph) {
                sampleMap[f.name] = ph;
            } else if (Array.isArray(f.options) && f.options.length) {
                sampleMap[f.name] = f.options[0];
            } else if (f.field_type === 'email') {
                sampleMap[f.name] = 'alex@company.nl';
            } else if (f.field_type === 'tel') {
                sampleMap[f.name] = '+31 6 12345678';
            } else if (f.field_type === 'number' || f.field_type === 'range') {
                sampleMap[f.name] = String(f.default_value || f.min || '100');
            } else {
                sampleMap[f.name] = f.label || f.name;
            }
        });
        const renderTokens = (tpl) => tpl.replace(/\{\{([a-zA-Z0-9_]+)\}\}/g, (m, key) =>
            Object.prototype.hasOwnProperty.call(sampleMap, key) ? sampleMap[key] : m
        );
        const subj = renderTokens(document.getElementById('form_auto_resp_subj')?.value || 'We received your message — {{form_title}}');
        const body = renderTokens(document.getElementById('form_auto_resp_body')?.value || 'Hi,\n\nThank you for contacting us via {{form_title}}.');
        box.innerHTML = `<div style="font-weight:600;color:var(--ink);margin-bottom:4px;">Preview Subject: ${esc(subj)}</div><div style="white-space:pre-line;">${esc(body)}</div>`;
    };

    function renderCondRoutes() {
        const wrap = document.getElementById('dpfCondRoutesList');
        if (!wrap) return;
        if (!state.condRoutes.length) {
            wrap.innerHTML = '<div style="padding:12px;border:1px dashed var(--rule-strong);border-radius:3px;font-size:12.5px;color:var(--ink-muted);">No conditional email routes configured. Click <strong>+ Add Route Rule</strong> to route specific submissions to team members.</div>';
            return;
        }
        const keys = state.fields.map(f => f.name).filter(Boolean);
        wrap.innerHTML = state.condRoutes.map((r, ri) => `
            <div class="dpf-route-row">
                <select class="form-select" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateCondRoute(${ri}, 'field', this.value)">
                    <option value="">Select field...</option>
                    ${keys.map(k => `<option value="${esc(k)}" ${r.field === k ? 'selected' : ''}>${esc(k)}</option>`).join('')}
                    ${r.field && !keys.includes(r.field) ? `<option value="${esc(r.field)}" selected>${esc(r.field)}</option>` : ''}
                </select>
                <select class="form-select" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateCondRoute(${ri}, 'operator', this.value)">
                    ${[['equals', 'equals'], ['not_equals', 'not equals'], ['contains', 'contains'], ['not_empty', 'not empty']].map(([op, lbl]) => `<option value="${op}" ${(r.operator || 'equals') === op ? 'selected' : ''}>${lbl}</option>`).join('')}
                </select>
                <input type="text" class="form-input" style="padding:4px 8px;font-size:12.5px;" value="${esc(r.value || '')}" placeholder="Match value" oninput="dpfUpdateCondRoute(${ri}, 'value', this.value)" />
                <input type="email" class="form-input" style="padding:4px 8px;font-size:12.5px;" value="${esc(r.recipient_email || '')}" placeholder="team@company.com" oninput="dpfUpdateCondRoute(${ri}, 'recipient_email', this.value)" />
                <button type="button" class="dpf-mini-btn dpf-mini-btn-danger" onclick="dpfRemoveCondRoute(${ri})">&times;</button>
            </div>
        `).join('');
    }

    window.dpfAddCondRoute = function() {
        state.condRoutes.push({ field: state.fields[0]?.name || '', operator: 'equals', value: '', recipient_email: '' });
        dpfMarkDirty();
        renderCondRoutes();
    };
    window.dpfUpdateCondRoute = function(idx, key, val) {
        if (!state.condRoutes[idx]) return;
        state.condRoutes[idx][key] = val;
        dpfMarkDirty();
    };
    window.dpfRemoveCondRoute = function(idx) {
        state.condRoutes.splice(idx, 1);
        dpfMarkDirty();
        renderCondRoutes();
    };

    // ==================== GOHIGHLEVEL CRM VISUAL EDITORS (2-WAY JSON SYNC) ====================
    function serializeGhlStandardRows() {
        const out = {};
        for (const r of state.ghlStandardRows) {
            const ghl = String(r.ghlField || '').trim();
            const fld = String(r.formField || '').trim();
            if (ghl && fld) out[ghl] = fld;
        }
        return out;
    }

    function serializeGhlAttrRows() {
        const out = {};
        for (const r of state.ghlAttrRows) {
            const ak = String(r.attrKey || '').trim();
            const tgt = String(r.target || '').trim();
            if (ak && tgt) out[ak] = tgt;
        }
        return out;
    }

    const GHL_BUILTIN_TAG_RULE_TYPES = new Set([
        'has_gclid',
        'has_fbclid',
        'lead_score',
        'attribution_channel',
        'utm_campaign'
    ]);

    function serializeGhlTagRules() {
        const out = [];
        for (const r of state.ghlTagRules) {
            const rt = String(r.rule_type || 'field_value').trim() || 'field_value';
            const cleanOpt = (v) => {
                const t = String(v == null ? '' : v).trim();
                return t ? t : null;
            };
            const tag = String(r.tag == null ? '' : r.tag).trim();
            if (rt === 'source_page_slug') {
                const slug = cleanOpt(r.source_page_slug);
                if (!slug || !tag) continue;
                out.push({
                    rule_type: rt,
                    source_page_slug: slug,
                    field_name: null,
                    field_value: null,
                    field_tag_prefix: null,
                    tag
                });
            } else if (rt === 'field_tag_prefix') {
                const fname = cleanOpt(r.field_name);
                const rawPrefix = r.field_tag_prefix != null ? String(r.field_tag_prefix) : '';
                const prefix = rawPrefix.length > 0 ? rawPrefix : null;
                if (!fname) continue;
                out.push({
                    rule_type: rt,
                    source_page_slug: null,
                    field_name: fname,
                    field_value: cleanOpt(r.field_value),
                    field_tag_prefix: prefix,
                    tag: ''
                });
            } else if (rt === 'field_value') {
                const fname = cleanOpt(r.field_name);
                if (!tag) continue;
                out.push({
                    rule_type: rt,
                    source_page_slug: null,
                    field_name: fname,
                    field_value: cleanOpt(r.field_value),
                    field_tag_prefix: null,
                    tag
                });
            } else if (GHL_BUILTIN_TAG_RULE_TYPES.has(rt)) {
                out.push({
                    rule_type: rt,
                    source_page_slug: null,
                    field_name: null,
                    field_value: null,
                    field_tag_prefix: null,
                    tag
                });
            } else {
                const rawPrefix = r.field_tag_prefix != null ? String(r.field_tag_prefix) : '';
                const prefix = rawPrefix.length > 0 ? rawPrefix : null;
                const slug = cleanOpt(r.source_page_slug);
                const fname = cleanOpt(r.field_name);
                if (!slug && !fname && !prefix && !tag) continue;
                out.push({
                    rule_type: rt,
                    source_page_slug: slug,
                    field_name: fname,
                    field_value: cleanOpt(r.field_value),
                    field_tag_prefix: prefix,
                    tag
                });
            }
        }
        return out;
    }

    function syncGhlVisualToJson(which) {
        if (!which || which === 'standard') {
            const el = document.getElementById('form_ghl_standard_map');
            if (el) el.value = JSON.stringify(serializeGhlStandardRows(), null, 2);
            state.ghlJsonDirty.standard = false;
        }
        if (!which || which === 'attribution') {
            const el = document.getElementById('form_ghl_attribution_map');
            if (el) el.value = JSON.stringify(serializeGhlAttrRows(), null, 2);
            state.ghlJsonDirty.attribution = false;
        }
        if (!which || which === 'tagRules') {
            const el = document.getElementById('form_ghl_tag_rules');
            if (el) el.value = JSON.stringify(serializeGhlTagRules(), null, 2);
            state.ghlJsonDirty.tagRules = false;
        }
    }

    function buildFormFieldOptions(selectedName) {
        const keys = [];
        const opts = ['<option value="">Select form field...</option>'];
        state.fields.forEach(f => {
            if (!f.name || keys.includes(f.name)) return;
            keys.push(f.name);
            const label = f.label && f.label !== f.name ? `${f.label} (${f.name})` : f.name;
            opts.push(`<option value="${esc(f.name)}" ${selectedName === f.name ? 'selected' : ''}>${esc(label)}</option>`);
        });
        if (selectedName && !keys.includes(selectedName)) {
            opts.push(`<option value="${esc(selectedName)}" selected>${esc(selectedName)}</option>`);
        }
        return opts.join('');
    }

    function renderGhlStandardMap() {
        const wrap = document.getElementById('dpfGhlStandardMapList');
        if (!wrap) return;
        if (!state.ghlStandardRows.length) {
            wrap.innerHTML = '<div class="dpf-ghl-empty">Automatic smart matching is active (matches <code>email</code>, <code>phone</code>, <code>name</code>, <code>postcode</code>, etc.). Click <strong>+ Add Field Map</strong> to override a field explicitly.</div>';
            return;
        }
        const counts = {};
        state.ghlStandardRows.forEach(r => {
            const k = String(r.ghlField || '').trim();
            if (k) counts[k] = (counts[k] || 0) + 1;
        });
        const dupKeys = Object.keys(counts).filter(k => counts[k] > 1);
        const rowsHtml = state.ghlStandardRows.map((row, idx) => {
            const hasCustomGhl = row.ghlField && !GHL_STANDARD_KEY_SET.has(row.ghlField);
            const isDup = !!(row.ghlField && counts[String(row.ghlField).trim()] > 1);
            return `
            <div class="dpf-ghl-map-row${isDup ? ' is-duplicate' : ''}" data-ghl-std-row="${idx}">
                <select class="form-select" aria-label="Form field" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateGhlStandardRow(${idx}, 'formField', this.value)">
                    ${buildFormFieldOptions(row.formField)}
                </select>
                <span class="dpf-ghl-map-arrow" aria-hidden="true">&rarr;</span>
                <select class="form-select" aria-label="GHL contact field" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateGhlStandardRow(${idx}, 'ghlField', this.value)">
                    <option value="">GHL field...</option>
                    ${GHL_STANDARD_FIELDS.map(([k, lbl]) => `<option value="${esc(k)}" ${row.ghlField === k ? 'selected' : ''}>${esc(lbl)}</option>`).join('')}
                    ${hasCustomGhl ? `<option value="${esc(row.ghlField)}" selected>${esc(row.ghlField)}</option>` : ''}
                </select>
                <button type="button" class="dpf-mini-btn dpf-mini-btn-danger" title="Remove mapping" onclick="dpfRemoveGhlStandardRow(${idx})">&times;</button>
            </div>`;
        }).join('');
        const warnHtml = dupKeys.length
            ? `<div class="dpf-ghl-dup-warn" role="alert">Duplicate GHL field mapping (${esc(dupKeys.join(', '))}) &mdash; only the last row per GHL field will be saved.</div>`
            : '';
        wrap.innerHTML = rowsHtml + warnHtml;
    }

    function renderGhlAttributionMap() {
        const wrap = document.getElementById('dpfGhlAttributionMapList');
        if (!wrap) return;
        if (!state.ghlAttrRows.length) {
            wrap.innerHTML = '<div class="dpf-ghl-empty">No attribution or lead score custom field mappings yet. Click <strong>+ Add Attribution Map</strong> to push UTM, GCLID, FBCLID, or <code>lead_score</code> to GoHighLevel custom fields.</div>';
            return;
        }
        const presetKeys = new Set(GHL_ATTRIBUTION_KEYS.map(([k]) => k));
        const counts = {};
        state.ghlAttrRows.forEach(r => {
            const norm = String(r.attrKey || '').trim().replace(/^_+/, '').toLowerCase();
            if (norm) counts[norm] = (counts[norm] || 0) + 1;
        });
        const dupKeys = Object.keys(counts).filter(k => counts[k] > 1);
        const rowsHtml = state.ghlAttrRows.map((row, idx) => {
            const norm = String(row.attrKey || '').trim().replace(/^_+/, '').toLowerCase();
            const isDup = !!(norm && counts[norm] > 1);
            return `
            <div class="dpf-ghl-map-row${isDup ? ' is-duplicate' : ''}" data-ghl-attr-row="${idx}">
                <select class="form-select" aria-label="Attribution key" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateGhlAttrRow(${idx}, 'attrKey', this.value)">
                    <option value="">Select attribution key...</option>
                    ${GHL_ATTRIBUTION_KEYS.map(([k, lbl]) => `<option value="${esc(k)}" ${row.attrKey === k ? 'selected' : ''}>${esc(lbl)}</option>`).join('')}
                    ${row.attrKey && !presetKeys.has(row.attrKey) ? `<option value="${esc(row.attrKey)}" selected>${esc(row.attrKey)}</option>` : ''}
                </select>
                <span class="dpf-ghl-map-arrow" aria-hidden="true">&rarr;</span>
                <input type="text" class="form-input" aria-label="GHL custom field target" style="padding:4px 8px;font-family:var(--font-mono);font-size:12px;" value="${esc(row.target || '')}" placeholder="contact.gclid or id:cf_123" oninput="dpfUpdateGhlAttrRow(${idx}, 'target', this.value)" />
                <button type="button" class="dpf-mini-btn dpf-mini-btn-danger" title="Remove attribution mapping" onclick="dpfRemoveGhlAttrRow(${idx})">&times;</button>
            </div>`;
        }).join('');
        const warnHtml = dupKeys.length
            ? `<div class="dpf-ghl-dup-warn" role="alert">Duplicate attribution key (${esc(dupKeys.join(', '))}) &mdash; keep one row per attribution key.</div>`
            : '';
        wrap.innerHTML = rowsHtml + warnHtml;
    }

    function renderGhlTagRules() {
        const wrap = document.getElementById('dpfGhlTagRulesList');
        if (!wrap) return;
        if (!state.ghlTagRules.length) {
            wrap.innerHTML = '<div class="dpf-ghl-empty">No conditional CRM tag rules configured. Click <strong>+ Add Tag Rule</strong> to tag contacts dynamically based on answers, source page, GCLID/FBCLID, or lead score.</div>';
            return;
        }
        const knownRuleTypes = new Set(GHL_TAG_RULE_TYPES.map(([k]) => k));
        wrap.innerHTML = state.ghlTagRules.map((r, idx) => {
            const rt = r.rule_type || 'field_value';
            let middleCols = '';
            if (rt === 'field_value') {
                middleCols = `
                    <select class="form-select" aria-label="Form field" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateGhlTagRule(${idx}, 'field_name', this.value, false)">
                        ${buildFormFieldOptions(r.field_name)}
                    </select>
                    <input type="text" class="form-input" aria-label="Match value" style="padding:4px 8px;font-size:12.5px;" value="${esc(r.field_value || '')}" placeholder="Match value (blank = any)" oninput="dpfUpdateGhlTagRule(${idx}, 'field_value', this.value, false)" />
                    <input type="text" class="form-input" aria-label="CRM tag" style="padding:4px 8px;font-size:12.5px;" value="${esc(r.tag || '')}" placeholder="Tag to apply" oninput="dpfUpdateGhlTagRule(${idx}, 'tag', this.value, false)" />
                `;
            } else if (rt === 'field_tag_prefix') {
                middleCols = `
                    <select class="form-select" aria-label="Form field" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateGhlTagRule(${idx}, 'field_name', this.value, false)">
                        ${buildFormFieldOptions(r.field_name)}
                    </select>
                    <input type="text" class="form-input" aria-label="Tag prefix" style="padding:4px 8px;font-size:12.5px;" value="${esc(r.field_tag_prefix || '')}" placeholder="Tag prefix (e.g. Service: )" oninput="dpfUpdateGhlTagRule(${idx}, 'field_tag_prefix', this.value, false)" />
                    <input type="text" class="form-input" aria-label="Optional value filter" style="padding:4px 8px;font-size:12.5px;" value="${esc(r.field_value || '')}" placeholder="Only if value matches (optional)" oninput="dpfUpdateGhlTagRule(${idx}, 'field_value', this.value, false)" />
                `;
            } else if (rt === 'source_page_slug') {
                middleCols = `
                    <input type="text" class="form-input dpf-ghl-tag-span-2" aria-label="Source page slug" style="padding:4px 8px;font-family:var(--font-mono);font-size:12px;" value="${esc(r.source_page_slug || '')}" placeholder="Source page slug (e.g. zonnepanelen-advies)" oninput="dpfUpdateGhlTagRule(${idx}, 'source_page_slug', this.value, false)" />
                    <input type="text" class="form-input" aria-label="CRM tag" style="padding:4px 8px;font-size:12.5px;" value="${esc(r.tag || '')}" placeholder="Tag to apply (e.g. LP Solar)" oninput="dpfUpdateGhlTagRule(${idx}, 'tag', this.value, false)" />
                `;
            } else {
                const hintMap = {
                    has_gclid: ['Applied when GCLID is captured', 'GCLID aanwezig (default)'],
                    has_fbclid: ['Applied when FBCLID is captured', 'FBCLID aanwezig (default)'],
                    lead_score: ['Supports {score} placeholder', 'Lead Score: {score}'],
                    attribution_channel: ['Supports {channel} placeholder', 'Bron: {channel}'],
                    utm_campaign: ['Supports {utm_campaign} placeholder', 'Campagne: {utm_campaign}']
                };
                const [hintTxt, tagPh] = hintMap[rt] || ['Conditional CRM tag template', 'Tag template'];
                middleCols = `
                    <div class="dpf-ghl-tag-hint">${esc(hintTxt)}</div>
                    <input type="text" class="form-input" aria-label="CRM tag template" style="padding:4px 8px;font-size:12.5px;" value="${esc(r.tag || '')}" placeholder="${esc(tagPh)}" oninput="dpfUpdateGhlTagRule(${idx}, 'tag', this.value, false)" />
                `;
            }
            return `
            <div class="dpf-ghl-tag-row" data-ghl-tag-row="${idx}">
                <select class="form-select" aria-label="Tag rule type" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateGhlTagRule(${idx}, 'rule_type', this.value, true)">
                    ${GHL_TAG_RULE_TYPES.map(([k, lbl]) => `<option value="${esc(k)}" ${rt === k ? 'selected' : ''}>${esc(lbl)}</option>`).join('')}
                    ${!knownRuleTypes.has(rt) ? `<option value="${esc(rt)}" selected>${esc(rt)}</option>` : ''}
                </select>
                ${middleCols}
                <button type="button" class="dpf-mini-btn dpf-mini-btn-danger" title="Remove tag rule" onclick="dpfRemoveGhlTagRule(${idx})">&times;</button>
            </div>`;
        }).join('');
    }

    function renderGhlEditors() {
        renderGhlStandardMap();
        renderGhlAttributionMap();
        renderGhlTagRules();
    }

    window.dpfAddGhlStandardRow = function() {
        const usedFields = new Set(state.ghlStandardRows.map(r => r.formField));
        const usedGhl = new Set(state.ghlStandardRows.map(r => r.ghlField));
        const nextField = (state.fields.find(f => f.name && !usedFields.has(f.name)) || state.fields[0])?.name || '';
        const nextGhl = (GHL_STANDARD_FIELDS.find(([k]) => !usedGhl.has(k)) || GHL_STANDARD_FIELDS[0])[0];
        state.ghlStandardRows.push({ formField: nextField, ghlField: nextGhl });
        syncGhlVisualToJson('standard');
        dpfMarkDirty();
        renderGhlStandardMap();
    };
    window.dpfUpdateGhlStandardRow = function(idx, key, val) {
        if (!state.ghlStandardRows[idx]) return;
        state.ghlStandardRows[idx][key] = val;
        syncGhlVisualToJson('standard');
        dpfMarkDirty();
        if (key === 'ghlField') renderGhlStandardMap();
    };
    window.dpfRemoveGhlStandardRow = function(idx) {
        state.ghlStandardRows.splice(idx, 1);
        syncGhlVisualToJson('standard');
        dpfMarkDirty();
        renderGhlStandardMap();
    };

    window.dpfAddGhlAttrRow = function() {
        const used = new Set(state.ghlAttrRows.map(r => r.attrKey));
        const nextAttr = (GHL_ATTRIBUTION_KEYS.find(([k]) => !used.has(k)) || GHL_ATTRIBUTION_KEYS[0])[0];
        state.ghlAttrRows.push({ attrKey: nextAttr, target: '' });
        syncGhlVisualToJson('attribution');
        dpfMarkDirty();
        renderGhlAttributionMap();
    };
    window.dpfUpdateGhlAttrRow = function(idx, key, val) {
        if (!state.ghlAttrRows[idx]) return;
        state.ghlAttrRows[idx][key] = val;
        syncGhlVisualToJson('attribution');
        dpfMarkDirty();
        if (key === 'attrKey') renderGhlAttributionMap();
    };
    window.dpfRemoveGhlAttrRow = function(idx) {
        state.ghlAttrRows.splice(idx, 1);
        syncGhlVisualToJson('attribution');
        dpfMarkDirty();
        renderGhlAttributionMap();
    };

    window.dpfAddGhlTagRule = function() {
        state.ghlTagRules.push({
            rule_type: 'field_value',
            source_page_slug: '',
            field_name: state.fields[0]?.name || '',
            field_value: '',
            field_tag_prefix: '',
            tag: ''
        });
        syncGhlVisualToJson('tagRules');
        dpfMarkDirty();
        renderGhlTagRules();
    };
    window.dpfUpdateGhlTagRule = function(idx, key, val, rerender) {
        if (!state.ghlTagRules[idx]) return;
        state.ghlTagRules[idx][key] = val;
        syncGhlVisualToJson('tagRules');
        dpfMarkDirty();
        if (rerender) renderGhlTagRules();
    };
    window.dpfRemoveGhlTagRule = function(idx) {
        state.ghlTagRules.splice(idx, 1);
        syncGhlVisualToJson('tagRules');
        dpfMarkDirty();
        renderGhlTagRules();
    };

    window.dpfOnGhlJsonInput = function(which) {
        if (which && Object.prototype.hasOwnProperty.call(state.ghlJsonDirty, which)) {
            state.ghlJsonDirty[which] = true;
        }
        dpfMarkDirty();
    };

    window.dpfApplyGhlJsonToVisual = function(silent, onlyDirty) {
        const applyStd = !onlyDirty || state.ghlJsonDirty.standard;
        const applyAttr = !onlyDirty || state.ghlJsonDirty.attribution;
        const applyRules = !onlyDirty || state.ghlJsonDirty.tagRules;

        const stdParsed = applyStd
            ? parseJsonSafe('form_ghl_standard_map', {}, 'GHL Standard Field Map JSON', 'stringMap')
            : undefined;
        if (applyStd && stdParsed === null) return false;
        const attrParsed = applyAttr
            ? parseJsonSafe('form_ghl_attribution_map', {}, 'GHL Attribution Field Map JSON', 'stringMap')
            : undefined;
        if (applyAttr && attrParsed === null) return false;
        const rulesParsed = applyRules
            ? parseJsonSafe('form_ghl_tag_rules', [], 'GHL Tag Rules JSON', 'tagRuleArray')
            : undefined;
        if (applyRules && rulesParsed === null) return false;

        if (applyStd) {
            state.ghlStandardRows = parseGhlStandardMapToRows(stdParsed);
            syncGhlVisualToJson('standard');
        }
        if (applyAttr) {
            state.ghlAttrRows = parseGhlAttrMapToRows(attrParsed);
            syncGhlVisualToJson('attribution');
        }
        if (applyRules) {
            state.ghlTagRules = rulesParsed.map(normalizeGhlTagRule);
            syncGhlVisualToJson('tagRules');
        }
        renderGhlEditors();
        if (!silent) showToast('Synced GHL JSON to visual rows');
        return true;
    };

    // ==================== MONDAY.COM BOARD INTEGRATION & COLUMN MAPPING ====================
    function serializeMondayMappings() {
        const out = [];
        for (const r of state.mondayMappings) {
            const colId = String(r.column_id || '').trim();
            const src = String(r.source_field || '').trim();
            const sval = String(r.static_value || '').trim();
            const ctype = String(r.column_type || '').trim();
            if (!colId) continue;
            if (!src && !sval) continue;
            out.push({
                source_field: src || '__static__',
                column_id: colId,
                column_type: ctype === 'auto' ? '' : ctype,
                static_value: src === '__static__' || !src ? sval : ''
            });
        }
        return out;
    }

    function syncMondayVisualToJson() {
        const el = document.getElementById('form_monday_column_mappings');
        if (el) el.value = JSON.stringify(serializeMondayMappings(), null, 2);
        state.mondayJsonDirty = false;
    }

    function buildMondaySourceOptions(selectedSrc) {
        const opts = ['<option value="">Select source field...</option>'];
        const seen = new Set();
        opts.push('<optgroup label="Form Fields">');
        state.fields.forEach(f => {
            if (!f.name || seen.has(f.name)) return;
            seen.add(f.name);
            const lbl = f.label && f.label !== f.name ? `${f.label} (${f.name})` : f.name;
            opts.push(`<option value="${esc(f.name)}" ${selectedSrc === f.name ? 'selected' : ''}>${esc(lbl)}</option>`);
        });
        opts.push('</optgroup>');
        opts.push('<optgroup label="Static &amp; Attribution Metadata">');
        MONDAY_SPECIAL_SOURCES.forEach(([k, lbl]) => {
            seen.add(k);
            opts.push(`<option value="${esc(k)}" ${selectedSrc === k ? 'selected' : ''}>${esc(lbl)}</option>`);
        });
        opts.push('</optgroup>');
        if (selectedSrc && !seen.has(selectedSrc)) {
            opts.push(`<option value="${esc(selectedSrc)}" selected>${esc(selectedSrc)}</option>`);
        }
        return opts.join('');
    }

    function updateMondayBoardDatalists(board) {
        const groupsEl = document.getElementById('dpfMondayGroupsList');
        const colsEl = document.getElementById('dpfMondayColumnsList');
        state.mondayActiveGroups = Array.isArray(board && board.groups) ? board.groups : [];
        state.mondayActiveColumns = Array.isArray(board && board.columns) ? board.columns : [];
        if (groupsEl) {
            groupsEl.innerHTML = state.mondayActiveGroups
                .map(g => `<option value="${esc(g.id)}">${esc(g.title)} (${esc(g.id)})</option>`)
                .join('');
        }
        if (colsEl) {
            colsEl.innerHTML = state.mondayActiveColumns
                .map(c => `<option value="${esc(c.id)}">${esc(c.title)} [${esc(c.type)}]</option>`)
                .join('');
        }
        renderMondayMappings();
    }

    function renderMondayMappings() {
        const wrap = document.getElementById('dpfMondayColumnMappingsList');
        if (!wrap) return;
        if (!state.mondayMappings.length) {
            wrap.innerHTML = '<div class="dpf-ghl-empty">No board column mappings yet. Click <strong>+ Add Column Mapping</strong> (or set Column ID directly on individual fields in the Form Fields tab).</div>';
            return;
        }
        const knownColMap = new Map(state.mondayActiveColumns.map(c => [c.id, c]));
        wrap.innerHTML = state.mondayMappings.map((row, idx) => {
            const isStatic = row.source_field === '__static__' || (!row.source_field && !!row.static_value);
            const ctype = row.column_type || 'auto';
            const colPickerHtml = state.mondayActiveColumns.length
                ? `<select class="form-select" aria-label="Monday column" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateMondayMapping(${idx}, 'column_id', this.value, true)">
                        <option value="">Select column...</option>
                        ${state.mondayActiveColumns.map(c => `<option value="${esc(c.id)}" ${row.column_id === c.id ? 'selected' : ''}>${esc(c.title)} (${esc(c.id)} · ${esc(c.type)})</option>`).join('')}
                        ${row.column_id && !knownColMap.has(row.column_id) ? `<option value="${esc(row.column_id)}" selected>${esc(row.column_id)}</option>` : ''}
                   </select>`
                : `<input type="text" class="form-input" list="dpfMondayColumnsList" aria-label="Monday column ID" style="padding:4px 8px;font-family:var(--font-mono);font-size:12px;" value="${esc(row.column_id || '')}" placeholder="column_id (e.g. email_mk1)" oninput="dpfUpdateMondayMapping(${idx}, 'column_id', this.value, false)" />`;
            return `
            <div class="dpf-ghl-tag-row" data-monday-col-row="${idx}">
                <select class="form-select" aria-label="Source field" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateMondayMapping(${idx}, 'source_field', this.value, true)">
                    ${buildMondaySourceOptions(row.source_field)}
                </select>
                ${isStatic
                    ? `<input type="text" class="form-input" aria-label="Static value" style="padding:4px 8px;font-size:12.5px;" value="${esc(row.static_value || '')}" placeholder="Static value (e.g. New Lead)" oninput="dpfUpdateMondayMapping(${idx}, 'static_value', this.value, false)" />`
                    : colPickerHtml}
                ${isStatic
                    ? colPickerHtml
                    : `<select class="form-select" aria-label="Monday column type" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateMondayMapping(${idx}, 'column_type', this.value, false)">
                        ${MONDAY_COLUMN_TYPES.map(([k, lbl]) => `<option value="${esc(k)}" ${ctype === k ? 'selected' : ''}>${esc(lbl)}</option>`).join('')}
                       </select>`}
                ${isStatic
                    ? `<select class="form-select" aria-label="Monday column type" style="min-height:30px;font-size:12.5px;" onchange="dpfUpdateMondayMapping(${idx}, 'column_type', this.value, false)">
                        ${MONDAY_COLUMN_TYPES.map(([k, lbl]) => `<option value="${esc(k)}" ${ctype === k ? 'selected' : ''}>${esc(lbl)}</option>`).join('')}
                       </select>`
                    : `<span style="font-size:11.5px;color:var(--ink-muted);font-family:var(--font-mono);white-space:nowrap;">&rarr; ${esc(row.column_id || 'column')}</span>`}
                <button type="button" class="dpf-mini-btn dpf-mini-btn-danger" title="Remove column mapping" onclick="dpfRemoveMondayMapping(${idx})">&times;</button>
            </div>`;
        }).join('');
    }

    window.dpfAddMondayMapping = function() {
        const usedFields = new Set(state.mondayMappings.map(r => r.source_field));
        const nextField = (state.fields.find(f => f.name && !usedFields.has(f.name)) || state.fields[0])?.name || '';
        state.mondayMappings.push({ source_field: nextField, column_id: '', column_type: 'auto', static_value: '' });
        syncMondayVisualToJson();
        dpfMarkDirty();
        renderMondayMappings();
    };

    window.dpfUpdateMondayMapping = function(idx, key, val, rerender) {
        if (!state.mondayMappings[idx]) return;
        state.mondayMappings[idx][key] = val;
        if (key === 'column_id' && state.mondayActiveColumns.length) {
            const matched = state.mondayActiveColumns.find(c => c.id === val);
            if (matched && matched.type) {
                const known = new Set(MONDAY_COLUMN_TYPES.map(([k]) => k));
                if (known.has(matched.type)) {
                    state.mondayMappings[idx].column_type = matched.type;
                }
            }
        }
        syncMondayVisualToJson();
        dpfMarkDirty();
        if (rerender) renderMondayMappings();
    };

    window.dpfRemoveMondayMapping = function(idx) {
        state.mondayMappings.splice(idx, 1);
        syncMondayVisualToJson();
        dpfMarkDirty();
        renderMondayMappings();
    };

    window.dpfOnMondayJsonInput = function() {
        state.mondayJsonDirty = true;
        dpfMarkDirty();
    };

    window.dpfApplyMondayJsonToVisual = function(silent) {
        const raw = (document.getElementById('form_monday_column_mappings')?.value || '').trim();
        if (!raw) {
            state.mondayMappings = [];
            syncMondayVisualToJson();
            renderMondayMappings();
            return true;
        }
        try {
            const parsed = JSON.parse(raw);
            if (!Array.isArray(parsed)) {
                showToast('Invalid Monday.com Column Mappings JSON: expected an array', true);
                return false;
            }
            state.mondayMappings = parsed.map(normalizeMondayMapping);
            syncMondayVisualToJson();
            renderMondayMappings();
            if (!silent) showToast('Synced Monday.com JSON to visual rows');
            return true;
        } catch (e) {
            showToast('Invalid Monday.com Column Mappings JSON: ' + e.message, true);
            return false;
        }
    };

    window.dpfSelectMondayBoard = function(boardId) {
        const inp = document.getElementById('form_monday_board_id');
        if (inp && boardId) {
            inp.value = boardId;
            dpfMarkDirty();
        }
        const found = state.mondayBoards.find(b => String(b.id) === String(boardId));
        if (found) {
            updateMondayBoardDatalists(found);
            const note = document.getElementById('dpfMondayStatusNote');
            if (note) {
                note.className = 'dpf-ghl-creds-note is-ready';
                note.textContent = `Board "${found.name}" loaded: ${found.groups.length} group(s), ${found.columns.length} writable column(s).`;
            }
        }
    };

    window.dpfLoadMondayBoards = async function() {
        const btn = document.getElementById('dpfLoadMondayBoardsBtn');
        const note = document.getElementById('dpfMondayStatusNote');
        if (btn) btn.disabled = true;
        if (note) {
            note.className = 'dpf-ghl-creds-note';
            note.textContent = 'Loading boards and columns from Monday.com...';
        }
        try {
            const apiVersion = (document.getElementById('form_monday_api_version')?.value || '').trim() || 'current';
            const res = await fetch('/wp-json/daypress/v1/integrations/monday/boards', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || ''
                },
                body: JSON.stringify({
                    form_id: state.formId > 0 ? state.formId : undefined,
                    api_version: apiVersion
                })
            });
            const data = await res.json().catch(() => ({}));
            if (res.ok && Array.isArray(data.boards)) {
                state.mondayBoards = data.boards;
                const picker = document.getElementById('dpfMondayBoardPicker');
                const currentBoardId = (document.getElementById('form_monday_board_id')?.value || '').trim();
                if (picker) {
                    picker.style.display = 'block';
                    picker.innerHTML = '<option value="">Choose a loaded board...</option>' +
                        data.boards.map(b => `<option value="${esc(b.id)}" ${String(b.id) === currentBoardId ? 'selected' : ''}>${esc(b.name)} (#${esc(b.id)})</option>`).join('');
                }
                const matched = data.boards.find(b => String(b.id) === currentBoardId) || data.boards[0];
                if (matched) {
                    if (!currentBoardId) {
                        const inp = document.getElementById('form_monday_board_id');
                        if (inp) inp.value = matched.id;
                        if (picker) picker.value = matched.id;
                        dpfMarkDirty();
                    }
                    updateMondayBoardDatalists(matched);
                }
                if (note) {
                    note.className = 'dpf-ghl-creds-note is-ready';
                    note.textContent = `Loaded ${data.boards.length} active board(s) from Monday.com.`;
                }
                showToast(`Loaded ${data.boards.length} Monday.com board(s)`);
            } else {
                const msg = data.message || data.error || 'Failed to load Monday.com boards';
                if (note) {
                    note.className = 'dpf-ghl-creds-note is-missing';
                    note.textContent = msg;
                }
                showToast(msg, true);
            }
        } catch (_) {
            showToast('Network error loading Monday.com boards', true);
        } finally {
            if (btn) btn.disabled = false;
        }
    };

    window.dpfLoadMondayBoardDetails = async function() {
        const boardId = (document.getElementById('form_monday_board_id')?.value || '').trim();
        if (!boardId) {
            return window.dpfLoadMondayBoards();
        }
        const btn = document.getElementById('dpfInspectMondayBoardBtn');
        const note = document.getElementById('dpfMondayStatusNote');
        if (btn) btn.disabled = true;
        try {
            const apiVersion = (document.getElementById('form_monday_api_version')?.value || '').trim() || 'current';
            const res = await fetch('/wp-json/daypress/v1/integrations/monday/boards', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    'X-WP-Nonce': (window.wpApiSettings && window.wpApiSettings.nonce) || ''
                },
                body: JSON.stringify({
                    form_id: state.formId > 0 ? state.formId : undefined,
                    board_id: boardId,
                    api_version: apiVersion
                })
            });
            const data = await res.json().catch(() => ({}));
            if (res.ok && Array.isArray(data.boards) && data.boards.length > 0) {
                const board = data.boards[0];
                updateMondayBoardDatalists(board);
                if (note) {
                    note.className = 'dpf-ghl-creds-note is-ready';
                    note.textContent = `Board "${board.name}" inspected: ${board.groups.length} group(s), ${board.columns.length} writable column(s).`;
                }
                showToast(`Loaded ${board.columns.length} columns for "${board.name}"`);
            } else {
                const msg = data.message || data.error || 'Board not found or inaccessible';
                if (note) {
                    note.className = 'dpf-ghl-creds-note is-missing';
                    note.textContent = msg;
                }
                showToast(msg, true);
            }
        } catch (_) {
            showToast('Network error inspecting Monday.com board', true);
        } finally {
            if (btn) btn.disabled = false;
        }
    };

    // ==================== EMBED & LINK TAB ====================
    function renderEmbedTab() {
        const fid = state.formId;
        const scEl = document.getElementById('dpfEmbedTabShortcode');
        const epEl = document.getElementById('dpfEmbedTabEndpoint');
        const notice = document.getElementById('dpfEmbedSaveNotice');
        const mcpPre = document.getElementById('dpfMcpAttachSnippet');
        const placesWrap = document.getElementById('dpfBuilderPlacementsList');
        const placesMeta = document.getElementById('dpfEmbedPlacementMeta');
        const tabCnt = document.getElementById('dpfTabPlacesCount');

        if (scEl) scEl.value = fid > 0 ? '[daypress_form id="' + fid + '"]' : 'Save form to generate shortcode';
        if (epEl) epEl.value = fid > 0 ? '/wp-json/daypress/v1/forms/' + fid + '/submit' : '/wp-json/daypress/v1/forms/{id}/submit';
        if (notice) notice.style.display = fid > 0 ? 'none' : 'block';
        if (mcpPre) {
            mcpPre.textContent = JSON.stringify({
                tool: 'daypress_attach_form',
                arguments: { form_id: fid > 0 ? fid : 1, post_id: 2, position: 'append' }
            }, null, 2);
        }
        if (tabCnt) tabCnt.textContent = String(state.placements.length);
        if (placesMeta) placesMeta.textContent = state.placements.length + (state.placements.length === 1 ? ' placement' : ' placements');
        if (placesWrap) {
            if (!state.placements.length) {
                placesWrap.innerHTML = '<div style="padding:14px;border:1px dashed var(--rule-strong);border-radius:3px;font-size:13px;color:var(--ink-muted);">Not linked to any page, post, or template yet. Use the panel above to link this form in one click.</div>';
            } else {
                placesWrap.innerHTML = state.placements.map(p => `
                    <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;padding:9px 12px;background:var(--paper-sunk);border:1px solid var(--rule);border-radius:3px;">
                        <div>
                            <strong style="font-size:13.5px;color:var(--ink);">${esc(p.title)}</strong>
                            <span class="dpf-meta-pill dpf-meta-pill-muted">${esc(p.target_type)}</span>
                            <span class="dpf-meta-pill dpf-meta-pill-blue">${esc(p.editor_mode)}</span>
                        </div>
                        <div style="display:flex;gap:10px;font-size:12.5px;">
                            <a href="${esc(p.edit_url)}" style="text-decoration:none;font-weight:500;">Open Editor</a>
                            ${p.view_url ? `<a href="${esc(p.view_url)}" target="_blank" rel="noopener" style="text-decoration:none;">View Live</a>` : ''}
                        </div>
                    </div>
                `).join('');
            }
        }
    }

    window.dpfAttachCurrentForm = async function(btn) {
        if (!state.formId) {
            const saved = await window.dpfSaveForm(true);
            if (!saved) return;
        }
        const postId = parseInt(document.getElementById('dpfBuilderAttachTarget')?.value || '0', 10);
        const position = document.getElementById('dpfBuilderAttachPos')?.value || 'append';
        const heading = document.getElementById('dpfBuilderAttachHeading')?.value.trim() || '';
        if (!postId) {
            showToast('Choose a page or post to link to', true);
            return;
        }
        const submitBtn = btn || document.getElementById('dpfBuilderAttachBtn');
        if (submitBtn) submitBtn.disabled = true;
        try {
            const res = await fetch('/d-admin/api/forms', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    action: 'attach_to_post',
                    id: state.formId,
                    post_id: postId,
                    position,
                    title: heading || undefined
                })
            });
            const data = await res.json().catch(() => ({}));
            if (res.ok && data.success) {
                if (data.placement && !state.placements.some(p => p.target_id === data.placement.target_id && p.target_type === data.placement.target_type)) {
                    state.placements.push(data.placement);
                }
                renderEmbedTab();
                showToast('Form linked to "' + (data.placement?.title || 'page') + '"');
            } else {
                showToast(data.error || 'Failed to link form', true);
            }
        } catch (_) {
            showToast('Network error while linking form', true);
        } finally {
            if (submitBtn) submitBtn.disabled = false;
        }
    };

    window.dpfCreatePageWithCurrentForm = async function(btn) {
        if (!state.formId) {
            const saved = await window.dpfSaveForm(true);
            if (!saved) return;
        }
        const pageTitle = document.getElementById('dpfBuilderNewPageTitle')?.value.trim() || '';
        const status = document.getElementById('dpfBuilderNewPageStatus')?.value || 'publish';
        if (!pageTitle) {
            showToast('Enter a page title first', true);
            return;
        }
        const submitBtn = btn || document.getElementById('dpfBuilderCreatePageBtn');
        if (submitBtn) submitBtn.disabled = true;
        try {
            const res = await fetch('/d-admin/api/forms', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    action: 'create_page_with_form',
                    id: state.formId,
                    title: pageTitle,
                    status
                })
            });
            const data = await res.json().catch(() => ({}));
            if (res.ok && data.success) {
                if (data.placement) {
                    state.placements.push(data.placement);
                    const sel = document.getElementById('dpfBuilderAttachTarget');
                    if (sel && data.post_id) {
                        const opt = document.createElement('option');
                        opt.value = String(data.post_id);
                        opt.textContent = '[page] ' + (data.placement.title || pageTitle) + ' (Blocks' + (status !== 'publish' ? ', ' + status : '') + ')';
                        sel.appendChild(opt);
                    }
                }
                renderEmbedTab();
                showToast('Created page "' + pageTitle + '" with this form embedded');
            } else {
                showToast(data.error || 'Failed to create page', true);
            }
        } catch (_) {
            showToast('Network error while creating page', true);
        } finally {
            if (submitBtn) submitBtn.disabled = false;
        }
    };

    // ==================== SCHEMA JSON MODAL ====================
    window.dpfOpenSchemaModal = function() {
        const ta = document.getElementById('dpfSchemaFieldsJson');
        if (ta) ta.value = JSON.stringify(state.fields, null, 2);
        document.getElementById('dpfSchemaModal')?.classList.add('is-open');
    };
    window.dpfCloseSchemaModal = function() {
        document.getElementById('dpfSchemaModal')?.classList.remove('is-open');
    };
    window.dpfApplySchemaModal = function() {
        const raw = document.getElementById('dpfSchemaFieldsJson')?.value || '[]';
        try {
            const parsed = JSON.parse(raw);
            if (!Array.isArray(parsed)) throw new Error('Expected a JSON array of fields');
            state.fields = parsed.map(normalizeField);
            state.selectedIdx = state.fields.length ? 0 : -1;
            dpfMarkDirty();
            renderStepBar();
            renderCanvas();
            renderInspector();
            renderMergeTagBars();
            renderCondRoutes();
            renderGhlEditors();
            renderMondayMappings();
            dpfCloseSchemaModal();
            showToast('Schema applied to builder');
        } catch (e) {
            showToast('Invalid JSON: ' + e.message, true);
        }
    };

    // ==================== SAVE & UTILITIES ====================
    window.dpfSyncSubmitPreview = function() {
        const el = document.getElementById('dpfCanvasSubmitPreview');
        if (el) el.textContent = document.getElementById('form_submit_label')?.value.trim() || 'Send Message';
    };

    window.dpfCopyText = async function(text) {
        try {
            await navigator.clipboard.writeText(text);
            showToast('Copied to clipboard');
        } catch (_) {
            window.prompt('Copy:', text);
        }
    };

    function parseJsonSafe(id, fallback, label, expectedKind) {
        const raw = (document.getElementById(id)?.value || '').trim();
        if (!raw) return fallback;
        try {
            const parsed = JSON.parse(raw);
            if ((expectedKind === 'object' || expectedKind === 'stringMap') && (!parsed || typeof parsed !== 'object' || Array.isArray(parsed))) {
                showToast('Invalid ' + label + ': expected a JSON object', true);
                return null;
            }
            if (expectedKind === 'stringMap') {
                for (const [k, v] of Object.entries(parsed)) {
                    if (typeof v !== 'string') {
                        showToast('Invalid ' + label + ': value for "' + k + '" must be a string', true);
                        return null;
                    }
                }
            }
            if ((expectedKind === 'array' || expectedKind === 'tagRuleArray') && !Array.isArray(parsed)) {
                showToast('Invalid ' + label + ': expected a JSON array', true);
                return null;
            }
            if (expectedKind === 'tagRuleArray') {
                const strFields = ['rule_type', 'source_page_slug', 'field_name', 'field_value', 'field_tag_prefix', 'tag'];
                for (let i = 0; i < parsed.length; i++) {
                    const item = parsed[i];
                    if (!item || typeof item !== 'object' || Array.isArray(item)) {
                        showToast('Invalid ' + label + ': item #' + (i + 1) + ' must be a JSON object', true);
                        return null;
                    }
                    for (const fk of strFields) {
                        if (Object.prototype.hasOwnProperty.call(item, fk) && item[fk] !== null && typeof item[fk] !== 'string') {
                            showToast('Invalid ' + label + ': item #' + (i + 1) + ' "' + fk + '" must be a string or null', true);
                            return null;
                        }
                    }
                }
            }
            return parsed;
        } catch (e) {
            showToast('Invalid ' + label + ': ' + e.message, true);
            return null;
        }
    }

    window.dpfSaveForm = async function(silentRedirect) {
        const title = (document.getElementById('dpfFormTitle')?.value || '').trim() || 'Untitled Form';
        if (state.ghlJsonDirty.standard || state.ghlJsonDirty.attribution || state.ghlJsonDirty.tagRules) {
            if (!window.dpfApplyGhlJsonToVisual(true, true)) return false;
        }
        syncGhlVisualToJson();
        if (state.mondayJsonDirty) {
            if (!window.dpfApplyMondayJsonToVisual(true)) return false;
        }
        syncMondayVisualToJson();
        const monday_column_mappings = serializeMondayMappings();
        const ghl_standard_field_map = parseJsonSafe('form_ghl_standard_map', {}, 'GHL Standard Field Map JSON', 'stringMap');
        if (ghl_standard_field_map === null) return false;
        const ghl_attribution_field_map = parseJsonSafe('form_ghl_attribution_map', {}, 'GHL Attribution Field Map JSON', 'stringMap');
        if (ghl_attribution_field_map === null) return false;
        const ghl_tag_rules = parseJsonSafe('form_ghl_tag_rules', [], 'GHL Tag Rules JSON', 'tagRuleArray');
        if (ghl_tag_rules === null) return false;

        const ghl_static_tags = (document.getElementById('form_ghl_static_tags')?.value || '')
            .split(',').map(s => s.trim()).filter(Boolean);
        const step_titles = trimTrailingEmpty(
            (document.getElementById('form_step_titles')?.value || '')
                .split(',').map(s => s.trim())
        );
        const clearCaptchaSecret = !!document.getElementById('form_clear_captcha_secret')?.checked;

        // Preserve any advanced/backend-only keys from baseSettings (e.g. ghl_base_url_override)
        const settings = Object.assign({}, state.baseSettings, {
            submit_label: (document.getElementById('form_submit_label')?.value || '').trim() || 'Send Message',
            success_message: (document.getElementById('form_success_msg')?.value || '').trim() || 'Thank you! Your submission has been received.',
            redirect_url: (document.getElementById('form_redirect_url')?.value || '').trim(),
            recipient_email: (document.getElementById('form_recipient_email')?.value || '').trim(),
            email_subject_template: (document.getElementById('form_email_subject')?.value || '').trim() || '[Daypress Form] New submission: {{form_title}}',
            webhook_url: (document.getElementById('form_webhook_url')?.value || '').trim(),
            step_titles,
            show_progress_bar: document.getElementById('form_show_progress_bar')?.checked !== false,
            enable_honeypot: document.getElementById('form_enable_honeypot')?.checked !== false,
            conditional_routes: state.condRoutes.filter(r => r.field && r.recipient_email),
            auto_responder_enabled: !!document.getElementById('form_auto_resp_enabled')?.checked,
            auto_responder_email_field: (document.getElementById('form_auto_resp_field')?.value || '').trim() || 'email',
            auto_responder_subject: (document.getElementById('form_auto_resp_subj')?.value || '').trim(),
            auto_responder_body: document.getElementById('form_auto_resp_body')?.value || '',
            min_submit_seconds: parseInt(document.getElementById('form_min_sec')?.value || '0', 10) || 0,
            rate_limit_per_minute: parseInt(document.getElementById('form_rate_limit')?.value || '15', 10) || 15,
            captcha_provider: document.getElementById('form_captcha_provider')?.value || 'none',
            captcha_site_key: (document.getElementById('form_captcha_site')?.value || '').trim(),
            captcha_secret_key: (document.getElementById('form_captcha_secret')?.value || '').trim(),
            redirect_mode: document.getElementById('form_redirect_mode')?.value || 'ajax',
            thankyou_guard_enabled: !!document.getElementById('form_thankyou_guard')?.checked,
            lead_scoring_enabled: !!document.getElementById('form_lead_scoring_enabled')?.checked,
            lead_score_formula: document.getElementById('form_lead_score_formula')?.value || 'sum_clamped_1_10',
            conversion_event_name: (document.getElementById('form_conversion_event_name')?.value || '').trim(),
            gtag_send_to: (document.getElementById('form_gtag_send_to')?.value || '').trim(),
            fbq_event_name: (document.getElementById('form_fbq_event_name')?.value || '').trim(),
            adflow_lead_label: (document.getElementById('form_adflow_lead_label')?.value || '').trim(),
            ghl_enabled: !!document.getElementById('form_ghl_enabled')?.checked,
            ghl_send_attribution_source: document.getElementById('form_ghl_send_attribution_source')?.checked !== false,
            ghl_dry_run: !!document.getElementById('form_ghl_dry_run')?.checked,
            ghl_api_version: (document.getElementById('form_ghl_api_version')?.value || '').trim() || '2021-07-28',
            ghl_static_tags,
            ghl_tag_rules,
            ghl_standard_field_map,
            ghl_attribution_field_map,
            ghl_note_template: document.getElementById('form_ghl_note_template')?.value || '',
            monday_enabled: !!document.getElementById('form_monday_enabled')?.checked,
            monday_dry_run: !!document.getElementById('form_monday_dry_run')?.checked,
            monday_board_id: (document.getElementById('form_monday_board_id')?.value || '').trim(),
            monday_group_id: (document.getElementById('form_monday_group_id')?.value || '').trim(),
            monday_item_name_template: (document.getElementById('form_monday_item_name_template')?.value || '').trim(),
            monday_api_version: (document.getElementById('form_monday_api_version')?.value || '').trim() || 'current',
            monday_create_labels_if_missing: document.getElementById('form_monday_create_labels')?.checked !== false,
            monday_column_mappings,
            monday_create_update_note: document.getElementById('form_monday_create_update_note')?.checked !== false,
            monday_update_template: document.getElementById('form_monday_update_template')?.value || ''
        });

        const btn = document.getElementById('dpfSaveBtn');
        if (btn) { btn.disabled = true; btn.textContent = 'Saving...'; }

        try {
            const res = await fetch('/d-admin/api/forms', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    action: 'save_form',
                    id: state.formId > 0 ? state.formId : undefined,
                    title,
                    fields: state.fields,
                    settings,
                    clear_captcha_secret: clearCaptchaSecret
                })
            });
            const data = await res.json().catch(() => ({}));
            if (res.ok && data.success) {
                const savedId = Number(data.form) || state.formId;
                const wasNew = state.formId <= 0 && savedId > 0;
                state.formId = savedId;
                state.baseSettings = Object.assign({}, settings, { captcha_secret_key: '' });
                const capInp = document.getElementById('form_captcha_secret');
                if (capInp) capInp.value = '';
                const clearCap = document.getElementById('form_clear_captcha_secret');
                if (clearCap) clearCap.checked = false;
                const idChip = document.getElementById('dpfFormIdChip');
                if (idChip) idChip.textContent = '#' + savedId;
                const entriesLink = document.getElementById('dpfEntriesLink');
                if (entriesLink) {
                    entriesLink.href = '/d-admin/forms/entries?form_id=' + savedId;
                    entriesLink.style.display = '';
                }
                clearDirty();
                renderEmbedTab();
                showToast('Form saved to SQLite (#' + savedId + ')');
                if (wasNew) {
                    window.history.replaceState({}, '', '/d-admin/forms/edit?id=' + savedId);
                }
                return true;
            } else {
                showToast(data.error || 'Failed to save form', true);
                return false;
            }
        } catch (err) {
            showToast('Network error while saving form', true);
            return false;
        } finally {
            if (btn) { btn.disabled = false; btn.textContent = 'Save Form'; }
        }
    };

    window.retryCrmJob = async function(jobId) {
        showToast('Retrying CRM sync job #' + jobId + '...');
        const res = await fetch('/wp-json/daypress/v1/integrations/ghl/retry/' + jobId, { method: 'POST' });
        const data = await res.json().catch(() => ({}));
        if (res.ok && data.success) {
            showToast('CRM sync job #' + jobId + ' dispatched (' + (data.status || 'updated') + ')');
            setTimeout(() => location.reload(), 450);
        } else {
            showToast(data.message || 'CRM retry failed', true);
        }
    };

    document.addEventListener('keydown', (e) => {
        if ((e.ctrlKey || e.metaKey) && (e.key === 's' || e.key === 'S')) {
            e.preventDefault();
            window.dpfSaveForm();
        }
    });

    document.addEventListener('DOMContentLoaded', () => {
        if (state.fields.length > 0) state.selectedIdx = 0;
        if (state.isDirty) dpfMarkDirty();
        renderStepBar();
        renderCanvas();
        renderInspector();
        renderEmbedTab();
        renderMergeTagBars();
        renderCondRoutes();
        renderGhlEditors();
        renderMondayMappings();
        window.dpfRenderAutoRespPreview();
    });
})();
</script>"###;

    format!(
        "<script>\n(function() {{\n    const INITIAL_FORM_ID = {edit_id};\n    const INITIAL_FIELDS = {initial_fields_json};\n    const INITIAL_SETTINGS = {initial_settings_json};\n    const INITIAL_PLACEMENTS = {initial_placements_json};\n{body}"
    )
}
