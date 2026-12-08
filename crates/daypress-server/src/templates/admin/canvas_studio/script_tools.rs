//! Canvas Studio actions and wiring: inspector edits, arrange/align, clipboard, mobile rebuild,
//! image upload and publishing.

pub const JS_TOOLS: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$, $$ = CS.$$;
const FRAME_KEYS = ["left", "top", "width", "height", "right", "bottom", "transform"];

// ---------------------------------------------------------------- actions
const sel = () => CS.selNodes();
const kids = () => S.canvas.children;
CS.remove = () => { if (!S.sel.length) return; CS.change(() => { S.canvas.children = kids().filter(n => !S.sel.includes(n.id)); S.sel = []; CS.tidyGroups(); }); };
CS.duplicate = (nodes, offset) => {
    nodes = nodes || sel(); if (!nodes.length) return;
    CS.change(() => {
        const copies = nodes.map(n => {
            const c = CS.clone(n);
            S.canvas.children.push(c);
            const b = CS.box(n.id);
            if (b && offset !== 0) { CS.setPx(c, "left", b.x + 16); CS.setPx(c, "top", b.y + 16); }
            return c;
        });
        CS.regroup(copies);
        S.sel = copies.map(c => c.id);
    });
};
CS.reorder = (how) => {
    if (!S.sel.length) return;
    CS.change(() => {
        const list = kids(), picked = list.filter(n => S.sel.includes(n.id)), rest = list.filter(n => !S.sel.includes(n.id));
        if (how === "front") S.canvas.children = rest.concat(picked);
        else if (how === "back") S.canvas.children = picked.concat(rest);
        else {
            const step = how === "forward" ? 1 : -1, arr = list.slice();
            const idxs = arr.map((n, i) => S.sel.includes(n.id) ? i : -1).filter(i => i >= 0);
            (step > 0 ? idxs.reverse() : idxs).forEach(i => {
                const j = i + step;
                if (j < 0 || j >= arr.length || S.sel.includes(arr[j].id)) return;
                [arr[i], arr[j]] = [arr[j], arr[i]];
            });
            S.canvas.children = arr;
        }
    });
};
CS.align = (how) => {
    const nodes = sel(); if (!nodes.length) return;
    const u = nodes.length === 1 ? { x: 0, y: 0, w: CS.W(), h: CS.boardH() } : CS.unionBox(S.sel);
    CS.change(() => {
        const boxes = nodes.map(n => ({ n, b: CS.box(n.id) }));
        if (how === "dh" || how === "dv") {
            const H = how === "dh", key = H ? "x" : "y", len = H ? "w" : "h";
            boxes.sort((a, b) => a.b[key] - b.b[key]);
            const total = boxes.reduce((s, o) => s + o.b[len], 0), gap = (u[len] - total) / (boxes.length - 1);
            let at = u[key];
            boxes.forEach(o => { CS.setPx(o.n, H ? "left" : "top", at); at += o.b[len] + gap; });
            return;
        }
        boxes.forEach(({ n, b }) => {
            if (how === "l") CS.setPx(n, "left", u.x);
            if (how === "c") CS.setPx(n, "left", u.x + (u.w - b.w) / 2);
            if (how === "r") CS.setPx(n, "left", u.x + u.w - b.w);
            if (how === "t") CS.setPx(n, "top", u.y);
            if (how === "m") CS.setPx(n, "top", u.y + (u.h - b.h) / 2);
            if (how === "b") CS.setPx(n, "top", u.y + u.h - b.h);
        });
    });
};
let lastNudge = 0;
CS.nudge = (dx, dy) => {
    if (!S.sel.length || CS.stacked()) return;
    if (Date.now() - lastNudge > 700) CS.checkpoint();
    lastNudge = Date.now();
    sel().filter(n => !n.locked).forEach(n => { const b = CS.box(n.id); CS.setPx(n, "left", b.x + dx); CS.setPx(n, "top", b.y + dy); });
    CS.render();
};

/** Locks the selection, or unlocks it when every selected element is already locked. */
CS.toggleLock = () => {
    const nodes = sel(); if (!nodes.length) return;
    const unlock = nodes.every(n => n.locked);
    CS.change(() => nodes.forEach(n => { if (unlock) delete n.locked; else n.locked = true; }));
    CS.hint(unlock ? "Unlocked." : "Locked. Pick it from Layers to change it.");
};

/** Lays every element out in one column on mobile, as a starting point to adjust by hand. */
CS.autoMobile = () => CS.change(() => {
    const cv = S.canvas, M = 20, avail = 375 - 2 * M;
    cv.data.mobile_stack = false;
    S.bp = "desktop"; CS.renderBoard();
    const order = kids().map(n => ({ n, b: CS.box(n.id), fs: CS.px(CS.raw(n, "font_size")), ls: CS.px(CS.raw(n, "letter_spacing")) }))
        .filter(o => o.b && o.n.styles.hide_mobile !== true)
        .sort((a, b) => (a.b.y - b.b.y) || (a.b.x - b.b.x));
    kids().forEach(n => { if (n.styles.mobile) FRAME_KEYS.concat(["font_size", "letter_spacing"]).forEach(k => delete n.styles.mobile[k]); });
    S.bp = "mobile"; CS.renderBoard();
    let y = 28;
    order.forEach(({ n, b, fs, ls }) => {
        const L = n.styles.mobile = n.styles.mobile || {};
        const sized = CS.isSet(n.styles.height);
        const w = n.type === "Button" ? Math.min(b.w, avail) : !sized || b.w >= 200 || b.h <= 4 ? avail : b.w;
        L.left = M + "px"; L.top = Math.round(y) + "px"; L.width = Math.round(w) + "px";
        if (sized) L.height = Math.max(1, Math.round(b.h <= 4 ? b.h : b.h * w / b.w)) + "px";
        if (fs) { const m = Math.max(Math.min(fs, 16), fs * 0.5); L.font_size = Math.round(m) + "px"; if (ls) L.letter_spacing = Math.round(ls * m / fs * 10) / 10 + "px"; }
        const el = CS.elOf(n.id); CS.styleEl(el, n);
        y += el.offsetHeight + 24;
    });
    cv.styles.mobile = cv.styles.mobile || {};
    cv.styles.mobile.height = Math.max(400, Math.round(y + 4)) + "px";
    S.sel = [];
});

async function upload(file) {
    const n = sel()[0]; if (!n || !file) return;
    CS.toast("Uploading " + file.name + "…");
    const fd = new FormData(); fd.append("file", file, file.name);
    try {
        const res = await fetch("/wp-json/wp/v2/media", { method: "POST", credentials: "same-origin", headers: { "X-WP-Nonce": S.boot.nonce || "" }, body: fd });
        const j = await res.json().catch(() => ({}));
        if (!res.ok || !j.source_url) throw new Error(j.message || res.statusText);
        CS.change(() => { n.data.src = j.source_url; if (!n.data.alt) n.data.alt = (j.alt_text || file.name.replace(/\.[^.]+$/, "")); });
        CS.toast("Image added.");
    } catch (err) { CS.toast("Upload failed: " + err.message); }
}

CS.togglePublish = togglePublish;
async function togglePublish() {
    const next = S.status === "publish" ? "draft" : "publish";
    try {
        if (S.dirty || S.saving) await (S.dirty ? CS.save() : S.saving);
        if (S.dirty && next === "publish") throw new Error("the latest changes didn't save, so the page wasn't published");
        const j = await CS.savePageMeta({ status: next });
        CS.setLink(j.link, j.slug);
        S.status = next; CS.showStatus(); CS.render(); CS.renderMenu(); CS.renderProject();
        CS.toast(next === "publish" ? "Published. The page is live." : "Switched to draft. The page is no longer public.");
    } catch (err) { CS.toast("Couldn't change status: " + err.message); }
}

// ---------------------------------------------------------------- inspector events
function applyField(t) {
    const nodes = sel(), v = t.value.trim();
    if (t.dataset.page) return CS.change(() => {
        if (t.dataset.page === "height") { const h = Math.max(120, Number(v) || 800); CS.setPx(S.canvas, "height", h); }
        else S.canvas.data.design_width = Math.max(320, Math.min(2400, parseInt(v, 10) || 1200));
    });
    if (t.dataset.cv) return CS.change(() => { S.canvas.styles[t.dataset.cv] = v || "#ffffff"; });
    if (!nodes.length) return;
    CS.change(() => nodes.forEach(n => {
        if (t.dataset.frame) {
            const k = t.dataset.frame, x = Number(v);
            if (!isFinite(x) || v === "") return;
            if (k === "x") CS.setPx(n, "left", x);
            if (k === "y") CS.setPx(n, "top", x);
            if (k === "w") CS.setPx(n, "width", Math.max(1, x));
            if (k === "h") CS.setPx(n, "height", Math.max(1, x));
            if (k === "r") CS.setRot(n, x);
        } else if (t.dataset.lpx) {
            if (v === "") delete CS.layer(n)[t.dataset.lpx]; else CS.layer(n)[t.dataset.lpx] = Number(v) + "px";
        } else if (t.dataset.s) {
            if (v === "") delete n.styles[t.dataset.s]; else n.styles[t.dataset.s] = v;
        } else if (t.dataset.d) {
            n.data = n.data || {};
            n.data[t.dataset.d] = t.dataset.d === "level" ? parseInt(v, 10) : t.value;
        } else if (t.dataset.dCheck !== undefined) {
            n.data.target = t.checked ? "_blank" : "_self";
        } else if (t.dataset.border) {
            const w = Math.max(0, Number(v) || 0);
            if (w) { n.styles.border_width = w + "px"; n.styles.border_style = "solid"; n.styles.border_color = n.styles.border_color || "#16171b"; }
            else { delete n.styles.border_width; delete n.styles.border_style; delete n.styles.border_color; }
        } else if (t.dataset.opacity !== undefined) {
            const o = Math.max(0, Math.min(100, Number(v)));
            if (o >= 100) delete n.styles.opacity; else n.styles.opacity = String(o / 100);
        } else if (t.dataset.hide !== undefined) {
            if (t.checked) n.styles["hide_" + S.bp] = true; else delete n.styles["hide_" + S.bp];
        }
    }));
}
function rememberPrevTemplate() {
    if (!CS.isBlankTemplate(S.template)) {
        S.prevTemplate = String(S.template || "").trim() || "default";
    } else if (!S.prevTemplate || CS.isBlankTemplate(S.prevTemplate)) {
        S.prevTemplate = "default";
    }
    return S.prevTemplate;
}
function initInspector() {
    const host = $("#cs-inspector");
    host.addEventListener("change", e => {
        const t = e.target;
        if (t.name === "cs-mob") return CS.change(() => { S.canvas.data.mobile_stack = t.value === "stack"; });
        if (t.name === "cs-wide") return CS.change(() => { if (t.value === "scale") delete S.canvas.styles.max_width; else S.canvas.styles.max_width = CS.W("desktop") + "px"; });
        if (t.name === "cs-chrome") {
            const checked = t.checked;
            const prevState = S.template;
            const prevRemembered = S.prevTemplate;
            let payload, nextTpl;
            if (!checked) {
                const prev = rememberPrevTemplate();
                nextTpl = "canvas";
                payload = { template: "canvas", meta: { _daypress_prev_template: prev } };
            } else {
                const restored = (S.prevTemplate && !CS.isBlankTemplate(S.prevTemplate)) ? S.prevTemplate : "default";
                nextTpl = restored;
                payload = { template: restored };
            }
            return CS.savePageMeta(payload).then(() => {
                S.template = nextTpl;
                CS.toast(checked ? "The site header and footer show on this page." : "This page is now only the canvas.");
                CS.renderInspector();
            }).catch(err => {
                S.template = prevState;
                S.prevTemplate = prevRemembered;
                t.checked = !checked;
                CS.renderInspector();
                CS.toast("Couldn't save: " + err.message);
            });
        }
        if (t.name === "cs-template") {
            const nextVal = t.value;
            const prevState = S.template;
            const prevRemembered = S.prevTemplate;
            let payload;
            if (CS.isBlankTemplate(nextVal)) {
                const prev = rememberPrevTemplate();
                payload = { template: "canvas", meta: { _daypress_prev_template: prev } };
            } else {
                S.prevTemplate = nextVal;
                payload = { template: nextVal };
            }
            return CS.savePageMeta(payload).then(() => {
                S.template = nextVal;
                CS.toast("Page template updated.");
                CS.renderInspector();
            }).catch(err => {
                S.template = prevState;
                S.prevTemplate = prevRemembered;
                CS.renderInspector();
                CS.toast("Couldn't save: " + err.message);
            });
        }
        if (CS.onInteractionChange(t) || CS.onMotionChange(t) || CS.onExtraChange(t)) return;
        if (t.matches("input, select")) applyField(t);
    });
    host.addEventListener("input", e => {
        // Colour pickers preview live; the change event records history.
        const t = e.target;
        if (CS.onInteractionInput(t) || CS.onMotionInput(t) || CS.onExtraInput(t) || t.dataset.x !== undefined) return;
        if (t.type !== "color") return;
        const key = t.dataset.s || t.dataset.cv;
        if (t.dataset.cv) S.canvas.styles[key] = t.value; else sel().forEach(n => { n.styles[key] = t.value; });
        CS.renderBoard(); CS.renderSel();
        const txt = t.parentElement.querySelector("input:not([type=color])"); if (txt) txt.value = t.value;
    });
    host.addEventListener("keydown", e => { if (e.key === "Enter" && e.target.matches("input")) { e.target.blur(); } });
    host.addEventListener("click", e => {
        const b = e.target.closest("button"); if (!b) return;
        if (CS.onInteractionClick(b) || CS.onMotionClick(b) || CS.onExtraClick(b)) return;
        if (b.dataset.setS) return CS.change(() => sel().forEach(n => { n.styles[b.dataset.setS] = b.dataset.v; }));
        if (b.dataset.align) return CS.align(b.dataset.align);
        const act = b.dataset.act;
        if (act === "delete") CS.remove();
        else if (act === "duplicate") CS.duplicate();
        else if (["front", "back", "forward", "backward"].includes(act)) CS.reorder(act);
        else if (act === "reset-frame") CS.change(() => sel().forEach(n => { const l = n.styles[S.bp]; if (l) FRAME_KEYS.forEach(k => delete l[k]); }));
        else if (act === "upload") $("#cs-file").click();
        else if (act === "auto-mobile") { CS.autoMobile(); CS.toast("Mobile layout rebuilt from desktop. Adjust anything by hand."); }
        else if (act === "toggle-publish") togglePublish();
        else if (act === "lock") CS.toggleLock();
        else if (act === "group") CS.group();
        else if (act === "ungroup") CS.ungroup();
    });
    $("#cs-file").addEventListener("change", e => { upload(e.target.files[0]); e.target.value = ""; });
}

window.CSInit = { initInspector, FRAME_KEYS };
})();
"###;
