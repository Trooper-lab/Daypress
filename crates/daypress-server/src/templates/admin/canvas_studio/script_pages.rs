//! Canvas Studio pages: the Pages panel with live thumbnails, page-to-page navigation, and new,
//! duplicate and delete. A "project" is every canvas page this user can edit, oldest first.

pub const JS_PAGES: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$, esc = CS.esc;
const pages = S.pages = (S.boot.pages || []).slice();
const here = () => pages.findIndex(p => p.id === S.boot.postId);
const I = {
    dup: '<svg viewBox="0 0 20 20"><rect x="6.5" y="6.5" width="10" height="10" rx="1.5"/><path d="M13.5 6.5V4.8c0-.7-.6-1.3-1.3-1.3H4.8c-.7 0-1.3.6-1.3 1.3v7.4c0 .7.6 1.3 1.3 1.3h1.7"/></svg>',
    set: '<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="2.6"/><path d="M10 2.5v2M10 15.5v2M2.5 10h2M15.5 10h2M4.7 4.7l1.4 1.4M13.9 13.9l1.4 1.4M4.7 15.3l1.4-1.4M13.9 6.1l1.4-1.4"/></svg>',
    del: '<svg viewBox="0 0 20 20"><path d="m5 5 10 10M15 5 5 15"/></svg>'
};

/** The page's Canvas node in editor shape, or null. */
function canvasOf(p) {
    if (p.id === S.boot.postId) return S.canvas;
    if (p._cv !== undefined) return p._cv;
    const kids = p.layout && p.layout.root && p.layout.root.children || [];
    const raw = kids.find(n => n.type === "Canvas");
    return (p._cv = raw ? CS.normalizeCanvas(JSON.parse(JSON.stringify(raw))) : null);
}
/** A scaled-down desktop render of a page, drawn with the editor's own renderer. */
function thumb(p, width) {
    const cv = canvasOf(p), box = document.createElement("div");
    box.className = "cs-thumb-board";
    if (!cv) { box.style.cssText = "inset:0;width:100%;height:100%;background:#fff"; return box; }
    const keep = [S.bp, S.canvas];
    S.bp = "desktop"; S.canvas = cv;
    try {
        const W = CS.W("desktop");
        box.style.width = W + "px";
        box.style.height = (CS.px(cv.styles.height) || 800) + "px";
        box.style.background = cv.styles.background_color || "#fff";
        box.style.transform = `scale(${width / W})`;
        cv.children.forEach(n => { const el = CS.makeEl(n); CS.styleEl(el, n); if (el.classList.contains("is-hidden")) return; box.appendChild(el); });
    } finally { S.bp = keep[0]; S.canvas = keep[1]; }
    return box;
}

CS.renderPages = () => {
    const list = $("#cs-pages-list"), cur = here();
    list.innerHTML = "";
    pages.forEach((p, i) => {
        const li = document.createElement("li");
        if (i === cur) li.className = "is-current";
        li.innerHTML = `<div class="cs-thumb-wrap"><button class="cs-thumb" data-open="${p.id}" aria-label="Open ${esc(p.title || "Untitled")}"></button>
            <div class="cs-thumb-acts"><button data-dup="${p.id}" title="Duplicate page">${I.dup}</button><button data-set="${p.id}" title="Page settings">${I.set}</button><button data-del="${p.id}" title="Delete page">${I.del}</button></div></div>
            <div class="cs-page-meta"><b>${i + 1}.</b><span class="ttl">${esc(p.title || "Untitled")}</span>${p.status === "publish" ? "" : ' <span class="draft">· Draft</span>'}<br>/${esc(p.slug || "")}</div>`;
        list.appendChild(li);
        const t = li.querySelector(".cs-thumb");
        t.appendChild(thumb(p, 264));
    });
    navArrows();
    const curLi = list.querySelector(".is-current");
    if (curLi) curLi.scrollIntoView({ block: "nearest" });
};

function navArrows() {
    const cur = here(), first = cur <= 0, last = cur < 0 || cur >= pages.length - 1;
    $("#cs-pages-prev").disabled = first; $("#cs-pages-next").disabled = last;
    $("#cs-prev").hidden = first; $("#cs-next").hidden = last;
}
/** Saves pending work, then opens another page in the editor. */
CS.goPage = async (id, hash) => {
    if (S.dirty || S.saving) { await (S.dirty ? CS.save(true) : S.saving); if (S.dirty) return CS.toast("Couldn't save this page, so it stays open."); }
    location.href = "/d-admin/canvas?post=" + id + (hash || "");
};
CS.stepPage = (d) => {
    const i = here() + d;
    if (i >= 0 && i < pages.length) CS.goPage(pages[i].id);
};

/** Copies `p` into a new draft page, preserving template, overrides, SEO, media and editor mode. */
async function duplicate(p) {
    CS.toast("Duplicating…");
    try {
        if (p.id === S.boot.postId && (S.dirty || S.saving)) {
            await (S.dirty ? CS.save(true) : S.saving);
        }
        const res = await CS.api(`/wp-json/daypress/v1/posts/${p.id}/duplicate`, { method: "POST" });
        const j = await res.json().catch(() => ({}));
        if (!res.ok || !j.id) throw new Error(j.message || res.statusText);
        const src = p.id === S.boot.postId ? S.layout : p.layout;
        const layout = src ? JSON.parse(JSON.stringify(src)) : null;
        if (layout && layout.root) layout.root.id = "root_" + j.id;
        pages.splice(pages.indexOf(p) + 1, 0, {
            id: j.id,
            title: (j.title && j.title.rendered) || ((p.title || "Untitled") + " (Copy)"),
            slug: j.slug || "",
            status: j.status || "draft",
            layout
        });
        CS.renderPages();
        CS.toast("Duplicated as a draft.");
    } catch (err) { CS.toast("Couldn't duplicate: " + err.message); }
}
async function remove(p) {
    if (!(await CS.confirm(`Delete “${p.title || "Untitled"}”? It moves to the trash, so you can still restore it from Pages in the dashboard.`))) return;
    try {
        const coll = p.restBase || (p.id === S.boot.postId ? CS.restColl() : "pages");
        const res = await CS.api(`/wp-json/wp/v2/${encodeURIComponent(coll)}/${p.id}`, { method: "DELETE" });
        if (!res.ok) { const e = await res.json().catch(() => ({})); throw new Error(e.message || res.statusText); }
        const i = pages.indexOf(p);
        pages.splice(i, 1);
        if (p.id === S.boot.postId) {
            S.dirty = false; clearTimeout(S.autoT);
            const next = pages[Math.min(i, pages.length - 1)];
            location.href = next ? "/d-admin/canvas?post=" + next.id : "/d-admin/canvas";
            return;
        }
        CS.renderPages();
        CS.toast("Page deleted.");
    } catch (err) { CS.toast("Couldn't delete: " + err.message); }
}
async function create() {
    try {
        const res = await CS.api("/wp-json/wp/v2/pages", { method: "POST", body: JSON.stringify({ title: "Page " + (pages.length + 1), status: "draft", content: "", editor_mode: "canvas" }) });
        const j = await res.json().catch(() => ({}));
        if (!res.ok || !j.id) throw new Error(j.message || res.statusText);
        CS.goPage(j.id, "#settings");
    } catch (err) { CS.toast("Couldn't create a page: " + err.message); }
}

function init() {
    const list = $("#cs-pages-list");
    list.addEventListener("click", e => {
        const b = e.target.closest("button"); if (!b) return;
        const find = id => pages.find(p => p.id === Number(id));
        if (b.dataset.open) { const id = Number(b.dataset.open); if (id !== S.boot.postId) CS.goPage(id); else CS.openPop(null); }
        else if (b.dataset.dup) duplicate(find(b.dataset.dup));
        else if (b.dataset.del) remove(find(b.dataset.del));
        else if (b.dataset.set) { const id = Number(b.dataset.set); if (id === S.boot.postId) CS.openPop("project"); else CS.goPage(id, "#settings"); }
    });
    $("#cs-page-new").addEventListener("click", create);
    $("#cs-pages-prev").addEventListener("click", () => CS.stepPage(-1));
    $("#cs-pages-next").addEventListener("click", () => CS.stepPage(1));
    $("#cs-prev").addEventListener("click", () => CS.stepPage(-1));
    $("#cs-next").addEventListener("click", () => CS.stepPage(1));
    navArrows();
    // Keep this page's entry current after a rename, address change or publish.
    const sync = () => { const p = pages[here()]; if (p) { p.title = S.title; p.slug = S.slug; p.status = S.status; } };
    const baseProject = CS.renderProject;
    CS.renderProject = () => { baseProject(); sync(); };
}
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init); else init();
})();
"###;
