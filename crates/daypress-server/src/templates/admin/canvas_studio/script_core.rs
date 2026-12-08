//! Canvas Studio core: page model, per-device frames, history, widget factory and saving.
//!
//! Frames follow `daypress-ast` `render/canvas.rs`: px authored against the width of the layer
//! they live in (desktop `design_width`, `styles.tablet` 768, `styles.mobile` 375). The editor
//! lays the board out at the current device's width, so a value read through [`CS.get`] is
//! already in on-screen board px, and a value written to the current layer needs no conversion.

pub const JS_CORE: &str = r###"
(function() {
"use strict";
const CS = window.CS = {};
const boot = window.__CS_BOOT__ || {};
const TABLET = 768, MOBILE = 375;
/** A view option remembered in this browser. */
function pref(k, dflt) { try { const v = localStorage.getItem("cs-" + k); return v === null ? dflt : v === "on"; } catch (e) { return dflt; } }
const S = CS.state = {
    bp: "desktop", sel: [], zoom: 1, autoFit: true, snap: true, grid: pref("grid", true), guides: pref("guides", false), sizes: pref("sizes", false), dirty: false,
    past: [], future: [], clip: null, layout: null, canvas: null, boot, handoff: null,
    title: boot.title || "Untitled", status: boot.status || "draft", slug: boot.slug || "",
    template: boot.template || "", prevTemplate: boot.prevTemplate || ""
};
const BLANK_TPLS = new Set(["canvas", "page-template-blank.php", "elementor_canvas", "leeg.php", "page_templates/leeg.php"]);
CS.isBlankTemplate = tpl => BLANK_TPLS.has(String(tpl || "").trim());
CS.canonicalTemplate = (tpl) => {
    const t = String(tpl || "").trim();
    if (!t || t === "default") return "default";
    if (t === "boxed") return "editorial";
    if (BLANK_TPLS.has(t)) return "canvas";
    return t;
};
CS.restColl = () => boot.restBase || (boot.postType === "post" ? "posts" : (boot.postType === "page" || !boot.postType) ? "pages" : boot.postType);
CS.$ = (q, r) => (r || document).querySelector(q);
CS.$$ = (q, r) => Array.from((r || document).querySelectorAll(q));
CS.uid = () => "cs_" + Math.random().toString(36).slice(2, 10);
const isSet = CS.isSet = v => v !== undefined && v !== null && String(v).trim() !== "";
const px = CS.px = v => {
    if (!isSet(v)) return null;
    const t = String(v).trim().replace(/px$/, "").trim();
    return /^-?\d*\.?\d+$/.test(t) ? Number(t) : null;
};
CS.esc = s => String(s == null ? "" : s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
CS.round = v => Math.round(v);

// ---------------------------------------------------------------- model
CS.W = bp => (bp || S.bp) === "mobile" ? MOBILE : (bp || S.bp) === "tablet" ? TABLET
    : (parseInt(S.canvas && S.canvas.data && S.canvas.data.design_width, 10) || 1200);
CS.stacked = () => S.bp === "mobile" && !!S.canvas.data.mobile_stack;

/** Style layers that apply on `bp`, narrowest first, with the width each was authored at. */
CS.chain = (node, bp) => {
    bp = bp || S.bp;
    const s = node.styles || {}, out = [];
    if (bp === "mobile" && s.mobile) out.push([s.mobile, MOBILE]);
    if (bp !== "desktop" && s.tablet) out.push([s.tablet, TABLET]);
    out.push([s, CS.W("desktop")]);
    return out;
};
/** A scalable property on `bp`, in that device's px (a number), or the raw value if not px. */
CS.get = (node, prop, bp) => {
    bp = bp || S.bp;
    const ns = node.styles || {};
    if (bp === "mobile" && S.canvas && S.canvas.data.mobile_stack && (prop === "font_size" || prop === "letter_spacing") && !isSet((ns.mobile || {})[prop])) {
        // A stacked mobile column keeps text readable instead of scaling it with the width.
        const fs = px(ns.font_size), v = px(ns[prop]);
        return fs && v !== null ? v * CS.stackFont(fs) / fs : v;
    }
    for (const [layer, w] of CS.chain(node, bp)) {
        if (!isSet(layer[prop])) continue;
        const p = px(layer[prop]);
        return p === null ? layer[prop] : p * CS.W(bp) / w;
    }
    return null;
};
/** Desktop font size to stacked-mobile size; matches `stack_font_px` in daypress-ast. */
CS.stackFont = fs => Math.round(Math.max(Math.min(fs, 16), fs * 0.5) * 100) / 100;
/** A shared (unscaled) property as authored, narrowest layer first. */
CS.raw = (node, prop, bp) => {
    for (const [layer] of CS.chain(node, bp)) if (isSet(layer[prop])) return layer[prop];
    return null;
};
/** The style layer edits on the current device go to: base styles on desktop. */
CS.layer = (node, create) => {
    node.styles = node.styles || {};
    if (S.bp === "desktop") return node.styles;
    if (!node.styles[S.bp] && create !== false) node.styles[S.bp] = {};
    return node.styles[S.bp] || null;
};
CS.setPx = (node, prop, v) => { CS.layer(node)[prop] = CS.round(v) + "px"; };
CS.rot = (node) => {
    const m = /rotate\((-?[\d.]+)deg\)/.exec(CS.raw(node, "transform") || "");
    return m ? Number(m[1]) : 0;
};
CS.setRot = (node, deg) => {
    deg = Math.round(((deg % 360) + 540) % 360 - 180);
    const layer = CS.layer(node);
    if (deg === 0 && S.bp === "desktop") delete layer.transform; else layer.transform = `rotate(${deg}deg)`;
};
CS.byId = id => S.canvas.children.find(n => n.id === id) || null;
CS.selNodes = () => S.sel.map(CS.byId).filter(Boolean);
CS.boardH = () => {
    const h = CS.get(S.canvas, "height");
    return typeof h === "number" && h > 0 ? h : 800;
};
const FRAME_KEYS = ["left", "top", "width", "height", "right", "bottom", "transform"];
CS.hasOverride = node => {
    const l = S.bp !== "desktop" && node.styles && node.styles[S.bp];
    return !!l && FRAME_KEYS.some(k => isSet(l[k]));
};

/** Moves nested `typography` / `background` values onto the flat keys the editor writes. */
function flattenStyles(s) {
    if (!s || typeof s !== "object") return;
    const t = s.typography;
    if (t && typeof t === "object") {
        const map = { font_size: "font_size", font_weight: "font_weight", color: "text_color", text_align: "text_align", line_height: "line_height", font_family: "font_family", letter_spacing: "letter_spacing" };
        Object.keys(map).forEach(k => { if (isSet(t[k]) && !isSet(s[map[k]])) s[map[k]] = t[k]; });
        delete s.typography;
    }
    const b = s.background;
    if (b && typeof b === "object") {
        if (isSet(b.color) && !isSet(s.background_color)) s.background_color = b.color;
        if (!isSet(b.image_url)) delete s.background;
    }
    flattenStyles(s.tablet); flattenStyles(s.mobile);
}
const zi = n => { const v = parseFloat(n.styles && n.styles.z_index); return isFinite(v) ? v : 0; };

/** Editor shape for a Canvas node: flat styles, and stacking order folded into the array. */
CS.normalizeCanvas = (cv) => {
    cv.data = cv.data || {}; cv.styles = cv.styles || {}; cv.children = cv.children || [];
    flattenStyles(cv.styles);
    cv.children = cv.children.map((n, i) => [n, i]).sort((a, b) => zi(a[0]) - zi(b[0]) || a[1] - b[1]).map(p => p[0]);
    cv.children.forEach(n => { n.styles = n.styles || {}; flattenStyles(n.styles); delete n.styles.z_index; });
    return cv;
};
function nodeHasCanvas(n) {
    if (!n || typeof n !== "object") return false;
    if (n.type === "Canvas") return true;
    return Array.isArray(n.children) && n.children.some(nodeHasCanvas);
}
function initLayout() {
    let L = boot.layout && typeof boot.layout === "object" ? boot.layout : null;
    if (!L || !L.root) L = { version: 1, root: { id: "root_" + boot.postId, type: "Root", styles: {}, children: [] } };
    L.version = L.version || 1;
    L.root.children = L.root.children || [];
    const hasCanvas = nodeHasCanvas(L.root);
    S.hadOther = L.root.children.some(n => n.type !== "Canvas");
    const isDayStudioHandoff = (boot.editorMode === "daystudio") || (S.hadOther && !hasCanvas);
    const isBlocksHandoff = !isDayStudioHandoff && (boot.editorMode === "blocks" && !!boot.hasBlockContent);
    if (isDayStudioHandoff || isBlocksHandoff) {
        S.handoff = isDayStudioHandoff ? "daystudio" : "blocks";
        S.layout = L;
        S.canvas = {
            id: "cs_handoff", type: "Canvas",
            data: { design_width: 1200, mobile_stack: false },
            styles: { height: "800px", background_color: "#ffffff" },
            children: []
        };
        S.dirty = false;
        return;
    }
    S.handoff = null;
    let cv = L.root.children.find(n => n.type === "Canvas");
    if (!cv && L.root.type === "Canvas") cv = L.root;
    if (!cv) {
        cv = { id: CS.uid(), type: "Canvas", data: { design_width: 1200, mobile_stack: false },
               styles: { height: "800px", background_color: "#ffffff" }, children: [] };
        L.root.children.push(cv);
        S.fresh = true;
    }
    CS.normalizeCanvas(cv);
    S.layout = L;
    S.canvas = cv;
}

// ---------------------------------------------------------------- history
const snap = () => JSON.stringify({ c: S.canvas, sel: S.sel });
function restore(json) {
    const o = JSON.parse(json);
    const i = S.layout.root.children.indexOf(S.canvas);
    S.layout.root.children[i] = o.c;
    S.canvas = o.c;
    S.sel = o.sel.filter(id => CS.byId(id));
}
/** Records the state before a change; call once per user action. */
CS.checkpoint = () => {
    S.past.push(snap());
    if (S.past.length > 150) S.past.shift();
    S.future = [];
    CS.setDirty(true);
};
/** Drops the last checkpoint when an action turned out to change nothing. */
CS.dropCheckpoint = () => { S.past.pop(); };
/** Records history, applies `fn`, and re-renders. */
CS.change = (fn) => { if (S.handoff) return; CS.checkpoint(); fn(); CS.render(); };
CS.undo = () => { if (S.handoff || !S.past.length) return; S.future.push(snap()); restore(S.past.pop()); CS.setDirty(true); CS.render(); };
CS.redo = () => { if (S.handoff || !S.future.length) return; S.past.push(snap()); restore(S.future.pop()); CS.setDirty(true); CS.render(); };
/** Marks unsaved work. Changes save on their own a moment after the last edit. */
CS.setDirty = (d) => {
    if (S.handoff) { S.dirty = false; clearTimeout(S.autoT); CS.showStatus(); return; }
    S.dirty = d;
    CS.showStatus();
    clearTimeout(S.autoT);
    if (d) S.autoT = setTimeout(() => { if (document.body.matches(".cs-busy, .cs-ns") || S.editing) return CS.setDirty(true); CS.save(true); }, 1500);
};
CS.showStatus = (err) => {
    const st = CS.$("#cs-status"); if (!st) return;
    const where = S.status === "publish" ? "Live" : "Draft";
    st.textContent = err ? "Not saved. Retrying…" : S.saving ? "Saving…" : S.dirty ? where + " · Unsaved" : where + " · Saved";
    st.classList.toggle("is-dirty", !!S.dirty && !err);
    st.classList.toggle("is-error", !!err);
    st.title = st.textContent;
    st.setAttribute("aria-label", st.textContent);
};

// ---------------------------------------------------------------- widgets
const FONT = '"Helvetica Neue", Helvetica, Arial, sans-serif';
CS.FONTS = [
    ["Helvetica", FONT], ["System", "-apple-system, BlinkMacSystemFont, \"Segoe UI\", sans-serif"],
    ["Georgia", "Georgia, \"Times New Roman\", serif"], ["Times", "\"Times New Roman\", Times, serif"],
    ["Courier", "\"Courier New\", Courier, monospace"], ["Verdana", "Verdana, Geneva, sans-serif"],
    ["Trebuchet", "\"Trebuchet MS\", sans-serif"]
];
CS.make = (tool) => {
    const id = CS.uid();
    switch (tool) {
        case "heading": return { id, type: "Heading", data: { text: "Your headline", level: 2 },
            styles: { width: "560px", font_family: FONT, font_size: "56px", font_weight: "700", line_height: "1.05", letter_spacing: "-1px", text_color: "#16171b", margin_top: "0px", margin_bottom: "0px" } };
        case "text": return { id, type: "Text", data: { content_html: "<p>Write something here. Double-click to edit this text.</p>" },
            styles: { width: "380px", font_family: FONT, font_size: "18px", line_height: "1.5", text_color: "#16171b" } };
        case "image": return { id, type: "Image", data: { src: "", alt: "" }, styles: { width: "400px", height: "300px", object_fit: "cover" } };
        case "rect": return { id, type: "Container", data: {}, styles: { width: "280px", height: "200px", background_color: "#3d5afe" } };
        case "ellipse": return { id, type: "Container", data: {}, styles: { width: "220px", height: "220px", background_color: "#ff7657", border_radius: "50%" } };
        case "line": return { id, type: "Container", data: {}, styles: { width: "320px", height: "2px", background_color: "#16171b" } };
        case "button": return { id, type: "Button", data: { text: "Get in touch", url: "#", target: "_self" },
            styles: { width: "200px", height: "56px", display: "flex", align_items: "center", justify_content: "center", font_family: FONT, font_size: "16px", font_weight: "600", text_color: "#ffffff", background_color: "#16171b", border_radius: "28px", text_decoration: "none" } };
        case "video": return { id, type: "Video", data: { url: "", aspect_ratio: "16/9", autoplay: false, muted: false, loop_video: false },
            styles: { width: "560px", height: "315px" } };
    }
    return null;
};
/** Adds a new widget with its centre at board point (x, y) on the current device. */
CS.addWidget = (tool, x, y) => {
    if (S.handoff) return null;
    const n = CS.make(tool);
    if (!n) return;
    CS.change(() => {
        // A new widget gets a desktop frame, which scales onto tablet and mobile until it is
        // moved there. On a smaller device the drop point is converted to desktop px.
        const k = CS.W() / CS.W("desktop");
        const w = (px(n.styles.width) || 200) * k, h = (px(n.styles.height) || 60) * k;
        const cw = CS.W(), ch = CS.boardH();
        let left = Math.max(0, Math.min(cw - w, x - w / 2)), top = Math.max(0, Math.min(ch - 20, y - h / 2));
        // Several clicks on the rail in a row cascade instead of stacking on one spot.
        const taken = (l, t) => S.canvas.children.some(o => {
            const el = CS.elOf(o.id);
            return el && Math.abs(el.offsetLeft + el.offsetWidth / 2 - (l + w / 2)) < 12
                && Math.abs(el.offsetTop + el.offsetHeight / 2 - (t + h / 2)) < 12;
        });
        for (let i = 0; i < 40 && taken(left, top); i++) { left += 24; top += 24; }
        n.styles.left = Math.round(left / k) + "px";
        n.styles.top = Math.round(top / k) + "px";
        S.canvas.children.push(n);
        S.sel = [n.id];
    });
    return n;
};
/** Gives copied elements their own groups, so a copy never joins the original's group. */
CS.regroup = (copies) => {
    const map = {};
    copies.forEach(c => { if (c.group) c.group = map[c.group] = map[c.group] || "g_" + CS.uid().slice(3); });
    CS.tidyGroups();
};
/** A group needs two members: a lone member leaves its group, and unused names are dropped. */
CS.tidyGroups = () => {
    const count = {};
    S.canvas.children.forEach(n => { if (n.group) count[n.group] = (count[n.group] || 0) + 1; });
    S.canvas.children.forEach(n => { const g = n.group; if (g && count[g] < 2) { delete n.group; delete count[g]; } });
    const names = S.canvas.data.groups;
    if (names) Object.keys(names).forEach(g => { if (!(count[g] >= 2)) delete names[g]; });
};
/** `ids` plus every other member of any group they belong to. */
CS.withGroups = (ids) => {
    const groups = new Set(ids.map(id => (CS.byId(id) || {}).group).filter(Boolean));
    if (!groups.size) return ids;
    const out = new Set(ids);
    S.canvas.children.forEach(n => { if (n.group && groups.has(n.group)) out.add(n.id); });
    return S.canvas.children.map(n => n.id).filter(id => out.has(id));
};
CS.clone = (node) => {
    const c = JSON.parse(JSON.stringify(node));
    const re = (n) => { n.id = CS.uid(); (n.children || []).forEach(re); };
    re(c);
    return c;
};

// ---------------------------------------------------------------- persistence
CS.api = (url, opts) => fetch(url, Object.assign({ credentials: "same-origin" }, opts, {
    headers: Object.assign({ "Content-Type": "application/json", "X-WP-Nonce": boot.nonce || "" }, (opts && opts.headers) || {})
}));
/** Saves the layout. `quiet` is the autosave: it reports through the status line only. */
CS.save = async (quiet) => {
    if (S.handoff) return false;
    if (S.saving) { S.saveAgain = true; return S.saving; }
    clearTimeout(S.autoT);
    const sent = JSON.stringify(S.layout);
    S.saving = true; CS.showStatus();
    S.saving = (async () => {
        try {
            const res = await CS.api(`/wp-json/daypress/v1/layout/${boot.postId}`, {
                method: "POST", body: JSON.stringify({ layout: S.layout, layout_json: S.layout })
            });
            if (!res.ok) {
                const e = await res.json().catch(() => ({}));
                throw new Error(e.message || res.statusText);
            }
            // Edits made while the request was out keep the page dirty.
            S.dirty = JSON.stringify(S.layout) !== sent;
            S.saving = null; CS.showStatus();
            if (!quiet) CS.toast(S.status === "publish" ? "Saved. The live page is updated." : "Saved as a draft.");
        } catch (err) {
            S.saving = null; CS.showStatus(true);
            if (!quiet) CS.toast("Couldn't save: " + err.message);
            // Try again in a while, not on every edit; the page stays marked unsaved meanwhile.
            S.saveAgain = false;
            S.autoT = setTimeout(() => CS.save(true), 5000);
            return false;
        }
        if (S.saveAgain || S.dirty) { S.saveAgain = false; if (S.dirty) CS.setDirty(true); }
        return true;
    })();
    return S.saving;
};
CS.savePageMeta = async (fields) => {
    const coll = CS.restColl();
    const res = await CS.api(`/wp-json/wp/v2/${encodeURIComponent(coll)}/${boot.postId}`, { method: "POST", body: JSON.stringify(fields) });
    if (!res.ok) {
        const e = await res.json().catch(() => ({}));
        throw new Error(e.message || res.statusText);
    }
    return res.json().catch(() => ({}));
};
CS.toast = (msg) => {
    const t = CS.$("#cs-toast");
    t.textContent = msg; t.classList.add("is-on");
    clearTimeout(CS._toastT); CS._toastT = setTimeout(() => t.classList.remove("is-on"), 2600);
};
function csToastDialog(mode, msg, defVal) {
    return new Promise((resolve) => {
        const prev = CS.$("#cs-toast-dlg"); if (prev) prev.remove();
        const isPrompt = mode === "prompt", box = document.createElement("div");
        box.id = "cs-toast-dlg";
        box.style.cssText = "position:fixed;bottom:24px;right:24px;width:min(360px,calc(100vw-32px));padding:14px 16px;background:var(--cs-pop,#2b2b2e);color:var(--cs-ink,#f4f4f5);border:1px solid var(--cs-line,#414145);border-radius:10px;box-shadow:0 16px 48px rgba(0,0,0,.45);display:flex;flex-direction:column;gap:10px;z-index:200;font:13px/1.45 -apple-system,BlinkMacSystemFont,sans-serif";
        box.innerHTML = `<div></div>${isPrompt ? '<input type="text" style="width:100%;padding:6px 9px;background:var(--cs-field,#3b3b3f);color:inherit;border:1px solid var(--cs-line,#414145);border-radius:6px;box-sizing:border-box;" />' : ""}<div style="display:flex;justify-content:flex-end;gap:8px;"><button type="button" class="cs-btn" data-c>Cancel</button><button type="button" class="cs-btn" style="background:#fff;color:#111" data-ok>${isPrompt ? "OK" : "Confirm"}</button></div>`;
        box.firstChild.textContent = String(msg || "");
        const inp = box.querySelector("input"); if (inp) inp.value = String(defVal || "");
        const done = (v) => { document.removeEventListener("keydown", onKey); box.remove(); resolve(v); };
        const onKey = (e) => { if (e.key === "Escape") { e.preventDefault(); done(isPrompt ? null : false); } else if (e.key === "Enter") { e.preventDefault(); done(isPrompt ? inp.value : true); } };
        box.querySelector("[data-c]").onclick = () => done(isPrompt ? null : false);
        box.querySelector("[data-ok]").onclick = () => done(isPrompt ? inp.value : true);
        document.body.appendChild(box); document.addEventListener("keydown", onKey);
        setTimeout(() => { if (inp) { inp.focus(); inp.select(); } else box.querySelector("[data-ok]").focus(); }, 10);
    });
}
CS.confirm = (msg) => csToastDialog("confirm", msg);
CS.prompt = (msg, defVal) => csToastDialog("prompt", msg, defVal);

initLayout();
})();
"###;
