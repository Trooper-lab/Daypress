//! Client-side unified state container, AST normalization and history stack (`scripts/core_state.rs`).

pub const JS_CORE_STATE: &str = r###"
(function() {
    const INITIAL_PAGE_META = __PAGE_META_JSON__;
    const INITIAL_IS_TEMPLATE = "__POST_TYPE__".indexOf("template:") === 0;

    window.DayStudioState = {
        // Canonical AST & Post Context
        postId: __POST_ID__,
        postSlug: (INITIAL_PAGE_META && INITIAL_PAGE_META.slug) || "__POST_SLUG__",
        postType: (INITIAL_PAGE_META && INITIAL_PAGE_META.post_type) || "__POST_TYPE__",
        siteTitle: "__SITE_TITLE__",
        pageMeta: INITIAL_PAGE_META || {},
        editorMode: (INITIAL_PAGE_META && INITIAL_PAGE_META.editor_mode) || "blocks",
        isHandoffLocked: false,
        pageMetaDirty: false,
        pageAst: null,
        currentContext: INITIAL_IS_TEMPLATE
            ? { type: "template", id: __POST_ID__, title: (INITIAL_PAGE_META && INITIAL_PAGE_META.title) || "__POST_TITLE__", slug: "__POST_SLUG__", templateType: "__POST_TYPE__".slice(9) }
            : { type: "post", id: __POST_ID__, title: (INITIAL_PAGE_META && INITIAL_PAGE_META.title) || "__POST_TITLE__", slug: (INITIAL_PAGE_META && INITIAL_PAGE_META.slug) || "__POST_SLUG__", postType: (INITIAL_PAGE_META && INITIAL_PAGE_META.post_type) || "__POST_TYPE__" },

        // Active Selection & Modifiers
        activeElementId: null,
        currentBreakpoint: "desktop", // "desktop" | "tablet" | "mobile"
        pseudoState: "default",       // "default" | "hover" | "focus" | "active"
        activeClassSelector: null,
        zoomLevel: 1.0,
        xrayMode: false,
        activeDrawer: "elements",     // "elements" | "navigator" | "templates" | "tokens" | "history" | "settings"
        drawerOpen: true,
        currentInspectorTab: "style", // "style" | "settings"

        // Mutation History Stack
        historyStack: [],
        historyIndex: -1,
        maxHistory: 50,

        // Persistence State
        isDirty: false,
        isSaving: false
    };

    function isTemplateContext() {
        const state = window.DayStudioState;
        if (!state) return false;
        const ctx = state.currentContext || {};
        return ctx.type === "template" || String(state.postType || "").indexOf("template:") === 0;
    }
    window.isTemplateContext = isTemplateContext;

    function normalizeTemplateSlug(raw) {
        const t = raw !== undefined && raw !== null ? String(raw).trim() : "";
        if (!t || t === "default") return "default";
        if (t === "boxed") return "editorial";
        if (["page-template-blank.php", "elementor_canvas", "leeg.php", "page_templates/leeg.php"].includes(t)) return "canvas";
        return t;
    }
    window.normalizeTemplateSlug = normalizeTemplateSlug;

    function syncPageMetaIntoAst(ast, meta) {
        if (!ast || !ast.root || !meta || isTemplateContext()) return;
        if (!ast.root.data || typeof ast.root.data !== "object") ast.root.data = {};
        const d = ast.root.data;
        d.page_template = normalizeTemplateSlug(meta.template);
        if (meta.title !== undefined) d.title = String(meta.title);
        if (meta.slug !== undefined) d.slug = String(meta.slug);
        if (meta.status !== undefined) d.status = String(meta.status || "publish");
        if (meta.seo_title !== undefined) d.seo_title = String(meta.seo_title || "");
        if (meta.seo_description !== undefined) d.seo_description = String(meta.seo_description || "");
        if (meta.seo_keyword !== undefined) d.focus_keyword = String(meta.seo_keyword || "");
        if (meta.seo_canonical !== undefined) d.canonical_url = String(meta.seo_canonical || "");
        if (meta.seo_og_image !== undefined) d.og_image = String(meta.seo_og_image || "");
        if (meta.seo_noindex !== undefined) d.noindex = Boolean(meta.seo_noindex);
    }
    window.syncPageMetaIntoAst = syncPageMetaIntoAst;

    function astContainsCanvasNode(node) {
        if (!node || typeof node !== "object") return false;
        if (node.type === "Canvas") return true;
        if (Array.isArray(node.children)) {
            for (const child of node.children) {
                if (astContainsCanvasNode(child)) return true;
            }
        }
        return false;
    }
    window.astContainsCanvasNode = astContainsCanvasNode;

    function isCanvasHandoffActive() {
        const state = window.DayStudioState;
        if (!state || isTemplateContext()) return false;
        if (state.editorMode === "canvas") return true;
        return astContainsCanvasNode(state.pageAst && state.pageAst.root);
    }
    window.isCanvasHandoffActive = isCanvasHandoffActive;

    function evaluateHandoffGuard() {
        const state = window.DayStudioState;
        const locked = isCanvasHandoffActive();
        state.isHandoffLocked = locked;
        const banner = document.getElementById("daystudio-handoff-banner");
        const zoomWrap = document.getElementById("daystudio-zoom-wrapper");
        const canvas = document.getElementById("daystudio-canvas");
        const dropzone = document.getElementById("daystudio-bottom-dropzone");
        const selChrome = document.getElementById("daystudio-selection-chrome");
        const boxOverlays = document.getElementById("daystudio-box-overlays");
        const btnPublish = document.getElementById("btn-primary-publish");
        const openCanvasBtn = document.getElementById("btn-handoff-open-canvas");
        const pageSettingsBtn = document.getElementById("btn-handoff-page-settings");
        if (openCanvasBtn && state.postId) openCanvasBtn.href = `/d-admin/canvas?post=${state.postId}`;
        if (pageSettingsBtn && state.postId) pageSettingsBtn.href = `/d-admin/post?post=${state.postId}&action=edit&post_type=${encodeURIComponent(state.postType || "page")}`;
        if (banner) banner.style.display = locked ? "flex" : "none";
        if (zoomWrap) zoomWrap.style.display = locked ? "none" : "";
        if (canvas) canvas.style.display = locked ? "none" : "";
        if (dropzone) dropzone.style.display = locked ? "none" : "";
        if (locked) {
            if (selChrome) selChrome.style.display = "none";
            if (boxOverlays) boxOverlays.style.display = "none";
        }
        if (btnPublish) {
            btnPublish.disabled = locked;
            btnPublish.title = locked ? "Owned by Canvas Studio — open in Canvas Studio to edit and save" : "Save Layout to SQLite (Ctrl+S)";
        }
        return locked;
    }
    window.evaluateHandoffGuard = evaluateHandoffGuard;

    // Parse Initial AST
    try {
        const raw = __LAYOUT_JSON_RAW__;
        window.DayStudioState.pageAst = normalizeAst(typeof raw === "string" ? JSON.parse(raw) : raw);
    } catch(e) {
        console.error("Failed to parse initial layout AST, initializing blank", e);
        window.DayStudioState.pageAst = normalizeAst(null);
    }
    syncPageMetaIntoAst(window.DayStudioState.pageAst, window.DayStudioState.pageMeta);

    // -------------------------------------------------------------
    // AST NORMALIZATION
    // -------------------------------------------------------------
    function normalizeAst(ast) {
        if (!ast) ast = { version: 1 };
        if (!ast.root) {
            ast.root = {
                id: "root",
                type: "Root",
                children: [
                    {
                        id: generateId("sec"),
                        type: "Section",
                        styles: { background_color: "#ffffff", padding_top: "60px", padding_bottom: "60px" },
                        children: [
                            {
                                id: generateId("cont"),
                                type: "Container",
                                styles: { text_align: "center" },
                                children: [
                                    {
                                        id: generateId("h"),
                                        type: "Heading",
                                        data: { text: "__POST_TITLE__", level: 1 },
                                        styles: { font_size: "36px", text_color: "#0f172a", margin_bottom: "16px" }
                                    }
                                ]
                            }
                        ]
                    }
                ]
            };
        } else {
            if (ast.root.type === "Section" && (ast.root.id === "root" || !ast.root.styles || !ast.root.styles.background_color)) {
                ast.root.type = "Root";
            }
            if (!ast.root.children) ast.root.children = [];
        }
        // Flatten nested import style objects (padding/typography/background/border) into the flat
        // keys the inspector edits, so edits are never shadowed by stale nested values.
        if (window.DayStyle) window.DayStyle.normalizeTreeStyles(ast.root);
        return ast;
    }
    window.normalizeAst = normalizeAst;

    // ID Generator
    function generateId(prefix) {
        return (prefix || "node") + "_" + Math.random().toString(36).substr(2, 7);
    }
    window.generateId = generateId;

    // -------------------------------------------------------------
    // MUTATION HISTORY ENGINE (UNDO / REDO)
    // -------------------------------------------------------------
    function pushHistorySnapshot() {
        const state = window.DayStudioState;
        if (!state.pageAst) return;
        const snapshot = JSON.stringify(state.pageAst);

        // Discard any redos beyond current index
        if (state.historyIndex < state.historyStack.length - 1) {
            state.historyStack = state.historyStack.slice(0, state.historyIndex + 1);
        }

        state.historyStack.push(snapshot);
        if (state.historyStack.length > state.maxHistory) {
            state.historyStack.shift();
        } else {
            state.historyIndex++;
        }

        markDirty(true);
        updateHistoryButtons();
    }
    window.pushHistorySnapshot = pushHistorySnapshot;

    function undo() {
        const state = window.DayStudioState;
        if (state.historyIndex > 0) {
            state.historyIndex--;
            state.pageAst = JSON.parse(state.historyStack[state.historyIndex]);
            markDirty(true);
            updateHistoryButtons();
            if (window.renderCanvas) window.renderCanvas();
            if (window.renderInspector) window.renderInspector();
            if (window.updateNavigator) window.updateNavigator();
        }
    }
    window.undo = undo;

    function redo() {
        const state = window.DayStudioState;
        if (state.historyIndex < state.historyStack.length - 1) {
            state.historyIndex++;
            state.pageAst = JSON.parse(state.historyStack[state.historyIndex]);
            markDirty(true);
            updateHistoryButtons();
            if (window.renderCanvas) window.renderCanvas();
            if (window.renderInspector) window.renderInspector();
            if (window.updateNavigator) window.updateNavigator();
        }
    }
    window.redo = redo;

    function updateHistoryButtons() {
        const state = window.DayStudioState;
        const btnUndo = document.getElementById("btn-undo");
        const btnRedo = document.getElementById("btn-redo");
        if (btnUndo) {
            if (state.historyIndex > 0) btnUndo.classList.remove("disabled");
            else btnUndo.classList.add("disabled");
        }
        if (btnRedo) {
            if (state.historyIndex < state.historyStack.length - 1) btnRedo.classList.remove("disabled");
            else btnRedo.classList.add("disabled");
        }
    }

    function markDirty(dirty) {
        const state = window.DayStudioState;
        state.isDirty = dirty;
        const pill = document.getElementById("status-save-pill");
        const lbl = document.getElementById("lbl-save-status");
        if (pill && lbl) {
            if (dirty) {
                pill.className = "save-status-pill unsaved";
                lbl.textContent = "Unsaved";
                if (window.scheduleLinterAudit) window.scheduleLinterAudit();
            } else {
                pill.className = "save-status-pill saved";
                lbl.textContent = "Saved";
            }
        }
    }
    window.markDirty = markDirty;

    function updateViewLiveLink() {
        const state = window.DayStudioState;
        const btnLive = document.getElementById("btn-view-live");
        const badge = document.getElementById("badge-template-type");
        const lblTitle = document.getElementById("lbl-template-title");
        const ssrHeader = document.getElementById("daystudio-ssr-header");
        const ssrFooter = document.getElementById("daystudio-ssr-footer");
        const ctx = state.currentContext || {};

        if (badge) badge.textContent = ctx.type === "template" ? (ctx.templateType || "Template") : (ctx.postType || "Page");
        if (lblTitle && ctx.title) lblTitle.textContent = ctx.title;

        // Hide the static SSR header/footer preview shells when editing a Header or Footer template
        // so the header/footer is never rendered twice on the artboard.
        const isHeaderOrFooterTpl = (ctx.type === "template" && ["header", "footer", "section_symbol", "popup"].includes(ctx.templateType))
            || state.postType === "template:header"
            || state.postType === "template:footer"
            || state.postType === "template:section_symbol"
            || state.postType === "template:popup";
        if (ssrHeader) ssrHeader.style.display = isHeaderOrFooterTpl ? "none" : "";
        if (ssrFooter) ssrFooter.style.display = isHeaderOrFooterTpl ? "none" : "";

        if (btnLive) {
            if (ctx.type === "template") {
                btnLive.href = ctx.templateType === "404_page" ? "/404-preview-check" : "/";
            } else if (ctx.slug && ctx.slug !== "__POST_SLUG__") {
                btnLive.href = "/" + ctx.slug.replace(/^\/+|\/+$/g, "") + "/";
            } else if (state.postId) {
                btnLive.href = "/?p=" + state.postId;
            } else {
                btnLive.href = "/";
            }
        }
    }
    window.updateViewLiveLink = updateViewLiveLink;
    document.addEventListener("DOMContentLoaded", () => {
        const ssrHeader = document.getElementById("daystudio-ssr-header");
        const ssrFooter = document.getElementById("daystudio-ssr-footer");
        if (ssrHeader) window.DayStudioState._initialHeaderHtml = ssrHeader.innerHTML;
        if (ssrFooter) window.DayStudioState._initialFooterHtml = ssrFooter.innerHTML;
        updateViewLiveLink();
        evaluateHandoffGuard();
    });

    // Push initial snapshot
    setTimeout(() => {
        pushHistorySnapshot();
        markDirty(false);
        updateViewLiveLink();
    }, 50);

    // -------------------------------------------------------------
    // AST RECURSIVE NODE TRAVERSAL
    // -------------------------------------------------------------
    function findNodeById(id, node) {
        if (!node) node = window.DayStudioState.pageAst ? window.DayStudioState.pageAst.root : null;
        if (!node) return null;
        if (node.id === id) return node;
        if (node.children) {
            for (const child of node.children) {
                const found = findNodeById(id, child);
                if (found) return found;
            }
        }
        return null;
    }
    window.findNodeById = findNodeById;

    function findParentNode(childId, node) {
        if (!node) node = window.DayStudioState.pageAst ? window.DayStudioState.pageAst.root : null;
        if (!node || !node.children) return null;
        for (const child of node.children) {
            if (child.id === childId) return node;
            const parent = findParentNode(childId, child);
            if (parent) return parent;
        }
        return null;
    }
    window.findParentNode = findParentNode;

    function isDescendant(ancestorId, testId) {
        const ancestor = findNodeById(ancestorId);
        if (!ancestor || !ancestor.children) return false;
        for (const child of ancestor.children) {
            if (child.id === testId) return true;
            if (isDescendant(child.id, testId)) return true;
        }
        return false;
    }
    window.isDescendant = isDescendant;
})();
"###;
