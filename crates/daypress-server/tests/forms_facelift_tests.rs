//! End-to-end integration tests for the Daypress Forms Facelift:
//! 1. Top-level Forms navigation promoted directly above Marketing (with All Forms, Add New, Entries).
//! 2. WordPress-native Forms Overview (`/d-admin/forms`), dedicated Builder (`/d-admin/forms/new`, `/d-admin/forms/edit`),
//!    backward-compatible `/d-admin/forms?form_id=X`, and Entries Vault (`/d-admin/forms/entries`).
//! 3. Live placement discovery ("Linked On") across Block pages, DayStudio Flow layouts, Canvas layouts, and templates.
//! 4. 1-click Attach to Page, Create Page with Form, Duplicate, Bulk Actions, and REST `/wp-json/daypress/v1/forms*` CRUD.
//! 5. MCP `daypress_create_form` (preset + 1-step attach), `daypress_update_form` (lossless partial settings merge),
//!    `daypress_attach_form`, `daypress_delete_form`, and `daypress_list_forms` placements.
//! 6. Edge cases: UTF-8 titles, empty states, non-existent IDs, unauthenticated access blocked, zero secret leakage.

use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
};
use daypress_server::adapters::mcp::{handle_mcp_rpc, JsonRpcRequest};
use daypress_server::application::CmsService;
use daypress_server::db::Database;
use daypress_server::models::{
    CreateFormRequest, CreatePostRequest, FormFieldSchema, FormSettings,
};
use daypress_server::{auth, create_app};
use serde_json::{json, Value};
use tower::ServiceExt;

fn admin_auth_header(db: &Database) -> String {
    let secret = db.get_auth_secret().expect("auth secret");
    let token = auth::create_jwt_token(1, "admin", "http://localhost:8090", &secret, 1);
    format!("Bearer {token}")
}

async fn read_body_text(resp: axum::response::Response) -> String {
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("read body");
    String::from_utf8_lossy(&bytes).to_string()
}

#[tokio::test]
async fn test_forms_sidebar_promoted_above_marketing_and_empty_overview() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());
    let auth = admin_auth_header(&db);

    // 1. Fresh DB with 0 forms (delete seeded starter form): `/d-admin/forms` renders clean WordPress overview with starter gallery
    for (f, _) in db.list_forms().unwrap_or_default() {
        let _ = db.delete_form(f.id);
    }
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/d-admin/forms")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html = read_body_text(res).await;

    // Verify top-level Forms nav appears BEFORE Marketing nav in sidebar
    let forms_nav_pos = html
        .find("<!-- 8a. FORMS")
        .expect("Top-level 8a. FORMS nav group must exist");
    let marketing_nav_pos = html
        .find("<!-- 8b. MARKETING")
        .expect("8b. MARKETING nav group must exist");
    assert!(
        forms_nav_pos < marketing_nav_pos,
        "Forms navigation must sit directly above Marketing"
    );

    // Verify Forms submenu links exist and Forms is NO LONGER inside Marketing submenu
    let marketing_section = &html[marketing_nav_pos..marketing_nav_pos + 900];
    assert!(
        !marketing_section.contains(r#"href="/d-admin/forms""#),
        "Forms must no longer be nested under Marketing submenu"
    );
    assert!(html.contains(r#"href="/d-admin/forms/new""#));
    assert!(html.contains(r#"href="/d-admin/forms/entries""#));

    // Verify empty-state starter cards are shown when 0 forms exist
    assert!(html.contains("Create your first form"));
    assert!(html.contains("/d-admin/forms/new?template=quote"));

    // 2. `/d-admin/forms/new?template=quote` loads the 2-step Quote Funnel preset in the builder
    let new_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/d-admin/forms/new?template=quote")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(new_res.status(), StatusCode::OK);
    let new_html = read_body_text(new_res).await;
    assert!(new_html.contains("Quote Request Funnel"));
    assert!(new_html.contains("nl_postcode"));
    assert!(new_html.contains("prg_303"));
    assert!(new_html.contains("dpfCanvasGrid"));
    assert!(new_html.contains("GoHighLevel CRM Sync Queue"));
}

#[tokio::test]
async fn test_forms_overview_builder_entries_attachments_and_placements_across_editors() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());
    let auth = admin_auth_header(&db);

    // 1. Create a form with UTF-8 title & encrypted captcha secret via /d-admin/api/forms
    let cap_secret = "turnstile_ultra_secret_value_999";
    let save_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/forms")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "action": "save_form",
                        "title": "Offerte Aanvraag — Zonnepanelen €",
                        "fields": [
                            { "name": "naam", "label": "Volledige naam", "field_type": "text", "required": true, "width": "half", "step": 1 },
                            { "name": "postcode", "label": "Postcode", "field_type": "text", "required": true, "validator_preset": "nl_postcode", "width": "half", "step": 1 },
                            { "name": "email", "label": "E-mail", "field_type": "email", "required": true, "width": "full", "step": 2 }
                        ],
                        "settings": {
                            "submit_label": "Offerte aanvragen",
                            "step_titles": ["Woning", "Contact"],
                            "redirect_mode": "prg_303",
                            "redirect_url": "/bedankt/",
                            "thankyou_guard_enabled": true,
                            "ghl_enabled": true,
                            "ghl_dry_run": true,
                            "captcha_provider": "turnstile",
                            "captcha_site_key": "0xSITE",
                            "captcha_secret_key": cap_secret
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(save_res.status(), StatusCode::OK);
    let save_json: Value = serde_json::from_str(&read_body_text(save_res).await).unwrap();
    let form_id = save_json["form"].as_i64().unwrap();
    assert!(form_id > 0);

    // 2. Create a standard Blocks page AND a DayStudio Flow page AND attach the form to both!
    let blocks_page = db
        .create_post(&CreatePostRequest {
            title: "Contact Pagina".to_string(),
            content: "<p>Neem contact op.</p>".to_string(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();

    let daystudio_page = db
        .create_post(&CreatePostRequest {
            title: "Zonnepanelen Landing".to_string(),
            content: "<section><p>Hero</p></section>".to_string(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    let base_layout = json!({
        "version": 1,
        "root": {
            "id": "root",
            "type": "Root",
            "children": [
                { "id": "hero-1", "type": "Section", "children": [] }
            ]
        }
    })
    .to_string();
    db.save_post_layout(
        daystudio_page.id,
        &base_layout,
        Some("<section>Hero</section>"),
    )
    .unwrap();

    // Attach to Blocks page via /d-admin/api/forms
    let attach1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/forms")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "action": "attach_to_post",
                        "id": form_id,
                        "post_id": blocks_page.id,
                        "position": "append",
                        "title": "Direct aanvragen"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(attach1.status(), StatusCode::OK);
    let attach1_json: Value = serde_json::from_str(&read_body_text(attach1).await).unwrap();
    assert_eq!(attach1_json["placement"]["placement_kind"], "shortcode");

    // Verify Blocks page content now contains the shortcode & heading
    let updated_blocks = db.get_post_by_id(blocks_page.id).unwrap().unwrap();
    assert!(updated_blocks
        .content
        .rendered
        .contains(&format!("[daypress_form id=\"{form_id}\"]")));
    assert!(updated_blocks.content.rendered.contains("Direct aanvragen"));

    // Attach to DayStudio page via /d-admin/api/forms (should insert native AST Form node!)
    let attach2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/forms")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "action": "attach_to_post",
                        "id": form_id,
                        "post_id": daystudio_page.id,
                        "position": "append"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(attach2.status(), StatusCode::OK);
    let attach2_json: Value = serde_json::from_str(&read_body_text(attach2).await).unwrap();
    assert_eq!(attach2_json["placement"]["placement_kind"], "ast_form");
    assert_eq!(attach2_json["placement"]["editor_mode"], "daystudio");

    // 3. Create a brand new page with the form via `create_page_with_form`
    let create_page_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/forms")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "action": "create_page_with_form",
                        "id": form_id,
                        "title": "Gratis Offerte",
                        "status": "publish"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_page_res.status(), StatusCode::OK);
    let cp_json: Value = serde_json::from_str(&read_body_text(create_page_res).await).unwrap();
    assert!(cp_json["post_id"].as_i64().unwrap() > 0);

    // 4. Verify placement discovery finds all 3 linked pages!
    let placements = db.list_form_placements().unwrap();
    let form_places = placements.get(&form_id).expect("placements for form");
    assert_eq!(
        form_places.len(),
        3,
        "Expected 3 linked pages (Blocks, DayStudio, Created Page), got {:?}",
        form_places
    );

    // 5. Verify `/d-admin/forms` Overview shows the form, shortcode, 2 Steps badge, GHL Dry-Run badge, and linked page chips — zero secret leak!
    let overview_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/d-admin/forms")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(overview_res.status(), StatusCode::OK);
    let overview_html = read_body_text(overview_res).await;
    assert!(overview_html.contains("Offerte Aanvraag — Zonnepanelen €"));
    assert!(overview_html.contains("2 Steps"));
    assert!(overview_html.contains("GHL Dry-Run"));
    assert!(overview_html.contains("Contact Pagina"));
    assert!(overview_html.contains("Zonnepanelen Landing"));
    assert!(!overview_html.contains(cap_secret));

    // 6. Verify `/d-admin/forms/edit?id=X` AND `/d-admin/forms?form_id=X` both render the Builder without leaking cap_secret
    for uri in [
        format!("/d-admin/forms/edit?id={form_id}"),
        format!("/d-admin/forms?form_id={form_id}"),
    ] {
        let edit_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&uri)
                    .header(header::AUTHORIZATION, &auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(edit_res.status(), StatusCode::OK);
        let edit_html = read_body_text(edit_res).await;
        assert!(edit_html.contains("Offerte Aanvraag — Zonnepanelen €"));
        assert!(edit_html.contains("Configured (leave blank to keep existing)"));
        assert!(edit_html.contains("GoHighLevel CRM Sync Queue"));
        assert!(!edit_html.contains(cap_secret), "Secret leaked at {uri}");
    }

    // 7. Duplicate form & verify duplicate exists cleanly without copying plaintext secret
    let dup_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/forms")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "action": "duplicate_form", "id": form_id }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dup_res.status(), StatusCode::OK);
    let dup_json: Value = serde_json::from_str(&read_body_text(dup_res).await).unwrap();
    let dup_id = dup_json["form"].as_i64().unwrap();
    assert_ne!(dup_id, form_id);
    let dup_form = db.get_form(dup_id).unwrap().unwrap();
    assert!(dup_form.title.contains("(Copy)"));
    assert!(!dup_form.settings_json.contains(cap_secret));

    // 8. Verify `/d-admin/api/forms/list` returns both forms with placements for DayStudio & Block Editor pickers
    let list_api = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/d-admin/api/forms/list")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_api.status(), StatusCode::OK);
    let list_json: Value = serde_json::from_str(&read_body_text(list_api).await).unwrap();
    let listed_forms = list_json["forms"].as_array().unwrap();
    assert!(listed_forms.iter().any(|f| f["id"] == form_id));
    assert!(listed_forms.iter().any(|f| f["id"] == dup_id));

    // 9. Verify `/d-admin/forms/entries` renders cleanly with submitted entries
    db.submit_form_entry_full(
        form_id,
        r#"{"naam":"Sanne de Vries","postcode":"1012 AB","email":"sanne@example.nl"}"#,
        "[]",
        "unread",
        "sent",
        "none",
        "/contact-pagina/",
        "hash_x",
        "TestAgent",
    )
    .unwrap();
    let entries_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/d-admin/forms/entries?form_id={form_id}"))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(entries_res.status(), StatusCode::OK);
    let entries_html = read_body_text(entries_res).await;
    assert!(entries_html.contains("Sanne de Vries"));
    assert!(entries_html.contains("GoHighLevel CRM Sync Queue"));

    // 10. Verify Block Editor includes `Add Form` picker button & DayStudio includes `enhanceDayStudioFormSelect`
    let editor_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/d-admin/post?post={}&action=edit&post_type=page",
                    blocks_page.id
                ))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(editor_res.status(), StatusCode::OK);
    let editor_html = read_body_text(editor_res).await;
    assert!(editor_html.contains("openFormPicker()"));
    assert!(editor_html.contains("formPickerModal"));

    let builder_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/d-admin/builder?post={}", daystudio_page.id))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(builder_res.status(), StatusCode::OK);
    let builder_html = read_body_text(builder_res).await;
    assert!(builder_html.contains("enhanceDayStudioFormSelect"));
    assert!(builder_html.contains("daystudio-form-picker-select"));
}

#[tokio::test]
async fn test_mcp_and_rest_v1_forms_preset_partial_update_attach_and_auth_guards() {
    let db = Database::new_in_memory().expect("in-memory db");
    let service = CmsService::from_adapter(db.clone());
    let app = create_app(db.clone());
    let auth = admin_auth_header(&db);

    let page = db
        .create_post(&CreatePostRequest {
            title: "Advies Aanvragen".to_string(),
            content: "<p>Intro tekst.</p>".to_string(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();

    // 1. MCP `daypress_create_form` with `preset: "quote"` and 1-step `attach_to_post_id`
    let create_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(1)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_create_form",
                "arguments": {
                    "title": "MCP Offerte Funnel",
                    "preset": "quote",
                    "settings": {
                        "recipient_email": "leads@agency.nl",
                        "redirect_mode": "prg_303",
                        "redirect_url": "/bedankt"
                    },
                    "attach_to_post_id": page.id,
                    "attach_position": "append",
                    "attach_heading": "Vraag direct een offerte aan"
                }
            }),
        },
    );
    let create_res = create_rpc.result.expect("create result");
    assert_eq!(create_res["isError"], false, "res={create_res}");
    let created: Value =
        serde_json::from_str(create_res["content"][0]["text"].as_str().unwrap()).unwrap();
    let fid = created["id"].as_i64().unwrap();
    assert_eq!(created["attached_to"]["target_id"], page.id);
    assert_eq!(
        created["admin_edit_url"],
        format!("/d-admin/forms/edit?id={fid}")
    );

    // 2. MCP `daypress_update_form` with PARTIAL settings MUST NOT wipe out `recipient_email` or `redirect_url`!
    let update_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(2)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_update_form",
                "arguments": {
                    "id": fid,
                    "settings": {
                        "submit_label": "Verstuur aanvraag"
                    }
                }
            }),
        },
    );
    assert_eq!(update_rpc.result.unwrap()["isError"], false);

    // Verify via MCP `daypress_get_form` that BOTH new and preserved settings exist + placements included!
    let get_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(3)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_get_form",
                "arguments": { "id": fid }
            }),
        },
    );
    let got: Value = serde_json::from_str(
        get_rpc.result.unwrap()["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(got["settings"]["submit_label"], "Verstuur aanvraag");
    assert_eq!(
        got["settings"]["recipient_email"], "leads@agency.nl",
        "Partial settings update must preserve existing recipient_email!"
    );
    assert_eq!(got["settings"]["redirect_url"], "/bedankt");
    assert_eq!(got["settings"]["redirect_mode"], "prg_303");
    assert_eq!(got["placements"].as_array().unwrap().len(), 1);
    assert_eq!(got["placements"][0]["target_id"], page.id);

    // 3. MCP `daypress_attach_form` on a second page
    let page2 = db
        .create_post(&CreatePostRequest {
            title: "Contact".to_string(),
            content: "<p>Bel of mail.</p>".to_string(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    let attach_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(4)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_attach_form",
                "arguments": {
                    "form_id": fid,
                    "post_id": page2.id,
                    "position": "prepend"
                }
            }),
        },
    );
    assert_eq!(attach_rpc.result.unwrap()["isError"], false);

    // Verify `daypress_list_forms` returns placements for both pages
    let list_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(5)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_list_forms",
                "arguments": {}
            }),
        },
    );
    let listed: Value = serde_json::from_str(
        list_rpc.result.unwrap()["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let listed_item = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == fid)
        .expect("created form in daypress_list_forms");
    assert_eq!(listed_item["placements"].as_array().unwrap().len(), 2);

    // 4. REST API `/wp-json/daypress/v1/forms` & `/forms/{id}` requires Admin auth (401 without)
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/wp-json/daypress/v1/forms")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let rest_get = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/wp-json/daypress/v1/forms/{fid}"))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rest_get.status(), StatusCode::OK);
    let rest_json: Value = serde_json::from_str(&read_body_text(rest_get).await).unwrap();
    assert_eq!(rest_json["id"], fid);
    assert_eq!(rest_json["placements"].as_array().unwrap().len(), 2);

    // Non-existent form returns 404 cleanly
    let not_found = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/wp-json/daypress/v1/forms/999999")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(not_found.status(), StatusCode::NOT_FOUND);

    // 5. MCP `daypress_delete_form` cleanly removes the form
    let del_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(6)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_delete_form",
                "arguments": { "id": fid }
            }),
        },
    );
    assert_eq!(del_rpc.result.unwrap()["isError"], false);
    assert!(db.get_form(fid).unwrap().is_none());

    // Deleting non-existent form returns clean error (no panic)
    let del_missing = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(7)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_delete_form",
                "arguments": { "id": fid }
            }),
        },
    );
    assert_eq!(del_missing.result.unwrap()["isError"], true);
}

#[tokio::test]
async fn test_attach_form_to_canvas_page_and_missing_targets_edge_cases() {
    let db = Database::new_in_memory().expect("in-memory db");
    let form_id = db
        .save_form_record(&CreateFormRequest {
            id: None,
            title: "Canvas Contact".to_string(),
            fields: vec![FormFieldSchema {
                name: "email".to_string(),
                label: "Email".to_string(),
                field_type: "email".to_string(),
                required: true,
                ..Default::default()
            }],
            settings: FormSettings::default(),
        })
        .unwrap();

    let canvas_page = db
        .create_post(&CreatePostRequest {
            title: "Artboard Landing".to_string(),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    let canvas_layout = json!({
        "version": 1,
        "root": {
            "id": "root",
            "type": "Root",
            "children": [
                {
                    "id": "canvas-1",
                    "type": "Canvas",
                    "data": { "design_width": 1440 },
                    "children": []
                }
            ]
        }
    })
    .to_string();
    db.save_post_layout(canvas_page.id, &canvas_layout, Some("<div></div>"))
        .unwrap();

    let placed = db
        .attach_form_to_post(form_id, canvas_page.id, "append", None)
        .expect("attach to canvas");
    assert_eq!(placed.editor_mode, "canvas");
    assert_eq!(placed.placement_kind, "ast_form");

    let saved_layout = db.get_post_layout(canvas_page.id).unwrap().unwrap();
    assert!(saved_layout.contains(&format!("\"form_id\":{form_id}")));

    // Missing form or missing post must error cleanly without panic
    assert!(db
        .attach_form_to_post(99999, canvas_page.id, "append", None)
        .is_err());
    assert!(db
        .attach_form_to_post(form_id, 99999, "append", None)
        .is_err());
}

#[tokio::test]
async fn test_forms_facelift_regression_fixes_entries_query_idempotency_canvas_and_aliases() {
    let db = Database::new_in_memory().expect("in-memory db");
    let service = CmsService::from_adapter(db.clone());
    let app = create_app(db.clone());
    let auth = admin_auth_header(&db);

    // 1. Entries Vault & exports MUST accept empty `form_id=` query parameter (submitted by All Forms + Search)
    for uri in [
        "/d-admin/forms/entries?status=all&form_id=&s=test",
        "/d-admin/api/forms/export-csv?form_id=&s=hello%20%26%20world",
        "/d-admin/api/forms/export-json?form_id=&status=all",
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::AUTHORIZATION, &auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            res.status(),
            StatusCode::OK,
            "Expected 200 OK for {uri}, got {}",
            res.status()
        );
    }

    // 2. Explicit non-existent form ID on `/d-admin/forms/edit?id=999999` must redirect instead of opening Form #1
    let missing_edit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/d-admin/forms/edit?id=999999")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        missing_edit.status().is_redirection(),
        "Expected redirect for missing form edit id, got {}",
        missing_edit.status()
    );

    // 3. Unknown action on `/d-admin/api/forms` must return 400 and NOT silently create a form
    let forms_before = db.list_forms().unwrap().len();
    let bad_action = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/forms")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "action": "typo_action" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_action.status(), StatusCode::BAD_REQUEST);
    assert_eq!(db.list_forms().unwrap().len(), forms_before);

    // 4. Create form with trailing backslash in title AND literal `__INITIAL_SETTINGS_JSON__` in placeholder
    let special_id = db
        .save_form_record(&CreateFormRequest {
            id: None,
            title: r#"Sales \"#.to_string(),
            fields: vec![FormFieldSchema {
                name: "full_name".to_string(),
                label: "Full Name".to_string(),
                field_type: "text".to_string(),
                placeholder: "__INITIAL_SETTINGS_JSON__".to_string(),
                step: 1,
                ..Default::default()
            }],
            settings: FormSettings::default(),
        })
        .unwrap();
    db.set_secret(
        &format!("captcha_secret_key:form:{special_id}"),
        "super_secret_to_cleanup",
    )
    .unwrap();

    // Overview Delete button must NOT embed raw title inside onclick string
    let ov_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/d-admin/forms")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let ov_html = read_body_text(ov_res).await;
    assert!(ov_html.contains(&format!("onclick=\"deleteFormRow({special_id})\"")));

    // Builder script must NOT corrupt INITIAL_FIELDS by substituting `__INITIAL_SETTINGS_JSON__`
    let bld_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/d-admin/forms/edit?id={special_id}"))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bld_html = read_body_text(bld_res).await;
    assert!(
        bld_html.contains("\"placeholder\":\"__INITIAL_SETTINGS_JSON__\""),
        "Field placeholder literal token must remain intact inside INITIAL_FIELDS"
    );

    // 5. Shortcode regex with reordered attributes (`class="hero" id="X"`) and non-matching `[daypress_form_custom]`
    let reordered_page = db
        .create_post(&CreatePostRequest {
            title: "Reordered Shortcode Page".to_string(),
            content: format!(
                r#"<p>[daypress_form_custom]</p><p>[daypress_form class="hero" id="{special_id}"]</p>"#
            ),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    let places = db.list_form_placements().unwrap();
    assert!(
        places
            .get(&special_id)
            .is_some_and(|list| list.iter().any(|p| p.target_id == reordered_page.id)),
        "Placement scanner must detect [daypress_form class=\"hero\" id=\"{special_id}\"]"
    );

    // 6. Idempotent attach across Blocks, DayStudio, and DayCanvas + non-overlapping Canvas frame placement
    let blocks_p = db
        .create_post(&CreatePostRequest {
            title: "Idempotent Blocks".to_string(),
            content: "<p>Intro</p>".to_string(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    db.attach_form_to_post(special_id, blocks_p.id, "append", None)
        .unwrap();
    db.attach_form_to_post(special_id, blocks_p.id, "append", None)
        .unwrap();
    let blocks_after = db.get_post_by_id(blocks_p.id).unwrap().unwrap();
    let sc_token = format!("[daypress_form id=\"{special_id}\"]");
    assert_eq!(
        blocks_after.content.rendered.matches(&sc_token).count(),
        1,
        "Second attach_form_to_post on blocks page must be idempotent"
    );

    // DayCanvas with existing hero child (top: 40px, height: 600px) and canvas height 700px
    let canvas_p = db
        .create_post(&CreatePostRequest {
            title: "Canvas Framing".to_string(),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    let canvas_layout = json!({
        "version": 1,
        "root": {
            "id": "root",
            "type": "Root",
            "children": [{
                "id": "canvas-1",
                "type": "Canvas",
                "data": { "design_width": 1200 },
                "styles": { "height": "700px" },
                "children": [{
                    "id": "hero-box",
                    "type": "Container",
                    "styles": { "left": "60px", "top": "40px", "width": "1080px", "height": "600px" },
                    "children": []
                }]
            }]
        }
    })
    .to_string();
    db.save_post_layout(canvas_p.id, &canvas_layout, Some("<div></div>"))
        .unwrap();
    let _ = db.toggle_plugin_status("daypress-forms", Some(false));
    db.attach_form_to_post(special_id, canvas_p.id, "append", None)
        .unwrap();
    // DayStudio/Canvas attach must re-activate daypress-forms plugin
    assert!(db.is_plugin_active("daypress-forms"));
    // Second attach must be idempotent
    db.attach_form_to_post(special_id, canvas_p.id, "append", None)
        .unwrap();
    let canvas_json: Value =
        serde_json::from_str(&db.get_post_layout(canvas_p.id).unwrap().unwrap()).unwrap();
    let canvas_node = &canvas_json["root"]["children"][0];
    let canvas_children = canvas_node["children"].as_array().unwrap();
    assert_eq!(
        canvas_children.len(),
        2,
        "Hero + exactly 1 idempotent Form node"
    );
    let form_top_px: i64 = canvas_children[1]["styles"]["top"]
        .as_str()
        .unwrap()
        .trim_end_matches("px")
        .parse()
        .unwrap();
    assert!(
        form_top_px >= 680,
        "Canvas form must be placed below hero (640px + 40px gap), got {form_top_px}px"
    );
    let canvas_h_px: i64 = canvas_node["styles"]["height"]
        .as_str()
        .unwrap()
        .trim_end_matches("px")
        .parse()
        .unwrap();
    assert!(
        canvas_h_px >= form_top_px + 460,
        "Canvas height must expand to contain form, got {canvas_h_px}px"
    );

    // Trashed post cannot be attached to
    let trash_p = db
        .create_post(&CreatePostRequest {
            title: "Trashed".to_string(),
            content: "<p>Old</p>".to_string(),
            status: "trash".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    assert!(db
        .attach_form_to_post(special_id, trash_p.id, "append", None)
        .is_err());

    // 7. Serde alias support & invalid type rejection in `merge_form_settings_json` + accurate entry_count on REST PUT
    db.submit_form_entry_full(
        special_id,
        r#"{"full_name":"Pieter"}"#,
        "[]",
        "unread",
        "sent",
        "none",
        "/test",
        "h",
        "UA",
    )
    .unwrap();
    let alias_put = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/wp-json/daypress/v1/forms/{special_id}"))
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "settings": {
                            "enable_autoresponder": true,
                            "autoresponder_subject": "Bedankt!"
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(alias_put.status(), StatusCode::OK);
    let alias_json: Value = serde_json::from_str(&read_body_text(alias_put).await).unwrap();
    assert_eq!(
        alias_json["form"]["settings"]["auto_responder_enabled"],
        true
    );
    assert_eq!(
        alias_json["form"]["settings"]["auto_responder_subject"],
        "Bedankt!"
    );
    assert_eq!(
        alias_json["form"]["entry_count"], 1,
        "REST PUT must report actual entry_count, not hardcoded 0"
    );

    // Invalid settings type must return 400 Bad Request (and MCP isError: true), not silently swallow
    let bad_put = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/wp-json/daypress/v1/forms/{special_id}"))
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "settings": { "min_submit_seconds": "not-a-number" } }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_put.status(), StatusCode::BAD_REQUEST);

    let bad_mcp = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(99)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_update_form",
                "arguments": {
                    "id": special_id,
                    "settings": { "min_submit_seconds": "bad" }
                }
            }),
        },
    );
    assert_eq!(bad_mcp.result.unwrap()["isError"], true);

    // REST POST with non-existent `attach_to_post_id` must return 404 and NOT leave an orphan form
    let count_before_orphan = db.list_forms().unwrap().len();
    let bad_attach_create = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/wp-json/daypress/v1/forms")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "title": "Should Not Orphan",
                        "preset": "contact",
                        "attach_to_post_id": 999999
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_attach_create.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        db.list_forms().unwrap().len(),
        count_before_orphan,
        "Failed attach_to_post_id must not create an orphan form"
    );

    // 8. Deleting form cleans up its encrypted captcha secret
    assert!(db
        .get_secret(&format!("captcha_secret_key:form:{special_id}"))
        .unwrap()
        .is_some());
    assert!(db.delete_form(special_id).unwrap());
    assert!(db
        .get_secret(&format!("captcha_secret_key:form:{special_id}"))
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn test_mcp_update_form_attach_parity_and_ghl_builder_credentials_ui() {
    let db = Database::new_in_memory().expect("in-memory db");
    let service = CmsService::from_adapter(db.clone());
    let app = create_app(db.clone());
    let auth = admin_auth_header(&db);

    // 1. Verify MCP `tools/list` schema exposes attach_to_post_id/attach_position/attach_heading on `daypress_update_form`
    let tools_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(101)),
            method: "tools/list".into(),
            params: json!({}),
        },
    );
    let tools = tools_rpc.result.unwrap()["tools"]
        .as_array()
        .cloned()
        .unwrap();
    let update_schema = tools
        .iter()
        .find(|t| t["name"] == "daypress_update_form")
        .expect("daypress_update_form tool schema");
    let props = &update_schema["inputSchema"]["properties"];
    assert!(props.get("attach_to_post_id").is_some());
    assert!(props.get("attach_position").is_some());
    assert!(props.get("attach_heading").is_some());

    // 2. Create base form and target pages (publish + trash)
    let form_id = db
        .save_form_record(&CreateFormRequest {
            id: None,
            title: "Original CRM Form".to_string(),
            fields: vec![
                FormFieldSchema {
                    name: "naam".to_string(),
                    label: "Volledige naam".to_string(),
                    field_type: "text".to_string(),
                    required: true,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "email".to_string(),
                    label: "E-mail".to_string(),
                    field_type: "email".to_string(),
                    required: true,
                    ..Default::default()
                },
            ],
            settings: FormSettings {
                recipient_email: "ops@agency.nl".to_string(),
                ..Default::default()
            },
        })
        .unwrap();

    let live_page = db
        .create_post(&CreatePostRequest {
            title: "Offerte Landing".to_string(),
            content: "<p>Bestaande inhoud.</p>".to_string(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();

    let trashed_page = db
        .create_post(&CreatePostRequest {
            title: "Oude Pagina".to_string(),
            content: "<p>Weg.</p>".to_string(),
            status: "trash".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();

    let media_attachment = db
        .create_post(&CreatePostRequest {
            title: "Hero Banner".to_string(),
            content: String::new(),
            status: "inherit".to_string(),
            post_type: "attachment".to_string(),
            ..Default::default()
        })
        .unwrap();

    // 3. Pre-validation failures on `daypress_update_form` MUST NOT persist title/settings mutations!
    for (req_id, bad_attach) in [
        (102, json!(999999)),
        (103, json!(trashed_page.id)),
        (104, json!("not-an-integer")),
        (1041, json!(media_attachment.id)),
    ] {
        let err_rpc = handle_mcp_rpc(
            &service,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(req_id)),
                method: "tools/call".into(),
                params: json!({
                    "name": "daypress_update_form",
                    "arguments": {
                        "id": form_id,
                        "title": "Mutated Title Should Not Save",
                        "settings": { "submit_label": "Mutated Button" },
                        "attach_to_post_id": bad_attach
                    }
                }),
            },
        );
        assert_eq!(
            err_rpc.result.unwrap()["isError"],
            true,
            "Expected validation error for attach_to_post_id={bad_attach}"
        );
        let unchanged = db.get_form(form_id).unwrap().unwrap();
        assert_eq!(
            unchanged.title, "Original CRM Form",
            "Failed attach_to_post_id={bad_attach} must not mutate form title"
        );
        let unchanged_settings: FormSettings =
            serde_json::from_str(&unchanged.settings_json).unwrap();
        assert_ne!(unchanged_settings.submit_label, "Mutated Button");
    }

    // 4. Happy path: `daypress_update_form` updates title + partial settings AND attaches to live_page in 1 step
    let ok_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(105)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_update_form",
                "arguments": {
                    "id": form_id,
                    "title": "Updated CRM Form",
                    "settings": {
                        "submit_label": "Verstuur naar CRM"
                    },
                    "attach_to_post_id": live_page.id,
                    "attach_position": "prepend",
                    "attach_heading": "Direct contact opnemen"
                }
            }),
        },
    );
    let ok_res = ok_rpc.result.unwrap();
    assert_eq!(ok_res["isError"], false, "res={ok_res}");
    let updated_payload: Value =
        serde_json::from_str(ok_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(updated_payload["status"], "updated");
    assert_eq!(updated_payload["id"], form_id);
    assert_eq!(updated_payload["attached_to"]["target_id"], live_page.id);
    assert_eq!(
        updated_payload["attached_to"]["placement_kind"],
        "shortcode"
    );
    assert_eq!(updated_payload["form"]["title"], "Updated CRM Form");

    // 4b. Explicit JSON `null` for optional `fields` & `settings` (common AI MCP tool-call pattern)
    //     must preserve existing fields/settings instead of failing deserialization.
    let null_opt_rpc = handle_mcp_rpc(
        &service,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(106)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_update_form",
                "arguments": {
                    "id": form_id,
                    "fields": null,
                    "settings": null,
                    "attach_to_post_id": null
                }
            }),
        },
    );
    let null_opt_res = null_opt_rpc.result.unwrap();
    assert_eq!(null_opt_res["isError"], false, "res={null_opt_res}");
    let null_opt_payload: Value =
        serde_json::from_str(null_opt_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(null_opt_payload["status"], "updated");
    assert!(null_opt_payload["attached_to"].is_null());
    assert_eq!(null_opt_payload["form"]["title"], "Updated CRM Form");

    let saved_form = db.get_form(form_id).unwrap().unwrap();
    assert_eq!(saved_form.title, "Updated CRM Form");
    let saved_settings: FormSettings = serde_json::from_str(&saved_form.settings_json).unwrap();
    assert_eq!(saved_settings.submit_label, "Verstuur naar CRM");
    assert_eq!(
        saved_settings.recipient_email, "ops@agency.nl",
        "Partial settings merge must preserve recipient_email"
    );
    let updated_page = db.get_post_by_id(live_page.id).unwrap().unwrap();
    assert!(updated_page
        .content
        .rendered
        .contains(&format!("[daypress_form id=\"{form_id}\"]")));
    assert!(updated_page
        .content
        .rendered
        .contains("Direct contact opnemen"));
    assert!(
        updated_page.content.rendered.find("Direct contact opnemen")
            < updated_page.content.rendered.find("Bestaande inhoud."),
        "prepend position must place heading & form before existing content"
    );

    // 5. Form Builder GoHighLevel CRM credentials badges (unconfigured -> configured -> form override) & visual editors
    let edit_unconf = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/d-admin/forms/edit?id={form_id}"))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(edit_unconf.status(), StatusCode::OK);
    let unconf_html = read_body_text(edit_unconf).await;
    assert!(unconf_html.contains(r#"href="/d-admin/options-privacy""#));
    assert!(unconf_html.contains(r#"data-ghl-secret-badge="ghl_api_token""#));
    assert!(unconf_html.contains(r#"data-ghl-secret-badge="ghl_location_id""#));
    assert!(unconf_html.contains("Not configured"));
    assert!(unconf_html.contains("dpfGhlStandardMapList"));
    assert!(unconf_html.contains("dpfGhlAttributionMapList"));
    assert!(unconf_html.contains("dpfGhlTagRulesList"));
    assert!(unconf_html.contains("dpfGhlAdvancedJsonDetails"));

    // Configure sitewide encrypted GHL secrets
    let ghl_tok = "pit-super-secret-ghl-token-987654321";
    let ghl_loc = "loc-super-secret-ghl-location-123456";
    db.set_secret("ghl_api_token", ghl_tok).unwrap();
    db.set_secret("ghl_location_id", ghl_loc).unwrap();

    let edit_conf = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/d-admin/forms/edit?id={form_id}"))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(edit_conf.status(), StatusCode::OK);
    let conf_html = read_body_text(edit_conf).await;
    assert!(conf_html.contains("Configured ("));
    assert!(conf_html.contains("ready for live LeadConnector v2 sync"));
    assert!(
        !conf_html.contains(ghl_tok),
        "Plaintext ghl_api_token must NEVER leak into builder HTML"
    );
    assert!(
        !conf_html.contains(ghl_loc),
        "Plaintext ghl_location_id must NEVER leak into builder HTML"
    );

    // Configure per-form encrypted GHL secret overrides and confirm "Form override (...)" badge + zero leakage
    let override_tok = "pit-per-form-override-secret-5555";
    let override_loc = "loc-per-form-override-8888";
    db.set_secret(&format!("ghl_api_token:form:{form_id}"), override_tok)
        .unwrap();
    db.set_secret(&format!("ghl_location_id:form:{form_id}"), override_loc)
        .unwrap();

    let edit_override = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/d-admin/forms/edit?id={form_id}"))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(edit_override.status(), StatusCode::OK);
    let override_html = read_body_text(edit_override).await;
    assert!(
        override_html.contains("Form override ("),
        "Per-form GHL secrets must render Form override badge"
    );
    assert!(
        !override_html.contains(override_tok) && !override_html.contains(override_loc),
        "Per-form plaintext GHL override secrets must NEVER leak into builder HTML"
    );

    // New form screen (edit_id == 0) must still resolve sitewide "Configured (" badges, not form #1 overrides
    let new_screen = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/d-admin/forms/new?template=quote")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(new_screen.status(), StatusCode::OK);
    let new_html = read_body_text(new_screen).await;
    assert!(new_html.contains("Configured ("));
    assert!(!new_html.contains("Form override ("));

    // Save structured GHL field maps & tag rules via /d-admin/api/forms and verify reload
    let save_ghl = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/forms")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "action": "save_form",
                        "id": form_id,
                        "title": "Updated CRM Form",
                        "fields": [
                            { "name": "naam", "label": "Volledige naam", "field_type": "text", "required": true },
                            { "name": "email", "label": "E-mail", "field_type": "email", "required": true }
                        ],
                        "settings": {
                            "ghl_enabled": true,
                            "ghl_dry_run": true,
                            "ghl_standard_field_map": { "name": "naam", "email": "email" },
                            "ghl_attribution_field_map": { "_gclid": "contact.gclid", "lead_score": "id:cf_score" },
                            "ghl_tag_rules": [
                                { "rule_type": "field_value", "field_name": "naam", "field_value": "VIP", "tag": "VIP Lead" },
                                { "rule_type": "has_gclid", "tag": "Google Ads Lead" }
                            ]
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(save_ghl.status(), StatusCode::OK);

    let reloaded = db.get_form(form_id).unwrap().unwrap();
    let reloaded_settings: FormSettings = serde_json::from_str(&reloaded.settings_json).unwrap();
    assert_eq!(
        reloaded_settings
            .ghl_standard_field_map
            .get("name")
            .map(String::as_str),
        Some("naam")
    );
    assert_eq!(
        reloaded_settings
            .ghl_attribution_field_map
            .get("_gclid")
            .map(String::as_str),
        Some("contact.gclid")
    );
    assert_eq!(reloaded_settings.ghl_tag_rules.len(), 2);
    assert_eq!(reloaded_settings.ghl_tag_rules[0].tag, "VIP Lead");
    assert_eq!(reloaded_settings.ghl_tag_rules[1].tag, "Google Ads Lead");
}
