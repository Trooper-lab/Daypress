//! Canvas Studio chrome: full-screen workspace, floating docks, artboard and editing overlays.

pub const CSS: &str = r#"
:root {
    --cs-ink: #16171b;
    --cs-ink-2: #4a4d55;
    --cs-muted: #8a8e97;
    --cs-line: #e3e4e8;
    --cs-chrome: #ffffff;
    --cs-field: #f3f4f6;
    --cs-work: #1c1c1e;
    --cs-dock: rgba(98, 98, 102, 0.94);
    --cs-pop: #2e2e30;
    --cs-sel: #3d6dff;
    --cs-sel-soft: rgba(61, 109, 255, 0.16);
    --cs-guide: #ff2e88;
    --cs-ui: 13px/1.35 -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", system-ui, sans-serif;
}
* { box-sizing: border-box; }
html, body { margin: 0; height: 100%; overflow: hidden; background: var(--cs-work); color: var(--cs-ink); font: var(--cs-ui); }
button { font: inherit; color: inherit; }
svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; flex: none; }
:focus-visible { outline: 2px solid var(--cs-sel); outline-offset: 1px; }
[hidden] { display: none !important; }

/* Workspace: the page fills the window */
#cs-stage { position: fixed; inset: 0; overflow: auto; overscroll-behavior: contain; background: var(--cs-work); }
#cs-stage-inner {
    display: flex; flex-direction: column; align-items: center;
    min-width: 100%; width: max-content; min-height: 100%;
    padding: 0 0 132px;
}
#cs-stage-inner.is-framed { padding-top: 40px; }
#cs-device-label { height: 0; overflow: visible; align-self: stretch; text-align: center; color: rgba(255,255,255,0.5); font-size: 12px; font-variant-numeric: tabular-nums; transform: translateY(-26px); }
#cs-frame { position: relative; flex: none; }
#cs-stage-inner.is-framed #cs-frame { box-shadow: 0 0 0 1px rgba(255,255,255,0.08), 0 20px 60px rgba(0,0,0,0.45); }
#cs-board {
    position: absolute; left: 0; top: 0;
    transform-origin: 0 0;
    background: #fff;
    overflow: hidden;
    font-family: "Helvetica Neue", Helvetica, Arial, sans-serif;
    color: #16171b;
}
#cs-board.is-stacked { display: flex; flex-direction: column; align-items: flex-start; gap: 20px; padding: 20px; }
#cs-board > [data-id] { margin: 0; box-sizing: border-box; user-select: none; }
#cs-board > [data-id] img { display: block; }
#cs-board > [data-id]:not(.is-editing):hover { outline: 1px solid rgba(61, 109, 255, 0.6); outline-offset: 0; }
#cs-board > [data-id].is-hidden { opacity: 0.25; }
#cs-board > [data-id].is-editing { outline: 1px solid var(--cs-sel); user-select: text; cursor: text; }
#cs-board .cs-ph {
    display: grid; place-items: center; width: 100%; height: 100%;
    background: repeating-linear-gradient(45deg, #eceef2 0 10px, #e4e6eb 10px 20px);
    color: #7b808a; font: 500 13px/1.3 -apple-system, BlinkMacSystemFont, system-ui, sans-serif; text-align: center;
}
#cs-board .cs-ph svg { width: 28px; height: 28px; margin-bottom: 4px; }
#cs-board .cs-ph-wire { position: relative; background: #eceef1; }
#cs-board .cs-ph-wire svg { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; fill: none; stroke: #b9bdc6; stroke-width: 1; }
#cs-board .cs-ph-wire span { position: relative; padding: 3px 10px; border-radius: 12px; background: #eceef1; color: #8a8e97; font-size: 12px; }
#cs-board .cs-video { background: #16171b; color: #fff; }
#cs-board .cs-video .cs-ph { background: none; color: rgba(255,255,255,0.8); }
#cs-board.is-dropping { box-shadow: inset 0 0 0 2px var(--cs-sel); }

/* Grid overlay: a fine square grid that reads on light and dark pages alike */
#cs-grid { position: absolute; inset: 0; mix-blend-mode: difference; opacity: 0.32; }
#cs-grid[hidden] { display: none; }

#cs-ui { position: absolute; inset: 0; pointer-events: none; z-index: 5; }
#cs-sel .cs-box { position: absolute; border: 1px solid var(--cs-sel); transform-origin: 50% 50%; }
#cs-sel .cs-box.is-group { border-style: dashed; }
#cs-sel .cs-h {
    position: absolute; width: 9px; height: 9px; margin: -4.5px 0 0 -4.5px;
    background: #fff; border: 1px solid var(--cs-sel); border-radius: 2px; pointer-events: auto; touch-action: none;
}
#cs-sel .cs-h[data-h="nw"] { left: 0; top: 0; cursor: nwse-resize; }
#cs-sel .cs-h[data-h="n"] { left: 50%; top: 0; cursor: ns-resize; }
#cs-sel .cs-h[data-h="ne"] { left: 100%; top: 0; cursor: nesw-resize; }
#cs-sel .cs-h[data-h="e"] { left: 100%; top: 50%; cursor: ew-resize; }
#cs-sel .cs-h[data-h="se"] { left: 100%; top: 100%; cursor: nwse-resize; }
#cs-sel .cs-h[data-h="s"] { left: 50%; top: 100%; cursor: ns-resize; }
#cs-sel .cs-h[data-h="sw"] { left: 0; top: 100%; cursor: nesw-resize; }
#cs-sel .cs-h[data-h="w"] { left: 0; top: 50%; cursor: ew-resize; }
#cs-sel .cs-h[data-h="rot"] { left: 50%; top: -26px; border-radius: 50%; cursor: grab; }
#cs-sel .cs-h[data-h="rot"]::after { content: ""; position: absolute; left: 3px; top: 8px; width: 1px; height: 17px; background: var(--cs-sel); }
.cs-readout {
    position: absolute; left: 50%; top: calc(100% + 10px); transform: translateX(-50%);
    padding: 3px 7px; border-radius: 4px; background: var(--cs-guide); color: #fff;
    font: 500 11px/1.3 -apple-system, BlinkMacSystemFont, system-ui, sans-serif; font-variant-numeric: tabular-nums; white-space: nowrap;
}
#cs-guides i { position: absolute; background: var(--cs-guide); }
#cs-guides i.v { top: 0; bottom: 0; width: 1px; margin-left: -0.5px; }
#cs-guides i.h { left: 0; right: 0; height: 1px; margin-top: -0.5px; }
#cs-guides b {
    position: absolute; transform: translate(-50%, -50%); padding: 1px 5px; border-radius: 3px;
    background: var(--cs-guide); color: #fff; font: 500 10px/1.4 -apple-system, system-ui, sans-serif; font-variant-numeric: tabular-nums;
}
#cs-marquee { position: absolute; border: 1px solid var(--cs-sel); background: var(--cs-sel-soft); }

#cs-height {
    position: absolute; left: 50%; bottom: -12px; transform: translateX(-50%);
    display: flex; align-items: center; gap: 8px; height: 24px; padding: 0 8px; cursor: ns-resize; z-index: 6; touch-action: none;
}
#cs-height i { display: block; width: 40px; height: 6px; border-radius: 3px; background: #8d8d93; box-shadow: 0 0 0 2px var(--cs-work); }
#cs-height span { display: none; padding: 2px 6px; border-radius: 4px; background: var(--cs-guide); color: #fff; font-size: 11px; font-variant-numeric: tabular-nums; }
#cs-height:hover i, #cs-height.is-active i { background: var(--cs-sel); }
#cs-height:hover span, #cs-height.is-active span { display: block; }
#cs-stack-note { max-width: 420px; margin-top: 18px; text-align: center; color: rgba(255,255,255,0.7); line-height: 1.5; }
.cs-link { border: 0; background: none; padding: 0; color: var(--cs-sel); cursor: pointer; text-decoration: underline; text-underline-offset: 2px; }
#cs-stack-note .cs-link { color: #9db6ff; }
body.cs-busy, body.cs-busy * { cursor: grabbing !important; user-select: none !important; }
body.cs-ns, body.cs-ns * { cursor: ns-resize !important; user-select: none !important; }

/* Floating docks */
.cs-dockwrap { position: fixed; bottom: 16px; z-index: 30; display: flex; align-items: center; gap: 10px; }
.cs-left { left: 16px; }
.cs-right { right: 16px; }
.cs-dock {
    display: flex; align-items: center; gap: 2px; height: 56px; padding: 0 6px;
    background: var(--cs-dock); border-radius: 10px; color: #fff;
    box-shadow: 0 6px 24px rgba(0,0,0,0.28); backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px);
}
.cs-dk {
    display: grid; place-items: center; min-width: 44px; height: 44px; padding: 0; border: 0; border-radius: 8px;
    background: transparent; color: #fff; cursor: pointer; text-decoration: none;
}
.cs-dk svg { width: 26px; height: 26px; stroke-width: 1.6; }
.cs-dk:hover { background: rgba(255,255,255,0.12); }
.cs-dk[aria-pressed="true"], .cs-dk[aria-selected="true"] { background: rgba(255,255,255,0.2); }
.cs-dk:disabled { opacity: 0.35; cursor: default; background: transparent; }
.cs-devs { display: flex; gap: 2px; }
.cs-devs .cs-dk { min-width: 40px; }
.cs-dock-sep { width: 1px; height: 26px; margin: 0 4px; background: rgba(255,255,255,0.22); }
.cs-zoom { min-width: 52px; font-size: 13px; font-variant-numeric: tabular-nums; }
.cs-orb {
    display: grid; place-items: center; width: 56px; height: 56px; padding: 0; border: 0; border-radius: 50%;
    background: #f1f1f2; color: #1c1c1e; cursor: pointer; text-decoration: none;
    font: 500 22px/1 -apple-system, BlinkMacSystemFont, "Inter", system-ui, sans-serif; letter-spacing: -0.5px;
    box-shadow: 0 6px 24px rgba(0,0,0,0.28);
}
.cs-orb:hover { background: #fff; }
.cs-eye { background: var(--cs-dock); color: #fff; backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px); }
.cs-eye:hover { background: rgba(120,120,125,0.96); }
.cs-eye svg { width: 30px; height: 30px; stroke-width: 1.6; }
.cs-status { color: rgba(255,255,255,0.62); font-size: 12px; white-space: nowrap; padding: 4px 10px; border-radius: 12px; background: rgba(28,28,30,0.6); }
.cs-status.is-dirty::before { content: ""; display: inline-block; width: 6px; height: 6px; border-radius: 50%; background: #f5a623; margin-right: 6px; vertical-align: 1px; }
.cs-status.is-error { color: #ff9a8f; }

/* Cross-builder handoff banner & mixed notice */
#cs-handoff-banner.cs-handoff {
    position: fixed; inset: 0; z-index: 45; display: grid; place-items: center; padding: 24px;
    background: rgba(20, 20, 22, 0.82); backdrop-filter: blur(8px); -webkit-backdrop-filter: blur(8px);
}
.cs-ho-card {
    width: min(480px, 100%); padding: 28px; border-radius: 14px;
    background: #2e2e30; color: #f4f4f5; border: 1px solid #414145;
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55);
}
.cs-ho-badge {
    display: inline-block; padding: 3px 9px; border-radius: 999px; margin-bottom: 12px;
    background: rgba(61, 109, 255, 0.18); color: #9db6ff; font-size: 11.5px; font-weight: 600; letter-spacing: 0.02em;
}
.cs-ho-card h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; color: #fff; }
.cs-ho-card p { margin: 0 0 20px; color: #c3c3c8; font-size: 13.5px; line-height: 1.5; }
.cs-ho-actions { display: flex; flex-wrap: wrap; gap: 10px; margin-bottom: 16px; }
.cs-ho-btn {
    display: inline-flex; align-items: center; justify-content: center; height: 38px; padding: 0 16px;
    border-radius: 8px; border: 1px solid #525258; background: #3a3a3f; color: #f4f4f5;
    font-size: 13.5px; font-weight: 600; text-decoration: none; cursor: pointer;
}
.cs-ho-btn:hover { background: #47474d; border-color: #6a6a72; }
.cs-ho-btn.primary { border-color: transparent; background: #3d6dff; color: #fff; }
.cs-ho-btn.primary:hover { background: #2f5cf0; }
.cs-ho-link { color: #9db6ff; font-size: 12.5px; text-decoration: none; }
.cs-ho-link:hover { text-decoration: underline; }
.cs-mixed-notice {
    position: fixed; top: 14px; left: 50%; transform: translateX(-50%); z-index: 36;
    display: flex; align-items: center; gap: 10px; max-width: calc(100vw - 48px);
    padding: 8px 12px 8px 14px; border-radius: 999px;
    background: rgba(46, 46, 48, 0.96); color: #f4f4f5; border: 1px solid #4a4a50;
    box-shadow: 0 8px 28px rgba(0, 0, 0, 0.35); font-size: 12.5px;
}
.cs-mixed-notice a { color: #9db6ff; font-weight: 600; text-decoration: none; white-space: nowrap; }
.cs-mixed-notice a:hover { text-decoration: underline; }
.cs-mixed-close {
    display: grid; place-items: center; width: 22px; height: 22px; padding: 0; border: 0; border-radius: 50%;
    background: rgba(255, 255, 255, 0.1); color: #f4f4f5; cursor: pointer; font-size: 15px; line-height: 1;
}
.cs-mixed-close:hover { background: rgba(255, 255, 255, 0.2); }
"#;
