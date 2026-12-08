//! Canvas Studio keyboard shortcuts, clipboard, device switching and start-up.

pub const JS_KEYS: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$, $$ = CS.$$;

CS.copy = (cut) => {
    const nodes = CS.selNodes(); if (!nodes.length) return;
    S.clip = JSON.stringify(nodes);
    try { localStorage.setItem("cs-clip", S.clip); } catch (e) {}
    if (cut) CS.remove();
};
CS.paste = () => {
    let raw = S.clip;
    try { raw = localStorage.getItem("cs-clip") || raw; } catch (e) {}
    if (!raw) return;
    let nodes; try { nodes = JSON.parse(raw); } catch (e) { return; }
    CS.change(() => {
        const copies = nodes.map(n => CS.clone(n));
        copies.forEach(c => {
            // Pasting onto the same spot as the original offsets it so both stay visible.
            if (S.canvas.children.some(o => o.styles.left === c.styles.left && o.styles.top === c.styles.top)) {
                ["left", "top"].forEach(k => { const v = CS.px(c.styles[k]); if (v !== null) c.styles[k] = (v + 16) + "px"; });
            }
            S.canvas.children.push(c);
        });
        CS.regroup(copies);
        S.sel = copies.map(c => c.id);
    });
};

CS.setDevice = (bp) => {
    if (S.bp === bp) return;
    if (S.editing) CS.stopEdit();
    S.bp = bp; S.autoFit = true;
    if (S.blocks && CS.stacked()) CS.toggleBlocks(false);
    CS.render();
    if (CS.renderGuidesCard && CS.openPopName() === "guides") CS.renderGuidesCard();
    $("#cs-stage").scrollTo(0, 0);
};

function typing(e) {
    const t = e.target;
    return t && (t.isContentEditable || /^(INPUT|SELECT|TEXTAREA)$/.test(t.tagName));
}
document.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey, k = e.key;
    if (S.handoff) {
        if (k === "Escape" && CS.openPopName()) CS.openPop(null);
        return;
    }
    if (mod && k.toLowerCase() === "s") { e.preventDefault(); if (S.editing) CS.stopEdit(); CS.save(); return; }
    if (S.editing) { if (k === "Escape") { e.preventDefault(); CS.stopEdit(); } return; }
    if (typing(e)) return;
    if (!$("#cs-help").hidden) { if (k === "Escape") $("#cs-help").hidden = true; return; }
    if (k === "Escape" && CS.openPopName()) { CS.openPop(null); return; }
    if (k === "Escape" && S.commenting) { CS.toggleComments(false); return; }
    if (k === "Escape" && S.blocks) { CS.toggleBlocks(false); return; }
    const lk = k.toLowerCase();
    if (mod && lk === "z") { e.preventDefault(); e.shiftKey ? CS.redo() : CS.undo(); return; }
    if (mod && lk === "y") { e.preventDefault(); CS.redo(); return; }
    if (mod && lk === "d") { e.preventDefault(); CS.duplicate(); return; }
    if (mod && lk === "c") { CS.copy(false); return; }
    if (mod && lk === "x") { CS.copy(true); return; }
    if (mod && lk === "v") { e.preventDefault(); CS.paste(); return; }
    if (mod && lk === "a") { e.preventDefault(); S.sel = S.canvas.children.filter(n => !n.locked).map(n => n.id); CS.render(); return; }
    if (mod && e.shiftKey && lk === "l") { e.preventDefault(); CS.toggleLock(); return; }
    if (mod && lk === "g") { e.preventDefault(); e.shiftKey ? CS.ungroup() : CS.group(); return; }
    if (mod && k === "0") { e.preventDefault(); CS.setZoom(CS.fitZoom(), true); return; }
    if (mod && (k === "=" || k === "+")) { e.preventDefault(); CS.setZoom(S.zoom * 1.25); return; }
    if (mod && k === "-") { e.preventDefault(); CS.setZoom(S.zoom / 1.25); return; }
    if (mod) return;
    if (k === "Backspace" || k === "Delete") { e.preventDefault(); CS.remove(); return; }
    if (k === "Escape") { S.sel = []; S.pagePanel = false; CS.render(); return; }
    if (e.altKey && !S.sel.length && (k === "ArrowLeft" || k === "ArrowRight")) { e.preventDefault(); CS.stepPage(k === "ArrowLeft" ? -1 : 1); return; }
    if (k.startsWith("Arrow")) {
        e.preventDefault();
        const st = e.shiftKey ? 10 : 1;
        CS.nudge(k === "ArrowLeft" ? -st : k === "ArrowRight" ? st : 0, k === "ArrowUp" ? -st : k === "ArrowDown" ? st : 0);
        return;
    }
    if (k === "Enter" && S.sel.length === 1) { e.preventDefault(); CS.startEdit(S.sel[0]); return; }
    if (k === "]") return CS.reorder(e.shiftKey ? "front" : "forward");
    if (k === "[") return CS.reorder(e.shiftKey ? "back" : "backward");
    if (k === "}") return CS.reorder("front");
    if (k === "{") return CS.reorder("back");
    if (k === "1") return CS.setDevice("desktop");
    if (k === "2") return CS.setDevice("tablet");
    if (k === "3") return CS.setDevice("mobile");
    if (lk === "s") return CS.toggleOpt("snap");
    if (lk === "h") return CS.toggleOpt("guides");
    if (lk === "x") return CS.toggleOpt("sizes");
    if (lk === "l") return CS.toggleLayers();
    if (lk === "g") return CS.toggleOpt("grid");
    if (lk === "t") return CS.addAtCenter("text");
    if (lk === "d") return CS.togglePop("devices");
    if (lk === "p") return CS.togglePop("project");
    if (lk === "b") return CS.toggleBlocks();
    if (lk === "c") return CS.toggleComments();
    if (k === "?") return CS.togglePop("help");
});

/** Preview opens the page on this host, whatever site address the settings hold. */
CS.setLink = (link, slug) => {
    let path = "";
    try { if (link) path = new URL(link, location.origin).pathname + new URL(link, location.origin).search; } catch (e) {}
    if (!path || path === "/") path = slug ? "/" + slug + "/" : "/?p=" + S.boot.postId;
    $("#cs-preview").href = path;
};
function start() {
    CS.initDock();
    CS.initDrop();
    window.CSInit.initInspector();
    window.CSInit.initLayers();
    const dismissMixed = $("[data-dismiss-mixed]");
    if (dismissMixed) dismissMixed.addEventListener("click", () => { const n = $("#cs-mixed-notice"); if (n) n.hidden = true; });
    if (S.handoff) {
        const hb = $("#cs-handoff-banner"); if (hb) hb.hidden = false;
        const fr = $("#cs-frame"); if (fr) fr.hidden = true;
        const sn = $("#cs-stack-note"); if (sn) sn.hidden = true;
    }
    CS.setDirty(false);
    CS.render();
    // Images load after the first layout; redraw the selection once they have a size.
    $("#cs-board").addEventListener("load", () => CS.renderSel(), true);
    if (location.hash === "#menu" || location.hash === "#settings") { history.replaceState(null, "", location.pathname + location.search); CS.openPop("project"); }
    if (S.fresh && !S.handoff) CS.hint("A blank page. Press + at the bottom left to add widgets.");
}
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start); else start();
})();
"###;
