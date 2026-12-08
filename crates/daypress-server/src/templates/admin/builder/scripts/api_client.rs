//! SQLite dual-write persistence and Theme Builder REST API client (`scripts/api_client.rs`).

pub const JS_API_CLIENT: &str = r###"
(function() {
    const restNonce = () => (window.wpApiSettings && window.wpApiSettings.nonce) || "";

    window.StudioApi = {
        // -------------------------------------------------------------
        // LAYOUT PERSISTENCE (ZERO MOCK / SQLITE DUAL-WRITE)
        // -------------------------------------------------------------
        async saveLayout() {
            const state = window.DayStudioState;
            if (state.isHandoffLocked || (window.isCanvasHandoffActive && window.isCanvasHandoffActive())) {
                if (window.showToast) window.showToast("This page is owned by Canvas Studio — open in Canvas Studio to save");
                return;
            }
            if (state.isSaving) return;
            state.isSaving = true;

            const pill = document.getElementById("status-save-pill");
            const lbl = document.getElementById("lbl-save-status");
            const btnSaveText = document.getElementById("btn-save-text");

            if (pill) pill.className = "save-status-pill saving";
            if (lbl) lbl.textContent = "Saving...";
            if (btnSaveText) btnSaveText.textContent = "Saving...";

            try {
                const targetEndpoint = state.currentContext.type === "template"
                    ? `/wp-json/daypress/v1/templates/${state.currentContext.id}`
                    : `/wp-json/daypress/v1/layout/${state.postId}`;

                const targetMethod = state.currentContext.type === "template" ? "PUT" : "POST";

                const bodyPayload = state.currentContext.type === "template"
                    ? {
                        title: state.currentContext.title,
                        layout: state.pageAst,
                        layout_json: state.pageAst,
                        status: "publish"
                    }
                    : {
                        layout: state.pageAst,
                        layout_json: state.pageAst
                    };

                const res = await fetch(targetEndpoint, {
                    method: targetMethod,
                    headers: {
                        "Content-Type": "application/json",
                        "X-WP-Nonce": restNonce()
                    },
                    credentials: "include",
                    body: JSON.stringify(bodyPayload)
                });

                if (res.ok) {
                    if (state.currentContext.type !== "template" && state.pageMetaDirty && state.postId > 0) {
                        const rootData = (state.pageAst && state.pageAst.root && state.pageAst.root.data) || {};
                        const pt = String(state.postType || "page");
                        const wpRestCollection = pt === "post" ? "posts" : (pt === "page" ? "pages" : pt);
                        const rawTpl = rootData.page_template;
                        const templateVal = (rawTpl === undefined || rawTpl === null || rawTpl === "default") ? "" : String(rawTpl);
                        const metaRes = await fetch(`/wp-json/wp/v2/${wpRestCollection}/${state.postId}`, {
                            method: "POST",
                            headers: { "Content-Type": "application/json", "X-WP-Nonce": restNonce() },
                            credentials: "include",
                            body: JSON.stringify({
                                title: state.currentContext.title,
                                slug: state.currentContext.slug,
                                status: rootData.status || (state.pageMeta && state.pageMeta.status) || "publish",
                                template: templateVal,
                                seo_title: rootData.seo_title || "",
                                seo_description: rootData.seo_description || "",
                                seo_keyword: rootData.focus_keyword || "",
                                seo_canonical: rootData.canonical_url || "",
                                seo_og_image: rootData.og_image || "",
                                seo_noindex: Boolean(rootData.noindex)
                            })
                        }).catch(() => null);
                        if (metaRes && metaRes.ok) {
                            const savedPost = await metaRes.json().catch(() => null);
                            if (savedPost && state.pageMeta) {
                                state.pageMeta.title = (savedPost.title && savedPost.title.rendered) || state.currentContext.title;
                                state.pageMeta.slug = savedPost.slug || state.currentContext.slug;
                                state.pageMeta.status = savedPost.status || rootData.status || "publish";
                                state.pageMeta.template = savedPost.template !== undefined ? savedPost.template : templateVal;
                                state.pageMeta.seo_title = savedPost.seo_title || "";
                                state.pageMeta.seo_description = savedPost.seo_description || "";
                                state.pageMeta.seo_keyword = savedPost.seo_keyword || "";
                                state.pageMeta.seo_canonical = savedPost.seo_canonical || "";
                                state.pageMeta.seo_og_image = savedPost.seo_og_image || "";
                                state.pageMeta.seo_noindex = Boolean(savedPost.seo_noindex);
                            }
                            state.pageMetaDirty = false;
                        }
                    }
                    window.markDirty(false);
                    if (btnSaveText) btnSaveText.textContent = "Publish";
                    if (window.showToast) window.showToast("Layout & Page Settings saved to SQLite");
                } else {
                    const errJson = await res.json().catch(() => ({}));
                    console.error("Save error response:", errJson);
                    if (pill) pill.className = "save-status-pill unsaved";
                    if (lbl) lbl.textContent = "Failed";
                    if (btnSaveText) btnSaveText.textContent = "Retry";
                    if (window.showToast) window.showToast("Save failed: " + (errJson.message || res.statusText));
                }
            } catch(err) {
                console.error("Network exception saving layout:", err);
                if (pill) pill.className = "save-status-pill unsaved";
                if (lbl) lbl.textContent = "Error";
                if (btnSaveText) btnSaveText.textContent = "Retry";
                if (window.showToast) window.showToast("Network error saving layout");
            } finally {
                state.isSaving = false;
            }
        },

        // -------------------------------------------------------------
        // THEME BUILDER REST API METHODS
        // -------------------------------------------------------------
        async getTemplates(templateType) {
            const url = templateType
                ? `/wp-json/daypress/v1/templates?template_type=${templateType}`
                : `/wp-json/daypress/v1/templates`;
            const res = await fetch(url, { credentials: "include" });
            if (!res.ok) throw new Error("Failed to fetch templates");
            return await res.json();
        },

        async getTemplate(id) {
            const res = await fetch(`/wp-json/daypress/v1/templates/${id}`, { credentials: "include" });
            if (!res.ok) throw new Error("Failed to fetch template " + id);
            return await res.json();
        },

        async createTemplate(payload) {
            const res = await fetch("/wp-json/daypress/v1/templates", {
                method: "POST",
                headers: { "Content-Type": "application/json", "X-WP-Nonce": restNonce() },
                credentials: "include",
                body: JSON.stringify(payload)
            });
            if (!res.ok) throw new Error("Failed to create template");
            return await res.json();
        },

        async updateTemplate(id, payload) {
            const res = await fetch(`/wp-json/daypress/v1/templates/${id}`, {
                method: "PUT",
                headers: { "Content-Type": "application/json", "X-WP-Nonce": restNonce() },
                credentials: "include",
                body: JSON.stringify(payload)
            });
            if (!res.ok) throw new Error("Failed to update template");
            return await res.json();
        },

        async deleteTemplate(id) {
            const res = await fetch(`/wp-json/daypress/v1/templates/${id}?force=true`, {
                method: "DELETE",
                headers: { "X-WP-Nonce": restNonce() },
                credentials: "include"
            });
            if (!res.ok) throw new Error("Failed to delete template");
            return await res.json();
        },

        async getConditions(id) {
            const res = await fetch(`/wp-json/daypress/v1/templates/${id}/conditions`, { credentials: "include" });
            if (!res.ok) throw new Error("Failed to fetch conditions");
            return await res.json();
        },

        async setConditions(id, conditions) {
            const res = await fetch(`/wp-json/daypress/v1/templates/${id}/conditions`, {
                method: "POST",
                headers: { "Content-Type": "application/json", "X-WP-Nonce": restNonce() },
                credentials: "include",
                body: JSON.stringify({ conditions })
            });
            if (!res.ok) throw new Error("Failed to save conditions");
            return await res.json();
        },

        async getStarters() {
            const res = await fetch("/wp-json/daypress/v1/templates/starter", { credentials: "include" });
            if (!res.ok) throw new Error("Failed to fetch starters");
            return await res.json();
        },

        async installStarter(starterId, title) {
            const res = await fetch("/wp-json/daypress/v1/templates/starter", {
                method: "POST",
                headers: { "Content-Type": "application/json", "X-WP-Nonce": restNonce() },
                credentials: "include",
                body: JSON.stringify({ starter_id: starterId, title: title || "Starter Template" })
            });
            if (!res.ok) throw new Error("Failed to install starter");
            return await res.json();
        },

        async getPagesAndPosts(search) {
            const q = search ? `&search=${encodeURIComponent(search)}` : "";
            const [pagesRes, postsRes] = await Promise.all([
                fetch(`/wp-json/wp/v2/pages?per_page=100${q}`, { credentials: "include" }),
                fetch(`/wp-json/wp/v2/posts?per_page=100${q}`, { credentials: "include" })
            ]);
            const pages = pagesRes.ok ? await pagesRes.json() : [];
            const posts = postsRes.ok ? await postsRes.json() : [];
            return {
                pages: Array.isArray(pages) ? pages : [],
                posts: Array.isArray(posts) ? posts : []
            };
        },

        async getPostLayout(postId) {
            const res = await fetch(`/wp-json/daypress/v1/layout/${postId}`, { credentials: "include" });
            if (!res.ok) throw new Error("Failed to load layout for post " + postId);
            return await res.json();
        },

        async getPost(postId, postType) {
            const col = postType === "post" ? "posts" : (postType === "page" || !postType ? "pages" : postType);
            const res = await fetch(`/wp-json/wp/v2/${col}/${postId}`, { credentials: "include" });
            if (!res.ok) throw new Error("Failed to load post " + postId);
            return await res.json();
        },

        async createQuickPage(title) {
            const res = await fetch("/wp-json/wp/v2/pages", {
                method: "POST",
                headers: { "Content-Type": "application/json", "X-WP-Nonce": restNonce() },
                credentials: "include",
                body: JSON.stringify({ title: title || "New Page", status: "publish" })
            });
            if (!res.ok) throw new Error("Failed to create page");
            return await res.json();
        },

        async createQuickCanvasPage(title) {
            const res = await fetch("/wp-json/wp/v2/pages", {
                method: "POST",
                headers: { "Content-Type": "application/json", "X-WP-Nonce": restNonce() },
                credentials: "include",
                body: JSON.stringify({
                    title: title || "New Canvas Page",
                    content: "",
                    status: "publish",
                    editor_mode: "canvas"
                })
            });
            if (!res.ok) throw new Error("Failed to create Canvas page");
            return await res.json();
        }
    };
})();
"###;
