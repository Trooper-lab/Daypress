//! Canvas Studio & 2-Workflow Unification E2E & `v1.0.6` Backward Compatibility Tests.
//!
//! Validates:
//! 1. Per-page `_daypress_editor_mode` ownership & `v1.0.6` auto-inference across DB, REST,
//!    layout saves (`blocks` -> `daystudio` / `canvas`), revision restores, and 1-Click/WXR imports.
//! 2. 2-Workflow Admin UI (`GET /d-admin/edit`), Admin Sidebar, and Public Admin Bar.
//! 3. `/d-admin/post` Lock Card (`#editorBuilderLockCard`), non-clobbering Page Settings,
//!    `POST /wp-json/daypress/v1/layout/{id}/to-blocks`, and authoritative SSR transition.
//! 4. Cross-builder handoff guards (`/d-admin/builder?post={canvas}`, `/d-admin/canvas?post={daystudio}`)
//!    and Theme Template exemption (`/d-admin/builder?template_id={id}`).
//! 5. Unified Page Settings (`post.template` <-> `layout_json.root.data.page_template`),
//!    non-admin `EditorUser` matrix/assign-page authz, and non-clobbering Canvas `cs-chrome` toggle.
//! 6. `v1.0.6` regression checks (legacy `root.data.page_template`, `"boxed"`, Gutenberg/ACF,
//!    Dynamic Theme Templates, and `verify_schema_contract`).

use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
};
use base64::Engine;
use daypress_ast::{DaypressLayout, DaypressNode, NodeKind, StyleProperties};
use daypress_server::adapters::database::post_ast::infer_editor_mode;
use daypress_server::theme_builder::models::{
    ConditionType, CreateConditionDto, CreateTemplateRequest, RuleTarget, TemplateSettings,
    TemplateType,
};
use daypress_server::theme_builder::ThemeTemplateRepository;
use daypress_server::{
    create_app, CreatePostRequest, CreateUserRequest, Database, ImportBundleRequest, ImportPost,
    UpdatePostRequest,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tower::ServiceExt;

fn basic_auth(user: &str, pass: &str) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
    format!("Basic {encoded}")
}

fn admin_req(method: &str, uri: &str, body: Option<Value>) -> Request<Body> {
    user_req("admin", "admin", method, uri, body)
}

fn user_req(user: &str, pass: &str, method: &str, uri: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("Authorization", basic_auth(user, pass))
        .header("Content-Type", "application/json");
    match body {
        Some(val) => builder.body(Body::from(val.to_string())).unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

async fn read_text(res: axum::response::Response) -> String {
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

async fn read_json(res: axum::response::Response) -> Value {
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

fn temp_db_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "daypress_canvas_int_{}_{}_{}.sqlite",
        label,
        std::process::id(),
        nanos
    ))
}

fn sample_canvas_layout(title: &str) -> DaypressLayout {
    DaypressLayout {
        version: 1,
        root: DaypressNode {
            id: "root".to_string(),
            kind: NodeKind::Root,
            styles: StyleProperties::default(),
            children: vec![DaypressNode {
                id: "canvas_1".to_string(),
                kind: NodeKind::Canvas {
                    design_width: 1200,
                    mobile_stack: true,
                    transition: "fade".to_string(),
                },
                styles: StyleProperties {
                    height: Some("700px".to_string()),
                    ..Default::default()
                },
                children: vec![
                    DaypressNode {
                        id: "cv_heading".to_string(),
                        kind: NodeKind::Heading {
                            text: title.to_string(),
                            level: 1,
                        },
                        styles: StyleProperties {
                            position: Some("absolute".to_string()),
                            top: Some("48px".to_string()),
                            left: Some("64px".to_string()),
                            ..Default::default()
                        },
                        children: vec![],
                    },
                    DaypressNode {
                        id: "cv_copy".to_string(),
                        kind: NodeKind::Text {
                            content_html: "<p>Canvas artboard copy.</p>".to_string(),
                        },
                        styles: StyleProperties {
                            position: Some("absolute".to_string()),
                            top: Some("160px".to_string()),
                            left: Some("64px".to_string()),
                            ..Default::default()
                        },
                        children: vec![],
                    },
                ],
            }],
        },
        global_styles: None,
    }
}

fn sample_daystudio_layout(heading: &str, body: &str) -> DaypressLayout {
    DaypressLayout {
        version: 1,
        root: DaypressNode {
            id: "root".to_string(),
            kind: NodeKind::Root,
            styles: StyleProperties::default(),
            children: vec![DaypressNode {
                id: "sec_1".to_string(),
                kind: NodeKind::Section,
                styles: StyleProperties {
                    padding_top: Some("48px".to_string()),
                    css_classes: Some("daystudio-node".to_string()),
                    ..Default::default()
                },
                children: vec![
                    DaypressNode {
                        id: "ds_h1".to_string(),
                        kind: NodeKind::Heading {
                            text: heading.to_string(),
                            level: 1,
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "ds_p1".to_string(),
                        kind: NodeKind::Text {
                            content_html: format!("<p>{}</p>", body),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                    DaypressNode {
                        id: "ds_btn".to_string(),
                        kind: NodeKind::Button {
                            text: "Learn More".to_string(),
                            url: "/about/".to_string(),
                            target: "_self".to_string(),
                        },
                        styles: StyleProperties::default(),
                        children: vec![],
                    },
                ],
            }],
        },
        global_styles: None,
    }
}

#[tokio::test]
async fn test_ownership_and_v106_auto_inference() {
    // 1. Direct infer_editor_mode contract matrix
    let canvas_json = serde_json::to_string(&sample_canvas_layout("Canvas Hero")).unwrap();
    let ds_json = serde_json::to_string(&sample_daystudio_layout("Flow Hero", "Copy")).unwrap();
    let gb_json = json!({
        "version": 1,
        "root": {
            "id": "gutenberg_root",
            "type": "Section",
            "styles": {},
            "children": [{ "id": "gb_1", "type": "Text", "data": { "content_html": "<p>Block</p>" }, "styles": {} }]
        }
    })
    .to_string();
    let acf_json = json!({
        "version": 1,
        "root": {
            "id": "root",
            "type": "Root",
            "styles": {},
            "children": [{ "id": "acf_sec_10_0", "type": "CustomHtml", "data": { "raw": "<p>Classic</p>" }, "styles": {} }]
        }
    })
    .to_string();
    let empty_json = json!({
        "version": 1,
        "root": { "id": "root", "type": "Root", "styles": {}, "children": [] }
    })
    .to_string();

    assert_eq!(infer_editor_mode(Some(&canvas_json), "", false), "canvas");
    assert_eq!(infer_editor_mode(Some(&ds_json), "", false), "daystudio");
    assert_eq!(
        infer_editor_mode(
            Some(&gb_json),
            "<!-- wp:paragraph --><p>Block</p><!-- /wp:paragraph -->",
            false
        ),
        "blocks"
    );
    assert_eq!(
        infer_editor_mode(Some(&acf_json), "<p>Classic</p>", false),
        "blocks"
    );
    assert_eq!(infer_editor_mode(Some(&empty_json), "", false), "blocks");
    assert_eq!(infer_editor_mode(None, "", false), "blocks");
    assert_eq!(
        infer_editor_mode(Some(&acf_json), "<p>Elem</p>", true),
        "daystudio"
    );

    // 2. Real v1.0.6-shaped SQLite rows (NO `_daypress_editor_mode` postmeta)
    let db_path = temp_db_path("v106_infer");
    let _ = std::fs::remove_file(&db_path);
    let file_db = Database::new(&db_path).expect("file DB");
    file_db.seed_data().expect("seed DB");

    let mut legacy_ids = HashMap::new();
    {
        let raw_conn = rusqlite::Connection::open(&db_path).expect("open raw sqlite");
        for (slug, title, content, layout_opt, has_elem_meta) in [
            (
                "v106-canvas",
                "v106 Canvas",
                "<p>cv</p>",
                Some(canvas_json.as_str()),
                false,
            ),
            (
                "v106-daystudio",
                "v106 DayStudio",
                "<p>ds</p>",
                Some(ds_json.as_str()),
                false,
            ),
            (
                "v106-gutenberg",
                "v106 Gutenberg",
                "<!-- wp:paragraph --><p>GB</p><!-- /wp:paragraph -->",
                Some(gb_json.as_str()),
                false,
            ),
            (
                "v106-acf",
                "v106 ACF",
                "<p>Classic</p>",
                Some(acf_json.as_str()),
                false,
            ),
            (
                "v106-empty",
                "v106 Empty",
                "",
                Some(empty_json.as_str()),
                false,
            ),
            (
                "v106-elementor",
                "v106 Elementor",
                "<p>El</p>",
                Some(ds_json.as_str()),
                true,
            ),
        ] {
            raw_conn
                .execute(
                    r#"INSERT INTO posts (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, post_name, post_modified, post_modified_gmt, guid, post_type, post_parent, menu_order, layout_json)
                       VALUES (1, '2026-01-01 00:00:00', '2026-01-01 00:00:00', ?1, ?2, '', 'publish', ?3, '2026-01-01 00:00:00', '2026-01-01 00:00:00', '', 'page', 0, 0, ?4)"#,
                    rusqlite::params![content, title, slug, layout_opt],
                )
                .unwrap();
            let id = raw_conn.last_insert_rowid();
            if has_elem_meta {
                raw_conn
                    .execute(
                        "INSERT INTO postmeta (post_id, meta_key, meta_value) VALUES (?1, '_elementor_edit_mode', 'builder')",
                        rusqlite::params![id],
                    )
                    .unwrap();
            }
            legacy_ids.insert(slug, id);
        }
    }

    assert_eq!(
        file_db
            .get_post_by_id(legacy_ids["v106-canvas"])
            .unwrap()
            .unwrap()
            .editor_mode,
        "canvas"
    );
    assert_eq!(
        file_db
            .get_post_by_id(legacy_ids["v106-daystudio"])
            .unwrap()
            .unwrap()
            .editor_mode,
        "daystudio"
    );
    assert_eq!(
        file_db
            .get_post_by_id(legacy_ids["v106-gutenberg"])
            .unwrap()
            .unwrap()
            .editor_mode,
        "blocks"
    );
    assert_eq!(
        file_db
            .get_post_by_id(legacy_ids["v106-acf"])
            .unwrap()
            .unwrap()
            .editor_mode,
        "blocks"
    );
    assert_eq!(
        file_db
            .get_post_by_id(legacy_ids["v106-empty"])
            .unwrap()
            .unwrap()
            .editor_mode,
        "blocks"
    );
    assert_eq!(
        file_db
            .get_post_by_id(legacy_ids["v106-elementor"])
            .unwrap()
            .unwrap()
            .editor_mode,
        "daystudio"
    );

    drop(file_db);
    let _ = std::fs::remove_file(&db_path);

    // 3. Explicit mode persistence across create_post, update_post, save_post_layout, revisions, and imports
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());

    // Create explicit canvas page via REST
    let res = app
        .clone()
        .oneshot(admin_req(
            "POST",
            "/wp-json/wp/v2/pages",
            Some(json!({
                "title": "Explicit Canvas",
                "slug": "explicit-canvas",
                "content": "",
                "status": "publish",
                "editor_mode": "canvas"
            })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let created_cv = read_json(res).await;
    assert_eq!(created_cv["editor_mode"], "canvas");

    // Create a Gutenberg blocks page (`gutenberg_root`) -> transitions to `"daystudio"` on Flow layout save!
    let gb_page = db
        .create_post(&CreatePostRequest {
            title: "Blocks Then Flow".to_string(),
            slug: Some("blocks-then-flow".to_string()),
            content: "<!-- wp:paragraph --><p>Original Gutenberg block</p><!-- /wp:paragraph -->"
                .to_string(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(gb_page.editor_mode, "blocks");
    let initial_layout = db.get_post_layout(gb_page.id).unwrap().unwrap();
    assert!(initial_layout.contains("gutenberg_root"));

    // Save DayStudio Flow layout over that existing `gutenberg_root` page
    let flow_layout = sample_daystudio_layout("Promoted to DayStudio", "Flow content");
    let save_res = app
        .clone()
        .oneshot(admin_req(
            "POST",
            &format!("/wp-json/daypress/v1/layout/{}", gb_page.id),
            Some(json!({ "layout": flow_layout })),
        ))
        .await
        .unwrap();
    assert_eq!(save_res.status(), StatusCode::OK);
    let promoted = db.get_post_by_id(gb_page.id).unwrap().unwrap();
    assert_eq!(promoted.editor_mode, "daystudio");

    // Updating `content` via update_post while in `"daystudio"` mode must NOT clobber `layout_json`
    db.update_post(
        gb_page.id,
        &UpdatePostRequest {
            content: Some("<p>Ignored partial body</p>".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    let layout_after_update = db.get_post_layout(gb_page.id).unwrap().unwrap();
    assert!(layout_after_update.contains("Promoted to DayStudio"));

    // Convert to blocks, then restore earlier DayStudio revision -> editor_mode restores to `"daystudio"`
    let to_blocks_res = app
        .clone()
        .oneshot(admin_req(
            "POST",
            &format!("/wp-json/daypress/v1/layout/{}/to-blocks", gb_page.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(to_blocks_res.status(), StatusCode::OK);
    assert_eq!(
        db.get_post_by_id(gb_page.id).unwrap().unwrap().editor_mode,
        "blocks"
    );

    let revs = db.get_post_revisions(gb_page.id).unwrap();
    let ds_rev = revs
        .iter()
        .find(|r| r.has_layout && r.content.rendered.contains("Promoted to DayStudio"))
        .expect("DayStudio revision snapshot present");
    let restored = db
        .restore_post_revision(gb_page.id, ds_rev.id)
        .unwrap()
        .expect("restored post");
    assert_eq!(restored.editor_mode, "daystudio");

    // 4. 1-Click JSON bundle & WXR import mode classification
    let mut elem_meta = HashMap::new();
    elem_meta.insert("_elementor_edit_mode".to_string(), "builder".to_string());
    elem_meta.insert(
        "_elementor_data".to_string(),
        r#"[{"id":"el1","elType":"section","elements":[{"id":"c1","elType":"column","elements":[{"id":"w1","elType":"widget","widgetType":"heading","settings":{"title":"Imported Elementor"}}]}]}]"#.to_string(),
    );
    db.import_bundle(&ImportBundleRequest {
        posts: vec![
            ImportPost {
                id: Some(901),
                title: "Imported Elementor Page".to_string(),
                slug: "imported-elementor".to_string(),
                content: String::new(),
                post_type: "page".to_string(),
                status: "publish".to_string(),
                postmeta: elem_meta,
                ..Default::default()
            },
            ImportPost {
                id: Some(902),
                title: "Imported Gutenberg Post".to_string(),
                slug: "imported-gutenberg".to_string(),
                content: "<!-- wp:paragraph --><p>Imported block</p><!-- /wp:paragraph -->"
                    .to_string(),
                post_type: "post".to_string(),
                status: "publish".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    })
    .unwrap();

    let imp_elem = db.get_post_by_slug("imported-elementor").unwrap().unwrap();
    let imp_gb = db.get_post_by_slug("imported-gutenberg").unwrap().unwrap();
    assert_eq!(imp_elem.editor_mode, "daystudio");
    assert_eq!(imp_gb.editor_mode, "blocks");

    let wxr_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:wp="http://wordpress.org/export/1.2/" xmlns:content="http://purl.org/rss/1.0/modules/content/" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <channel>
    <wp:base_site_url>https://legacy.example.com</wp:base_site_url>
    <wp:base_blog_url>https://legacy.example.com</wp:base_blog_url>
    <item>
      <title>WXR Gutenberg Page</title>
      <wp:post_id>910</wp:post_id>
      <wp:post_name>wxr-gutenberg</wp:post_name>
      <wp:post_type>page</wp:post_type>
      <wp:status>publish</wp:status>
      <content:encoded><![CDATA[<!-- wp:paragraph --><p>Hello WXR block</p><!-- /wp:paragraph -->]]></content:encoded>
    </item>
    <item>
      <title>WXR Divi Page</title>
      <wp:post_id>911</wp:post_id>
      <wp:post_name>wxr-divi</wp:post_name>
      <wp:post_type>page</wp:post_type>
      <wp:status>publish</wp:status>
      <content:encoded><![CDATA[[et_pb_section][et_pb_row][et_pb_column][et_pb_text]Divi copy[/et_pb_text][/et_pb_column][/et_pb_row][/et_pb_section]]]></content:encoded>
      <wp:postmeta><wp:meta_key>_et_pb_use_builder</wp:meta_key><wp:meta_value>on</wp:meta_value></wp:postmeta>
    </item>
  </channel>
</rss>"#;
    let wxr_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/wp-json/daypress/v1/import-wxr")
                .header("Authorization", basic_auth("admin", "admin"))
                .header("Content-Type", "application/xml")
                .body(Body::from(wxr_xml))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wxr_res.status(), StatusCode::OK);
    assert_eq!(
        db.get_post_by_slug("wxr-gutenberg")
            .unwrap()
            .unwrap()
            .editor_mode,
        "blocks"
    );
    assert_eq!(
        db.get_post_by_slug("wxr-divi")
            .unwrap()
            .unwrap()
            .editor_mode,
        "daystudio"
    );
}

#[tokio::test]
async fn test_pages_list_sidebar_and_admin_bar_two_workflows() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());

    let blk = db
        .create_post(&CreatePostRequest {
            title: "Alpha Blocks Page".to_string(),
            slug: Some("alpha-blocks".to_string()),
            content: "<!-- wp:paragraph --><p>Blocks body</p><!-- /wp:paragraph -->".to_string(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();

    let ds = db
        .create_post(&CreatePostRequest {
            title: "Beta DayStudio Page".to_string(),
            slug: Some("beta-daystudio".to_string()),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    db.save_post_layout(
        ds.id,
        &serde_json::to_string(&sample_daystudio_layout("Beta Flow", "Flow body")).unwrap(),
        None,
    )
    .unwrap();

    let cv = db
        .create_post(&CreatePostRequest {
            title: "Gamma Canvas Page".to_string(),
            slug: Some("gamma-canvas".to_string()),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    db.save_post_layout(
        cv.id,
        &serde_json::to_string(&sample_canvas_layout("Gamma Canvas")).unwrap(),
        None,
    )
    .unwrap();

    let list_res = app
        .clone()
        .oneshot(admin_req("GET", "/d-admin/edit?post_type=page", None))
        .await
        .unwrap();
    assert_eq!(list_res.status(), StatusCode::OK);
    let html = read_text(list_res).await;

    // Sidebar has no top-level Canvas Studio entry and rows never render a 3rd Canvas Studio link
    assert!(!html.contains(">Canvas Studio<"));
    assert!(html.contains(&format!("/d-admin/builder?post={}", ds.id)));
    assert!(html.contains(&format!("/d-admin/canvas?post={}", cv.id)));
    assert!(html.contains(&format!("/d-admin/post?post={}", blk.id)));
    assert!(html.contains(&format!("/d-admin/post?post={}", ds.id)));
    assert!(html.contains(&format!("/d-admin/post?post={}", cv.id)));
    assert!(html.contains("DayStudio"));
    assert!(html.contains("Canvas"));
    assert!(html.contains("Settings"));

    // Public Admin Bar routes canvas-owned pages to /d-admin/canvas?post={id} and others to /d-admin/builder?post={id}
    let ab_cv = app
        .clone()
        .oneshot(admin_req("GET", "/gamma-canvas/", None))
        .await
        .unwrap();
    assert_eq!(ab_cv.status(), StatusCode::OK);
    let ab_cv_html = read_text(ab_cv).await;
    assert!(ab_cv_html.contains(&format!("/d-admin/canvas?post={}", cv.id)));

    let ab_ds = app
        .clone()
        .oneshot(admin_req("GET", "/beta-daystudio/", None))
        .await
        .unwrap();
    assert_eq!(ab_ds.status(), StatusCode::OK);
    let ab_ds_html = read_text(ab_ds).await;
    assert!(ab_ds_html.contains(&format!("/d-admin/builder?post={}", ds.id)));
}

#[tokio::test]
async fn test_post_editor_lock_card_and_to_blocks_conversion() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());

    // 1. DayStudio-owned page
    let ds = db
        .create_post(&CreatePostRequest {
            title: "Locked DayStudio Page".to_string(),
            slug: Some("locked-ds-page".to_string()),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    let ds_layout = sample_daystudio_layout("Visual Headline", "Visual body paragraph.");
    db.save_post_layout(ds.id, &serde_json::to_string(&ds_layout).unwrap(), None)
        .unwrap();

    // 2. Canvas-owned page
    let cv = db
        .create_post(&CreatePostRequest {
            title: "Locked Canvas Page".to_string(),
            slug: Some("locked-cv-page".to_string()),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    db.save_post_layout(
        cv.id,
        &serde_json::to_string(&sample_canvas_layout("Canvas Headline")).unwrap(),
        None,
    )
    .unwrap();

    // Verify /d-admin/post lock card for DayStudio
    let ds_editor_res = app
        .clone()
        .oneshot(admin_req(
            "GET",
            &format!("/d-admin/post?post={}&action=edit&post_type=page", ds.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(ds_editor_res.status(), StatusCode::OK);
    let ds_editor_html = read_text(ds_editor_res).await;
    assert!(ds_editor_html.contains("id=\"editorBuilderLockCard\""));
    assert!(ds_editor_html.contains("Open in DayStudio"));
    assert!(ds_editor_html.contains(&format!("/d-admin/builder?post={}", ds.id)));
    assert!(ds_editor_html.contains("Switch to Block Editor"));
    assert!(ds_editor_html.contains("confirmSwitchToBlocks"));
    // Sidebar Page Settings remain available in DOM
    assert!(
        ds_editor_html.contains("pageTemplateSelect") || ds_editor_html.contains("Page Attributes")
    );
    assert!(ds_editor_html.contains("seoTitle") || ds_editor_html.contains("SEO"));
    assert!(!ds_editor_html.contains("value=\"_daypress_editor_mode\""));

    // Verify /d-admin/post lock card for Canvas
    let cv_editor_res = app
        .clone()
        .oneshot(admin_req(
            "GET",
            &format!("/d-admin/post?post={}&action=edit&post_type=page", cv.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cv_editor_res.status(), StatusCode::OK);
    let cv_editor_html = read_text(cv_editor_res).await;
    assert!(cv_editor_html.contains("id=\"editorBuilderLockCard\""));
    assert!(cv_editor_html.contains("Open in Canvas Studio"));
    assert!(cv_editor_html.contains(&format!("/d-admin/canvas?post={}", cv.id)));

    // Saving Page Settings on a DayStudio page does NOT clobber layout_json
    let settings_res = app
        .clone()
        .oneshot(admin_req(
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", ds.id),
            Some(json!({
                "title": "Updated Settings Title",
                "seo_title": "Custom SEO Title",
                "template": "editorial"
            })),
        ))
        .await
        .unwrap();
    assert_eq!(settings_res.status(), StatusCode::OK);
    assert!(db
        .get_post_layout(ds.id)
        .unwrap()
        .unwrap()
        .contains("Visual Headline"));

    // Convert DayStudio page to Gutenberg blocks via POST /to-blocks
    let convert_res = app
        .clone()
        .oneshot(admin_req(
            "POST",
            &format!("/wp-json/daypress/v1/layout/{}/to-blocks", ds.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(convert_res.status(), StatusCode::OK);
    let convert_json = read_json(convert_res).await;
    assert_eq!(convert_json["success"], true);
    assert_eq!(convert_json["editor_mode"], "blocks");
    let blocks_content = convert_json["content"].as_str().unwrap();
    assert!(blocks_content.contains("<!-- wp:heading"));
    assert!(blocks_content.contains("Visual Headline"));
    assert!(db.get_post_layout(ds.id).unwrap().is_none());
    assert_eq!(
        db.get_post_by_id(ds.id).unwrap().unwrap().editor_mode,
        "blocks"
    );

    // Public SSR after conversion renders inside .entry-content without dp-visual-canvas and with zero raw <!-- wp: leaks
    let ssr_after_convert = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/locked-ds-page/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ssr_after_convert.status(), StatusCode::OK);
    let ssr_html = read_text(ssr_after_convert).await;
    assert!(ssr_html.contains("Visual Headline"));
    assert!(ssr_html.contains("Visual body paragraph."));
    assert!(!ssr_html.contains("<div class=\"dp-visual-canvas\">"));
    assert!(ssr_html.contains("entry-content"));
    assert!(!ssr_html.contains("<!-- wp:"));

    // Subsequent PUT /wp-json/wp/v2/pages/{id} content edits become authoritative on SSR
    let edit_blocks_res = app
        .clone()
        .oneshot(admin_req(
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", ds.id),
            Some(json!({
                "content": "<!-- wp:heading {\"level\":2} --><h2>Authoritative Block Edit</h2><!-- /wp:heading --><!-- wp:paragraph --><p>Fresh paragraph from Block Editor.</p><!-- /wp:paragraph -->"
            })),
        ))
        .await
        .unwrap();
    assert_eq!(edit_blocks_res.status(), StatusCode::OK);
    let ssr_after_edit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/locked-ds-page/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let ssr_edit_html = read_text(ssr_after_edit).await;
    assert!(ssr_edit_html.contains("Authoritative Block Edit"));
    assert!(ssr_edit_html.contains("Fresh paragraph from Block Editor."));
    assert!(!ssr_edit_html.contains("Visual body paragraph."));
    assert!(!ssr_edit_html.contains("<!-- wp:"));

    // Also verify Canvas -> to-blocks conversion clears layout_json & preserves reading order
    let cv_convert = app
        .clone()
        .oneshot(admin_req(
            "POST",
            &format!("/wp-json/daypress/v1/layout/{}/to-blocks", cv.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cv_convert.status(), StatusCode::OK);
    let cv_json = read_json(cv_convert).await;
    assert_eq!(cv_json["editor_mode"], "blocks");
    assert!(cv_json["content"]
        .as_str()
        .unwrap()
        .contains("Canvas Headline"));
    assert!(db.get_post_layout(cv.id).unwrap().is_none());
}

#[tokio::test]
async fn test_cross_builder_handoff_guards_and_template_exemption() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());

    let cv = db
        .create_post(&CreatePostRequest {
            title: "Canvas Guard Page".to_string(),
            slug: Some("canvas-guard".to_string()),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    db.save_post_layout(
        cv.id,
        &serde_json::to_string(&sample_canvas_layout("Guarded Canvas")).unwrap(),
        None,
    )
    .unwrap();

    let ds = db
        .create_post(&CreatePostRequest {
            title: "DayStudio Guard Page".to_string(),
            slug: Some("daystudio-guard".to_string()),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .unwrap();
    let ds_json =
        serde_json::to_string(&sample_daystudio_layout("Guarded Flow", "Section text")).unwrap();
    db.save_post_layout(ds.id, &ds_json, None).unwrap();

    // Theme Template for exemption check
    let repo = ThemeTemplateRepository::from_database(&db);
    let tpl = repo
        .create(&CreateTemplateRequest {
            title: "Global Header Template".to_string(),
            template_type: TemplateType::Header,
            status: Some("publish".to_string()),
            layout: Some(sample_daystudio_layout("Header Brand", "Nav")),
            layout_json: None,
            settings: Some(TemplateSettings::default()),
            priority: Some(10),
            is_active: Some(true),
            conditions: Some(vec![CreateConditionDto {
                id: None,
                condition_type: ConditionType::Include,
                rule_target: RuleTarget::EntireSite,
                target_id: String::new(),
                priority: 10,
            }]),
        })
        .unwrap();

    // 1. Opening a Canvas page in DayStudio renders handoff banner
    let ds_open_cv = app
        .clone()
        .oneshot(admin_req(
            "GET",
            &format!("/d-admin/builder?post={}", cv.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(ds_open_cv.status(), StatusCode::OK);
    let ds_open_cv_html = read_text(ds_open_cv).await;
    assert!(ds_open_cv_html.contains("daystudio-handoff-banner"));
    assert!(ds_open_cv_html.contains("Open in Canvas Studio"));
    assert!(ds_open_cv_html.contains(&format!("/d-admin/canvas?post={}", cv.id)));

    // 2. Opening a Theme Template in DayStudio bypasses handoff/lock guards
    let tpl_open = app
        .clone()
        .oneshot(admin_req(
            "GET",
            &format!("/d-admin/builder?template_id={}", tpl.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(tpl_open.status(), StatusCode::OK);
    let tpl_html = read_text(tpl_open).await;
    assert!(
        tpl_html.contains(&format!("template:{}", tpl.id))
            || tpl_html.contains("Global Header Template")
    );

    // 3. Opening a DayStudio page in Canvas Studio renders handoff banner and NEVER injects a Canvas node into DB
    let cv_open_ds = app
        .clone()
        .oneshot(admin_req(
            "GET",
            &format!("/d-admin/canvas?post={}", ds.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cv_open_ds.status(), StatusCode::OK);
    let cv_open_ds_html = read_text(cv_open_ds).await;
    assert!(cv_open_ds_html.contains("cs-handoff-banner"));
    assert!(cv_open_ds_html.contains("Open in DayStudio"));

    let persisted_ds_layout = db.get_post_layout(ds.id).unwrap().unwrap();
    assert!(!persisted_ds_layout.contains("\"Canvas\""));
}

#[tokio::test]
async fn test_unified_page_settings_editor_authz_and_canvas_chrome() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());

    // Create Contributor, Author, and Editor users for RBAC matrix & assign-page checks
    db.create_user(&CreateUserRequest {
        username: "sam_contrib".to_string(),
        email: "sam_contrib@example.com".to_string(),
        password: "ContribPassword123!".to_string(),
        role: Some("contributor".to_string()),
        ..Default::default()
    })
    .unwrap();
    db.create_user(&CreateUserRequest {
        username: "alex_author".to_string(),
        email: "alex_author@example.com".to_string(),
        password: "AuthorPassword123!".to_string(),
        role: Some("author".to_string()),
        ..Default::default()
    })
    .unwrap();
    db.create_user(&CreateUserRequest {
        username: "jane_editor".to_string(),
        email: "jane@example.com".to_string(),
        password: "EditorPassword123!".to_string(),
        role: Some("editor".to_string()),
        ..Default::default()
    })
    .unwrap();

    // Create a Header template to assign via override
    let repo = ThemeTemplateRepository::from_database(&db);
    let hdr = repo
        .create(&CreateTemplateRequest {
            title: "Custom Landing Header".to_string(),
            template_type: TemplateType::Header,
            status: Some("publish".to_string()),
            layout: Some(sample_daystudio_layout("Landing Header", "Menu")),
            layout_json: None,
            settings: Some(TemplateSettings::default()),
            priority: Some(10),
            is_active: Some(true),
            conditions: None,
        })
        .unwrap();

    // Create a Canvas page with full-width template, SEO, featured media, and header/footer overrides
    let cv = db
        .create_post(&CreatePostRequest {
            title: "Settings Preservation Canvas".to_string(),
            slug: Some("settings-canvas".to_string()),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            template: Some("full-width".to_string()),
            featured_media: Some(77),
            seo_title: Some("Preserved SEO Title".to_string()),
            seo_keyword: Some("rust-cms".to_string()),
            lang_code: Some("en".to_string()),
            editor_mode: Some("canvas".to_string()),
            ..Default::default()
        })
        .unwrap();
    db.save_post_layout(
        cv.id,
        &serde_json::to_string(&sample_canvas_layout("Settings Canvas")).unwrap(),
        None,
    )
    .unwrap();

    // 1. RBAC: GET /templates/matrix enforces EditorOrAboveUser (403 Contributor/Author, 200 Editor/Admin)
    for (uname, upass) in [
        ("sam_contrib", "ContribPassword123!"),
        ("alex_author", "AuthorPassword123!"),
    ] {
        let res = app
            .clone()
            .oneshot(user_req(
                uname,
                upass,
                "GET",
                "/wp-json/daypress/v1/templates/matrix",
                None,
            ))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
    }

    let matrix_res = app
        .clone()
        .oneshot(user_req(
            "jane_editor",
            "EditorPassword123!",
            "GET",
            "/wp-json/daypress/v1/templates/matrix",
            None,
        ))
        .await
        .unwrap();
    assert_eq!(matrix_res.status(), StatusCode::OK);

    let matrix_admin_res = app
        .clone()
        .oneshot(admin_req(
            "GET",
            "/wp-json/daypress/v1/templates/matrix",
            None,
        ))
        .await
        .unwrap();
    assert_eq!(matrix_admin_res.status(), StatusCode::OK);

    // POST /templates/assign-page enforces AdminUser (403 Editor, 200 Admin)
    let assign_editor_page_res = app
        .clone()
        .oneshot(user_req(
            "jane_editor",
            "EditorPassword123!",
            "POST",
            "/wp-json/daypress/v1/templates/assign-page",
            Some(json!({
                "post_id": cv.id,
                "header": format!("template:{}", hdr.id),
                "footer": "fallback"
            })),
        ))
        .await
        .unwrap();
    assert_eq!(assign_editor_page_res.status(), StatusCode::FORBIDDEN);

    let assign_editor_global_res = app
        .clone()
        .oneshot(user_req(
            "jane_editor",
            "EditorPassword123!",
            "POST",
            "/wp-json/daypress/v1/templates/assign-page",
            Some(json!({
                "route_key": "blog_index",
                "header": "none"
            })),
        ))
        .await
        .unwrap();
    assert_eq!(assign_editor_global_res.status(), StatusCode::FORBIDDEN);

    let assign_page_res = app
        .clone()
        .oneshot(admin_req(
            "POST",
            "/wp-json/daypress/v1/templates/assign-page",
            Some(json!({
                "post_id": cv.id,
                "header": format!("template:{}", hdr.id),
                "footer": "fallback"
            })),
        ))
        .await
        .unwrap();
    assert_eq!(assign_page_res.status(), StatusCode::OK);

    // 2. Updating template via /wp-json/wp/v2/pages/{id} mirrors & clears layout_json.root.data.page_template
    let set_landing = app
        .clone()
        .oneshot(admin_req(
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", cv.id),
            Some(json!({ "template": "landing" })),
        ))
        .await
        .unwrap();
    assert_eq!(set_landing.status(), StatusCode::OK);
    let raw_after_landing = db.get_post_layout(cv.id).unwrap().unwrap();
    assert_eq!(
        daypress_ast::extract_legacy_root_page_template(Some(&raw_after_landing)).as_deref(),
        Some("landing")
    );

    let reset_default = app
        .clone()
        .oneshot(admin_req(
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", cv.id),
            Some(json!({ "template": "default" })),
        ))
        .await
        .unwrap();
    assert_eq!(reset_default.status(), StatusCode::OK);
    let raw_after_default = db.get_post_layout(cv.id).unwrap().unwrap();
    assert_eq!(
        daypress_ast::extract_legacy_root_page_template(Some(&raw_after_default)),
        None
    );

    // 3. Non-clobbering Canvas cs-chrome toggle: full-width -> canvas (saving _daypress_prev_template) -> full-width
    app.clone()
        .oneshot(admin_req(
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", cv.id),
            Some(json!({ "template": "full-width" })),
        ))
        .await
        .unwrap();

    // Uncheck cs-chrome
    let toggle_off = app
        .clone()
        .oneshot(admin_req(
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", cv.id),
            Some(json!({
                "template": "canvas",
                "meta": { "_daypress_prev_template": "full-width" }
            })),
        ))
        .await
        .unwrap();
    assert_eq!(toggle_off.status(), StatusCode::OK);
    let off_json = read_json(toggle_off).await;
    assert_eq!(off_json["template"], "canvas");
    assert_eq!(off_json["meta"]["_daypress_prev_template"], "full-width");

    // Check cs-chrome back on using prevTemplate
    let toggle_on = app
        .clone()
        .oneshot(admin_req(
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", cv.id),
            Some(json!({ "template": "full-width" })),
        ))
        .await
        .unwrap();
    assert_eq!(toggle_on.status(), StatusCode::OK);
    let after = db.get_post_by_id(cv.id).unwrap().unwrap();
    assert_eq!(after.template, "full-width");
    assert_eq!(after.seo_title, "Preserved SEO Title");
    assert_eq!(after.seo_keyword, "rust-cms");
    assert_eq!(after.featured_media, 77);
    assert_eq!(after.lang_code, "en");
    assert_eq!(
        after
            .meta
            .get("_np_footer_override")
            .and_then(|v| v.as_str()),
        Some("fallback")
    );

    let matrix_after = app
        .clone()
        .oneshot(admin_req(
            "GET",
            "/wp-json/daypress/v1/templates/matrix",
            None,
        ))
        .await
        .unwrap();
    assert_eq!(matrix_after.status(), StatusCode::OK);
    let matrix_after_json = read_json(matrix_after).await;
    let matrix_row = matrix_after_json["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["post_id"].as_i64() == Some(cv.id))
        .expect("canvas page in matrix");
    assert_eq!(
        matrix_row["header"]["mode"].as_str(),
        Some(format!("template:{}", hdr.id).as_str())
    );
    assert_eq!(matrix_row["footer"]["mode"].as_str(), Some("fallback"));

    // Editorial template also round-trips cleanly
    app.clone()
        .oneshot(admin_req(
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", cv.id),
            Some(json!({ "template": "editorial" })),
        ))
        .await
        .unwrap();
    assert_eq!(
        db.get_post_by_id(cv.id).unwrap().unwrap().template,
        "editorial"
    );
}

#[tokio::test]
async fn test_v106_backward_compatibility_and_schema_contract() {
    let db_path = temp_db_path("v106_compat");
    let _ = std::fs::remove_file(&db_path);
    let db = Database::new(&db_path).expect("file DB");
    db.seed_data().expect("seed DB");
    db.create_user(&CreateUserRequest {
        username: "v106_admin".to_string(),
        email: "v106_admin@example.com".to_string(),
        password: "StrongAdminPass123!".to_string(),
        role: Some("Administrator".to_string()),
        ..Default::default()
    })
    .expect("create v106_admin user");

    // Create a Global Header & Footer Dynamic Theme Template
    let repo = ThemeTemplateRepository::from_database(&db);
    repo.create(&CreateTemplateRequest {
        title: "v1.0.6 Site Header".to_string(),
        template_type: TemplateType::Header,
        status: Some("publish".to_string()),
        layout: Some(sample_daystudio_layout("Legacy Header Nav", "Header")),
        layout_json: None,
        settings: Some(TemplateSettings::default()),
        priority: Some(10),
        is_active: Some(true),
        conditions: Some(vec![CreateConditionDto {
            id: None,
            condition_type: ConditionType::Include,
            rule_target: RuleTarget::EntireSite,
            target_id: String::new(),
            priority: 10,
        }]),
    })
    .unwrap();
    repo.create(&CreateTemplateRequest {
        title: "v1.0.6 Site Footer".to_string(),
        template_type: TemplateType::Footer,
        status: Some("publish".to_string()),
        layout: Some(sample_daystudio_layout("Legacy Footer Copy", "Footer")),
        layout_json: None,
        settings: Some(TemplateSettings::default()),
        priority: Some(10),
        is_active: Some(true),
        conditions: Some(vec![CreateConditionDto {
            id: None,
            condition_type: ConditionType::Include,
            rule_target: RuleTarget::EntireSite,
            target_id: String::new(),
            priority: 10,
        }]),
    })
    .unwrap();

    // Insert legacy v1.0.6 pages directly in SQLite (no `_wp_page_template`, no `_daypress_editor_mode`)
    let legacy_canvas_layout = json!({
        "version": 1,
        "root": {
            "id": "root",
            "type": "Root",
            "data": { "page_template": "canvas" },
            "styles": {},
            "children": [{
                "id": "sec_1",
                "type": "Section",
                "styles": {},
                "children": [{
                    "id": "h_1",
                    "type": "Heading",
                    "data": { "text": "Legacy v1.0.6 Canvas Page", "level": 1 },
                    "styles": {}
                }]
            }]
        }
    })
    .to_string();

    let legacy_boxed_layout = json!({
        "version": 1,
        "root": {
            "id": "root",
            "type": "Root",
            "data": { "page_template": "boxed" },
            "styles": {},
            "children": [{
                "id": "sec_b",
                "type": "Section",
                "styles": {},
                "children": [{
                    "id": "h_b",
                    "type": "Heading",
                    "data": { "text": "Legacy Boxed Page", "level": 1 },
                    "styles": {}
                }]
            }]
        }
    })
    .to_string();

    let (legacy_canvas_id, _legacy_boxed_id) = {
        let raw_conn = rusqlite::Connection::open(&db_path).expect("open raw sqlite");
        raw_conn
            .execute(
                r#"INSERT INTO posts (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, post_name, post_modified, post_modified_gmt, guid, post_type, post_parent, menu_order, layout_json)
                   VALUES (1, '2026-01-01 00:00:00', '2026-01-01 00:00:00', '<p>Legacy</p>', 'Legacy Canvas Title', '', 'publish', 'legacy-v106-canvas', '2026-01-01 00:00:00', '2026-01-01 00:00:00', '', 'page', 0, 0, ?1)"#,
                rusqlite::params![legacy_canvas_layout],
            )
            .unwrap();
        let cid = raw_conn.last_insert_rowid();

        raw_conn
            .execute(
                r#"INSERT INTO posts (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, post_name, post_modified, post_modified_gmt, guid, post_type, post_parent, menu_order, layout_json)
                   VALUES (1, '2026-01-01 00:00:00', '2026-01-01 00:00:00', '<p>Boxed</p>', 'Legacy Boxed Title', '', 'publish', 'legacy-v106-boxed', '2026-01-01 00:00:00', '2026-01-01 00:00:00', '', 'page', 0, 0, ?1)"#,
                rusqlite::params![legacy_boxed_layout],
            )
            .unwrap();
        let bid = raw_conn.last_insert_rowid();
        (cid, bid)
    };

    let app = create_app(db.clone());

    // 1. Hydrates `post.template == "canvas"` & appears in theme_builder/matrix
    let hydrated = db.get_post_by_id(legacy_canvas_id).unwrap().unwrap();
    assert_eq!(hydrated.template, "canvas");
    assert_eq!(hydrated.editor_mode, "daystudio");

    let matrix_res = app
        .clone()
        .oneshot(user_req(
            "v106_admin",
            "StrongAdminPass123!",
            "GET",
            "/wp-json/daypress/v1/templates/matrix",
            None,
        ))
        .await
        .unwrap();
    assert_eq!(matrix_res.status(), StatusCode::OK);
    let matrix_json = read_json(matrix_res).await;
    let matrix_row = matrix_json["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["post_id"].as_i64() == Some(legacy_canvas_id))
        .expect("legacy page in matrix");
    assert_eq!(matrix_row["page_template"], "canvas");

    // 2. Renders on SSR without header/footer
    let ssr_canvas = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/legacy-v106-canvas/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ssr_canvas.status(), StatusCode::OK);
    let ssr_canvas_html = read_text(ssr_canvas).await;
    assert!(ssr_canvas_html.contains("Legacy v1.0.6 Canvas Page"));
    assert!(!ssr_canvas_html.contains("dp-theme-header"));
    assert!(!ssr_canvas_html.contains("dp-theme-footer"));

    // 3. Resetting template to `"default"` stays reset & renders Dynamic Theme Header/Footer
    let reset_res = app
        .clone()
        .oneshot(user_req(
            "v106_admin",
            "StrongAdminPass123!",
            "PUT",
            &format!("/wp-json/wp/v2/pages/{}", legacy_canvas_id),
            Some(json!({ "template": "default" })),
        ))
        .await
        .unwrap();
    assert_eq!(reset_res.status(), StatusCode::OK);
    assert_eq!(
        db.get_post_by_id(legacy_canvas_id)
            .unwrap()
            .unwrap()
            .template,
        "default"
    );

    let ssr_reset = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/legacy-v106-canvas/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let ssr_reset_html = read_text(ssr_reset).await;
    assert!(ssr_reset_html.contains("dp-theme-header"));
    assert!(ssr_reset_html.contains("dp-theme-footer"));

    // 4. Legacy `"boxed"` renders cleanly with Dynamic Theme Header/Footer
    let ssr_boxed = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/legacy-v106-boxed/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ssr_boxed.status(), StatusCode::OK);
    let ssr_boxed_html = read_text(ssr_boxed).await;
    assert!(ssr_boxed_html.contains("Legacy Boxed Page"));
    assert!(ssr_boxed_html.contains("dp-theme-header"));

    // 5. Seeded Gutenberg post continues rendering cleanly
    let ssr_hello = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/hello-world/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ssr_hello.status(), StatusCode::OK);
    let hello_html = read_text(ssr_hello).await;
    assert!(hello_html.contains("dp-theme-header"));
    assert!(hello_html.contains("dp-theme-footer"));

    // 6. SQLite Schema v100 Contract remains 100% intact (zero DDL drift)
    let contract = db.verify_schema_contract();
    assert!(contract.backward_compatible);
    assert_eq!(contract.schema_version, 100);
    assert!(contract.missing_tables.is_empty());
    assert_eq!(contract.foreign_key_violations, 0);

    drop(db);
    let _ = std::fs::remove_file(&db_path);
}

#[tokio::test]
async fn test_cpt_header_override_save_draft_and_empty_canvas_to_blocks() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());

    // 1. Provision a CPT (`portfolio`) and create a CPT item with `_np_header_override = "none"`
    let cpt_res = app
        .clone()
        .oneshot(admin_req(
            "POST",
            "/wp-json/daypress/v1/content-types/preset",
            Some(json!({ "preset": "portfolio" })),
        ))
        .await
        .unwrap();
    assert!(cpt_res.status().is_success());

    let cpt_item = db
        .create_post(&CreatePostRequest {
            title: "Brand Identity Case".to_string(),
            slug: Some("brand-identity-case".to_string()),
            content: "<p>Portfolio item copy.</p>".to_string(),
            status: "publish".to_string(),
            post_type: "portfolio".to_string(),
            ..Default::default()
        })
        .unwrap();

    let assign_cpt = app
        .clone()
        .oneshot(admin_req(
            "POST",
            "/wp-json/daypress/v1/templates/assign-page",
            Some(json!({
                "post_id": cpt_item.id,
                "header": "none",
                "footer": "fallback"
            })),
        ))
        .await
        .unwrap();
    assert_eq!(assign_cpt.status(), StatusCode::OK);

    // Fetch /d-admin/post for CPT and verify #postForm attributes + Save Draft tracking
    let cpt_editor_res = app
        .clone()
        .oneshot(admin_req(
            "GET",
            &format!(
                "/d-admin/post?post={}&action=edit&post_type=portfolio",
                cpt_item.id
            ),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(cpt_editor_res.status(), StatusCode::OK);
    let cpt_editor_html = read_text(cpt_editor_res).await;
    assert!(cpt_editor_html.contains("id=\"postForm\""));
    assert!(cpt_editor_html.contains("data-header-override=\"none\""));
    assert!(cpt_editor_html.contains("data-footer-override=\"fallback\""));
    assert!(!cpt_editor_html.contains("postEditorForm"));
    assert!(cpt_editor_html.contains("loadedHeaderSlotVal"));
    assert!(cpt_editor_html.contains("hSel.value !== loadedHeaderSlotVal"));

    // 2. Empty / shape-only Canvas page converted via `to-blocks` clears layout_json and produces ""
    let shape_canvas = db
        .create_post(&CreatePostRequest {
            title: "Shape Only Canvas".to_string(),
            slug: Some("shape-only-canvas".to_string()),
            content: String::new(),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            editor_mode: Some("canvas".to_string()),
            ..Default::default()
        })
        .unwrap();
    let empty_canvas_layout = DaypressLayout {
        version: 1,
        root: DaypressNode {
            id: "root".to_string(),
            kind: NodeKind::Root,
            styles: StyleProperties::default(),
            children: vec![DaypressNode {
                id: "canvas_shape_only".to_string(),
                kind: NodeKind::Canvas {
                    design_width: 1200,
                    mobile_stack: true,
                    transition: String::new(),
                },
                styles: StyleProperties {
                    height: Some("400px".to_string()),
                    ..Default::default()
                },
                children: vec![DaypressNode {
                    id: "empty_box".to_string(),
                    kind: NodeKind::Container,
                    styles: StyleProperties {
                        position: Some("absolute".to_string()),
                        top: Some("40px".to_string()),
                        left: Some("40px".to_string()),
                        width: Some("200px".to_string()),
                        height: Some("100px".to_string()),
                        background_color: Some("#e8744a".to_string()),
                        ..Default::default()
                    },
                    children: vec![],
                }],
            }],
        },
        global_styles: None,
    };
    db.save_post_layout(
        shape_canvas.id,
        &serde_json::to_string(&empty_canvas_layout).unwrap(),
        Some(r#"<div class="dp-canvas-wrap"><svg viewBox="0 0 1200 400"></svg></div>"#),
    )
    .unwrap();

    let to_blocks_empty = app
        .clone()
        .oneshot(admin_req(
            "POST",
            &format!("/wp-json/daypress/v1/layout/{}/to-blocks", shape_canvas.id),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(to_blocks_empty.status(), StatusCode::OK);
    let to_blocks_json = read_json(to_blocks_empty).await;
    assert_eq!(to_blocks_json["success"], true);
    assert_eq!(to_blocks_json["editor_mode"], "blocks");
    assert_eq!(to_blocks_json["content"], "");
    assert!(db.get_post_layout(shape_canvas.id).unwrap().is_none());
    assert_eq!(
        db.get_post_by_id(shape_canvas.id)
            .unwrap()
            .unwrap()
            .editor_mode,
        "blocks"
    );
}
