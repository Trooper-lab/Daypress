//! Canvas Studio rendering: the board at the current device width, its widgets, zoom, and the
//! selection chrome drawn over it.

pub const JS_RENDER: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$;

const PH_VID = '<svg viewBox="0 0 24 24"><rect x="3.5" y="5.5" width="17" height="13" rx="1.5"/><path d="m10.5 9.5 4 2.5-4 2.5z"/></svg>';

function textHtml(n) {
    const html = (n.data && n.data.content_html) || "";
    // The editor only shows the text; scripts and handlers in stored HTML never run here.
    const t = document.createElement("template");
    t.innerHTML = html;
    t.content.querySelectorAll("script,style,iframe,object,embed").forEach(e => e.remove());
    t.content.querySelectorAll("*").forEach(e => Array.from(e.attributes).forEach(a => { if (/^on/i.test(a.name)) e.removeAttribute(a.name); }));
    return t.innerHTML;
}

/** The same wireframe the live page shows for a picture that isn't chosen yet. */
const WIRE = '<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><rect x="0" y="0" width="100" height="100" fill="none" vector-effect="non-scaling-stroke"/><path d="M0 0L100 100M100 0L0 100" vector-effect="non-scaling-stroke"/></svg>';
function makeEl(n) {
    let el;
    const d = n.data || {};
    switch (n.type) {
        case "Heading": {
            const lvl = Math.min(6, Math.max(1, parseInt(d.level, 10) || 2));
            el = document.createElement("h" + lvl);
            el.textContent = d.text || "";
            break;
        }
        case "Text": el = document.createElement("div"); el.innerHTML = textHtml(n); break;
        case "Image":
            if (d.src) { el = document.createElement("img"); el.src = d.src; el.alt = d.alt || ""; el.draggable = false; }
            else { el = document.createElement("div"); el.innerHTML = `<div class="cs-ph cs-ph-wire">${WIRE}<span>Picture</span></div>`; }
            break;
        case "Button": el = document.createElement("a"); el.textContent = d.text || "Button"; break;
        case "Video":
            el = document.createElement("div"); el.className = "cs-video";
            el.innerHTML = `<div class="cs-ph"><div>${PH_VID}<br>${d.url ? CS.esc(d.url.replace(/^https?:\/\//, "").slice(0, 40)) : "Video: add a YouTube or Vimeo link"}</div></div>`;
            break;
        default:
            el = CS.extraEl && CS.extraEl(n);
            if (el) break;
            el = document.createElement("div");
            if (n.type !== "Container") el.innerHTML = `<div class="cs-ph"><div>${CS.esc(n.type)}</div></div>`;
    }
    el.dataset.id = n.id;
    return el;
}

const unit = v => v === null ? "" : typeof v === "number" ? v + "px" : v;
/** Applies `n`'s styles for the current device, mirroring the public renderer. */
CS.styleEl = (el, n) => {
    const st = el.style, g = p => CS.get(n, p), r = p => CS.raw(n, p);
    const stacked = CS.stacked();
    st.cssText = "";
    if (stacked) {
        st.position = "relative";
        st.maxWidth = "100%";
        const w = CS.px(n.styles.width), h = CS.px(n.styles.height);
        if (w && h) { st.width = "100%"; st.aspectRatio = `${w} / ${h}`; }
    } else {
        st.position = "absolute";
        ["left", "top", "width", "height", "right", "bottom"].forEach(p => { st[p] = unit(g(p)); });
        st.transform = r("transform") || "";
    }
    st.fontSize = unit(g("font_size"));
    st.letterSpacing = unit(g("letter_spacing"));
    st.borderRadius = unit(g("border_radius"));
    const map = {
        background_color: "background", text_color: "color", font_family: "fontFamily", font_weight: "fontWeight",
        line_height: "lineHeight", text_align: "textAlign", font_style: "fontStyle", text_transform: "textTransform",
        opacity: "opacity", object_fit: "objectFit", box_shadow: "boxShadow", display: "display",
        align_items: "alignItems", justify_content: "justifyContent", text_decoration: "textDecoration",
        border_width: "borderWidth", border_style: "borderStyle", border_color: "borderColor",
        padding_top: "paddingTop", padding_right: "paddingRight", padding_bottom: "paddingBottom", padding_left: "paddingLeft",
        margin_top: "marginTop", margin_bottom: "marginBottom", filter: "filter"
    };
    Object.keys(map).forEach(k => { const v = r(k); if (v !== null) st[map[k]] = v; });
    if (n.type === "Video") { st.background = st.background || "#16171b"; }
    el.classList.toggle("is-hidden", !!r("hide_" + S.bp) && String(r("hide_" + S.bp)) !== "false");
    el.classList.toggle("is-locked", !!n.locked);
};
CS.makeEl = makeEl;

/** Re-renders everything. */
CS.render = () => {
    CS.renderBoard();
    CS.renderSel();
    if (CS.renderInspector) CS.renderInspector();
    if (CS.renderLayers) CS.renderLayers();
    CS.renderTop();
};

CS.renderBoard = () => {
    if (S.handoff) return;
    const board = $("#cs-board"), cv = S.canvas, stacked = CS.stacked();
    board.innerHTML = "";
    board.classList.toggle("is-stacked", stacked);
    board.style.width = CS.W() + "px";
    board.style.height = stacked ? "auto" : CS.boardH() + "px";
    board.style.background = CS.raw(cv, "background_color") || "#ffffff";
    cv.children.forEach(n => { const el = makeEl(n); CS.styleEl(el, n); board.appendChild(el); });
    $("#cs-stack-note").hidden = !stacked;
    $("#cs-height").hidden = stacked;
    CS.layoutFrame();
};

/** Sizes the zoomed frame around the board, draws the grid and writes the device label.
 *  Desktop at fit fills the window edge to edge; other devices sit framed in the middle. */
CS.layoutFrame = () => {
    const board = $("#cs-board"), frame = $("#cs-frame");
    if (S.autoFit) S.zoom = CS.fitZoom();
    const z = S.zoom, w = CS.W(), h = board.offsetHeight;
    board.style.transform = `scale(${z})`;
    frame.style.width = w * z + "px";
    frame.style.height = h * z + "px";
    const framed = !(S.bp === "desktop" && S.autoFit);
    $("#cs-stage-inner").classList.toggle("is-framed", framed);
    $("#cs-zoom-val").textContent = Math.round(z * 100) + "%";
    const names = { desktop: "Desktop", tablet: "Tablet", mobile: "Mobile" };
    $("#cs-device-label").textContent = framed ? `${names[S.bp]} · ${w} × ${Math.round(h)} px` : "";
    $("#cs-height span").textContent = Math.round(h) + " px";
    const g = $("#cs-grid"), cell = CS.gridSize() * z;
    g.hidden = !S.grid || CS.stacked();
    g.style.backgroundImage = "linear-gradient(to right, rgba(255,255,255,.75) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,.75) 1px, transparent 1px),"
        + "linear-gradient(to right, rgba(255,255,255,.35) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,.35) 1px, transparent 1px)";
    const major = cell * CS.gridMajor();
    g.style.backgroundSize = `${major}px ${major}px, ${major}px ${major}px, ${cell}px ${cell}px, ${cell}px ${cell}px`;
};
CS.fitZoom = () => {
    const stage = $("#cs-stage");
    if (S.bp === "desktop") return Math.max(0.1, Math.min(2, stage.clientWidth / CS.W()));
    return Math.max(0.1, Math.min(1, (stage.clientWidth - 128) / CS.W()));
};
CS.setZoom = (z, auto) => {
    S.autoFit = !!auto;
    S.zoom = Math.max(0.1, Math.min(4, z));
    CS.layoutFrame(); CS.renderSel();
};

CS.elOf = id => $(`#cs-board > [data-id="${id}"]`);
/** A widget's box in board px, read from the laid-out element. */
CS.box = (id) => {
    const el = CS.elOf(id);
    if (!el) return null;
    return { x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight };
};
CS.unionBox = (ids) => {
    const bs = ids.map(CS.box).filter(Boolean);
    if (!bs.length) return null;
    const x = Math.min(...bs.map(b => b.x)), y = Math.min(...bs.map(b => b.y));
    const r = Math.max(...bs.map(b => b.x + b.w)), btm = Math.max(...bs.map(b => b.y + b.h));
    return { x, y, w: r - x, h: btm - y };
};
/** Which resize handles a widget offers: text grows with its content, so only width. */
CS.handlesFor = (n) => {
    if (n.type === "Text" || n.type === "Heading") return CS.isSet(n.styles.height) ? ["nw", "n", "ne", "e", "se", "s", "sw", "w"] : ["e", "w"];
    return ["nw", "n", "ne", "e", "se", "s", "sw", "w"];
};

/** Draws selection boxes, handles and the live readout. */
CS.renderSel = (readout) => {
    const host = $("#cs-sel"), z = S.zoom;
    host.innerHTML = "";
    if (S.handoff) return;
    const nodes = CS.selNodes();
    if (!nodes.length || S.editing) return;
    const stacked = CS.stacked();
    const draw = (b, cls, rot) => {
        const d = document.createElement("div");
        d.className = "cs-box" + (cls ? " " + cls : "");
        Object.assign(d.style, { left: b.x * z + "px", top: b.y * z + "px", width: b.w * z + "px", height: b.h * z + "px" });
        if (rot) d.style.transform = `rotate(${rot}deg)`;
        host.appendChild(d);
        return d;
    };
    if (nodes.length === 1) {
        const n = nodes[0], b = CS.box(n.id);
        if (!b) return;
        const d = draw(b, "", stacked ? 0 : CS.rot(n));
        if (!readout && S.sizes) readout = Math.round(b.w) + " × " + Math.round(b.h);
        if (n.locked) {
            const k = document.createElement("span"); k.className = "cs-lockbadge"; k.title = "Locked";
            k.innerHTML = '<svg viewBox="0 0 12 12"><rect x="2.5" y="5.5" width="7" height="5" rx="1"/><path d="M4 5.5V4a2 2 0 0 1 4 0v1.5"/></svg>';
            d.appendChild(k);
        } else if (!stacked) {
            CS.handlesFor(n).concat(["rot"]).forEach(h => {
                const k = document.createElement("i"); k.className = "cs-h"; k.dataset.h = h; d.appendChild(k);
            });
        }
        if (readout) { const r = document.createElement("div"); r.className = "cs-readout"; r.textContent = readout; d.appendChild(r); }
        return;
    }
    nodes.forEach(n => { const b = CS.box(n.id); if (b) draw(b, "", stacked ? 0 : CS.rot(n)).style.borderColor = "rgba(61,90,254,0.5)"; });
    const u = CS.unionBox(S.sel);
    if (u) {
        const d = draw(u, "is-group", 0);
        if (!readout && S.sizes) readout = Math.round(u.w) + " × " + Math.round(u.h);
        if (readout) { const r = document.createElement("div"); r.className = "cs-readout"; r.textContent = readout; d.appendChild(r); }
    }
};

CS.renderTop = () => {
    CS.$$("#cs-devices button").forEach(b => b.setAttribute("aria-selected", String(b.dataset.bp === S.bp)));
    const nodes = CS.selNodes();
    $("#cs-sel-lock").disabled = !nodes.length;
    $("#cs-sel-lock").setAttribute("aria-pressed", String(!!nodes.length && nodes.every(n => n.locked)));
    $("#cs-sel-lock").dataset.tip = nodes.length && nodes.every(n => n.locked) ? "Unlock selection (⇧⌘L)" : "Lock selection (⇧⌘L)";
    CS.$$(".cs-tgl").forEach(b => b.setAttribute("aria-pressed", String(!!S[b.dataset.tgl])));
    if (CS.renderCols) CS.renderCols();
    if (CS.renderDevices) CS.renderDevices();
    if (CS.renderProject && !$("#cs-project").hidden) CS.renderProject();
};
})();
"###;
