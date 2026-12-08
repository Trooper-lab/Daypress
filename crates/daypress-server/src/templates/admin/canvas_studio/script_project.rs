//! Canvas Studio Devices panel and Project settings: title, description, address, password,
//! save as preset, export, publish. Every field saves to the page through the REST API.

pub const JS_PROJECT: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$, esc = CS.esc;
const ICON = {
    desktop: '<svg viewBox="0 0 24 24"><rect x="3" y="4.5" width="18" height="12" rx="1.2"/><path d="M8.5 20h7M12 16.5V20"/></svg>',
    tablet: '<svg viewBox="0 0 24 24"><rect x="5.5" y="3" width="13" height="18" rx="1.8"/><path d="M11 18h2"/></svg>',
    mobile: '<svg viewBox="0 0 24 24"><rect x="7.5" y="3" width="9" height="18" rx="1.8"/><path d="M11.2 18h1.6"/></svg>'
};
S.description = S.boot.description || "";
S.password = S.boot.password || "";
S.template = S.boot.template || "";
S.prevTemplate = S.boot.prevTemplate || "";

// ---------------------------------------------------------------- devices
const ownCount = bp => S.canvas.children.filter(n => n.styles[bp] && Object.keys(n.styles[bp]).length).length;
CS.renderDevices = () => {
    $("#cs-devices-ico").innerHTML = ICON[S.bp];
    const host = $("#cs-devices"); if (!host) return;
    const note = {
        desktop: "Primary",
        tablet: ownCount("tablet") ? `${ownCount("tablet")} moved here` : "Follows desktop",
        mobile: S.canvas.data.mobile_stack ? "Stacks in one column" : ownCount("mobile") ? `${ownCount("mobile")} moved here` : "Follows desktop"
    };
    host.innerHTML = ["desktop", "tablet", "mobile"].map(bp =>
        `<button class="cs-dev" data-bp="${bp}" role="tab" aria-selected="${S.bp === bp}"><span class="w">${CS.W(bp)}</span>${ICON[bp]}<span class="n">${note[bp]}</span></button>`).join("");
};

/** A page address from any text: accents become plain letters ("café" → "cafe"), other
 *  scripts keep their letters, and everything else becomes single hyphens. */
CS.slugify = (text) => String(text || "").normalize("NFKD").replace(/\p{M}+/gu, "").toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-+|-+$/g, "").slice(0, 190);

// ---------------------------------------------------------------- project settings
CS.renderProject = () => {
    const live = S.status === "publish", focus = document.activeElement;
    if (focus !== $("#cs-title")) $("#cs-title").value = S.title;
    if (focus !== $("#cs-desc")) $("#cs-desc").value = S.description;
    if (focus !== $("#cs-slug")) $("#cs-slug").value = S.slug;
    if (focus !== $("#cs-pw")) $("#cs-pw").value = S.password;
    let host = (S.boot.siteUrl || location.origin).replace(/^https?:\/\//, "").replace(/\/$/, "");
    $("#cs-site-url").textContent = host + "/";
    const pw = !!S.password || S.pwOpen;
    $("#cs-pw-switch").setAttribute("aria-checked", String(pw));
    $("#cs-pw-field").hidden = !pw;
    $("#cs-proj-state").textContent = live
        ? (S.password ? "Live, behind a password. Changes go live as they save." : "Live. Changes go live as they save.")
        : "Draft. Only people who edit this site can see it.";
    const pub = $("#cs-publish");
    pub.textContent = live ? "Unpublish" : "Publish";
    pub.classList.toggle("is-live", live);
    const fullSettings = $("#cs-full-settings");
    if (fullSettings) {
        fullSettings.href = `/d-admin/post?post=${encodeURIComponent(S.boot.postId)}&action=edit&post_type=${encodeURIComponent(S.boot.postType || "page")}`;
    }
};
async function saveMeta(fields, okMsg) {
    try {
        const j = await CS.savePageMeta(fields);
        if (j && j.slug) S.slug = j.slug;
        CS.setLink(j && j.link, S.slug);
        if (okMsg) CS.toast(okMsg);
        CS.renderProject(); CS.renderMenu();
        return true;
    } catch (err) { CS.toast("Couldn't save: " + err.message); CS.renderProject(); return false; }
}

/** Downloads the page as a standalone HTML file, as visitors get it. */
CS.exportHtml = exportHtml;
async function exportHtml() {
    if (S.dirty || S.saving) await (S.dirty ? CS.save(true) : S.saving);
    try {
        const res = await fetch($("#cs-preview").getAttribute("href"), { credentials: "same-origin" });
        if (!res.ok) throw new Error(S.status === "publish" ? res.statusText : "publish the page first");
        let html = await res.text();
        // Make root-relative files absolute so the export opens on its own.
        html = html.replace(/(\s(?:src|href)=["'])\/(?!\/)/g, "$1" + location.origin + "/");
        const a = document.createElement("a");
        a.href = URL.createObjectURL(new Blob([html], { type: "text/html" }));
        a.download = (S.slug || "page") + ".html";
        document.body.appendChild(a); a.click(); a.remove();
        setTimeout(() => URL.revokeObjectURL(a.href), 4000);
        CS.toast("Downloaded " + a.download + ".");
    } catch (err) { CS.toast("Couldn't export: " + err.message); }
}

function init() {
    $("#cs-devices").addEventListener("click", e => { const b = e.target.closest("[data-bp]"); if (b) CS.setDevice(b.dataset.bp); });
    const title = $("#cs-title"), desc = $("#cs-desc"), slug = $("#cs-slug"), pw = $("#cs-pw");
    [title, slug, pw].forEach(i => i.addEventListener("keydown", e => { if (e.key === "Enter") i.blur(); }));
    title.addEventListener("change", async () => {
        const v = title.value.trim() || "Untitled";
        if (await saveMeta({ title: v }, "Renamed.")) { S.title = v; document.title = v + " · Canvas Studio"; CS.renderProject(); CS.renderMenu(); }
    });
    desc.addEventListener("change", async () => { const v = desc.value.trim(); if (await saveMeta({ seo_description: v }, "Description saved.")) S.description = v; });
    slug.addEventListener("change", async () => {
        const v = CS.slugify(slug.value);
        if (!v) return CS.renderProject();
        await saveMeta({ slug: v }, "Address saved.");
    });
    $("#cs-pw-switch").addEventListener("click", async () => {
        if (S.password) { if (await saveMeta({ password: "" }, "Password removed. Anyone can see the page.")) { S.password = ""; S.pwOpen = false; CS.renderProject(); } return; }
        S.pwOpen = !S.pwOpen; CS.renderProject();
        if (S.pwOpen) pw.focus();
    });
    pw.addEventListener("change", async () => {
        const v = pw.value.trim();
        if (await saveMeta({ password: v }, v ? "Password set. Visitors need it to see the page." : "Password removed.")) { S.password = v; S.pwOpen = !!v; CS.renderProject(); }
    });
    $("#cs-publish").addEventListener("click", () => CS.togglePublish());
    $("#cs-export").addEventListener("click", exportHtml);
    $("#cs-page-settings").addEventListener("click", () => { CS.openPop(null); S.sel = []; S.pagePanel = true; CS.render(); });
    $("#cs-save-template").addEventListener("click", () => CS.savePreset && CS.savePreset(S.canvas.children.map(n => n.id), S.title));
}
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init); else init();
})();
"###;
