//! Canvas Studio widgets and presets: the two-pane library popover. The left column lists the
//! widgets and every preset category; the right side shows widget tiles or live thumbnails of
//! the presets, drawn with the editor's own renderer. Hovering a thumbnail plays its hover
//! states and animations. Click a preset to place it in the middle of the view, or drag it.
//! The user's own presets are stored at `/wp-json/daypress/v1/canvas-presets`.

pub const JS_PRESETS: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$, esc = CS.esc;

const ICONS = {
    widgets: '<svg viewBox="0 0 20 20"><rect x="3" y="3" width="6" height="6" rx="1.5"/><rect x="11" y="3" width="6" height="6" rx="3"/><rect x="3" y="11" width="6" height="6" rx="1.5"/><path d="m14 11 3.5 6h-7z"/></svg>',
    saved: '<svg viewBox="0 0 20 20"><path d="M5 3h10v14l-5-3.5L5 17z"/></svg>',
    spark: '<svg viewBox="0 0 20 20"><path d="M10 2.5 11.8 8.2 17.5 10l-5.7 1.8L10 17.5l-1.8-5.7L2.5 10l5.7-1.8z"/></svg>',
    cursor: '<svg viewBox="0 0 20 20"><path d="m4 3 12 6.2-5.2 1.6L8.6 16z"/></svg>',
    tap: '<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="2.6"/><circle cx="10" cy="10" r="6.5" fill="none"/></svg>',
    type: '<svg viewBox="0 0 20 20"><path d="M4 4.5h12M10 4.5V16" fill="none" stroke-width="2.2"/></svg>',
    button: '<svg viewBox="0 0 20 20"><rect x="2.5" y="6" width="15" height="8" rx="4"/></svg>',
    form: '<svg viewBox="0 0 20 20"><rect x="3" y="3.5" width="14" height="4" rx="1" fill="none"/><rect x="3" y="9" width="14" height="4" rx="1" fill="none"/><rect x="3" y="14.5" width="7" height="3" rx="1.5"/></svg>',
    media: '<svg viewBox="0 0 20 20"><rect x="2.5" y="4" width="15" height="12" rx="2" fill="none"/><path d="m8.5 7.5 4 2.5-4 2.5z"/></svg>',
    card: '<svg viewBox="0 0 20 20"><rect x="3" y="3" width="14" height="14" rx="2.5" fill="none"/><circle cx="7" cy="7.5" r="1.6"/><path d="M6 12.5h8M6 14.8h5" fill="none"/></svg>',
    menu: '<svg viewBox="0 0 20 20"><path d="M3 6h14M3 10h14M3 14h14" fill="none" stroke-width="1.8"/></svg>',
    popup: '<svg viewBox="0 0 20 20"><rect x="2.5" y="3" width="15" height="14" rx="2" fill="none" stroke-dasharray="2 2"/><rect x="5.5" y="6" width="9" height="8" rx="1.5"/></svg>',
    hero: '<svg viewBox="0 0 20 20"><rect x="2.5" y="4" width="15" height="12" rx="2" fill="none"/><path d="M5 8h8M5 11h5" fill="none" stroke-width="1.8"/></svg>',
    content: '<svg viewBox="0 0 20 20"><rect x="3" y="4" width="4" height="4" rx="1"/><rect x="8.5" y="4" width="4" height="4" rx="1"/><rect x="14" y="4" width="3" height="4" rx="1"/><path d="M3 12h14M3 15h9" fill="none"/></svg>',
    footer: '<svg viewBox="0 0 20 20"><rect x="2.5" y="3" width="15" height="14" rx="2" fill="none"/><rect x="2.5" y="12" width="15" height="5" rx="1"/></svg>'
};
const CARD_W = 268, CARD_H = 164;
let saved = null, loading = null, view = null, query = "";
try { view = localStorage.getItem("cs-lib-view"); } catch (e) { /* private mode */ }

// ---------------------------------------------------------------- saved presets
async function loadSaved() {
    if (saved || loading) return loading;
    loading = (async () => {
        try { const r = await CS.api("/wp-json/daypress/v1/canvas-presets"); saved = r.ok ? await r.json() : []; }
        catch (e) { saved = []; }
        loading = null; CS.renderPresets();
    })();
    return loading;
}
async function storeSaved(next) {
    const r = await CS.api("/wp-json/daypress/v1/canvas-presets", { method: "PUT", body: JSON.stringify(next) });
    if (!r.ok) { const e = await r.json().catch(() => ({})); throw new Error(e.message || r.statusText); }
    saved = await r.json();
}

function cats() {
    return [{ cat: "Saved", group: "Presets", icon: "saved", items: saved || [], saved: true }].concat(CS.presetLibrary());
}
function itemOf(cat, i) { const c = cats().find(x => x.cat === cat); return c && c.items[i]; }

// ---------------------------------------------------------------- thumbnails
function bounds(nodes) {
    const xs = nodes.map(n => CS.px(n.styles.left) || 0), ys = nodes.map(n => CS.px(n.styles.top) || 0);
    const x = Math.min(...xs), y = Math.min(...ys);
    const r = Math.max(...nodes.map((n, i) => xs[i] + (CS.px(n.styles.width) || 200)));
    const b = Math.max(...nodes.map((n, i) => ys[i] + (CS.px(n.styles.height) || (n.type === "Text" ? 30 * 2 : 60))));
    return { x, y, w: Math.max(1, r - x), h: Math.max(1, b - y) };
}
function fontsOf(nodes) { return [...new Set(nodes.map(n => CS.gfName(n.styles.font_family)).filter(Boolean))]; }

/** A scaled-down render of `nodes`, centred in a card; `hover` shows their hover states. */
function thumb(nodes, hover) {
    const bb = bounds(nodes), box = document.createElement("div");
    box.className = "cs-thumb-board";
    const keep = [S.bp, S.canvas];
    S.bp = "desktop"; S.canvas = { type: "Canvas", data: { design_width: 1200 }, styles: {}, children: [] };
    try {
        box.style.width = bb.w + "px"; box.style.height = bb.h + "px";
        const k = Math.min((CARD_W - 28) / bb.w, (CARD_H - 28) / bb.h, 0.6);
        box.style.transform = `translate(${(CARD_W - bb.w * k) / 2}px, ${(CARD_H - bb.h * k) / 2}px) scale(${k})`;
        nodes.forEach((n0, i) => {
            const n = JSON.parse(JSON.stringify(n0));
            n.id = "t" + i;
            n.styles.left = ((CS.px(n.styles.left) || 0) - bb.x) + "px";
            n.styles.top = ((CS.px(n.styles.top) || 0) - bb.y) + "px";
            const el = CS.makeEl(n); CS.styleEl(el, n);
            if (hover && n.styles.hover) {
                const h = n.styles.hover, st = el.style;
                st.transition = "all 300ms ease";
                requestAnimationFrame(() => {
                    if (h.background_color) st.background = h.background_color;
                    if (h.text_color) st.color = h.text_color;
                    if (h.border_color) st.borderColor = h.border_color;
                    if (h.box_shadow) st.boxShadow = h.box_shadow;
                    if (h.transform) st.transform = h.transform;
                });
            }
            box.appendChild(el);
            if (hover) playIn(el, n, bb.w);
        });
    } finally { S.bp = keep[0]; S.canvas = keep[1]; }
    return box;
}
const FROM = d => ({ fade: {}, up: { translate: `0 ${d}px` }, down: { translate: `0 ${-d}px` }, left: { translate: `${-d}px 0` }, right: { translate: `${d}px 0` },
    "zoom-in": { scale: 0.8 }, "zoom-out": { scale: 1.2 }, blur: { filter: "blur(16px)" }, spin: { rotate: "-20deg", scale: 0.9 } });
function playIn(el, n, w) {
    const fx = CS.da(n, "anim"), par = Number(CS.da(n, "parallax") || 0);
    if (fx && el.animate) {
        const from = FROM(Math.max(40, w * 0.05))[fx] || {}, to = {};
        Object.keys(from).forEach(k => { to[k] = k === "filter" ? "blur(0px)" : k === "scale" ? 1 : k === "rotate" ? "0deg" : "0 0"; });
        el.animate([Object.assign({ opacity: 0 }, from), Object.assign({ opacity: 1 }, to)],
            { duration: Number(CS.da(n, "dur")) || 800, delay: Number(CS.da(n, "delay")) || 0, easing: "cubic-bezier(0.16, 1, 0.3, 1)", fill: "backwards" });
    }
    if (par && el.animate) el.animate([{ translate: `0 ${par * 2}px` }, { translate: `0 ${-par * 2}px` }], { duration: 1800, easing: "ease-in-out", direction: "alternate", iterations: 2 });
}

// ---------------------------------------------------------------- the popover
const TAG_LABEL = { Animated: "Animated", Hover: "Hover", Click: "Click", Fixed: "Fixed", Sticky: "Sticky", "On load": "On load", Once: "Once a visit", Parallax: "Parallax", Form: "Form" };
function tagsOf(it) {
    const tags = new Set(it.tags || []);
    (it.nodes || []).forEach(n => {
        if (n.styles.hover) tags.add("Hover");
        if (CS.da(n, "click")) tags.add("Click");
        if (CS.da(n, "anim")) tags.add("Animated");
        if (/^fixed/.test(CS.da(n, "pin") || "")) tags.add("Fixed");
    });
    return [...tags].filter(t => TAG_LABEL[t]).slice(0, 3);
}
function card(c, it, i) {
    const tags = tagsOf(it).map(t => `<span>${esc(TAG_LABEL[t])}</span>`).join("");
    return `<div class="cs-card" draggable="true" data-cat="${esc(c.cat)}" data-i="${i}" title="Click to add, or drag onto the page">
        <button class="cs-card-thumb" data-insert aria-label="Add ${esc(it.name)}"></button>
        <div class="cs-card-meta"><span class="cs-card-name">${esc(it.name)}</span>${c.saved ? `<button class="cs-card-del" data-del="${i}" aria-label="Delete ${esc(it.name)}" title="Delete">×</button>` : ""}</div>
        ${tags ? `<div class="cs-card-tags">${tags}</div>` : ""}</div>`;
}

function renderNav() {
    const nav = $("#cs-lib-nav"); if (!nav) return;
    let html = `<button class="cs-lib-cat" data-view="" aria-current="${!view && !query}"><i>${ICONS.widgets}</i><span>Widgets</span></button>`, last = null;
    cats().forEach(c => {
        if (c.group !== last) { html += `<div class="cs-lib-sub">${esc(c.group)}</div>`; last = c.group; }
        const n = c.saved && !saved ? "…" : c.items.length;
        html += `<button class="cs-lib-cat" data-view="${esc(c.cat)}" aria-current="${!query && view === c.cat}"><i>${ICONS[c.icon] || ""}</i><span>${esc(c.cat)}</span><em>${n}</em></button>`;
    });
    nav.innerHTML = html;
}

CS.renderPresets = () => {
    const host = $("#cs-presets"); if (!host) return;
    if (!saved) loadSaved();
    renderNav();
    const all = cats(), q = query.trim().toLowerCase();
    let c = !q && view && all.find(x => x.cat === view);
    if (!q && view && !c) view = null;
    $("#cs-lib-tiles").hidden = !!(q || c);
    host.hidden = !(q || c);
    $("#cs-lib-title").textContent = q ? "Search" : c ? c.cat : "Widgets";
    if (!q && !c) return;
    let html = "", fonts = [];
    const list = q ? all.flatMap(x => x.items.map((it, i) => [x, it, i])).filter(([x, it]) => (it.name + " " + x.cat + " " + (it.tags || []).join(" ")).toLowerCase().includes(q))
        : c.items.map((it, i) => [c, it, i]);
    if (c && c.saved) {
        html += `<button class="cs-card cs-card-save" data-save${S.sel.length ? "" : " disabled"}><span>+</span>${S.sel.length ? "Save the selection as a preset" : "Select elements on the page, then save them here"}</button>`;
    }
    if (!list.length) html += `<p class="cs-lib-empty">${q ? "No presets match “" + esc(query) + "”." : c.saved && !saved ? "Loading…" : "Saved presets can be reused on every canvas page."}</p>`;
    html += list.map(([x, it, i]) => card(x, it, i)).join("");
    host.innerHTML = `<div class="cs-lib-grid">${html}</div>`;
    host.querySelectorAll(".cs-card[data-cat]").forEach(el => {
        const it = itemOf(el.dataset.cat, Number(el.dataset.i));
        if (!it) return;
        fonts = fonts.concat(fontsOf(it.nodes));
        el.querySelector(".cs-card-thumb").appendChild(thumb(it.nodes, false));
    });
    if (fonts.length) CS.loadFonts([...new Set(fonts)]);
};

// ---------------------------------------------------------------- placing a preset
/** Adds a preset's nodes: centred in the view, at a drop point, or at the page's top or bottom edge. */
function insert(it, at) {
    const nodes = it.nodes || [];
    if (!nodes.length) return;
    const k = CS.W() / CS.W("desktop"), bb = bounds(nodes), W = CS.W("desktop");
    let ox, oy;
    if (at) { ox = at.x / k - bb.w / 2; oy = at.y / k - bb.h / 2; }
    else { const c = CS.viewCenter(); ox = c.x / k - bb.w / 2; oy = c.y / k - bb.h / 2; }
    if (bb.w >= W * 0.9) ox = bb.x;
    if (!at && it.at === "top") oy = bb.y;
    if (!at && it.at === "bottom") oy = Math.max(0, (CS.px(S.canvas.styles.height) || 800) - bb.h - 40);
    ox = Math.max(0, Math.min(W - bb.w, ox)); oy = Math.max(0, oy);
    // Group keys become group ids: one group per key, and one for the pieces without a key.
    const gids = {}, refs = {}, names = S.canvas.data.groups = S.canvas.data.groups || {};
    const gidOf = key => gids[key] || (gids[key] = "g_" + CS.uid().slice(3));
    const loose = nodes.filter(n => !n.g).length > 1;
    nodes.forEach(n => { if (n.ref) refs[n.ref] = CS.uid(); });
    const forms = S.boot.forms || [];
    CS.change(() => {
        const copies = nodes.map(n => {
            const cp = JSON.parse(JSON.stringify(n));
            cp.id = cp.ref ? refs[cp.ref] : CS.uid();
            delete cp.ref; delete cp.locked; delete cp.group;
            if (cp.g) { cp.group = gidOf(cp.g); if (!names[cp.group]) names[cp.group] = (it.groups && it.groups[cp.g]) || it.name; }
            else if (loose) { cp.group = gidOf(""); if (!names[cp.group]) names[cp.group] = it.name; }
            delete cp.g;
            if (typeof cp.csTarget === "string" && cp.csTarget[0] === "@") cp.csTarget = gidOf(cp.csTarget.slice(1));
            else if (Array.isArray(cp.csTarget)) cp.csTarget = cp.csTarget.map(r => refs[String(r).replace(/^#/, "")]).filter(Boolean);
            if (cp.data && cp.data.form_id === "auto") cp.data.form_id = (forms[0] && forms[0].id) || 0;
            cp.styles.left = Math.round((CS.px(cp.styles.left) || 0) - bb.x + ox) + "px";
            cp.styles.top = Math.round((CS.px(cp.styles.top) || 0) - bb.y + oy) + "px";
            S.canvas.children.push(cp);
            return cp;
        });
        // Keep the piece on the page if it lands below the bottom.
        const bottom = Math.max(...copies.map(cp => CS.px(cp.styles.top) + (CS.px(cp.styles.height) || 60)));
        const need = Math.ceil(bottom + 80);
        if (need > (CS.px(S.canvas.styles.height) || 0)) S.canvas.styles.height = need + "px";
        // Tablet and mobile pages with their own height grow too, or the new piece is cut off there.
        ["tablet", "mobile"].forEach(bp => {
            const layer = S.canvas.styles[bp], h = layer && CS.px(layer.height);
            const scaled = Math.ceil(need * CS.W(bp) / CS.W("desktop"));
            if (h && h < scaled) layer.height = scaled + "px";
        });
        CS.refreshTargets();
        S.sel = copies.map(cp => cp.id);
    });
    if (nodes.some(n => CS.da(n, "start") === "hidden")) CS.toast("Placed “" + it.name + "”. Parts marked hidden stay hidden on the live page until clicked or timed.");
}

CS.insertPreset = insert;

/** Saves elements as a reusable preset, keeping their groups and click targets. */
CS.savePreset = async (ids, fallbackName) => {
    const nodes = S.canvas.children.filter(n => ids.includes(n.id));
    if (!nodes.length) return CS.toast("There's nothing on the page to save yet.");
    const name = ((await CS.prompt("Name this preset", fallbackName || "My preset")) || "").trim();
    if (!name) return;
    const keys = {}, groups = {}, names = S.canvas.data.groups || {};
    const keyOf = gid => keys[gid] || (keys[gid] = "k" + Object.keys(keys).length);
    const clean = nodes.map(n => {
        const c = JSON.parse(JSON.stringify(n));
        // A fixed menu or popup piece keeps its phone layout; everything else follows the page.
        delete c.tablet; delete c.styles.tablet; delete c.locked;
        if (!/^fixed/.test(CS.da(c, "pin") || "")) delete c.styles.mobile;
        c.ref = c.id; delete c.id;
        if (c.group) { c.g = keyOf(c.group); groups[c.g] = names[c.group] || name; delete c.group; }
        if (typeof c.csTarget === "string") { if (nodes.some(m => m.group === c.csTarget)) c.csTarget = "@" + keyOf(c.csTarget); else delete c.csTarget; }
        else if (Array.isArray(c.csTarget)) c.csTarget = c.csTarget.filter(id => ids.includes(id)).map(id => "#" + id);
        if (!c.csTarget && CS.da(c, "click")) CS.setDa(c, "target", null);
        return c;
    });
    try {
        await loadSaved();
        await storeSaved((saved || []).concat([{ id: "p_" + CS.uid().slice(3), name, groups, nodes: clean }]));
        view = "Saved"; query = ""; CS.renderPresets();
        CS.toast("Saved “" + name + "” to Presets.");
    } catch (err) { CS.toast("Couldn't save the preset: " + err.message); }
};

// ---------------------------------------------------------------- events
function init() {
    const pop = $("#cs-widgets"), host = $("#cs-presets"), search = $("#cs-lib-search");
    $("#cs-lib-nav").addEventListener("click", e => {
        const b = e.target.closest("[data-view]"); if (!b) return;
        view = b.dataset.view || null; query = ""; search.value = "";
        try { localStorage.setItem("cs-lib-view", view || ""); } catch (err) { /* private mode */ }
        CS.renderPresets();
        host.scrollTop = 0;
    });
    search.addEventListener("input", () => { query = search.value; CS.renderPresets(); });
    search.addEventListener("keydown", e => { if (e.key === "Escape" && search.value) { e.stopPropagation(); search.value = query = ""; CS.renderPresets(); } });
    host.addEventListener("click", async e => {
        const b = e.target.closest("button"); if (!b) return;
        if (b.dataset.save !== undefined) return CS.savePreset(CS.withGroups(S.sel), "My preset");
        if (b.dataset.del !== undefined) {
            const it = saved[Number(b.dataset.del)];
            if (!(await CS.confirm(`Delete the preset “${it.name}”?`))) return;
            try { await storeSaved(saved.filter(p => p !== it)); CS.renderPresets(); } catch (err) { CS.toast("Couldn't delete: " + err.message); }
            return;
        }
        const c = b.closest(".cs-card[data-cat]");
        if (b.dataset.insert !== undefined && c) {
            const it = itemOf(c.dataset.cat, Number(c.dataset.i));
            if (it) { CS.openPop(null); insert(it); }
        }
    });
    // Hovering a card plays its hover states and animations.
    host.addEventListener("pointerover", e => {
        const c = e.target.closest(".cs-card[data-cat]"); if (!c || c.contains(e.relatedTarget)) return;
        const it = itemOf(c.dataset.cat, Number(c.dataset.i)), t = c.querySelector(".cs-card-thumb");
        if (!it || !tagsOf(it).some(x => /Hover|Animated|Parallax/.test(x))) return;
        t.replaceChildren(thumb(it.nodes, true));
    });
    host.addEventListener("pointerout", e => {
        const c = e.target.closest(".cs-card[data-cat]"); if (!c || c.contains(e.relatedTarget)) return;
        const it = itemOf(c.dataset.cat, Number(c.dataset.i)), t = c.querySelector(".cs-card-thumb");
        if (it && tagsOf(it).some(x => /Hover|Animated|Parallax/.test(x))) t.replaceChildren(thumb(it.nodes, false));
    });
    host.addEventListener("dragstart", e => {
        const c = e.target.closest(".cs-card[data-cat]"); if (!c) return;
        e.dataTransfer.setData("text/cs-preset", c.dataset.cat + "\n" + c.dataset.i);
        e.dataTransfer.effectAllowed = "copy";
        setTimeout(() => pop.classList.add("is-dragging"), 0);
    });
    host.addEventListener("dragend", () => CS.openPop(null));
    const stage = $("#cs-stage");
    stage.addEventListener("dragover", e => {
        if (!e.dataTransfer.types.includes("text/cs-preset")) return;
        e.preventDefault(); e.dataTransfer.dropEffect = "copy";
        $("#cs-board").classList.add("is-dropping");
    });
    stage.addEventListener("drop", e => {
        const v = e.dataTransfer.getData("text/cs-preset");
        if (!v) return;
        e.preventDefault();
        $("#cs-board").classList.remove("is-dropping");
        const [cat, i] = v.split("\n"), it = itemOf(cat, Number(i));
        if (it) insert(it, CS.toBoard(e));
    });
}
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init); else init();
})();
"###;
