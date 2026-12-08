//! Artboard WYSIWYG DOM Builder for Core Containers and Basic Widgets (`scripts/canvas_render.rs`).

pub const JS_CANVAS_RENDER: &str = r###"
(function() {
    const ALLOWED_SEMANTIC_TAGS = new Set([
        "div", "section", "article", "aside", "nav", "header", "footer", "main",
        "figure", "figcaption", "blockquote", "dl", "dt", "dd", "ol", "ul", "li",
        "p", "span", "cite", "code", "pre", "details", "summary", "address", "time",
        "mark", "small", "strong", "em", "b", "i", "kbd", "sub", "sup",
        "table", "thead", "tbody", "tfoot", "tr", "th", "td", "caption", "hgroup",
        "label", "fieldset", "legend", "button", "h1", "h2", "h3", "h4", "h5", "h6"
    ]);

    function resolveSemanticTag(node, defaultTag) {
        const raw = (
            (node.data && (node.data.html_tag || node.data.tag)) ||
            (node.styles && (node.styles.html_tag || node.styles.tag)) ||
            ""
        ).trim().toLowerCase();
        return ALLOWED_SEMANTIC_TAGS.has(raw) ? raw : defaultTag;
    }

    const ALLOWED_INLINE_TAGS = new Set([
        "em", "strong", "b", "i", "span", "code", "small", "mark", "sub", "sup", "kbd", "br", "cite", "time",
        "svg", "path", "circle", "rect", "line", "polyline", "polygon", "g", "defs", "lineargradient", "stop"
    ]);

    function sanitizeInlineHtml(raw) {
        if (!raw) return "";
        const str = String(raw);
        if (!str.includes("<")) return str;
        const tpl = document.createElement("template");
        tpl.innerHTML = str;
        const cleanTree = (root) => {
            for (const child of Array.from(root.childNodes)) {
                if (child.nodeType === Node.ELEMENT_NODE) {
                    const tag = child.tagName.toLowerCase();
                    if (!ALLOWED_INLINE_TAGS.has(tag)) {
                        const frag = document.createDocumentFragment();
                        while (child.firstChild) frag.appendChild(child.firstChild);
                        cleanTree(frag);
                        child.replaceWith(frag);
                        continue;
                    }
                    for (const attr of Array.from(child.attributes)) {
                        const n = attr.name.toLowerCase();
                        if (n.startsWith("on") || n === "contenteditable" || n === "draggable" || n.startsWith("data-daystudio") || n.startsWith("data-elementor")) {
                            child.removeAttribute(attr.name);
                        }
                    }
                    cleanTree(child);
                }
            }
        };
        cleanTree(tpl.content);
        return tpl.innerHTML;
    }
    window.sanitizeInlineHtml = sanitizeInlineHtml;

    function renderCanvas() {
        const canvas = document.getElementById("daystudio-canvas");
        if (!canvas) return;
        canvas.innerHTML = "";
        if (window.resetStateRules) window.resetStateRules();

        const state = window.DayStudioState;
        if (window.evaluateHandoffGuard && window.evaluateHandoffGuard()) {
            if (window.applyRootBodyStylesToCanvas) window.applyRootBodyStylesToCanvas();
            return;
        }
        if (!state.pageAst || !state.pageAst.root) return;
        if (window.applyRootBodyStylesToCanvas) window.applyRootBodyStylesToCanvas();

        for (const child of (state.pageAst.root.children || [])) {
            const childEl = buildDomNode(child);
            if (childEl) canvas.appendChild(childEl);
        }

        if (window.applyForcedState) window.applyForcedState();
        if (window.updateSelectionChrome) window.updateSelectionChrome();
    }
    window.renderCanvas = renderCanvas;

    function buildDomNode(node) {
        if (!node || node.type === "Canvas") return null;
        let el = null;

        if (window.isProWidget && window.isProWidget(node.type)) {
            el = window.renderProWidget(node);
        } else {
            el = buildStandardNode(node);
        }

        if (!el) return null;

        if (node.id && node.id !== "root" && !node.id.startsWith("daystudio-") && !el.id) {
            el.id = node.id;
        }
        el.dataset.nodeId = node.id;
        el.classList.add("daystudio-node", "node-" + (node.type || "unknown").toLowerCase());

        if (window.applyNodeStyles) window.applyNodeStyles(el, node);
        if (window.applyDynamicCanvasPreview) window.applyDynamicCanvasPreview(el, node);

        const isLocked = node.data && node.data._locked;
        if (node.id !== "root" && !isLocked) {
            el.draggable = true;
            el.setAttribute("draggable", "true");
        }

        el.addEventListener("dragstart", (e) => {
            if (isLocked || node.id === "root") {
                e.preventDefault();
                return;
            }
            e.stopPropagation();
            window._draggedNavNodeId = node.id;
            window._draggedPaletteType = null;
            e.dataTransfer.setData("text/plain", node.id);
            e.dataTransfer.setData("application/x-daystudio-node", node.id);
            e.dataTransfer.effectAllowed = "move";
            el.classList.add("is-dragging");
        });

        el.addEventListener("dragend", (e) => {
            e.stopPropagation();
            el.classList.remove("is-dragging");
            window._draggedNavNodeId = null;
            if (window.hideDropIndicator) window.hideDropIndicator();
        });

        el.addEventListener("dragover", (e) => {
            e.preventDefault();
            e.stopPropagation();
            const draggedNodeId = window._draggedNavNodeId;
            if (draggedNodeId && (draggedNodeId === node.id || (window.isDescendant && window.isDescendant(draggedNodeId, node.id)))) {
                e.dataTransfer.dropEffect = "none";
                return;
            }
            e.dataTransfer.dropEffect = window._draggedPaletteType ? "copy" : "move";
            const rect = el.getBoundingClientRect();
            const relY = e.clientY - rect.top;
            const isContainer = ["Section", "Container", "Column", "Grid", "Flex", "MegaMenuContainer"].includes(node.type);
            let pos = relY < rect.height * 0.5 ? "before" : "after";
            if (isContainer && relY >= rect.height * 0.25 && relY <= rect.height * 0.75) {
                pos = "inside";
            }
            el.dataset.dropPos = pos;
            if (window.showDropIndicator) window.showDropIndicator(el, pos);
        });

        el.addEventListener("dragleave", (e) => {
            e.stopPropagation();
            delete el.dataset.dropPos;
        });

        el.addEventListener("drop", (e) => {
            e.preventDefault();
            e.stopPropagation();
            const pos = el.dataset.dropPos || "after";
            delete el.dataset.dropPos;
            if (window.hideDropIndicator) window.hideDropIndicator();

            const rawText = e.dataTransfer ? e.dataTransfer.getData("text/plain") : "";
            const paletteType = window._draggedPaletteType
                || (e.dataTransfer && e.dataTransfer.getData("application/x-daystudio-palette"))
                || (rawText.startsWith("palette:") ? rawText.slice(8) : null);

            if (paletteType) {
                window._draggedPaletteType = null;
                if (window.insertWidgetRelativeTo) {
                    window.insertWidgetRelativeTo(paletteType, node.id, pos);
                } else if (window.insertWidgetFromPalette) {
                    window.insertWidgetFromPalette(paletteType);
                }
                return;
            }

            const draggedNodeId = window._draggedNavNodeId || rawText;
            if (draggedNodeId && draggedNodeId !== node.id && window.moveNode) {
                window._draggedNavNodeId = null;
                window.moveNode(draggedNodeId, node.id, pos);
            }
        });

        el.addEventListener("click", (e) => {
            if (el.tagName === "A" || e.target.closest("a")) {
                e.preventDefault();
            }
            e.stopPropagation();
            if (window.selectElement) window.selectElement(node.id);
        });

        if (["Heading", "Text", "Button"].includes(node.type) && !isLocked) {
            el.addEventListener("dblclick", (e) => {
                e.stopPropagation();
                if (node.styles && node.styles.raw_settings && node.styles.raw_settings["data-dynamic"]) {
                    if (window.showToast) window.showToast("Bound to Dynamic Field — unbind in Inspector to edit static text", "info");
                    return;
                }
                el.contentEditable = "true";
                el.focus();
                const onBlur = () => {
                    el.removeAttribute("contenteditable");
                    el.removeEventListener("blur", onBlur);
                    if (!node.data) node.data = {};
                    if (node.type === "Text") {
                        node.data.content_html = el.innerHTML;
                    } else {
                        node.data.text = sanitizeInlineHtml(el.innerHTML.trim());
                    }
                    window.markDirty(true);
                    window.pushHistorySnapshot();
                    if (window.renderInspector) window.renderInspector();
                };
                el.addEventListener("blur", onBlur);
            });
        } else if (node.type === "CustomHtml" && !isLocked) {
            el.addEventListener("dblclick", (e) => {
                const target = e.target.closest("h1, h2, h3, h4, h5, h6, p, li, a.btn, a.wp-block-button__link, blockquote");
                if (!target || !el.contains(target)) return;
                e.stopPropagation();
                target.contentEditable = "true";
                target.style.outline = "2px dashed #3b82f6";
                target.focus();
                const onBlur = () => {
                    target.removeAttribute("contenteditable");
                    target.style.outline = "";
                    target.removeEventListener("blur", onBlur);
                    if (!node.data) node.data = {};
                    const clone = el.cloneNode(true);
                    clone.classList.remove("daystudio-node", "node-customhtml", "is-selected", "is-hovered", "is-dragging",
                        "daystudio-hidden-bp", "daystudio-force-hover", "daystudio-force-focus", "daystudio-force-active");
                    (el.dataset.daystudioClasses || "").split(/\s+/).filter(Boolean).forEach(c => clone.classList.remove(c));
                    const baseStyle = el.dataset.daystudioBaseStyle || "";
                    if (baseStyle) clone.setAttribute("style", baseStyle); else clone.removeAttribute("style");
                    clone.removeAttribute("data-daystudio-base-style");
                    clone.removeAttribute("data-daystudio-classes");
                    if (!clone.className) clone.removeAttribute("class");
                    clone.removeAttribute("data-node-id");
                    clone.removeAttribute("draggable");
                    node.data.raw = clone.outerHTML;
                    window.markDirty(true);
                    window.pushHistorySnapshot();
                    if (window.renderInspector) window.renderInspector();
                    if (window.updateNavigator) window.updateNavigator();
                };
                target.addEventListener("blur", onBlur);
            });
        }

        el.addEventListener("mouseenter", (e) => {
            e.stopPropagation();
            if (window.onNodeHover) window.onNodeHover(node.id);
        });

        return el;
    }
    window.buildDomNode = buildDomNode;

    function buildStandardNode(node) {
        let el = null;
        const type = node.type || "Container";

        switch(type) {
            case "Section": {
                el = document.createElement(resolveSemanticTag(node, "section"));
                el.className = "dp-section";
                renderChildren(el, node);
                break;
            }
            case "Container": {
                el = document.createElement(resolveSemanticTag(node, "div"));
                const isBoxed = !!(node.data && node.data.boxed);
                el.className = isBoxed ? "dp-container dp-container-boxed" : "dp-container";
                if (isBoxed) {
                    const inner = document.createElement("div");
                    inner.className = "dp-container-inner";
                    renderChildren(inner, node);
                    el.appendChild(inner);
                } else {
                    renderChildren(el, node);
                }
                break;
            }
            case "Column": {
                el = document.createElement(resolveSemanticTag(node, "div"));
                el.className = "dp-column";
                renderChildren(el, node);
                break;
            }
            case "Grid": {
                el = document.createElement(resolveSemanticTag(node, "div"));
                el.className = "dp-grid";
                renderChildren(el, node);
                break;
            }
            case "Flex": {
                el = document.createElement(resolveSemanticTag(node, "div"));
                el.className = "dp-flex";
                renderChildren(el, node);
                break;
            }
            case "Heading": {
                const level = (node.data && node.data.level) || 2;
                el = document.createElement("h" + level);
                el.className = "dp-heading";
                el.innerHTML = sanitizeInlineHtml((node.data && node.data.text) || "Heading Text");
                break;
            }
            case "Text": {
                el = document.createElement(resolveSemanticTag(node, "div"));
                el.className = "dp-text";
                el.innerHTML = (node.data && node.data.content_html) || "<p>Text content block...</p>";
                break;
            }
            case "Button": {
                const isBtnTag = resolveSemanticTag(node, "a") === "button" && !(node.data && node.data.url);
                el = document.createElement(isBtnTag ? "button" : "a");
                // `html_tag: "a"` is a plain text link (mirrors render/html/basic.rs).
                el.className = (node.styles && node.styles.html_tag === "a") ? "dp-link" : "dp-button";
                if (!isBtnTag) el.href = (node.data && node.data.url) || "#";
                const icon = node.data && node.data.icon ? `<i class="${node.data.icon}"></i> ` : "";
                const labelHtml = sanitizeInlineHtml((node.data && node.data.text) || "Button Action");
                el.innerHTML = icon ? `${icon}<span>${labelHtml}</span>` : labelHtml;
                break;
            }
            case "Image": {
                el = document.createElement("img");
                el.className = "dp-image";
                el.src = (node.data && node.data.src) || "/static/daypress-icon.svg";
                el.alt = (node.data && node.data.alt) || "Image";
                break;
            }
            case "Video": {
                el = document.createElement("div");
                el.className = "dp-video";
                let url = (node.data && node.data.url) || "https://www.youtube.com/embed/dQw4w9WgXcQ";
                const ytMatch = /youtube\.com\/watch\?v=([a-zA-Z0-9_-]+)/.exec(url) || /youtu\.be\/([a-zA-Z0-9_-]+)/.exec(url);
                if (ytMatch) url = `https://www.youtube.com/embed/${ytMatch[1]}`;
                const ratio = String((node.data && node.data.aspect_ratio) || "16:9").replace(":", "/");
                el.innerHTML = `<iframe src="${url}" style="width:100%; aspect-ratio: ${ratio}; border:none; border-radius:8px;" allowfullscreen></iframe>`;
                break;
            }
            case "Spacer": {
                el = document.createElement("div");
                el.className = "dp-spacer";
                const h = (node.data && node.data.height) || 48;
                el.style.height = (typeof h === "number" ? h + "px" : h);
                break;
            }
            case "Divider": {
                el = document.createElement("hr");
                el.className = "dp-divider";
                const lineStyle = (node.data && node.data.style) || "solid";
                el.style.borderTop = `1px ${lineStyle} #cbd5e1`;
                el.style.margin = "20px 0";
                break;
            }
            case "Icon": {
                el = document.createElement("span");
                el.className = "dp-icon";
                const iconClass = (node.data && node.data.name) || "fa-solid fa-star";
                el.innerHTML = `<i class="${iconClass}"></i>`;
                break;
            }
            case "CustomHtml": {
                const rawHtml = (node.data && node.data.raw) || "<section class=\"section white\"><div class=\"container\"><h2>ACF Section</h2></div></section>";
                const tpl = document.createElement("template");
                tpl.innerHTML = rawHtml.trim();
                if (tpl.content.children.length === 1) {
                    el = tpl.content.firstElementChild;
                } else {
                    el = document.createElement("div");
                    el.innerHTML = rawHtml;
                }
                el.querySelectorAll("[data-aos]").forEach(a => a.classList.add("aos-animate"));
                break;
            }
            default: {
                el = document.createElement("div");
                renderChildren(el, node);
            }
        }
        return el;
    }

    function renderChildren(el, node) {
        if (!node.children || !Array.isArray(node.children)) return;
        for (const child of node.children) {
            const childDom = buildDomNode(child);
            if (childDom) el.appendChild(childDom);
        }
    }
})();
"###;
