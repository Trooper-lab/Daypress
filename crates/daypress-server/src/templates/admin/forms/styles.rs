//! Scoped CSS for the Daypress Forms Overview, Visual Form Builder, and Entries Vault.
//! Follows Daypress Desk (WordPress-authentic Daylight & Ink tokens) and app-screen craft rules:
//! flat surfaces, 1px structural rules, tabular figures, zero gradients, zero decorative emoji.

pub const FORMS_STYLES: &str = r#"
<style>
    /* ==================== SHARED FORMS UTILITIES ==================== */
    .dpf-num {
        font-variant-numeric: tabular-nums;
        text-align: right;
    }

    .dpf-shortcode-btn {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 3px 8px;
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        font: 400 12px/1.4 var(--font-mono);
        color: var(--ink);
        cursor: pointer;
        white-space: nowrap;
        transition: border-color 0.12s, background-color 0.12s;
        max-width: 100%;
    }

    .dpf-shortcode-btn:hover {
        border-color: var(--press);
        background: var(--press-wash);
        color: var(--press);
    }

    .dpf-shortcode-btn svg {
        width: 13px;
        height: 13px;
        flex-shrink: 0;
        color: var(--ink-muted);
    }

    .dpf-shortcode-btn:hover svg {
        color: var(--press);
    }

    .dpf-placement-list {
        display: flex;
        flex-wrap: wrap;
        gap: 5px;
        align-items: center;
    }

    .dpf-placement-chip {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 2px 7px;
        border-radius: var(--radius-sm);
        border: 1px solid var(--rule);
        background: var(--paper-raised);
        color: var(--ink);
        font: 500 12px/1.35 var(--font-sans);
        text-decoration: none;
        max-width: 210px;
        transition: border-color 0.12s, background-color 0.12s;
    }

    .dpf-placement-chip:hover {
        border-color: var(--press);
        background: var(--press-wash);
        color: var(--press);
    }

    .dpf-placement-chip-kind {
        font: 500 11px/1 var(--font-sans);
        color: var(--ink-muted);
        flex-shrink: 0;
    }

    .dpf-placement-chip-title {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .dpf-link-inline-btn {
        background: transparent;
        border: 1px dashed var(--rule-strong);
        border-radius: var(--radius-sm);
        padding: 2px 8px;
        font: 500 12px/1.35 var(--font-sans);
        color: var(--press);
        cursor: pointer;
    }

    .dpf-link-inline-btn:hover {
        background: var(--press-wash);
        border-color: var(--press);
    }

    .dpf-meta-pill-row {
        display: flex;
        flex-wrap: wrap;
        gap: 5px;
        margin-top: 4px;
    }

    .dpf-meta-pill-row .dpf-meta-pill {
        margin-left: 0;
    }

    .dpf-meta-pill {
        display: inline-flex;
        align-items: center;
        padding: 1px 6px;
        border-radius: var(--radius-sm);
        font: 500 11.5px/1.4 var(--font-sans);
        margin-left: 6px;
        vertical-align: middle;
    }

    .dpf-meta-pill-blue {
        background: var(--press-wash);
        color: var(--press);
    }

    .dpf-meta-pill-green {
        background: var(--moss-wash);
        color: var(--moss);
    }

    .dpf-meta-pill-amber {
        background: var(--ochre-wash);
        color: var(--ochre);
    }

    .dpf-meta-pill-danger {
        background: #fef2f2;
        color: var(--danger);
    }

    .dpf-meta-pill-muted {
        background: var(--paper-sunk);
        color: var(--ink-muted);
        border: 1px solid var(--rule);
    }

    /* ==================== STARTER STRIP (EMPTY STATE) ==================== */
    .dpf-empty-shell {
        background: var(--paper-raised);
        border: 1px solid var(--rule-strong);
        padding: 28px 24px;
        margin-top: 12px;
    }

    .dpf-empty-head {
        display: flex;
        justify-content: space-between;
        align-items: flex-start;
        gap: 16px;
        flex-wrap: wrap;
        margin-bottom: 18px;
    }

    .dpf-empty-head h2 {
        font: 600 16px/1.35 var(--font-sans);
        color: var(--ink);
        margin: 0 0 4px 0;
    }

    .dpf-empty-head p {
        font: 400 13.5px/1.5 var(--font-sans);
        color: var(--ink-muted);
        margin: 0;
    }

    .dpf-starter-grid {
        display: grid;
        grid-template-columns: repeat(4, minmax(0, 1fr));
        gap: 12px;
    }

    .dpf-starter-card {
        display: flex;
        flex-direction: column;
        justify-content: space-between;
        gap: 12px;
        padding: 16px;
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-md);
        text-align: left;
        cursor: pointer;
        text-decoration: none;
        color: var(--ink);
        transition: border-color 0.12s, background-color 0.12s;
    }

    .dpf-starter-card:hover {
        border-color: var(--oxide);
        background: var(--paper-raised);
    }

    .dpf-starter-card strong {
        display: block;
        font: 600 14px/1.35 var(--font-sans);
        color: var(--ink);
        margin-bottom: 4px;
    }

    .dpf-starter-card span {
        font: 400 12.5px/1.45 var(--font-sans);
        color: var(--ink-muted);
    }

    .dpf-starter-card-foot {
        font: 500 12px/1 var(--font-sans);
        color: var(--oxide);
    }

    /* ==================== MODAL DIALOG (EMBED & LINK / SCHEMA JSON) ==================== */
    .dpf-modal-backdrop {
        display: none;
        position: fixed;
        inset: 0;
        background: rgba(29, 35, 39, 0.56);
        z-index: 100020;
        align-items: center;
        justify-content: center;
        padding: 20px;
    }

    .dpf-modal-backdrop.is-open {
        display: flex;
    }

    .dpf-modal {
        width: min(680px, 100%);
        max-height: 88vh;
        display: flex;
        flex-direction: column;
        background: var(--paper-raised);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius-md);
        box-shadow: 0 18px 44px rgba(0, 0, 0, 0.22);
        overflow: hidden;
    }

    .dpf-modal-wide {
        width: min(880px, 100%);
    }

    .dpf-modal-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 12px;
        padding: 14px 18px;
        border-bottom: 1px solid var(--rule);
        background: var(--paper-sunk);
    }

    .dpf-modal-header h2 {
        margin: 0;
        font: 600 15px/1.35 var(--font-sans);
        color: var(--ink);
    }

    .dpf-modal-close {
        width: 28px;
        height: 28px;
        border: 1px solid transparent;
        border-radius: var(--radius-sm);
        background: transparent;
        color: var(--ink-muted);
        font-size: 18px;
        line-height: 1;
        cursor: pointer;
    }

    .dpf-modal-close:hover {
        color: var(--ink);
        background: var(--paper-raised);
        border-color: var(--rule);
    }

    .dpf-modal-body {
        padding: 18px;
        overflow-y: auto;
        display: flex;
        flex-direction: column;
        gap: 18px;
    }

    .dpf-modal-footer {
        display: flex;
        justify-content: flex-end;
        gap: 8px;
        padding: 12px 18px;
        border-top: 1px solid var(--rule);
        background: var(--paper-sunk);
    }

    .dpf-joined-input {
        display: flex;
        align-items: stretch;
    }

    .dpf-joined-input input {
        border-top-right-radius: 0 !important;
        border-bottom-right-radius: 0 !important;
        border-right: 0 !important;
        font-family: var(--font-mono) !important;
        font-size: 12.5px !important;
    }

    .dpf-joined-input button {
        border-top-left-radius: 0;
        border-bottom-left-radius: 0;
        white-space: nowrap;
    }

    /* ==================== FORM BUILDER STUDIO ==================== */
    .dpf-studio-wrap {
        margin: 0 -20px -32px;
        display: flex;
        flex-direction: column;
        min-height: calc(100vh - var(--topbar-h) - 52px);
    }

    .dpf-studio-topbar {
        position: sticky;
        top: var(--topbar-h);
        z-index: 40;
        background: var(--paper-raised);
        border-bottom: 1px solid var(--rule-strong);
        padding: 0 20px;
    }

    .dpf-studio-topbar-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 10px 0 8px;
        flex-wrap: wrap;
    }

    .dpf-studio-title-group {
        display: flex;
        align-items: center;
        gap: 10px;
        min-width: 0;
        flex: 1 1 320px;
    }

    .dpf-back-link {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 5px 9px;
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        background: var(--paper-sunk);
        color: var(--ink);
        font: 500 12.5px/1.2 var(--font-sans);
        text-decoration: none;
        white-space: nowrap;
    }

    .dpf-back-link:hover {
        border-color: var(--rule-strong);
        background: var(--paper);
    }

    .dpf-title-inline {
        flex: 1 1 200px;
        max-width: 380px;
        font: 600 16px/1.3 var(--font-sans) !important;
        padding: 5px 10px !important;
        border: 1px solid transparent !important;
        background: transparent !important;
        border-radius: var(--radius-sm) !important;
    }

    .dpf-title-inline:hover {
        border-color: var(--rule) !important;
        background: var(--paper-sunk) !important;
    }

    .dpf-title-inline:focus {
        border-color: var(--focus) !important;
        background: var(--paper-raised) !important;
    }

    .dpf-id-chip {
        font: 500 12px/1 var(--font-mono);
        color: var(--ink-muted);
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        padding: 4px 7px;
        white-space: nowrap;
    }

    .dpf-dirty-state {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        font: 500 12px/1 var(--font-sans);
        color: var(--ink-muted);
        white-space: nowrap;
    }

    .dpf-dirty-dot {
        width: 7px;
        height: 7px;
        border-radius: 999px;
        background: var(--moss);
    }

    .dpf-dirty-state.is-dirty .dpf-dirty-dot {
        background: var(--ochre);
    }

    .dpf-studio-actions {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
    }

    .dpf-studio-tabs {
        display: flex;
        align-items: center;
        gap: 20px;
        border-top: 1px solid var(--rule);
        overflow-x: auto;
    }

    .dpf-studio-tab {
        position: relative;
        background: transparent;
        border: 0;
        padding: 10px 2px;
        font: 500 13.5px/1.3 var(--font-sans);
        color: var(--ink-muted);
        cursor: pointer;
        white-space: nowrap;
        transition: color 0.12s;
    }

    .dpf-studio-tab:hover {
        color: var(--ink);
    }

    .dpf-studio-tab.is-active {
        color: var(--ink);
        font-weight: 600;
    }

    .dpf-studio-tab.is-active::after {
        content: "";
        position: absolute;
        left: 0;
        right: 0;
        bottom: 0;
        height: 2px;
        background: var(--oxide);
    }

    .dpf-tab-count {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        margin-left: 5px;
        padding: 1px 6px;
        border-radius: var(--radius-pill);
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        font: 500 11px/1.3 var(--font-sans);
        color: var(--ink-muted);
        font-variant-numeric: tabular-nums;
    }

    .dpf-tab-panel {
        display: none;
        flex: 1;
    }

    .dpf-tab-panel.is-active {
        display: block;
    }

    /* ==================== 3-PANE VISUAL BUILDER WORKSPACE ==================== */
    .dpf-builder-grid {
        display: grid;
        grid-template-columns: 248px minmax(0, 1fr) 336px;
        min-height: calc(100vh - var(--topbar-h) - 146px);
        align-items: stretch;
    }

    .dpf-palette-pane {
        background: var(--paper-raised);
        border-right: 1px solid var(--rule-strong);
        padding: 14px 12px 24px;
        display: flex;
        flex-direction: column;
        gap: 16px;
    }

    .dpf-palette-group-title {
        font: 600 12px/1.3 var(--font-sans);
        color: var(--ink-muted);
        margin: 0 0 8px 2px;
    }

    .dpf-palette-grid {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 6px;
    }

    .dpf-palette-btn {
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 7px 7px;
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        font: 500 11.5px/1.25 var(--font-sans);
        color: var(--ink);
        cursor: pointer;
        text-align: left;
        white-space: nowrap;
        transition: border-color 0.12s, background-color 0.12s;
    }

    .dpf-palette-btn:hover {
        border-color: var(--oxide);
        background: var(--oxide-wash);
        color: var(--ink);
    }

    .dpf-palette-btn svg {
        width: 14px;
        height: 14px;
        flex-shrink: 0;
        color: var(--ink-muted);
    }

    .dpf-palette-btn:hover svg {
        color: var(--oxide);
    }

    .dpf-preset-list {
        display: flex;
        flex-direction: column;
        gap: 6px;
    }

    .dpf-preset-btn {
        display: flex;
        justify-content: space-between;
        align-items: center;
        width: 100%;
        padding: 7px 9px;
        background: var(--paper-raised);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        font: 500 12px/1.3 var(--font-sans);
        color: var(--ink);
        cursor: pointer;
        text-align: left;
    }

    .dpf-preset-btn:hover {
        border-color: var(--press);
        background: var(--press-wash);
        color: var(--press);
    }

    /* Center Canvas */
    .dpf-canvas-pane {
        background: var(--paper);
        padding: 18px 24px 36px;
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 14px;
        min-width: 0;
    }

    .dpf-step-bar {
        width: 100%;
        max-width: 780px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        flex-wrap: wrap;
        background: var(--paper-raised);
        border: 1px solid var(--rule-strong);
        padding: 8px 12px;
    }

    .dpf-step-pills {
        display: flex;
        align-items: center;
        gap: 6px;
        flex-wrap: wrap;
    }

    .dpf-step-pill {
        padding: 4px 10px;
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        background: var(--paper-sunk);
        color: var(--ink-muted);
        font: 500 12.5px/1.3 var(--font-sans);
        cursor: pointer;
    }

    .dpf-step-pill:hover {
        color: var(--ink);
        border-color: var(--rule-strong);
    }

    .dpf-step-pill.is-active {
        background: var(--ink);
        border-color: var(--ink);
        color: var(--paper-raised);
    }

    .dpf-canvas-sheet {
        width: 100%;
        max-width: 780px;
        background: var(--paper-raised);
        border: 1px solid var(--rule-strong);
        padding: 22px 24px 24px;
    }

    .dpf-canvas-sheet-head {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 12px;
        padding-bottom: 14px;
        margin-bottom: 16px;
        border-bottom: 1px solid var(--rule);
        flex-wrap: wrap;
    }

    .dpf-canvas-grid {
        display: grid;
        grid-template-columns: repeat(12, minmax(0, 1fr));
        gap: 12px;
    }

    .dpf-col-full { grid-column: span 12; }
    .dpf-col-half { grid-column: span 6; }
    .dpf-col-third { grid-column: span 4; }
    .dpf-col-two_thirds { grid-column: span 8; }

    .dpf-field-card {
        position: relative;
        background: var(--paper-raised);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        padding: 12px 14px;
        cursor: pointer;
        transition: border-color 0.12s, background-color 0.12s;
    }

    .dpf-field-card:hover {
        border-color: var(--rule-strong);
        background: var(--paper-sunk);
    }

    .dpf-field-card.is-selected {
        border-color: var(--press);
        box-shadow: inset 0 0 0 1px var(--press);
        background: var(--press-wash);
    }

    .dpf-field-card.is-drag-over {
        border-top: 3px solid var(--oxide);
    }

    .dpf-field-card-top {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 8px;
        margin-bottom: 7px;
    }

    .dpf-field-label-line {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
        flex-wrap: wrap;
    }

    .dpf-drag-handle {
        color: var(--ink-muted);
        cursor: grab;
        display: inline-flex;
        align-items: center;
    }

    .dpf-field-label-txt {
        font: 600 13.5px/1.3 var(--font-sans);
        color: var(--ink);
    }

    .dpf-req-star {
        color: var(--danger);
        font-weight: 700;
    }

    .dpf-field-toolbar {
        display: inline-flex;
        align-items: center;
        gap: 3px;
        opacity: 0.25;
        transition: opacity 0.12s;
    }

    .dpf-field-card:hover .dpf-field-toolbar,
    .dpf-field-card.is-selected .dpf-field-toolbar {
        opacity: 1;
    }

    .dpf-mini-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        min-width: 24px;
        height: 24px;
        padding: 0 5px;
        background: var(--paper-raised);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius-sm);
        color: var(--ink);
        font: 500 11.5px/1 var(--font-sans);
        cursor: pointer;
    }

    .dpf-mini-btn:hover {
        border-color: var(--press);
        color: var(--press);
    }

    .dpf-mini-btn-danger:hover {
        border-color: var(--danger);
        color: var(--danger);
    }

    .dpf-mock-input {
        width: 100%;
        min-height: 34px;
        padding: 6px 10px;
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius-sm);
        background: var(--paper-raised);
        color: var(--ink-muted);
        font: 400 13px/1.4 var(--font-sans);
        pointer-events: none;
    }

    .dpf-mock-textarea {
        min-height: 62px;
    }

    .dpf-mock-choices {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
        padding-top: 2px;
    }

    .dpf-mock-choice {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 4px 9px;
        background: var(--paper-raised);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        font: 400 12.5px/1.3 var(--font-sans);
        color: var(--ink);
    }

    .dpf-field-badges {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        margin-top: 8px;
    }

    .dpf-field-chip {
        font: 500 11px/1.3 var(--font-mono);
        padding: 1px 6px;
        border-radius: var(--radius-sm);
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        color: var(--ink-muted);
    }

    .dpf-field-chip-cond {
        background: var(--ochre-wash);
        border-color: transparent;
        color: var(--ochre);
        font-family: var(--font-sans);
    }

    .dpf-field-chip-crm {
        background: var(--moss-wash);
        border-color: transparent;
        color: var(--moss);
        font-family: var(--font-mono);
    }

    .dpf-canvas-empty {
        grid-column: span 12;
        border: 1px dashed var(--rule-strong);
        border-radius: var(--radius-sm);
        padding: 36px 20px;
        text-align: center;
        background: var(--paper-sunk);
        color: var(--ink-muted);
    }

    .dpf-canvas-footer {
        margin-top: 18px;
        padding-top: 16px;
        border-top: 1px solid var(--rule);
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 12px;
        flex-wrap: wrap;
    }

    /* Right Inspector */
    .dpf-inspector-pane {
        background: var(--paper-raised);
        border-left: 1px solid var(--rule-strong);
        padding: 14px 16px 28px;
        display: flex;
        flex-direction: column;
        gap: 14px;
        min-width: 0;
    }

    .dpf-inspector-head {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding-bottom: 10px;
        border-bottom: 1px solid var(--rule);
    }

    .dpf-inspector-head h3 {
        margin: 0;
        font: 600 14px/1.3 var(--font-sans);
        color: var(--ink);
    }

    .dpf-insp-section {
        border-top: 1px solid var(--rule);
        padding-top: 12px;
        display: flex;
        flex-direction: column;
        gap: 10px;
    }

    .dpf-insp-section:first-of-type {
        border-top: 0;
        padding-top: 0;
    }

    .dpf-insp-section-title {
        font: 600 12px/1.3 var(--font-sans);
        color: var(--ink-muted);
    }

    .dpf-insp-row-2 {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 8px;
    }

    .dpf-insp-field label {
        display: block;
        font: 500 12px/1.35 var(--font-sans);
        color: var(--ink);
        margin-bottom: 4px;
    }

    .dpf-width-seg {
        display: grid;
        grid-template-columns: repeat(4, 1fr);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius-sm);
        overflow: hidden;
    }

    .dpf-width-seg button {
        border: 0;
        border-right: 1px solid var(--rule);
        background: var(--paper-raised);
        padding: 5px 4px;
        font: 500 12px/1.2 var(--font-sans);
        color: var(--ink-muted);
        cursor: pointer;
    }

    .dpf-width-seg button:last-child {
        border-right: 0;
    }

    .dpf-width-seg button.is-active {
        background: var(--ink);
        color: var(--paper-raised);
    }

    .dpf-option-row {
        display: grid;
        grid-template-columns: 1fr 56px 26px;
        gap: 6px;
        align-items: center;
    }

    /* ==================== SETTINGS / EMBED / NOTIFICATIONS / INTEGRATIONS PANELS ==================== */
    .dpf-panel-container {
        max-width: 1120px;
        margin: 0 auto;
        padding: 20px 24px 40px;
        display: flex;
        flex-direction: column;
        gap: 18px;
    }

    .dpf-settings-grid {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 18px;
        align-items: start;
    }

    .dpf-merge-bar {
        display: flex;
        flex-wrap: wrap;
        gap: 5px;
        margin-top: 6px;
    }

    .dpf-merge-chip {
        padding: 2px 7px;
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
        font: 400 11.5px/1.35 var(--font-mono);
        color: var(--press);
        cursor: pointer;
    }

    .dpf-merge-chip:hover {
        background: var(--press-wash);
        border-color: var(--press);
    }

    .dpf-route-row {
        display: grid;
        grid-template-columns: 1fr 110px 1fr 1.3fr 30px;
        gap: 8px;
        align-items: center;
        padding: 8px;
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
    }

    /* ==================== GOHIGHLEVEL CRM VISUAL CONNECTION & MAPPING ==================== */
    .dpf-ghl-creds-bar {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 12px;
        flex-wrap: wrap;
        padding: 10px 12px;
        margin-bottom: 14px;
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
    }

    .dpf-ghl-creds-items {
        display: flex;
        flex-wrap: wrap;
        gap: 10px 16px;
        align-items: center;
    }

    .dpf-ghl-cred-item {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        font: 500 12px/1.3 var(--font-sans);
        color: var(--ink);
    }

    .dpf-ghl-cred-item code {
        font-family: var(--font-mono);
        font-size: 11px;
        color: var(--ink-muted);
    }

    .dpf-ghl-creds-note {
        width: 100%;
        font: 400 11.5px/1.4 var(--font-sans);
        color: var(--ink-muted);
        padding-top: 6px;
        border-top: 1px solid var(--rule);
    }

    .dpf-ghl-creds-note.is-ready {
        color: var(--moss);
    }

    .dpf-ghl-creds-note.is-missing {
        color: var(--ochre);
    }

    .dpf-two-col-grid {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 10px;
    }

    .dpf-ghl-meta-row {
        display: grid;
        grid-template-columns: 140px minmax(0, 1fr);
        gap: 10px;
    }

    .dpf-ghl-maps-grid {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 18px;
        align-items: start;
    }

    .dpf-ghl-section-head {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 10px;
        margin-bottom: 6px;
    }

    .dpf-ghl-section-head h3 {
        margin: 0;
        font: 600 13.5px/1.35 var(--font-sans);
        color: var(--ink);
    }

    .dpf-ghl-rows-list {
        display: flex;
        flex-direction: column;
        gap: 8px;
    }

    .dpf-ghl-map-row {
        display: grid;
        grid-template-columns: minmax(0, 1fr) 16px minmax(0, 1fr) 28px;
        gap: 6px;
        align-items: center;
        padding: 7px 8px;
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
    }

    .dpf-ghl-map-row.is-duplicate {
        border-color: var(--ochre);
        background: var(--ochre-wash);
    }

    .dpf-ghl-dup-warn {
        font: 500 12px/1.4 var(--font-sans);
        color: var(--ochre);
        padding: 6px 9px;
        background: var(--ochre-wash);
        border: 1px solid var(--ochre);
        border-radius: var(--radius-sm);
    }

    .dpf-ghl-map-arrow {
        text-align: center;
        color: var(--ink-muted);
        font: 500 12px/1 var(--font-mono);
        user-select: none;
    }

    .dpf-ghl-tag-row {
        display: grid;
        grid-template-columns: 185px minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1fr) 28px;
        gap: 8px;
        align-items: center;
        padding: 8px;
        background: var(--paper-sunk);
        border: 1px solid var(--rule);
        border-radius: var(--radius-sm);
    }

    .dpf-ghl-tag-hint {
        grid-column: span 2;
        font: 400 12px/1.35 var(--font-sans);
        color: var(--ink-muted);
        padding: 4px 6px;
    }

    .dpf-ghl-tag-span-2 {
        grid-column: span 2;
    }

    .dpf-ghl-empty {
        padding: 11px 12px;
        border: 1px dashed var(--rule-strong);
        border-radius: var(--radius-sm);
        font: 400 12.5px/1.45 var(--font-sans);
        color: var(--ink-muted);
    }

    .dpf-ghl-json-grid {
        display: grid;
        grid-template-columns: repeat(3, minmax(0, 1fr));
        gap: 12px;
        margin-top: 10px;
    }

    .dpf-preview-banner {
        width: 100%;
        max-width: 780px;
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 12px;
        padding: 10px 14px;
        background: var(--press-wash);
        border: 1px solid var(--press);
        color: var(--press);
        font: 500 13px/1.4 var(--font-sans);
    }

    .dpf-preview-progress {
        height: 6px;
        background: var(--paper-sunk);
        border-radius: var(--radius-pill);
        overflow: hidden;
        margin-bottom: 14px;
    }

    .dpf-preview-progress-bar {
        height: 100%;
        background: var(--oxide);
        transition: width 0.2s ease;
    }

    /* ==================== RESPONSIVE BREAKPOINTS ==================== */
    @media (max-width: 1180px) {
        .dpf-builder-grid {
            grid-template-columns: 210px minmax(0, 1fr);
        }
        .dpf-inspector-pane {
            grid-column: 1 / -1;
            border-left: 0;
            border-top: 1px solid var(--rule-strong);
        }
        .dpf-starter-grid {
            grid-template-columns: repeat(2, minmax(0, 1fr));
        }
        .dpf-ghl-maps-grid,
        .dpf-ghl-json-grid {
            grid-template-columns: 1fr;
        }
    }

    @media (max-width: 820px) {
        .dpf-builder-grid {
            grid-template-columns: 1fr;
        }
        .dpf-canvas-pane {
            order: 1;
            padding: 14px 14px 24px;
        }
        .dpf-palette-pane {
            order: 2;
            border-right: 0;
            border-top: 1px solid var(--rule-strong);
            border-bottom: 0;
        }
        .dpf-inspector-pane {
            order: 3;
        }
        .dpf-settings-grid {
            grid-template-columns: 1fr;
        }
        .dpf-col-half,
        .dpf-col-third,
        .dpf-col-two_thirds {
            grid-column: span 12;
        }
        .dpf-route-row,
        .dpf-ghl-meta-row,
        .dpf-ghl-map-row,
        .dpf-ghl-tag-row,
        .dpf-ghl-maps-grid,
        .dpf-ghl-json-grid {
            grid-template-columns: 1fr;
        }
        .dpf-ghl-map-row .dpf-mini-btn,
        .dpf-ghl-tag-row .dpf-mini-btn,
        .dpf-route-row .dpf-mini-btn {
            justify-self: end;
            padding: 0 10px;
        }
        .dpf-ghl-map-arrow {
            display: none;
        }
        .dpf-ghl-tag-hint,
        .dpf-ghl-tag-span-2 {
            grid-column: span 1;
        }
        .dpf-starter-grid {
            grid-template-columns: 1fr;
        }
        .dpf-studio-wrap {
            margin: 0 -16px -40px;
        }
    }

    @media (max-width: 640px) {
        .dpf-two-col-grid {
            grid-template-columns: 1fr;
        }
    }
</style>
"#;
