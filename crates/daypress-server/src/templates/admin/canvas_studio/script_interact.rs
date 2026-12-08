//! Canvas Studio direct manipulation: select, marquee, move (⌥ duplicates), resize, rotate,
//! smart snapping with guides, page height, drops from the widget rail and inline text editing.

pub const JS_INTERACT: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$;
const SNAP = 6;
let sess = null;

/** Pointer position in board px. */
CS.toBoard = e => toBoard(e);
function toBoard(e) {
    const r = $("#cs-board").getBoundingClientRect();
    return { x: (e.clientX - r.left) / S.zoom, y: (e.clientY - r.top) / S.zoom };
}

// ---------------------------------------------------------------- snapping
function targets(exclude) {
    const W = CS.W(), H = $("#cs-board").offsetHeight;
    const xs = [{ v: 0 }, { v: W / 2, c: 1 }, { v: W }], ys = [{ v: 0 }, { v: H / 2, c: 1 }, { v: H }];
    if (S.guides && CS.colLines) { CS.colLines().forEach(v => xs.push({ v })); CS.rowLines().forEach(v => ys.push({ v })); }
    S.canvas.children.forEach(n => {
        if (exclude.includes(n.id)) return;
        const b = CS.box(n.id); if (!b) return;
        xs.push({ v: b.x, b }, { v: b.x + b.w / 2, b, c: 1 }, { v: b.x + b.w, b });
        ys.push({ v: b.y, b }, { v: b.y + b.h / 2, b, c: 1 }, { v: b.y + b.h, b });
    });
    return { xs, ys };
}
/** Best offset that brings one of `edges` onto a target line, within the snap distance. */
function bestSnap(edges, lines) {
    const thr = SNAP / S.zoom;
    let best = null;
    edges.forEach(e => lines.forEach(l => {
        const d = l.v - e;
        if (Math.abs(d) <= thr && (!best || Math.abs(d) < Math.abs(best.d))) best = { d, line: l };
    }));
    return best;
}
function drawGuides(gx, gy, box) {
    const g = $("#cs-guides"), z = S.zoom;
    g.innerHTML = "";
    const add = (cls, prop, v) => { const i = document.createElement("i"); i.className = cls; i.style[prop] = v * z + "px"; g.appendChild(i); };
    if (gx) add("v", "left", gx.line.v);
    if (gy) add("h", "top", gy.line.v);
    // Distance to the sibling the box snapped against, Readymag-style.
    const gap = (a1, a2, pos, horiz) => {
        const len = a2 - a1; if (len < 4) return;
        const b = document.createElement("b"); b.textContent = Math.round(len);
        if (horiz) { b.style.left = (a1 + len / 2) * z + "px"; b.style.top = pos * z + "px"; }
        else { b.style.top = (a1 + len / 2) * z + "px"; b.style.left = pos * z + "px"; }
        g.appendChild(b);
    };
    if (box && gy && gy.line.b) {
        const s = gy.line.b, mid = box.y + box.h / 2;
        if (s.x + s.w <= box.x) gap(s.x + s.w, box.x, mid, true); else if (box.x + box.w <= s.x) gap(box.x + box.w, s.x, mid, true);
    }
    if (box && gx && gx.line.b) {
        const s = gx.line.b, mid = box.x + box.w / 2;
        if (s.y + s.h <= box.y) gap(s.y + s.h, box.y, mid, false); else if (box.y + box.h <= s.y) gap(box.y + box.h, s.y, mid, false);
    }
}
const clearGuides = () => { $("#cs-guides").innerHTML = ""; };

// ---------------------------------------------------------------- pointer sessions
function startMove(e, p) {
    const ids = S.sel.filter(id => !(CS.byId(id) || {}).locked);
    if (!ids.length) return;
    sess = { kind: "move", sx: p.x, sy: p.y, ids, started: false, alt: e.altKey,
             start: ids.map(id => ({ id, b: CS.box(id) })), union: CS.unionBox(ids) };
}
function startResize(e, p, h) {
    const n = CS.selNodes()[0];
    sess = { kind: "resize", h, id: n.id, sx: p.x, sy: p.y, b: CS.box(n.id), rot: CS.rot(n), started: false };
}
function startRotate(e, p) {
    const n = CS.selNodes()[0], b = CS.box(n.id);
    sess = { kind: "rotate", id: n.id, cx: b.x + b.w / 2, cy: b.y + b.h / 2, r0: CS.rot(n), started: false };
}

function onDown(e) {
    if (S.handoff || e.target.closest("#cs-handoff-banner, #cs-mixed-notice")) return;
    if (e.button !== 0 || S.editing && e.target.closest(".is-editing")) return;
    if (S.editing) CS.stopEdit();
    const p = toBoard(e);
    const handle = e.target.closest(".cs-h");
    if (handle) {
        e.preventDefault(); e.stopPropagation();
        if (handle.dataset.h === "rot") startRotate(e, p); else startResize(e, p, handle.dataset.h);
        return;
    }
    if (e.target.closest("#cs-height")) {
        e.preventDefault();
        sess = { kind: "height", sy: e.clientY, h0: $("#cs-board").offsetHeight, started: false };
        return;
    }
    const hit = e.target.closest("#cs-board > [data-id]");
    // Locked elements can't be picked on the page (use Layers); a press goes to the page instead.
    const el = hit && !(CS.byId(hit.dataset.id) || {}).locked ? hit : null;
    if (el) {
        e.preventDefault();
        const id = el.dataset.id;
        // A grouped element brings its whole group along; ⌘-click picks just that element.
        const pick = e.metaKey || e.ctrlKey ? [id] : CS.withGroups([id]);
        if (e.shiftKey) {
            S.sel = S.sel.includes(id) ? S.sel.filter(x => !pick.includes(x)) : S.sel.concat(pick.filter(x => !S.sel.includes(x)));
            CS.render(); return;
        }
        const inGroup = S.sel.length > pick.length && S.sel.includes(id);
        if (!S.sel.includes(id)) { S.sel = pick; CS.render(); }
        if (!CS.stacked()) startMove(e, p);
        // A click (no drag) on one member of a multi-selection narrows it to that member's group.
        if (inGroup && sess) sess.narrowTo = pick;
        else if (inGroup) { S.sel = pick; CS.render(); }
        return;
    }
    if (e.target.closest("#cs-stage") && !e.target.closest("#cs-stack-note")) {
        if (!e.shiftKey && S.sel.length) { S.sel = []; CS.render(); }
        sess = { kind: "marquee", sx: p.x, sy: p.y, base: e.shiftKey ? S.sel.slice() : [], started: false };
    }
}

function onMove(e) {
    if (!sess) return;
    const p = toBoard(e);
    if (!sess.started) {
        const dist = sess.kind === "height" ? Math.abs(e.clientY - sess.sy) : Math.hypot(p.x - (sess.sx || 0), p.y - (sess.sy || 0)) * S.zoom;
        if (sess.kind !== "rotate" && dist < 3) return;
        sess.started = true;
        if (sess.kind !== "marquee") CS.checkpoint();
        if (sess.kind === "move" && sess.alt) duplicateForMove();
        document.body.classList.add(sess.kind === "height" ? "cs-ns" : "cs-busy");
    }
    const noSnap = e.metaKey || e.ctrlKey || !S.snap;
    if (sess.kind === "move") return doMove(p, noSnap);
    if (sess.kind === "resize") return doResize(p, e.shiftKey, noSnap);
    if (sess.kind === "rotate") return doRotate(p, e.shiftKey);
    if (sess.kind === "height") return doHeight(e);
    if (sess.kind === "marquee") return doMarquee(p);
}

function onUp() {
    if (!sess) return;
    const s = sess; sess = null;
    document.body.classList.remove("cs-busy", "cs-ns");
    $("#cs-height").classList.remove("is-active");
    $("#cs-marquee").hidden = true;
    clearGuides();
    if (s.started) {
        CS._swallowClick = true; setTimeout(() => { CS._swallowClick = false; }, 0);
        CS.render();
    } else if (s.narrowTo) {
        S.sel = s.narrowTo; CS.render();
    }
}

function duplicateForMove() {
    const copies = sess.ids.map(id => {
        const n = CS.byId(id), c = CS.clone(n);
        S.canvas.children.splice(S.canvas.children.indexOf(n) + 1, 0, c);
        return c;
    });
    CS.regroup(copies);
    S.sel = copies.map(c => c.id);
    CS.renderBoard();
    sess.ids = S.sel.slice();
    sess.start = sess.start.map((st, i) => ({ id: copies[i].id, b: st.b }));
}

function doMove(p, noSnap) {
    let dx = p.x - sess.sx, dy = p.y - sess.sy;
    const u = sess.union;
    let gx = null, gy = null;
    if (!noSnap) {
        const t = targets(sess.ids);
        gx = bestSnap([u.x + dx, u.x + dx + u.w / 2, u.x + dx + u.w], t.xs);
        gy = bestSnap([u.y + dy, u.y + dy + u.h / 2, u.y + dy + u.h], t.ys);
        if (gx) dx += gx.d;
        if (gy) dy += gy.d;
    }
    sess.start.forEach(({ id, b }) => {
        const n = CS.byId(id);
        CS.setPx(n, "left", b.x + dx); CS.setPx(n, "top", b.y + dy);
        const el = CS.elOf(id); if (el) CS.styleEl(el, n);
    });
    drawGuides(gx, gy, { x: u.x + dx, y: u.y + dy, w: u.w, h: u.h });
    CS.renderSel(`X ${Math.round(u.x + dx)}   Y ${Math.round(u.y + dy)}`);
}

function doResize(p, keepRatio, noSnap) {
    const { h, b, rot } = sess, n = CS.byId(sess.id);
    const rad = rot * Math.PI / 180, cos = Math.cos(rad), sin = Math.sin(rad);
    const wx = p.x - sess.sx, wy = p.y - sess.sy;
    // Pointer delta in the widget's own (rotated) axes.
    const lx = wx * cos + wy * sin, ly = -wx * sin + wy * cos;
    const sx = h.includes("e") ? 1 : h.includes("w") ? -1 : 0;
    const sy = h.includes("s") ? 1 : h.includes("n") ? -1 : 0;
    let w = Math.max(4, b.w + sx * lx), hh = Math.max(2, b.h + sy * ly);
    if (keepRatio && sx && sy) { const k = Math.max(w / b.w, hh / b.h); w = b.w * k; hh = b.h * k; }
    let gx = null, gy = null;
    if (!noSnap && rot === 0) {
        const t = targets([sess.id]);
        if (sx) { const edge = sx > 0 ? b.x + w : b.x + b.w - w; gx = bestSnap([edge], t.xs); if (gx) w += sx * gx.d; }
        if (sy) { const edge = sy > 0 ? b.y + hh : b.y + b.h - hh; gy = bestSnap([edge], t.ys); if (gy) hh += sy * gy.d; }
    }
    // Keep the opposite edge fixed: shift the centre along the rotated axes.
    const dcx = sx * (w - b.w) / 2, dcy = sy * (hh - b.h) / 2;
    const cx = b.x + b.w / 2 + dcx * cos - dcy * sin, cy = b.y + b.h / 2 + dcx * sin + dcy * cos;
    CS.setPx(n, "left", cx - w / 2); CS.setPx(n, "top", cy - hh / 2);
    if (sx) CS.setPx(n, "width", w);
    if (sy) CS.setPx(n, "height", hh);
    const el = CS.elOf(n.id); if (el) CS.styleEl(el, n);
    drawGuides(gx, gy, null);
    const bx = CS.box(n.id);
    CS.renderSel(`${Math.round(bx.w)} × ${Math.round(bx.h)}`);
}

function doRotate(p, step) {
    let deg = Math.atan2(p.y - sess.cy, p.x - sess.cx) * 180 / Math.PI + 90;
    if (step) deg = Math.round(deg / 15) * 15;
    else if (S.snap) { const r = Math.round(deg / 45) * 45; if (Math.abs(r - deg) < 3) deg = r; }
    const n = CS.byId(sess.id);
    CS.setRot(n, deg);
    const el = CS.elOf(n.id); if (el) CS.styleEl(el, n);
    CS.renderSel(`${Math.round(CS.rot(n))}°`);
}

function doHeight(e) {
    const h = Math.max(120, sess.h0 + (e.clientY - sess.sy) / S.zoom);
    CS.setPx(S.canvas, "height", h);
    $("#cs-board").style.height = Math.round(h) + "px";
    $("#cs-height").classList.add("is-active");
    CS.layoutFrame();
}

function doMarquee(p) {
    const m = $("#cs-marquee"), z = S.zoom;
    const x = Math.min(p.x, sess.sx), y = Math.min(p.y, sess.sy), w = Math.abs(p.x - sess.sx), h = Math.abs(p.y - sess.sy);
    Object.assign(m.style, { left: x * z + "px", top: y * z + "px", width: w * z + "px", height: h * z + "px" });
    m.hidden = false;
    const hit = S.canvas.children.filter(n => !n.locked).filter(n => {
        const b = CS.box(n.id);
        return b && b.x < x + w && b.x + b.w > x && b.y < y + h && b.y + b.h > y;
    }).map(n => n.id);
    S.sel = Array.from(new Set(sess.base.concat(CS.withGroups(hit))));
    CS.renderSel();
}

// ---------------------------------------------------------------- inline text editing
CS.startEdit = (id) => {
    const n = CS.byId(id), el = CS.elOf(id);
    if (!n || !el || !["Heading", "Text", "Button"].includes(n.type)) return;
    S.editing = id;
    el.classList.add("is-editing");
    el.contentEditable = n.type === "Text" ? "true" : "plaintext-only";
    el.focus();
    const range = document.createRange(); range.selectNodeContents(el);
    const sel = window.getSelection(); sel.removeAllRanges(); sel.addRange(range);
    CS.renderSel();
};
CS.stopEdit = () => {
    const id = S.editing; if (!id) return;
    S.editing = null;
    const n = CS.byId(id), el = CS.elOf(id);
    if (!n || !el) return CS.render();
    el.contentEditable = "false";
    el.classList.remove("is-editing");
    const before = JSON.stringify(n.data);
    const next = Object.assign({}, n.data);
    if (n.type === "Text") next.content_html = el.innerHTML.trim() || "<p></p>";
    else next.text = el.innerText.replace(/\s+\n/g, "\n").trim();
    if (JSON.stringify(next) !== before) { CS.checkpoint(); n.data = next; }
    CS.render();
};

// ---------------------------------------------------------------- drop from the rail
function initDrop() {
    const stage = $("#cs-stage");
    CS.$$(".cs-tool[data-tool]").forEach(t => {
        t.addEventListener("dragstart", e => { e.dataTransfer.setData("text/cs-tool", t.dataset.tool); e.dataTransfer.effectAllowed = "copy"; });
        t.addEventListener("click", () => { CS.openPop(null); CS.addAtCenter(t.dataset.tool); });
        // Fade the popover so the page under it can take the drop; close it once the drag ends.
        t.addEventListener("dragstart", () => setTimeout(() => $("#cs-widgets").classList.add("is-dragging"), 0));
        t.addEventListener("dragend", () => CS.openPop(null));
    });
    stage.addEventListener("dragover", e => {
        if (!e.dataTransfer.types.includes("text/cs-tool")) return;
        e.preventDefault(); e.dataTransfer.dropEffect = "copy";
        $("#cs-board").classList.add("is-dropping");
    });
    stage.addEventListener("dragleave", e => { if (!stage.contains(e.relatedTarget)) $("#cs-board").classList.remove("is-dropping"); });
    stage.addEventListener("drop", e => {
        const tool = e.dataTransfer.getData("text/cs-tool");
        $("#cs-board").classList.remove("is-dropping");
        if (!tool) return;
        e.preventDefault();
        const p = toBoard(e);
        CS.addWidget(tool, p.x, p.y);
    });
}

document.addEventListener("pointerdown", onDown, true);
document.addEventListener("pointermove", onMove);
document.addEventListener("pointerup", onUp);
document.addEventListener("pointercancel", onUp);
document.addEventListener("click", e => { if (CS._swallowClick) { e.stopPropagation(); e.preventDefault(); } }, true);
document.addEventListener("dblclick", e => {
    if (S.handoff) return;
    const el = e.target.closest("#cs-board > [data-id]");
    if (el && !S.editing && !(CS.byId(el.dataset.id) || {}).locked) CS.startEdit(el.dataset.id);
});
document.addEventListener("dragstart", e => { if (e.target.closest && e.target.closest("#cs-board")) e.preventDefault(); });
CS.initDrop = initDrop;
})();
"###;
