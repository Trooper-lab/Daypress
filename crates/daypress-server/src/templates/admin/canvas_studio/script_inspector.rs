//! Canvas Studio inspector: page settings when nothing is selected, element properties for one
//! selection, and align/distribute for several.

pub const JS_INSPECTOR: &str = r###"
(function() {
"use strict";
const CS = window.CS, S = CS.state, $ = CS.$, esc = CS.esc;
const NAMES = { Heading: "Heading", Text: "Text", Image: "Image", Container: "Shape", Button: "Button", Video: "Video", CustomHtml: "Embed", Map: "Map", Form: "Form", NativeForm: "Form" };
const DEV = { desktop: "Desktop", tablet: "Tablet", mobile: "Mobile" };
const I = {
    al: '<svg viewBox="0 0 20 20"><path d="M4 3v14M7 6h9M7 11h5"/></svg>', ac: '<svg viewBox="0 0 20 20"><path d="M10 3v14M5 6h10M7 12h6"/></svg>',
    ar: '<svg viewBox="0 0 20 20"><path d="M16 3v14M4 6h9M8 11h5"/></svg>', at: '<svg viewBox="0 0 20 20"><path d="M3 4h14M6 7v9M11 7v5"/></svg>',
    am: '<svg viewBox="0 0 20 20"><path d="M3 10h14M6 5v10M12 7v6"/></svg>', ab: '<svg viewBox="0 0 20 20"><path d="M3 16h14M6 4v9M11 8v5"/></svg>',
    dh: '<svg viewBox="0 0 20 20"><path d="M3 3v14M17 3v14M8 6v8M12 6v8"/></svg>', dv: '<svg viewBox="0 0 20 20"><path d="M3 3h14M3 17h14M6 8h8M6 12h8"/></svg>',
    tl: '<svg viewBox="0 0 20 20"><path d="M3 5h14M3 10h9M3 15h12"/></svg>', tc: '<svg viewBox="0 0 20 20"><path d="M3 5h14M5.5 10h9M4 15h12"/></svg>',
    tr: '<svg viewBox="0 0 20 20"><path d="M3 5h14M8 10h9M5 15h12"/></svg>'
};

// ---------------------------------------------------------------- field builders
const num = v => (typeof v === "number" ? Math.round(v * 100) / 100 : "");
const fld = (lbl, attrs, val, extra) => `<label class="cs-f"><span${lbl.length > 2 ? ' class="wide"' : ""}>${lbl}</span><input ${attrs} value="${esc(val)}"${extra || ""}></label>`;
const color = (key, val, scope) => `<div class="cs-f"><input type="color" data-${scope || "s"}="${key}" value="${esc(/^#[0-9a-f]{6}$/i.test(val || "") ? val : "#000000")}"><input data-${scope || "s"}="${key}" value="${esc(val || "")}" placeholder="none" spellcheck="false"></div>`;
const sel = (attrs, opts, val) => `<label class="cs-f full"><select ${attrs}>${opts.map(([v, l]) => `<option value="${esc(v)}"${String(v) === String(val) ? " selected" : ""}>${esc(l)}</option>`).join("")}</select></label>`;
const sec = (title, body, aside) => `<div class="cs-sec"><div class="cs-sec-title"><span>${title}</span>${aside || ""}</div>${body}</div>`;
const lab = t => `<label class="cs-label">${t}</label>`;
CS.ui = { fld, color, sel, sec, lab, num };

function pageInspector() {
    const cv = S.canvas, desk = S.bp === "desktop";
    const h = CS.stacked() ? "auto" : Math.round(CS.boardH());
    let html = `<div class="cs-panel-head"><span>Page</span><span class="cs-badge">${DEV[S.bp]}</span></div>`;
    html += sec("Artboard",
        `<div class="cs-grid">${fld("W", 'type="number" disabled', CS.W())}${fld("H", `type="number" min="120" data-page="height"${CS.stacked() ? " disabled" : ""}`, h)}</div>
         ${lab("Background")}${color("background_color", CS.raw(cv, "background_color") || "#ffffff", "cv")}
         ${desk ? lab("Design width") + `<div class="cs-grid">${fld("px", 'type="number" min="320" max="2400" data-page="design_width"', cv.data.design_width || 1200)}</div><p class="cs-note" style="margin-top:6px">Everything is laid out at this width, then scaled to the visitor's screen.</p>` : ""}`);
    if (desk) {
        const wide = CS.px(cv.styles.max_width), centred = !!wide && wide <= CS.W("desktop");
        html += sec("On wide screens",
            `<label class="cs-check"><input type="radio" name="cs-wide" value="scale"${centred ? "" : " checked"}> <span>Fill the window<br><span class="cs-muted">Scales up like the editor shows it, so full width stays full width</span></span></label>
             <label class="cs-check"><input type="radio" name="cs-wide" value="centre"${centred ? " checked" : ""}> <span>Stay at ${CS.W("desktop")} px, centred<br><span class="cs-muted">The background still reaches the screen edges</span></span></label>`);
        const chrome = !CS.isBlankTemplate(S.template);
        const tplVal = CS.canonicalTemplate(S.template);
        const tplOpts = [
            ["default", "Default Template"],
            ["full-width", "Full-Width Clean Canvas"],
            ["landing", "Landing Page Hero"],
            ["editorial", "Editorial Longform"],
            ["canvas", "Canvas (No Header / Footer)"]
        ];
        if (!tplOpts.some(([v]) => v === tplVal)) tplOpts.push([tplVal, tplVal]);
        const settingsHref = `/d-admin/post?post=${encodeURIComponent(S.boot.postId)}&action=edit&post_type=${encodeURIComponent(S.boot.postType || "page")}`;
        html += sec("Site header and footer",
            `<label class="cs-check"><input type="checkbox" name="cs-chrome"${chrome ? " checked" : ""}> Show the site's header and footer</label>
             ${lab("Page template")}${sel('name="cs-template"', tplOpts, tplVal)}
             <p class="cs-note" style="margin-top:8px">${chrome ? "The live page and preview show them around this canvas, which the editor doesn't. Turn this off for a page that is only the canvas." : "The page is only this canvas, as you see it here."}</p>
             <p class="cs-note" style="margin-top:6px"><a class="cs-link" href="${settingsHref}">Page Settings (SEO, Header/Footer, i18n)</a></p>`);
    }
    html += sec("Mobile",
        `<label class="cs-check"><input type="radio" name="cs-mob" value="stack"${cv.data.mobile_stack ? " checked" : ""}> <span>Stack automatically<br><span class="cs-muted">One column, in page order</span></span></label>
         <label class="cs-check"><input type="radio" name="cs-mob" value="free"${cv.data.mobile_stack ? "" : " checked"}> <span>Arrange by hand<br><span class="cs-muted">Its own layout, scaled from desktop until you change it</span></span></label>
         <button class="cs-btn block" data-act="auto-mobile">Rebuild mobile layout from desktop</button>`);
    html += CS.pageMotionSection() + CS.pageInteractionSection();
    if (S.hadOther) html += `<div class="cs-empty">This page also has DayStudio sections. They stay above the artboard on the live page. <a class="cs-link" href="/d-admin/builder?post=${esc(S.boot.postId)}">Open in DayStudio</a></div>`;
    return html + `<div class="cs-empty">Add elements with + at the bottom left. Click one to change it, drag to move.</div>`;
}

function elementInspector(n) {
    const g = p => CS.get(n, p), r = p => CS.raw(n, p), d = n.data || {}, b = CS.box(n.id) || { x: 0, y: 0, w: 0, h: 0 };
    const textual = ["Heading", "Text", "Button"].includes(n.type), autoH = CS.handlesFor(n).length === 2;
    const stacked = CS.stacked();
    let html = `<div class="cs-panel-head"><span>${CS.isLine(n) ? "Line" : NAMES[n.type] || n.type}</span><span class="cs-badge">${DEV[S.bp]}</span></div>`;
    let pos = stacked ? `<p class="cs-note">Mobile is stacking automatically, so position comes from page order.</p>` :
        `<div class="cs-grid">${fld("X", 'type="number" data-frame="x"', num(b.x))}${fld("Y", 'type="number" data-frame="y"', num(b.y))}
         ${fld("W", 'type="number" min="1" data-frame="w"', num(b.w))}${fld("H", `type="number" min="1" data-frame="h"${autoH ? ' disabled title="Text height follows its content"' : ""}`, autoH ? "" : num(b.h), autoH ? ' placeholder="auto"' : "")}
         ${fld("°", 'type="number" data-frame="r"', CS.rot(n))}</div>`;
    if (S.bp !== "desktop" && !stacked) {
        pos += CS.hasOverride(n)
            ? `<div class="cs-row"><span class="cs-muted">Own position on ${DEV[S.bp].toLowerCase()}</span><button class="cs-link" data-act="reset-frame" style="flex:none">Match desktop</button></div>`
            : `<p class="cs-note" style="margin:8px 0 0">Scaled from desktop. Moving it here only changes ${DEV[S.bp].toLowerCase()}.</p>`;
    }
    html += sec("Position and size", pos);

    if (n.type === "Heading" || n.type === "Text" || n.type === "Button") {
        let body = "";
        if (n.type === "Button") body += lab("Label") + `<label class="cs-f full"><input data-d="text" value="${esc(d.text || "")}"></label>`
            + lab("Link") + `<label class="cs-f full"><input data-d="url" value="${esc(d.url || "")}" placeholder="https://"></label>`
            + `<label class="cs-check"><input type="checkbox" data-d-check="target"${d.target === "_blank" ? " checked" : ""}> Open in a new tab</label>`;
        else body += `<p class="cs-note">Double-click the text on the page to edit it.</p>`;
        if (n.type === "Heading") body += lab("Level") + sel('data-d="level"', [[1, "Heading 1"], [2, "Heading 2"], [3, "Heading 3"], [4, "Heading 4"], [5, "Heading 5"], [6, "Heading 6"]], d.level || 2);
        body += lab("Font") + CS.fontSelect(r("font_family") || "");
        body += `<div class="cs-grid" style="margin-top:6px">${sel('data-s="font_weight"', [["300", "Light"], ["400", "Regular"], ["500", "Medium"], ["600", "Semibold"], ["700", "Bold"], ["800", "Extra bold"]], r("font_weight") || "400")}
            ${fld("Size", 'type="number" min="1" data-lpx="font_size"', num(g("font_size")) || "")}
            ${fld("Line", 'type="number" step="0.05" min="0.5" data-s="line_height"', r("line_height") || "")}
            ${fld("Track", 'type="number" step="0.5" data-lpx="letter_spacing"', num(g("letter_spacing")) || 0)}</div>`;
        body += lab("Colour") + color("text_color", r("text_color") || "#16171b");
        if (n.type !== "Button") {
            const a = r("text_align") || "left";
            body += lab("Align") + `<div class="cs-btnrow">${[["left", I.tl], ["center", I.tc], ["right", I.tr]].map(([v, ic]) => `<button data-set-s="text_align" data-v="${v}" aria-pressed="${a === v}" title="Align ${v}">${ic}</button>`).join("")}</div>`;
        }
        html += sec("Text", body);
    }
    if (n.type === "Image") {
        html += sec("Image", `<div class="cs-actions"><button class="cs-btn" data-act="upload">Upload image</button></div>
            ${lab("Image address")}<label class="cs-f full"><input data-d="src" value="${esc(d.src || "")}" placeholder="https://… or /uploads/…"></label>
            ${lab("Description for screen readers")}<label class="cs-f full"><input data-d="alt" value="${esc(d.alt || "")}"></label>
            ${lab("Fit")}${sel('data-s="object_fit"', [["cover", "Fill the frame (crop)"], ["contain", "Fit inside the frame"], ["fill", "Stretch"]], r("object_fit") || "cover")}`);
    }
    if (n.type === "Video") {
        html += sec("Video", `${lab("YouTube or Vimeo link")}<label class="cs-f full"><input data-d="url" value="${esc(d.url || "")}" placeholder="https://youtube.com/watch?v=…"></label>`);
    }
    if (n.type === "Container") html += CS.shapeSection(n);
    else if (n.type === "Button" || n.type === "Image") {
        let body = n.type !== "Image" ? lab("Fill") + color("background_color", r("background_color") || "") : "";
        body += `<div class="cs-grid" style="margin-top:6px">${fld("Radius", 'data-s="border_radius" spellcheck="false"', r("border_radius") || "0")}${fld("Border", 'type="number" min="0" data-border="w"', CS.px(r("border_width")) || 0)}</div>`;
        if (CS.px(r("border_width"))) body += lab("Border colour") + color("border_color", r("border_color") || "#16171b");
        html += sec("Appearance", body);
    }
    html += CS.widgetSection(n) + CS.interactionSections(n) + CS.motionSections(n);
    html += sec("Layer",
        `<div class="cs-grid">${fld("Opacity", 'type="number" min="0" max="100" data-opacity', Math.round((r("opacity") === null ? 1 : Number(r("opacity"))) * 100))}</div>
         <label class="cs-check"><input type="checkbox" data-hide${r("hide_" + S.bp) === true ? " checked" : ""}> Hide on ${DEV[S.bp].toLowerCase()}</label>
         <div class="cs-actions" style="margin-top:10px"><button class="cs-btn" data-act="front" title="Bring to front">Front</button><button class="cs-btn" data-act="forward" title="Bring forward (])">Forward</button><button class="cs-btn" data-act="backward" title="Send backward ([)">Backward</button><button class="cs-btn" data-act="back" title="Send to back">Back</button></div>
         <div class="cs-actions" style="margin-top:6px"><button class="cs-btn" data-act="duplicate">Duplicate</button><button class="cs-btn" data-act="lock">${n.locked ? "Unlock" : "Lock"}</button><button class="cs-btn danger" data-act="delete">Delete</button></div>`);
    return html;
}

function multiInspector() {
    const n = S.sel.length;
    const row = (items) => `<div class="cs-btnrow">${items.map(([a, ic, t]) => `<button data-align="${a}" title="${t}">${ic}</button>`).join("")}</div>`;
    let html = `<div class="cs-panel-head"><span>${CS.selNodes().every(x => x.group && x.group === CS.selNodes()[0].group) ? (((S.canvas.data.groups || {})[CS.selNodes()[0].group]) || "Group") + ` <span class="cs-muted">${n}</span>` : n + " elements"}</span><span class="cs-badge">${DEV[S.bp]}</span></div>`;
    html += sec("Align", row([["l", I.al, "Align left"], ["c", I.ac, "Align centres"], ["r", I.ar, "Align right"]])
        + `<div style="height:6px"></div>` + row([["t", I.at, "Align top"], ["m", I.am, "Align middles"], ["b", I.ab, "Align bottom"]])
        + (n > 2 ? `<div style="height:6px"></div>` + row([["dh", I.dh, "Distribute horizontally"], ["dv", I.dv, "Distribute vertically"]]) : ""));
    const nodes = CS.selNodes(), one = nodes[0].group && nodes.every(x => x.group === nodes[0].group);
    html += sec("Layer", `<div class="cs-actions">${one ? '<button class="cs-btn" data-act="ungroup" title="⇧⌘G">Ungroup</button>' : '<button class="cs-btn" data-act="group" title="⌘G">Group</button>'}<button class="cs-btn" data-act="duplicate">Duplicate</button><button class="cs-btn" data-act="lock">Lock</button><button class="cs-btn danger" data-act="delete">Delete</button></div>`);
    html += CS.multiInteraction(nodes);
    return html;
}

CS.renderInspector = () => {
    const host = $("#cs-inspector");
    if (S.handoff) { host.hidden = true; host.innerHTML = ""; return; }
    if (host.contains(document.activeElement) && document.activeElement.matches("input:not([type=color]):not([type=checkbox]):not([type=radio]):not([type=range]), textarea")) {
        // Keep the field the user is typing in; refresh the frame numbers only.
        const b = S.sel.length === 1 && CS.box(S.sel[0]);
        if (b) [["x", b.x], ["y", b.y], ["w", b.w], ["h", b.h]].forEach(([k, v]) => {
            const f = host.querySelector(`[data-frame="${k}"]`); if (f && f !== document.activeElement && !f.disabled) f.value = Math.round(v);
        });
        return;
    }
    const nodes = CS.selNodes();
    host.hidden = !nodes.length && !S.pagePanel;
    if (host.hidden) { host.innerHTML = ""; return; }
    host.innerHTML = !nodes.length ? pageInspector() : nodes.length === 1 ? elementInspector(nodes[0]) : multiInspector();
};
})();
"###;
