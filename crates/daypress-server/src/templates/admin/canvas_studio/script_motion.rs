//! Canvas Studio motion: how an element scrolls (fixed or sticky), its entrance animation and
//! parallax, and the page transition.
//!
//! Everything is stored as `data-cs-*` entries in the element's `styles.data_attributes`, which
//! `daypress-ast` `render/canvas.rs` reads on the live page; the page transition is
//! `canvas.data.transition`.

pub const JS_MOTION: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$, esc = CS.esc;

/** A `data-cs-*` value of `n`, or null. */
CS.da = (n, k) => { const a = n.styles && n.styles.data_attributes; return a && CS.isSet(a["data-cs-" + k]) ? String(a["data-cs-" + k]) : null; };
CS.setDa = (n, k, v) => {
    const a = n.styles.data_attributes = n.styles.data_attributes || {};
    if (v === null || v === undefined || v === "") delete a["data-cs-" + k]; else a["data-cs-" + k] = String(v);
    if (!Object.keys(a).length) delete n.styles.data_attributes;
};

const EFFECTS = [["", "None"], ["fade", "Fade in"], ["up", "Slide up"], ["down", "Slide down"], ["left", "Slide in from the left"], ["right", "Slide in from the right"],
    ["zoom-in", "Zoom in"], ["zoom-out", "Zoom out"], ["blur", "Unblur"], ["spin", "Spin in"]];
const PINS = [["", "Scrolls with the page"], ["fixed-top", "Fixed on screen"], ["fixed-bottom", "Fixed to the bottom of the screen"], ["sticky", "Sticky: stops at the top"]];

CS.motionSections = (n) => {
    const { fld, sel, sec, lab } = CS.ui;
    const pin = CS.da(n, "pin") || "", fx = CS.da(n, "anim") || "";
    let scroll = sel('data-m="pin"', PINS, pin);
    if (pin === "fixed-top") scroll += `<p class="cs-note" style="margin-top:8px">Stays put while the page scrolls. Its distance from the top of the screen is its Y here, so place it in the first screen.</p>`;
    if (pin === "fixed-bottom") scroll += `<div class="cs-grid" style="margin-top:6px">${fld("From bottom", 'type="number" data-m="pin-offset"', CS.da(n, "pin-offset") || 0)}</div><p class="cs-note" style="margin-top:8px">Stays this far above the bottom edge of the screen, at its X position.</p>`;
    if (pin === "sticky") scroll += `<div class="cs-grid" style="margin-top:6px">${fld("Stop at", 'type="number" data-m="pin-offset"', CS.da(n, "pin-offset") || 0)}</div><p class="cs-note" style="margin-top:8px">Scrolls up until it is this far from the top of the screen, then stays there to the end of the page.</p>`;
    const m = n.styles.mobile, phone = m && CS.isSet(m.left) && (CS.isSet(m.top) || CS.isSet(m.bottom));
    if (/^fixed/.test(pin) && S.canvas.data.mobile_stack) scroll += phone
        ? `<p class="cs-note">It has its own phone layout, so it stays fixed on mobile too.</p>`
        : `<p class="cs-note">On mobile it joins the stacked column. To keep it on screen there too, arrange mobile by hand.</p>`;
    let anim = sel('data-m="anim"', EFFECTS, fx);
    if (fx) {
        anim += lab("Starts") + sel('data-m="trigger"', [["", "When it scrolls into view"], ["load", "When the page opens"]], CS.da(n, "trigger") || "");
        anim += `<div class="cs-grid" style="margin-top:6px">${fld("Time", 'type="number" min="100" max="5000" step="100" data-m="dur"', CS.da(n, "dur") || 800)}${fld("Delay", 'type="number" min="0" max="5000" step="100" data-m="delay"', CS.da(n, "delay") || 0)}</div>`;
        anim += `<label class="cs-check"><input type="checkbox" data-m="repeat"${CS.da(n, "repeat") === "1" ? " checked" : ""}> Play again each time it comes into view</label>`;
        anim += `<div class="cs-actions" style="margin-top:10px"><button class="cs-btn" data-m-act="play">▶ Preview</button></div>`;
    }
    const par = Number(CS.da(n, "parallax") || 0);
    anim += lab("Parallax") + `<div class="cs-range"><input type="range" min="-60" max="60" step="5" data-m="parallax" value="${par}"><span>${par ? (par > 0 ? "+" : "") + par : "Off"}</span></div>`;
    anim += `<p class="cs-note" style="margin-top:6px">Moves at a different speed from the page as you scroll. Left is slower, right is faster.</p>`;
    return sec("Scrolling", scroll) + sec("Animation", anim);
};

const TRANS = [["", "None"], ["fade", "Fade"], ["slide-up", "Slide up"], ["slide-left", "Slide left"], ["zoom", "Zoom"], ["wipe", "Wipe up"]];
CS.pageMotionSection = () => {
    const { sel, sec } = CS.ui, t = S.canvas.data.transition || "";
    const any = S.canvas.children.some(n => CS.da(n, "anim"));
    return sec("Page transition", `${sel('data-m="transition"', TRANS, t)}
        <p class="cs-note" style="margin-top:8px">Plays when a visitor moves to this page from another canvas page that also has a transition. Works in Chrome, Edge and Safari 18.2+; other browsers just change page.</p>
        <button class="cs-btn block" data-m-act="trans-all"${t ? "" : " disabled"}>Use on every canvas page</button>`)
        + (any ? sec("Animations", `<button class="cs-btn block" data-m-act="play-all">▶ Preview all animations</button>`) : "");
};

// ---------------------------------------------------------------- preview on the board
/** Plays `n`'s entrance on the board with the same motion as the live page. */
function play(n, extraDelay) {
    const el = CS.elOf(n.id), fx = CS.da(n, "anim");
    if (!el || !fx) return;
    const d = CS.W() * 0.04;
    const from = { fade: {}, up: { translate: `0 ${d}px` }, down: { translate: `0 ${-d}px` }, left: { translate: `${-d}px 0` }, right: { translate: `${d}px 0` },
        "zoom-in": { scale: 0.8 }, "zoom-out": { scale: 1.2 }, blur: { filter: "blur(16px)" }, spin: { rotate: "-20deg", scale: 0.9 } }[fx] || {};
    const to = {}; Object.keys(from).forEach(k => { to[k] = k === "filter" ? "blur(0px)" : k === "scale" ? 1 : k === "rotate" ? "0deg" : "0 0"; });
    el.animate([Object.assign({ opacity: 0 }, from), Object.assign({ opacity: 1 }, to)], {
        duration: Number(CS.da(n, "dur")) || 800, delay: (Number(CS.da(n, "delay")) || 0) + (extraDelay || 0),
        easing: "cubic-bezier(0.16, 1, 0.3, 1)", fill: "backwards"
    });
}
CS.playAll = () => {
    const nodes = S.canvas.children.filter(n => CS.da(n, "anim"));
    // Page-load animations first, then the rest top to bottom, as a visitor would see them.
    nodes.sort((a, b) => (CS.da(a, "trigger") === "load" ? 0 : 1) - (CS.da(b, "trigger") === "load" ? 0 : 1) || ((CS.box(a.id) || {}).y - (CS.box(b.id) || {}).y));
    nodes.forEach((n, i) => play(n, CS.da(n, "trigger") === "load" ? 0 : 150 * i));
};

async function transitionEverywhere() {
    const t = S.canvas.data.transition || "", others = (S.pages || []).filter(p => p.id !== S.boot.postId && p.layout && p.layout.root);
    if (!(await CS.confirm(`Use “${(TRANS.find(x => x[0] === t) || [, "None"])[1]}” on ${others.length + 1} canvas page${others.length ? "s" : ""}? Pages open in another tab should be reloaded first.`))) return;
    let failed = 0;
    for (const p of others) {
        const cv = (p.layout.root.children || []).find(c => c.type === "Canvas");
        if (!cv) continue;
        cv.data = cv.data || {};
        if (t) cv.data.transition = t; else delete cv.data.transition;
        const res = await CS.api(`/wp-json/daypress/v1/layout/${p.id}`, { method: "POST", body: JSON.stringify({ layout: p.layout, layout_json: p.layout }) }).catch(() => null);
        if (!res || !res.ok) failed++;
    }
    CS.toast(failed ? `Updated, but ${failed} page${failed > 1 ? "s" : ""} didn't save.` : "Every canvas page now uses this transition.");
}

// ---------------------------------------------------------------- inspector events
function apply(t) {
    const k = t.dataset.m, v = t.type === "checkbox" ? (t.checked ? "1" : "") : t.value.trim();
    if (k === "transition") return CS.change(() => { if (v) S.canvas.data.transition = v; else delete S.canvas.data.transition; });
    const nodes = CS.selNodes(); if (!nodes.length) return;
    CS.change(() => nodes.forEach(n => {
        if (k === "pin") { CS.setDa(n, "pin", v); if (!v) CS.setDa(n, "pin-offset", null); }
        else if (k === "anim") {
            CS.setDa(n, "anim", v);
            if (!v) ["trigger", "dur", "delay", "repeat"].forEach(x => CS.setDa(n, x, null));
        }
        else if (k === "parallax") CS.setDa(n, "parallax", Number(v) ? v : null);
        else if (k === "dur" || k === "delay" || k === "pin-offset") { const x = Math.round(Number(v)); CS.setDa(n, k, isFinite(x) && x !== 0 ? x : null); }
        else CS.setDa(n, k, v || null);
    }));
    if (k === "anim" && v) nodes.forEach(n => play(n));
}
CS.onMotionChange = t => { if (t.dataset.m === undefined) return false; apply(t); return true; };
CS.onMotionInput = t => {
    if (t.dataset.m !== "parallax") return false;
    const s = t.parentElement.querySelector("span"), v = Number(t.value);
    if (s) s.textContent = v ? (v > 0 ? "+" : "") + v : "Off";
    return true;
};
CS.onMotionClick = b => {
    const a = b.dataset.mAct; if (!a) return false;
    if (a === "play") CS.selNodes().forEach(n => play(n));
    else if (a === "play-all") CS.playAll();
    else if (a === "trans-all") transitionEverywhere();
    return true;
};
})();
"###;
