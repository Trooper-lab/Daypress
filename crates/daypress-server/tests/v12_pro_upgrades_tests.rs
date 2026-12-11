//! Gate 1 Black-Box Acceptance Test Suite for Daypress Core v1.2 & Daypress Pro Upgrades.
//!
//! Covers all 6 mandatory acceptance scenarios from `SPEC.md` §3:
//! 1. GHL LeadConnector v2 (`POST /contacts/upsert`, `/contacts/{id}/notes`, 422 fallback,
//!    503 retry queue + `process_due_crm_sync_jobs_once`, `ghl_dry_run`, and zero plaintext secret leaks).
//! 2. Universal Attribution & Consent Mode v2 (`wait_for_update`, GTM `<script>` + `<noscript>`,
//!    Meta `fbq('consent', ...)`, `dpAttribution` click-ID & referrer capture).
//! 3. FormStudio Funnels, Sliders, Scoring, Multi-Instance & PRG 303 (`range`, `dual_range`,
//!    `prefix_addon`, `auto_advance`, `nl_postcode`, conditional province income floor,
//!    `lead_score` 1..=10, 422 rejection, 303 PRG, single-use `dp_lead` guard, multi-instance IDs).
//! 4. Redirects, Internal `200` Alias & i18n (`rewrite_200` with `query_match` on `/` and CPT,
//!    prefix & regex capture forwarding, `nl-be` & `fr-be` `<html lang>` + `hreflang`).
//! 5. `NodeKind::ExternalEmbed` & `Permissions-Policy` (`payment=(self...)` rather than `payment=()`).
//! 6. Hardening Gaps (3, 4, 6-REST, 8): single `#daystudio-kit-css` in `<head>` (zero `#daypress-kit-css`
//!    in SSR body/header/footer), `.dp-design` body style scoping, `TestimonialCarousel` runtime JS,
//!    `POST /wp-json/daypress/v1/templates` `400` on invalid `layout_json`, and `render_layout_to_html`
//!    still emitting `#daypress-kit-css`.

use axum::{
    body::{to_bytes, Body},
    extract::State as AxState,
    http::{header, Request, StatusCode},
    routing::post,
    Json, Router,
};
use daypress_ast::{DaypressLayout, DaypressNode, NodeKind, StyleProperties, TestimonialSlide};
use daypress_server::{
    adapters::database::crm_sync::process_due_crm_sync_jobs_once,
    create_app,
    integrations::ghl::{dispatch_ghl_job_with_options, GhlClientOptions},
    models::{
        CreateFormRequest, CreatePostRequest, CreateRedirectRequest, DaypressLanguage,
        FieldThresholdRule, FormFieldSchema, FormSettings, GhlTagRule, ThresholdTrigger,
    },
    CmsService, ContentUseCase, Database,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tower::ServiceExt;

fn admin_jwt(db: &Database) -> String {
    let secret = db.get_auth_secret().expect("auth secret");
    let token =
        daypress_server::auth::create_jwt_token(1, "admin", "http://localhost:8090", &secret, 1);
    format!("Bearer {token}")
}

async fn read_response_text(res: axum::response::Response) -> String {
    let bytes = to_bytes(res.into_body(), usize::MAX)
        .await
        .expect("read response body");
    String::from_utf8_lossy(&bytes).into_owned()
}

#[derive(Clone, Debug)]
struct CapturedGhlReq {
    path: String,
    auth_header: String,
    version_header: String,
    body: Value,
}

#[derive(Clone)]
struct MockGhlState {
    requests: Arc<Mutex<Vec<CapturedGhlReq>>>,
    upsert_mode: Arc<Mutex<String>>, // "ok" | "422_once" | "503"
}

async fn mock_ghl_upsert(
    AxState(state): AxState<MockGhlState>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let auth_header = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let version_header = headers
        .get("Version")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    state
        .requests
        .lock()
        .expect("lock requests")
        .push(CapturedGhlReq {
            path: "/contacts/upsert".to_string(),
            auth_header,
            version_header,
            body: body.clone(),
        });

    let mut mode = state.upsert_mode.lock().expect("lock mode");
    match mode.as_str() {
        "422_once" => {
            *mode = "ok".to_string();
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": "Invalid customFields key" })),
            )
        }
        "503" => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "message": "Upstream maintenance" })),
        ),
        _ => (
            StatusCode::OK,
            Json(json!({ "contact": { "id": "ghl_contact_991" } })),
        ),
    }
}

async fn mock_ghl_notes(
    AxState(state): AxState<MockGhlState>,
    axum::extract::Path(contact_id): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let auth_header = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let version_header = headers
        .get("Version")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    state
        .requests
        .lock()
        .expect("lock requests")
        .push(CapturedGhlReq {
            path: format!("/contacts/{contact_id}/notes"),
            auth_header,
            version_header,
            body,
        });

    (
        StatusCode::CREATED,
        Json(json!({ "note": { "id": "note_1" } })),
    )
}

async fn spawn_mock_ghl_server(
    initial_mode: &str,
) -> (String, MockGhlState, tokio::task::JoinHandle<()>) {
    let state = MockGhlState {
        requests: Arc::new(Mutex::new(Vec::new())),
        upsert_mode: Arc::new(Mutex::new(initial_mode.to_string())),
    };
    let router = Router::new()
        .route("/contacts/upsert", post(mock_ghl_upsert))
        .route("/contacts/{contact_id}/notes", post(mock_ghl_notes))
        .with_state(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback mock");
    let addr = listener.local_addr().expect("mock local_addr");
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    (format!("http://{addr}"), state, handle)
}

// ============================================================================
// Scenario 1: GHL LeadConnector v2, 422 Fallback, 503 Retry Queue, Dry-Run & Secret Redaction
// ============================================================================

#[tokio::test]
async fn scenario_1_ghl_leadconnector_fallback_retry_dry_run_and_secret_redaction() {
    let (mock_base, mock_state, server_handle) = spawn_mock_ghl_server("ok").await;

    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());
    let auth = admin_jwt(&db);

    let ghl_token = "pit_live_secret_token_v12_acceptance_884422";
    let ghl_location = "loc_onlyforward_v12";

    // Store secrets via admin REST API
    let save_secrets_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/secrets")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "secrets": {
                            "ghl_api_token": ghl_token,
                            "ghl_location_id": ghl_location
                        }
                    })
                    .to_string(),
                ))
                .expect("build save secrets req"),
        )
        .await
        .expect("save secrets response");
    assert_eq!(save_secrets_res.status(), StatusCode::OK);

    let mut standard_map = HashMap::new();
    standard_map.insert("email".to_string(), "email".to_string());
    standard_map.insert("phone".to_string(), "telefoon".to_string());
    standard_map.insert("firstName".to_string(), "voornaam".to_string());

    let mut attr_map = HashMap::new();
    attr_map.insert("utm_source".to_string(), "key:attr_utm_source".to_string());
    attr_map.insert("lead_score".to_string(), "id:cf_lead_score_id".to_string());

    let fields = vec![
        FormFieldSchema {
            name: "voornaam".to_string(),
            label: "Voornaam".to_string(),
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
        FormFieldSchema {
            name: "telefoon".to_string(),
            label: "Telefoon".to_string(),
            field_type: "tel".to_string(),
            prefix_addon: "06".to_string(),
            ..Default::default()
        },
        FormFieldSchema {
            name: "budget".to_string(),
            label: "Budget".to_string(),
            field_type: "select".to_string(),
            ghl_custom_field_key: "tuin_budget".to_string(),
            ..Default::default()
        },
        FormFieldSchema {
            name: "tuin_formaat".to_string(),
            label: "Tuin formaat".to_string(),
            field_type: "text".to_string(),
            ghl_custom_field_id: "cf_id_tuin_formaat".to_string(),
            ..Default::default()
        },
    ];

    let form_settings = FormSettings {
        ghl_enabled: true,
        ghl_dry_run: false,
        ghl_base_url_override: Some(mock_base.clone()),
        ghl_static_tags: vec!["Website Lead".to_string()],
        ghl_tag_rules: vec![
            GhlTagRule {
                rule_type: Some("source_page_slug".to_string()),
                source_page_slug: Some("exclusieve-tuinen".to_string()),
                tag: "Page: Exclusieve Tuinen".to_string(),
                ..Default::default()
            },
            GhlTagRule {
                rule_type: Some("field_tag_prefix".to_string()),
                field_name: Some("budget".to_string()),
                field_tag_prefix: Some("Budget: ".to_string()),
                ..Default::default()
            },
            GhlTagRule {
                rule_type: Some("has_gclid".to_string()),
                ..Default::default()
            },
            GhlTagRule {
                rule_type: Some("lead_score".to_string()),
                ..Default::default()
            },
        ],
        ghl_standard_field_map: standard_map,
        ghl_attribution_field_map: attr_map,
        ..Default::default()
    };

    let form_id = db
        .save_form_record(&CreateFormRequest {
            id: None,
            title: "TIM Tuinaanleg Funnel".to_string(),
            fields: fields.clone(),
            settings: form_settings.clone(),
        })
        .expect("save form");
    let form_rec = db
        .get_form(form_id)
        .expect("get form")
        .expect("form exists");

    let mut data_map = serde_json::Map::new();
    data_map.insert("voornaam".to_string(), json!("Sander"));
    data_map.insert("email".to_string(), json!("sander@example.nl"));
    data_map.insert("telefoon".to_string(), json!("12345678"));
    data_map.insert("budget".to_string(), json!("50k+"));
    data_map.insert("tuin_formaat".to_string(), json!("450m2"));

    let mut attr = serde_json::Map::new();
    attr.insert("_utm_source".to_string(), json!("google"));
    attr.insert("_gclid".to_string(), json!("GCLID_TIM_001"));
    attr.insert("_attribution_channel".to_string(), json!("Google Ads"));

    // 1A. Happy path: POST /contacts/upsert + POST /contacts/{id}/notes
    let entry1 = db
        .submit_form_entry(
            form_id,
            &Value::Object(data_map.clone()).to_string(),
            "h1",
            "ua",
        )
        .expect("entry 1");
    let outcome1 = dispatch_ghl_job_with_options(
        &db,
        &form_rec,
        &fields,
        &form_settings,
        entry1,
        &data_map,
        &attr,
        Some(9),
        "https://tim.nl/exclusieve-tuinen/",
        GhlClientOptions {
            allow_loopback: true,
        },
    )
    .await
    .expect("dispatch 1");

    assert_eq!(outcome1.crm_status, "synced");
    assert_eq!(outcome1.contact_id.as_deref(), Some("ghl_contact_991"));
    assert!(!outcome1.used_minimal_fallback);

    {
        let reqs = mock_state.requests.lock().expect("lock requests");
        assert_eq!(reqs.len(), 2, "expected upsert + note, got {:?}", reqs);
        let upsert_req = &reqs[0];
        assert_eq!(upsert_req.path, "/contacts/upsert");
        assert_eq!(upsert_req.auth_header, format!("Bearer {ghl_token}"));
        assert_eq!(upsert_req.version_header, "2021-07-28");
        assert_eq!(upsert_req.body["locationId"], ghl_location);
        assert_eq!(upsert_req.body["phone"], "0612345678");

        let tags: Vec<&str> = upsert_req.body["tags"]
            .as_array()
            .expect("tags array")
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(tags.contains(&"Website Lead"), "{tags:?}");
        assert!(tags.contains(&"Page: Exclusieve Tuinen"), "{tags:?}");
        assert!(tags.contains(&"Budget: 50k+"), "{tags:?}");
        assert!(tags.contains(&"GCLID aanwezig"), "{tags:?}");
        assert!(tags.contains(&"Lead Score: 9"), "{tags:?}");

        let cfs = upsert_req.body["customFields"]
            .as_array()
            .expect("customFields array");
        assert!(
            cfs.iter()
                .any(|cf| cf["key"] == "tuin_budget" && cf["field_value"] == "50k+"),
            "missing key/field_value custom field: {cfs:?}"
        );
        assert!(
            cfs.iter()
                .any(|cf| cf["id"] == "cf_id_tuin_formaat" && cf["value"] == "450m2"),
            "missing id/value custom field: {cfs:?}"
        );
        assert!(
            cfs.iter()
                .any(|cf| cf["key"] == "attr_utm_source" && cf["field_value"] == "google"),
            "missing attribution key/field_value: {cfs:?}"
        );
        assert!(
            cfs.iter()
                .any(|cf| cf["id"] == "cf_lead_score_id" && cf["value"] == "9"),
            "missing lead_score id/value: {cfs:?}"
        );

        let note_req = &reqs[1];
        assert_eq!(note_req.path, "/contacts/ghl_contact_991/notes");
        assert_eq!(note_req.auth_header, format!("Bearer {ghl_token}"));
        assert_eq!(note_req.version_header, "2021-07-28");
        let note_body = note_req.body["body"].as_str().expect("note body string");
        assert!(note_body.contains("TIM Tuinaanleg Funnel"));
        assert!(note_body.contains("Lead Score: 9"));
        assert!(note_body.contains("GCLID_TIM_001"));
    }

    // 1B. 422 triggers immediate minimal fallback + note with dropped custom fields
    mock_state.requests.lock().expect("lock").clear();
    *mock_state.upsert_mode.lock().expect("lock") = "422_once".to_string();

    let entry2 = db
        .submit_form_entry(
            form_id,
            &Value::Object(data_map.clone()).to_string(),
            "h2",
            "ua",
        )
        .expect("entry 2");
    let outcome2 = dispatch_ghl_job_with_options(
        &db,
        &form_rec,
        &fields,
        &form_settings,
        entry2,
        &data_map,
        &attr,
        Some(8),
        "https://tim.nl/exclusieve-tuinen/",
        GhlClientOptions {
            allow_loopback: true,
        },
    )
    .await
    .expect("dispatch 2");

    assert_eq!(outcome2.crm_status, "synced");
    assert!(outcome2.used_minimal_fallback);
    assert!(!outcome2.dropped_custom_fields.is_empty());

    {
        let reqs = mock_state.requests.lock().expect("lock requests");
        assert_eq!(reqs.len(), 3, "expected 422 upsert + minimal upsert + note");
        assert!(reqs[0].body.get("customFields").is_some());
        assert!(
            reqs[1].body.get("customFields").is_none(),
            "minimal fallback must omit customFields"
        );
        assert_eq!(reqs[1].body["locationId"], ghl_location);
        let note_body = reqs[2].body["body"].as_str().expect("fallback note body");
        assert!(note_body.contains("Fallback Custom Fields"));
        assert!(note_body.contains("tuin_budget: 50k+"));
        assert!(note_body.contains("cf_id_tuin_formaat: 450m2"));
    }

    // 1C. 503 enqueues into daypress_crm_sync_queue, then process_due_crm_sync_jobs_once succeeds
    mock_state.requests.lock().expect("lock").clear();
    *mock_state.upsert_mode.lock().expect("lock") = "503".to_string();

    let entry3 = db
        .submit_form_entry(
            form_id,
            &Value::Object(data_map.clone()).to_string(),
            "h3",
            "ua",
        )
        .expect("entry 3");
    let outcome3 = dispatch_ghl_job_with_options(
        &db,
        &form_rec,
        &fields,
        &form_settings,
        entry3,
        &data_map,
        &attr,
        Some(7),
        "https://tim.nl/exclusieve-tuinen/",
        GhlClientOptions {
            allow_loopback: true,
        },
    )
    .await
    .expect("dispatch 3");
    assert_eq!(outcome3.crm_status, "queued");

    let info3_queued = db
        .get_form_entry_crm_info(entry3)
        .expect("crm info")
        .expect("entry3 info");
    assert_eq!(info3_queued.crm_status, "queued");

    let queued_jobs = db
        .list_crm_sync_jobs(Some(entry3), Some("pending"), 10)
        .expect("list pending jobs");
    assert_eq!(queued_jobs.len(), 1);
    assert_eq!(queued_jobs[0].last_http_status, Some(503));

    // Simulate retry window elapsed & upstream recovery
    db.reset_crm_sync_job_for_immediate_retry(queued_jobs[0].id)
        .expect("reset retry window");
    *mock_state.upsert_mode.lock().expect("lock") = "ok".to_string();
    mock_state.requests.lock().expect("lock").clear();

    let processed = process_due_crm_sync_jobs_once(
        &db,
        10,
        GhlClientOptions {
            allow_loopback: true,
        },
    )
    .await;
    assert_eq!(processed, 1);

    let info3_synced = db
        .get_form_entry_crm_info(entry3)
        .expect("crm info")
        .expect("entry3 synced info");
    assert_eq!(info3_synced.crm_status, "synced");
    assert_eq!(
        info3_synced.crm_contact_id.as_deref(),
        Some("ghl_contact_991")
    );
    assert_eq!(mock_state.requests.lock().expect("lock").len(), 2);

    // 1D. Dry-run records crm_status = "dry_run" with zero external HTTP calls
    mock_state.requests.lock().expect("lock").clear();
    let mut dry_settings = form_settings.clone();
    dry_settings.ghl_dry_run = true;
    let dry_form_id = db
        .save_form_record(&CreateFormRequest {
            id: None,
            title: "Dry Run Funnel".to_string(),
            fields: fields.clone(),
            settings: dry_settings.clone(),
        })
        .expect("save dry form");
    let dry_form = db.get_form(dry_form_id).expect("get").expect("dry form");
    let entry4 = db
        .submit_form_entry(
            dry_form_id,
            &Value::Object(data_map.clone()).to_string(),
            "h4",
            "ua",
        )
        .expect("entry 4");

    let outcome4 = dispatch_ghl_job_with_options(
        &db,
        &dry_form,
        &fields,
        &dry_settings,
        entry4,
        &data_map,
        &attr,
        Some(10),
        "https://tim.nl/exclusieve-tuinen/",
        GhlClientOptions {
            allow_loopback: true,
        },
    )
    .await
    .expect("dispatch 4");
    assert_eq!(outcome4.crm_status, "dry_run");
    assert!(outcome4.dry_run_upsert_payload.is_some());
    assert!(outcome4.dry_run_note_payload.is_some());
    assert_eq!(
        mock_state.requests.lock().expect("lock").len(),
        0,
        "dry_run must make zero external HTTP calls"
    );
    let info4 = db
        .get_form_entry_crm_info(entry4)
        .expect("info4")
        .expect("row");
    assert_eq!(info4.crm_status, "dry_run");

    // 1E. Zero plaintext GHL_API_TOKEN leakage across admin/REST/public endpoints
    for uri in [
        "/d-admin/api/secrets",
        "/d-admin/options-privacy",
        "/d-admin/forms",
        &format!("/wp-json/daypress/v1/forms/{form_id}"),
        "/wp-json/wp/v2/settings",
        "/",
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::AUTHORIZATION, &auth)
                    .body(Body::empty())
                    .expect("build leak-check req"),
            )
            .await
            .expect("leak-check resp");
        let body_text = read_response_text(res).await;
        assert!(
            !body_text.contains(ghl_token),
            "Plaintext GHL_API_TOKEN leaked at {uri}!"
        );
    }

    server_handle.abort();
}

// ============================================================================
// Scenario 2: Universal Attribution & Consent Mode v2
// ============================================================================

#[tokio::test]
async fn scenario_2_universal_attribution_and_consent_mode_v2() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());
    let auth = admin_jwt(&db);

    let save_privacy = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/options-privacy")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "cookie_banner_enabled": true,
                        "gtm_id": "GTM-MQ3P922",
                        "ga4_id": "G-MDF2E0K401",
                        "google_ads_id": "AW-11124120638",
                        "google_ads_enhanced_conversions": true,
                        "meta_pixel_id": "1417953532975544",
                        "consent_mode": "consent_mode_default_denied",
                        "consent_url_passthrough": true,
                        "consent_ads_data_redaction": true,
                        "consent_wait_for_update_ms": 750,
                        "attribution_capture_enabled": true
                    })
                    .to_string(),
                ))
                .expect("build privacy save"),
        )
        .await
        .expect("privacy save response");
    assert_eq!(save_privacy.status(), StatusCode::OK);

    let home_res = app
        .oneshot(
            Request::builder()
                .uri("/")
                .body(Body::empty())
                .expect("build home req"),
        )
        .await
        .expect("home response");
    assert_eq!(home_res.status(), StatusCode::OK);
    let html = read_response_text(home_res).await;

    // Consent Mode v2 bootstrap
    assert!(html.contains("id=\"dp-consent-mode-v2\""));
    assert!(html.contains("gtag('consent', 'default'"));
    assert!(html.contains("wait_for_update: 750"));
    assert!(html.contains("gtag('set','url_passthrough',true)"));
    assert!(html.contains("gtag('set','ads_data_redaction',true)"));

    // GTM script + noscript iframe
    assert!(html.contains("https://www.googletagmanager.com/gtm.js?id="));
    assert!(html.contains("GTM-MQ3P922"));
    assert!(html.contains(
        "<noscript><iframe src=\"https://www.googletagmanager.com/ns.html?id=GTM-MQ3P922\""
    ));

    // Meta Pixel consent + init
    assert!(html.contains("fbq('consent',"));
    assert!(html.contains("fbq('init', '1417953532975544')"));

    // Universal Attribution JS capturing all click IDs, UTMs, landing_page, referrer
    assert!(html.contains("id=\"dp-attribution-script\""));
    assert!(html.contains("window.dpAttribution"));
    for key in [
        "utm_source",
        "utm_medium",
        "utm_campaign",
        "utm_term",
        "utm_content",
        "gclid",
        "wbraid",
        "gbraid",
        "fbclid",
        "msclkid",
        "ttclid",
        "landing_page",
        "referrer",
    ] {
        assert!(
            html.contains(key),
            "missing attribution key '{key}' in shell HTML"
        );
    }
}

// ============================================================================
// Scenario 3: FormStudio Funnels, Sliders, Scoring, Multi-Instance & PRG 303
// ============================================================================

#[tokio::test]
async fn scenario_3_formstudio_sliders_scoring_validation_prg_303_and_multi_instance() {
    let db = Database::new_in_memory().expect("in-memory db");
    let service = CmsService::from_adapter(db.clone());
    let app = create_app(db.clone());

    let mut scores = HashMap::new();
    scores.insert("Direct".to_string(), 7);
    scores.insert("Later".to_string(), 2);

    let mut eigenaar_scores = HashMap::new();
    eigenaar_scores.insert("Eigenaar".to_string(), 5);
    eigenaar_scores.insert("Huurder".to_string(), 1);

    let form_id = db
        .save_form_record(&CreateFormRequest {
            id: None,
            title: "VolopZon & Xpats Funnel".to_string(),
            fields: vec![
                FormFieldSchema {
                    name: "termijn".to_string(),
                    label: "Termijn".to_string(),
                    field_type: "radio".to_string(),
                    required: true,
                    options: vec!["Direct".to_string(), "Later".to_string()],
                    auto_advance: true,
                    option_scores: scores,
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "eigendom".to_string(),
                    label: "Woning".to_string(),
                    field_type: "select".to_string(),
                    required: true,
                    options: vec!["Eigenaar".to_string(), "Huurder".to_string()],
                    option_scores: eigenaar_scores,
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "verbruik".to_string(),
                    label: "Verbruik".to_string(),
                    field_type: "range".to_string(),
                    min: Some(1500.0),
                    max: Some(12000.0),
                    step_increment: Some(250.0),
                    unit_suffix: " kWh".to_string(),
                    default_value: "3500".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "huur_min".to_string(),
                    label: "Huurprijs".to_string(),
                    field_type: "dual_range".to_string(),
                    max_name: Some("huur_max".to_string()),
                    min: Some(800.0),
                    max: Some(4000.0),
                    default_value: "1200".to_string(),
                    default_max_value: Some("2400".to_string()),
                    unit_prefix: "€".to_string(),
                    step: 1,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "mobiel".to_string(),
                    label: "Mobiel".to_string(),
                    field_type: "tel".to_string(),
                    prefix_addon: "06".to_string(),
                    validator_preset: "nl_mobile_06_suffix".to_string(),
                    step: 2,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "postcode".to_string(),
                    label: "Postcode".to_string(),
                    field_type: "text".to_string(),
                    required: true,
                    validator_preset: "nl_postcode".to_string(),
                    step: 2,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "provincie".to_string(),
                    label: "Provincie".to_string(),
                    field_type: "text".to_string(),
                    required: true,
                    step: 2,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "inkomen".to_string(),
                    label: "Inkomen".to_string(),
                    field_type: "number".to_string(),
                    required: true,
                    threshold_rule: Some(FieldThresholdRule {
                        depends_on_field: "provincie".to_string(),
                        triggers: vec![ThresholdTrigger {
                            match_value: "Noord-Holland".to_string(),
                            min: Some(45000.0),
                            max: None,
                            error_message: "Minimum inkomen in Noord-Holland is €45.000"
                                .to_string(),
                        }],
                    }),
                    step: 2,
                    ..Default::default()
                },
            ],
            settings: FormSettings {
                redirect_url: "/bedankt".to_string(),
                redirect_mode: "prg_303".to_string(),
                thankyou_guard_enabled: true,
                lead_scoring_enabled: true,
                lead_score_formula: "offset_minus_2_1_10".to_string(),
                ..Default::default()
            },
        })
        .expect("save funnel form");

    // Create `/bedankt` page and a multi-instance page embedding [daypress_form id="..."] twice
    service
        .publish_content(CreatePostRequest {
            title: "Bedankt".to_string(),
            content: "<p>Bedankt voor uw aanvraag!</p>".to_string(),
            slug: Some("bedankt".to_string()),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .expect("create bedankt page");

    service
        .publish_content(CreatePostRequest {
            title: "Dual Form Page".to_string(),
            content: format!(
                "<section>[daypress_form id=\"{form_id}\"]</section><section>[daypress_form id=\"{form_id}\"]</section>"
            ),
            slug: Some("dual-forms".to_string()),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .expect("create dual-forms page");

    // 3A. Multi-instance DOM IDs & widget markup check
    let multi_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/dual-forms/")
                .body(Body::empty())
                .expect("req dual-forms"),
        )
        .await
        .expect("resp dual-forms");
    assert_eq!(multi_res.status(), StatusCode::OK);
    let multi_html = read_response_text(multi_res).await;
    assert!(
        multi_html.contains(&format!("id=\"dp-form-{form_id}-1\"")),
        "missing first instance id"
    );
    assert!(
        multi_html.contains(&format!("id=\"dp-form-{form_id}-2\"")),
        "missing second instance id"
    );
    assert!(multi_html.contains("data-dp-range=\"1\""));
    assert!(multi_html.contains("data-dp-dual=\"min\""));
    assert!(multi_html.contains("data-dp-dual=\"max\""));
    assert!(multi_html.contains("<span class=\"dp-prefix-addon\">06</span>"));
    assert!(multi_html.contains("data-dp-auto-advance=\"1\""));

    // 3B. Invalid postcode & below-floor income return 422
    let invalid_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/wp-json/daypress/v1/forms/{form_id}/submit"))
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::ACCEPT, "application/json")
                .body(Body::from(
                    "termijn=Direct&eigendom=Eigenaar&postcode=0000AA&provincie=Noord-Holland&inkomen=32000&mobiel=12345678",
                ))
                .expect("invalid submit req"),
        )
        .await
        .expect("invalid submit resp");
    assert!(
        invalid_res.status() == StatusCode::BAD_REQUEST
            || invalid_res.status() == StatusCode::UNPROCESSABLE_ENTITY,
        "expected 400 or 422, got {}",
        invalid_res.status()
    );
    let invalid_json: Value =
        serde_json::from_str(&read_response_text(invalid_res).await).expect("json error");
    assert!(invalid_json["fields"]["postcode"].is_string());
    assert!(invalid_json["fields"]["inkomen"].is_string());

    // 3C. Valid urlencoded POST returns 303 See Other -> /bedankt?dp_lead=...
    let prg_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/wp-json/daypress/v1/forms/{form_id}/submit"))
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::ACCEPT, "text/html")
                .body(Body::from(
                    "termijn=Direct&eigendom=Eigenaar&verbruik=4500&huur_min=1400&huur_max=2200&mobiel=12345678&postcode=1012+AB&provincie=Noord-Holland&inkomen=55000&_gclid=GCLID_PRG_TEST&_utm_source=google",
                ))
                .expect("prg submit req"),
        )
        .await
        .expect("prg submit resp");
    assert_eq!(prg_res.status(), StatusCode::SEE_OTHER);
    let loc = prg_res
        .headers()
        .get(header::LOCATION)
        .expect("Location header")
        .to_str()
        .expect("Location str")
        .to_string();
    assert!(
        loc.starts_with("/bedankt?dp_lead="),
        "unexpected location: {loc}"
    );

    // Verify lead_score (7 + 5 - 2 = 10, clamped 1..=10) persisted in DB
    let entries = db.list_form_entries(None, form_id).expect("entries");
    assert_eq!(entries.len(), 1);
    let crm_info = db
        .get_form_entry_crm_info(entries[0].id)
        .expect("crm info")
        .expect("row");
    assert_eq!(crm_info.lead_score, Some(10));
    assert!(crm_info.attribution_json.contains("GCLID_PRG_TEST"));

    // 3D. One-time dp_lead guard: first GET returns 200 (with no-store, private), replay & missing redirect 302 -> /
    let first_ty = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&loc)
                .body(Body::empty())
                .expect("first ty req"),
        )
        .await
        .expect("first ty resp");
    assert_eq!(first_ty.status(), StatusCode::OK);
    let cc = first_ty
        .headers()
        .get(header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        cc.contains("no-store"),
        "expected no-store Cache-Control, got {cc}"
    );

    let replay_ty = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&loc)
                .body(Body::empty())
                .expect("replay ty req"),
        )
        .await
        .expect("replay ty resp");
    assert_eq!(replay_ty.status(), StatusCode::FOUND);
    assert_eq!(
        replay_ty
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok()),
        Some("/")
    );

    let missing_tok_ty = app
        .oneshot(
            Request::builder()
                .uri("/bedankt")
                .body(Body::empty())
                .expect("missing token req"),
        )
        .await
        .expect("missing token resp");
    assert_eq!(missing_tok_ty.status(), StatusCode::FOUND);
    assert_eq!(
        missing_tok_ty
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok()),
        Some("/")
    );
}

// ============================================================================
// Scenario 4: Redirects, Internal `200` Alias & i18n (`nl-be` / `fr-be`)
// ============================================================================

#[tokio::test]
async fn scenario_4_redirects_rewrite_200_alias_and_be_i18n() {
    let db = Database::new_in_memory().expect("in-memory db");
    let service = CmsService::from_adapter(db.clone());
    let app = create_app(db.clone());

    let brochure_page = service
        .publish_content(CreatePostRequest {
            title: "Brochure Variant".to_string(),
            content: "<p>BROCHURE_TARGET_CONTENT_200</p>".to_string(),
            slug: Some("brochure-variant".to_string()),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .expect("brochure page");

    service
        .publish_content(CreatePostRequest {
            title: "Amazon NL Dienst".to_string(),
            content: "<p>DEFAULT_CPT_CONTENT</p>".to_string(),
            slug: Some("amazon-nl".to_string()),
            status: "publish".to_string(),
            post_type: "diensten".to_string(),
            ..Default::default()
        })
        .expect("cpt post");

    // 4A. rewrite_200 on `/` with query_match = "variant=brochure"
    db.create_redirect(&CreateRedirectRequest {
        source_path: "/".to_string(),
        target_url: "/brochure-variant".to_string(),
        status_code: 200,
        match_type: "exact".to_string(),
        query_match: "variant=brochure".to_string(),
        preserve_query: false,
        action_type: "rewrite_200".to_string(),
    })
    .expect("create home rewrite_200");

    // 4B. rewrite_200 on CPT route `/diensten/amazon-nl/` with query_match = "thema=onderzoek"
    db.create_redirect(&CreateRedirectRequest {
        source_path: "/diensten/amazon-nl/".to_string(),
        target_url: format!("/?page_id={}", brochure_page.id),
        status_code: 200,
        match_type: "exact".to_string(),
        query_match: "thema=onderzoek".to_string(),
        preserve_query: false,
        action_type: "rewrite_200".to_string(),
    })
    .expect("create cpt rewrite_200");

    // 4C. Prefix and Regex capture redirects
    db.create_redirect(&CreateRedirectRequest {
        source_path: "/ads/".to_string(),
        target_url: "/campagne/$rest".to_string(),
        status_code: 301,
        match_type: "prefix".to_string(),
        query_match: String::new(),
        preserve_query: true,
        action_type: "redirect".to_string(),
    })
    .expect("create prefix redirect");

    db.create_redirect(&CreateRedirectRequest {
        source_path: r"^/nl-promo/([a-z0-9-]+)$".to_string(),
        target_url: "/actie/$1".to_string(),
        status_code: 301,
        match_type: "regex".to_string(),
        query_match: String::new(),
        preserve_query: true,
        action_type: "redirect".to_string(),
    })
    .expect("create regex redirect");

    let home_alias = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/?variant=brochure")
                .body(Body::empty())
                .expect("home alias req"),
        )
        .await
        .expect("home alias resp");
    assert_eq!(home_alias.status(), StatusCode::OK);
    assert!(read_response_text(home_alias)
        .await
        .contains("BROCHURE_TARGET_CONTENT_200"));

    let cpt_alias = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/diensten/amazon-nl/?thema=onderzoek")
                .body(Body::empty())
                .expect("cpt alias req"),
        )
        .await
        .expect("cpt alias resp");
    assert_eq!(cpt_alias.status(), StatusCode::OK);
    assert!(read_response_text(cpt_alias)
        .await
        .contains("BROCHURE_TARGET_CONTENT_200"));

    let prefix_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/ads/zonnepanelen?gclid=XYZ")
                .body(Body::empty())
                .expect("prefix req"),
        )
        .await
        .expect("prefix resp");
    assert_eq!(prefix_res.status(), StatusCode::MOVED_PERMANENTLY);
    assert_eq!(
        prefix_res
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok()),
        Some("/campagne/zonnepanelen/?gclid=XYZ")
    );

    let regex_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/nl-promo/zomer-2026")
                .body(Body::empty())
                .expect("regex req"),
        )
        .await
        .expect("regex resp");
    assert_eq!(regex_res.status(), StatusCode::MOVED_PERMANENTLY);
    assert_eq!(
        regex_res
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok()),
        Some("/actie/zomer-2026")
    );

    // 4D. Multilingual nl-be & fr-be <html lang="nl-BE"> / hreflang
    db.upsert_language(&DaypressLanguage {
        code: "nl-be".to_string(),
        locale: String::new(),
        name: String::new(),
        native_name: String::new(),
        flag_emoji: String::new(),
        is_default: false,
        is_rtl: false,
        is_active: true,
        sort_order: 1,
    })
    .expect("register nl-be");
    db.upsert_language(&DaypressLanguage {
        code: "fr-be".to_string(),
        locale: String::new(),
        name: String::new(),
        native_name: String::new(),
        flag_emoji: String::new(),
        is_default: false,
        is_rtl: false,
        is_active: true,
        sort_order: 2,
    })
    .expect("register fr-be");

    let nl_be_page = service
        .publish_content(CreatePostRequest {
            title: "België NL".to_string(),
            content: "<p>Welkom in België</p>".to_string(),
            slug: Some("over-ons-be".to_string()),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .expect("nl-be page");
    let fr_be_page = service
        .publish_content(CreatePostRequest {
            title: "Belgique FR".to_string(),
            content: "<p>Bienvenue en Belgique</p>".to_string(),
            slug: Some("a-propos-be".to_string()),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .expect("fr-be page");

    let mut tr_map = HashMap::new();
    tr_map.insert("nl-be".to_string(), nl_be_page.id);
    tr_map.insert("fr-be".to_string(), fr_be_page.id);
    db.link_translation_map("post", Some("be_about_grp"), &tr_map)
        .expect("link translations");

    let nl_be_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/nl-be/over-ons-be/")
                .body(Body::empty())
                .expect("nl-be req"),
        )
        .await
        .expect("nl-be resp");
    assert_eq!(nl_be_res.status(), StatusCode::OK);
    let nl_be_html = read_response_text(nl_be_res).await;
    assert!(nl_be_html.contains("<html lang=\"nl-BE\""), "{nl_be_html}");
    assert!(nl_be_html.contains("hreflang=\"nl-BE\""), "{nl_be_html}");
    assert!(nl_be_html.contains("hreflang=\"fr-BE\""), "{nl_be_html}");

    let fr_be_res = app
        .oneshot(
            Request::builder()
                .uri("/fr-be/a-propos-be/")
                .body(Body::empty())
                .expect("fr-be req"),
        )
        .await
        .expect("fr-be resp");
    assert_eq!(fr_be_res.status(), StatusCode::OK);
    let fr_be_html = read_response_text(fr_be_res).await;
    assert!(fr_be_html.contains("<html lang=\"fr-BE\""), "{fr_be_html}");
}

// ============================================================================
// Scenario 5: ExternalEmbed & Permissions-Policy
// ============================================================================

#[tokio::test]
async fn scenario_5_external_embed_and_permissions_policy() {
    let db = Database::new_in_memory().expect("in-memory db");
    let service = CmsService::from_adapter(db.clone());
    let app = create_app(db.clone());
    let auth = admin_jwt(&db);

    // Verify default Permissions-Policy allows payment=(self)
    let default_home = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .body(Body::empty())
                .expect("default home req"),
        )
        .await
        .expect("default home resp");
    let default_pp = default_home
        .headers()
        .get("permissions-policy")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        default_pp.contains("payment=(self)"),
        "expected payment=(self), got {default_pp}"
    );
    assert!(!default_pp.contains("payment=()"));

    // Configure custom payment origin + create page with NodeKind::ExternalEmbed
    let save_priv = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/d-admin/api/options-privacy")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "permissions_policy_payment_origins": ["self", "https://buswhisky.com"]
                    })
                    .to_string(),
                ))
                .expect("save payment origins"),
        )
        .await
        .expect("save payment origins resp");
    assert_eq!(save_priv.status(), StatusCode::OK);

    let embed_layout = DaypressLayout {
        version: 1,
        global_styles: None,
        root: DaypressNode {
            id: "root".to_string(),
            kind: NodeKind::Root,
            styles: StyleProperties::default(),
            children: vec![DaypressNode {
                id: "sec_embed".to_string(),
                kind: NodeKind::Section,
                styles: StyleProperties::default(),
                children: vec![DaypressNode {
                    id: "bus_booking_embed".to_string(),
                    kind: NodeKind::ExternalEmbed {
                        embed_type: "modal_drawer".to_string(),
                        src: "https://booking.buswhisky.com/widget".to_string(),
                        trigger_hash: Some("#reserveren".to_string()),
                        trigger_query: Some("arrangement".to_string()),
                        consent_category: "necessary".to_string(),
                        lazy_load: true,
                        decorate_attribution: true,
                        event_bridge_json: r#"{"booking_complete":{"event":"purchase","fbq":"Purchase","beacon":"booking_complete"}}"#.to_string(),
                        aspect_ratio: Some("16/9".to_string()),
                        height_px: Some(640),
                        fallback_html: "<p>Boek uw arrangement</p>".to_string(),
                    },
                    styles: StyleProperties::default(),
                    children: vec![],
                }],
            }],
        },
    };

    let page = service
        .publish_content(CreatePostRequest {
            title: "Bus Booking".to_string(),
            content: "<p>Placeholder</p>".to_string(),
            slug: Some("boeken".to_string()),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            ..Default::default()
        })
        .expect("create booking page");
    service
        .update_layout_ast(
            page.id,
            &serde_json::to_string(&embed_layout).expect("serialize layout"),
        )
        .expect("save layout");

    let res = app
        .oneshot(
            Request::builder()
                .uri("/boeken/")
                .body(Body::empty())
                .expect("booking req"),
        )
        .await
        .expect("booking resp");
    assert_eq!(res.status(), StatusCode::OK);
    let pp = res
        .headers()
        .get("permissions-policy")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    assert!(
        pp.contains(r#"payment=(self "https://buswhisky.com")"#),
        "unexpected Permissions-Policy: {pp}"
    );

    let html = read_response_text(res).await;
    assert!(html.contains("dp-external-embed"));
    assert!(html.contains("data-decorate-attribution=\"true\""));
    assert!(html.contains("dpAttribution"));
    assert!(html.contains("dataLayer.push"));
    assert!(html.contains("/__daypress_event?name="));
    assert!(html.contains("Boek uw arrangement"));
}

// ============================================================================
// Scenario 6: Hardening Gaps (3, 4, 6-REST, 8)
// ============================================================================

#[tokio::test]
async fn scenario_6_hardening_gaps_kit_css_body_leak_carousel_and_template_validation() {
    let db = Database::new_in_memory().expect("in-memory db");
    let service = CmsService::from_adapter(db.clone());
    let app = create_app(db.clone());
    let auth = admin_jwt(&db);

    // 6A. Import an HTML design (.dp-design) with header, footer, and global CSS tokens
    let sample_html = r#"<!DOCTYPE html>
<html>
<head>
<title>OnlyForward Test | Brand</title>
<style>
:root { --accent-main: #a8401b; --ink-dark: #16171a; }
body { background-color: #f3eee4; color: #16171a; font-size: 18px; }
.hero { padding: 48px; }
</style>
</head>
<body>
<header class="site-hdr"><nav><a href="/">Home</a></nav></header>
<main>
<section class="hero"><h1>Editorial Headline</h1><p>Body paragraph</p></section>
</main>
<footer class="site-ftr"><p>Copyright 2026</p></footer>
</body>
</html>"#;

    let import_res = daypress_server::adapters::mcp::handle_mcp_rpc(
        &service,
        daypress_server::adapters::mcp::JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(1)),
            method: "tools/call".into(),
            params: json!({
                "name": "daypress_import_html_design",
                "arguments": {
                    "html": sample_html,
                    "slug": "imported-home",
                    "set_as_front_page": true,
                    "extract_header_footer": true
                }
            }),
        },
    );
    let imp_obj = import_res.result.expect("MCP import result");
    assert_eq!(imp_obj["isError"], false, "import error: {imp_obj:?}");

    // Ensure kit CSS is non-empty so `<style id="daystudio-kit-css">` is emitted in <head>
    db.set_option(
        "daypress_elementor_kit_css",
        ":root { --dp-kit-test: #a8401b; }",
    )
    .expect("set kit css");

    let ssr_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .body(Body::empty())
                .expect("home req"),
        )
        .await
        .expect("home resp");
    assert_eq!(ssr_res.status(), StatusCode::OK);
    let html = read_response_text(ssr_res).await;

    // Gap 8: `<style id="daystudio-kit-css">` appears exactly once in <head>;
    // ZERO `#daypress-kit-css` in SSR body/header/footer
    assert_eq!(
        html.matches("id=\"daystudio-kit-css\"").count(),
        1,
        "expected exactly one #daystudio-kit-css in SSR HTML"
    );
    assert_eq!(
        html.matches("daypress-kit-css").count(),
        0,
        "SSR HTML must not emit duplicate #daypress-kit-css"
    );

    // Gap 4: `.dp-design` body leak guard scopes theme `15px` and `#ffffff` away from `.dp-design`
    assert!(html.contains("dp-design"));
    assert!(
        html.contains("html.daystudio-theme-active:not(:has(.dp-design)) body"),
        "missing :not(:has(.dp-design)) scope on daystudio theme body"
    );
    assert!(
        html.contains("html:not(:has(.dp-design)) body"),
        "missing :not(:has(.dp-design)) scope on base 15px body"
    );

    // Gap 3: TestimonialCarousel emits click/autoplay JS
    let carousel_layout = DaypressLayout {
        version: 1,
        global_styles: Some(json!({})),
        root: DaypressNode {
            id: "root".to_string(),
            kind: NodeKind::Root,
            styles: StyleProperties::default(),
            children: vec![DaypressNode {
                id: "tc_acc".to_string(),
                kind: NodeKind::TestimonialCarousel {
                    slides: vec![
                        TestimonialSlide {
                            quote: "Top service".to_string(),
                            author: "Jan".to_string(),
                            role: None,
                            company: None,
                            avatar_url: None,
                            rating: None,
                        },
                        TestimonialSlide {
                            quote: "Snelle oplevering".to_string(),
                            author: "Piet".to_string(),
                            role: None,
                            company: None,
                            avatar_url: None,
                            rating: None,
                        },
                    ],
                    skin: Some("bubble".to_string()),
                    autoplay: true,
                    loop_slides: true,
                },
                styles: StyleProperties::default(),
                children: vec![],
            }],
        },
    };
    let rendered_full = daypress_ast::render_layout_to_html(&carousel_layout);
    assert!(
        rendered_full.contains("id=\"daypress-kit-css\""),
        "standalone render_layout_to_html must still emit #daypress-kit-css"
    );
    assert!(rendered_full.contains("dp-carousel-prev"));
    assert!(rendered_full.contains("dp-carousel-next"));
    assert!(rendered_full.contains("dp-carousel-dot"));
    assert!(rendered_full.contains("setInterval"));

    // Gap 6-REST: POST /wp-json/daypress/v1/templates with invalid layout_json returns HTTP 400
    let invalid_tpl_res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/wp-json/daypress/v1/templates")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "title": "Broken Template",
                        "template_type": "header",
                        "layout_json": { "not_a_valid_layout": true }
                    })
                    .to_string(),
                ))
                .expect("invalid template req"),
        )
        .await
        .expect("invalid template resp");
    assert_eq!(invalid_tpl_res.status(), StatusCode::BAD_REQUEST);
}

// ============================================================================
// Gate 2 Regression Tests
// ============================================================================

#[tokio::test]
async fn regression_urlencoded_malformed_percent_utf8_no_panic() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());

    let form_id = db
        .save_form_record(&CreateFormRequest {
            id: None,
            title: "UTF8 Percent Regression".to_string(),
            fields: vec![FormFieldSchema {
                name: "note".to_string(),
                label: "Note".to_string(),
                field_type: "text".to_string(),
                ..Default::default()
            }],
            settings: FormSettings::default(),
        })
        .expect("save form");

    // `%aé` and `%€` have multibyte UTF-8 immediately after `%` which previously panicked
    // when slicing `&raw[i + 1..i + 3]` across UTF-8 character boundaries.
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/wp-json/daypress/v1/forms/{form_id}/submit"))
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::ACCEPT, "application/json")
                .body(Body::from("note=100%25+%aé+%€+ok&email=test%40example.nl"))
                .expect("build urlencoded req"),
        )
        .await
        .expect("submit response");

    assert_eq!(res.status(), StatusCode::OK);
    let entries = db.list_form_entries(None, form_id).expect("entries");
    assert_eq!(entries.len(), 1);
    assert!(entries[0].data_json.contains("100%"));
    assert!(entries[0].data_json.contains("%aé"));
    assert!(entries[0].data_json.contains("%€"));
}

#[tokio::test]
async fn regression_external_embed_fallback_strips_xss() {
    let node = DaypressNode {
        id: "embed_xss_reg".to_string(),
        kind: NodeKind::ExternalEmbed {
            embed_type: "iframe".to_string(),
            src: "https://booking.example.com/embed".to_string(),
            trigger_hash: None,
            trigger_query: None,
            consent_category: "necessary".to_string(),
            lazy_load: true,
            decorate_attribution: false,
            event_bridge_json: String::new(),
            aspect_ratio: None,
            height_px: None,
            fallback_html: r#"<script>alert(1)</script><p onclick="evil()">hi</p>"#.to_string(),
        },
        styles: StyleProperties::default(),
        children: vec![],
    };

    let rendered = daypress_ast::render_node_to_html(&node);
    let ssr = daypress_ast::render::sanitize_ssr_html(&rendered);
    assert!(!ssr.contains("<script>alert(1)</script>"), "{ssr}");
    assert!(!ssr.contains("alert(1)"), "{ssr}");
    assert!(!ssr.contains("onclick="), "{ssr}");
    assert!(ssr.contains("hi"), "{ssr}");
}

#[tokio::test]
async fn regression_localized_and_cpt_thankyou_guard_and_lang() {
    let db = Database::new_in_memory().expect("in-memory db");
    let service = CmsService::from_adapter(db.clone());
    let app = create_app(db.clone());

    db.upsert_language(&DaypressLanguage {
        code: "nl-be".to_string(),
        locale: String::new(),
        name: String::new(),
        native_name: String::new(),
        flag_emoji: String::new(),
        is_default: false,
        is_rtl: false,
        is_active: true,
        sort_order: 1,
    })
    .expect("register nl-be");

    let blog_post = service
        .publish_content(CreatePostRequest {
            title: "Nieuws BE".to_string(),
            content: "<p>Belgisch nieuws</p>".to_string(),
            slug: Some("nieuws-be".to_string()),
            status: "publish".to_string(),
            post_type: "post".to_string(),
            ..Default::default()
        })
        .expect("blog post");
    db.link_post_translation(blog_post.id, "nl-be", Some("grp_news_be"))
        .expect("link blog post nl-be");

    let ty_be = service
        .publish_content(CreatePostRequest {
            title: "Bedankt BE".to_string(),
            content: "<p>BEDANKT_BE_GUARDED</p>".to_string(),
            slug: Some("bedankt-be".to_string()),
            status: "publish".to_string(),
            post_type: "page".to_string(),
            meta: Some(json!({ "_dp_thankyou_guard": true })),
            ..Default::default()
        })
        .expect("ty_be page");
    db.link_post_translation(ty_be.id, "nl-be", Some("grp_ty_be"))
        .expect("link ty_be");

    let ty_cpt = service
        .publish_content(CreatePostRequest {
            title: "Offerte Bedankt CPT".to_string(),
            content: "<p>BEDANKT_CPT_GUARDED</p>".to_string(),
            slug: Some("bedankt-cpt".to_string()),
            status: "publish".to_string(),
            post_type: "diensten".to_string(),
            meta: Some(json!({ "_dp_thankyou_guard": true })),
            ..Default::default()
        })
        .expect("ty_cpt post");
    db.link_post_translation(ty_cpt.id, "nl-be", Some("grp_ty_cpt"))
        .expect("link ty_cpt");

    // 1. `/{lang}/page/{num}` resolves <html lang="nl-BE">
    let paged_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/nl-be/page/1")
                .body(Body::empty())
                .expect("paged req"),
        )
        .await
        .expect("paged resp");
    assert_eq!(paged_res.status(), StatusCode::OK);
    let paged_html = read_response_text(paged_res).await;
    assert!(paged_html.contains("<html lang=\"nl-BE\""), "{paged_html}");

    // 2. `/{lang}/{slug}/` enforces dp_lead guard and <html lang="nl-BE">
    let missing_be = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/nl-be/bedankt-be/")
                .body(Body::empty())
                .expect("missing be req"),
        )
        .await
        .expect("missing be resp");
    assert_eq!(missing_be.status(), StatusCode::FOUND);
    assert_eq!(
        missing_be
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok()),
        Some("/")
    );

    let tok_be = db.create_thankyou_token(1, 101, 900).expect("tok_be");
    let valid_be = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/nl-be/bedankt-be/?dp_lead={tok_be}"))
                .body(Body::empty())
                .expect("valid be req"),
        )
        .await
        .expect("valid be resp");
    assert_eq!(valid_be.status(), StatusCode::OK);
    let cc_be = valid_be
        .headers()
        .get(header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    assert!(cc_be.contains("no-store"), "got {cc_be}");
    let be_html = read_response_text(valid_be).await;
    assert!(be_html.contains("<html lang=\"nl-BE\""), "{be_html}");
    assert!(be_html.contains("BEDANKT_BE_GUARDED"));

    let replay_be = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/nl-be/bedankt-be/?dp_lead={tok_be}"))
                .body(Body::empty())
                .expect("replay be req"),
        )
        .await
        .expect("replay be resp");
    assert_eq!(replay_be.status(), StatusCode::FOUND);
    assert_eq!(
        replay_be
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok()),
        Some("/")
    );

    // 3. `/{lang}/{post_type}/{slug}/` enforces dp_lead guard and <html lang="nl-BE">
    let missing_cpt = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/nl-be/diensten/bedankt-cpt/")
                .body(Body::empty())
                .expect("missing cpt req"),
        )
        .await
        .expect("missing cpt resp");
    assert_eq!(missing_cpt.status(), StatusCode::FOUND);

    let tok_cpt = db.create_thankyou_token(1, 102, 900).expect("tok_cpt");
    let valid_cpt = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/nl-be/diensten/bedankt-cpt/?dp_lead={tok_cpt}"))
                .body(Body::empty())
                .expect("valid cpt req"),
        )
        .await
        .expect("valid cpt resp");
    assert_eq!(valid_cpt.status(), StatusCode::OK);
    let cc_cpt = valid_cpt
        .headers()
        .get(header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    assert!(cc_cpt.contains("no-store"), "got {cc_cpt}");
    let cpt_html = read_response_text(valid_cpt).await;
    assert!(cpt_html.contains("<html lang=\"nl-BE\""), "{cpt_html}");
    assert!(cpt_html.contains("BEDANKT_CPT_GUARDED"));
}

#[tokio::test]
async fn regression_redirect_capture_blocks_open_redirect() {
    let db = Database::new_in_memory().expect("in-memory db");
    let app = create_app(db.clone());

    // Prefix rule `/legacy/` -> `/$rest` and regex rule `^/re/(.*)$` -> `/$1`
    db.create_redirect(&CreateRedirectRequest {
        source_path: "/legacy/".to_string(),
        target_url: "/$rest".to_string(),
        status_code: 301,
        match_type: "prefix".to_string(),
        query_match: String::new(),
        preserve_query: false,
        action_type: "redirect".to_string(),
    })
    .expect("create legacy prefix");

    db.create_redirect(&CreateRedirectRequest {
        source_path: r"^/re/(.*)$".to_string(),
        target_url: "/$1".to_string(),
        status_code: 301,
        match_type: "regex".to_string(),
        query_match: String::new(),
        preserve_query: false,
        action_type: "redirect".to_string(),
    })
    .expect("create re regex");

    for payload in [
        "/legacy//evil.com/",
        r"/legacy/\evil.com",
        "/legacy/https://evil.com",
        "/re//evil.com/",
        r"/re/\evil.com",
        "/re/https://evil.com",
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(payload)
                    .body(Body::empty())
                    .expect("open-redirect req"),
            )
            .await
            .expect("open-redirect resp");
        if let Some(loc) = res
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
        {
            assert!(
                !loc.starts_with("//")
                    && !loc.starts_with("/\\")
                    && !loc.contains("https://evil.com")
                    && !loc.contains("http://evil.com")
                    && !loc.contains('\\'),
                "open-redirect payload '{payload}' produced unsafe Location '{loc}'"
            );
        }
    }
}

#[tokio::test]
async fn regression_redirect_query_malformed_percent_utf8_no_panic() {
    let db = Database::new_in_memory().expect("in-memory db");
    db.create_redirect(&CreateRedirectRequest {
        source_path: "/".to_string(),
        target_url: "/nl/".to_string(),
        status_code: 301,
        match_type: "exact".to_string(),
        query_match: "thema=ok".to_string(),
        preserve_query: true,
        action_type: "redirect".to_string(),
    })
    .expect("create redirect");

    // Multi-byte UTF-8 immediately after `%` in query string or query_match must never panic
    // (`plugins_seo::decode_query_component` previously sliced `&raw[i + 1..i + 3]`).
    assert!(db
        .match_redirect_and_increment_with_query("/", "thema=%€")
        .is_none());
    assert!(db
        .match_redirect_and_increment_with_query("/", "thema=%aé")
        .is_none());
    assert!(db
        .match_redirect_and_increment_with_query("/", "thema=%🔥")
        .is_none());

    db.create_redirect(&CreateRedirectRequest {
        source_path: "/promo/".to_string(),
        target_url: "/nl/".to_string(),
        status_code: 301,
        match_type: "exact".to_string(),
        query_match: "tag=%€".to_string(),
        preserve_query: false,
        action_type: "redirect".to_string(),
    })
    .expect("create utf8 query_match redirect");

    assert!(db
        .match_redirect_and_increment_with_query("/promo/", "tag=%€")
        .is_some());
}
