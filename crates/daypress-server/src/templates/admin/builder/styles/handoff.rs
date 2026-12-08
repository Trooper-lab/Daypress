//! Cross-builder handoff banner and mode badge styles (`styles/handoff.rs`).

pub const CSS_HANDOFF: &str = r#"
/* -------------------------------------------------------------
   CROSS-BUILDER HANDOFF BANNER (CANVAS STUDIO OWNED PAGES)
   ------------------------------------------------------------- */
.daystudio-handoff-banner {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    box-sizing: border-box;
    padding: 48px 24px;
    min-height: calc(100vh - 96px);
    background: var(--day-chassis-subtle, #0a0b0c);
    color: var(--day-ink, #efe9de);
}

.daystudio-handoff-banner .handoff-card {
    width: 100%;
    max-width: 520px;
    background: var(--day-surface, #1a1c1f);
    border: 1px solid var(--day-rule, #393836);
    border-radius: var(--day-radius-md, 4px);
    padding: 28px 26px;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.45);
    display: flex;
    flex-direction: column;
    gap: 12px;
    text-align: left;
}

.daystudio-handoff-banner .handoff-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    padding: 3px 8px;
    border-radius: 3px;
    font-family: var(--day-font-mono, monospace);
    font-size: 10.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    background: var(--day-violet-tint, rgba(194, 201, 255, 0.15));
    color: var(--day-violet, #c2c9ff);
    border: 1px solid rgba(194, 201, 255, 0.28);
}

.daystudio-handoff-banner .handoff-title {
    font-size: 18px;
    font-weight: 600;
    color: var(--day-ink-bright, #fbf8f2);
    margin: 0;
}

.daystudio-handoff-banner .handoff-desc {
    font-size: 12.5px;
    line-height: 1.55;
    color: var(--day-muted, #a7a297);
    margin: 0;
}

.daystudio-handoff-banner .handoff-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 8px;
}

.daystudio-handoff-banner .handoff-btn-primary,
.daystudio-handoff-banner .handoff-btn-secondary {
    text-decoration: none;
    height: 32px;
    padding: 0 14px;
    font-size: 12px;
}

.template-type-badge.mode-canvas {
    background: rgba(232, 116, 74, 0.16);
    color: var(--day-oxide, #e8744a);
}

.template-type-badge.mode-flow {
    background: var(--day-violet-tint, rgba(194, 201, 255, 0.15));
    color: var(--day-violet, #c2c9ff);
}
"#;
