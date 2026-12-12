use axum::{
    body::{to_bytes, Body},
    extract::State,
    http::{Request, StatusCode},
    routing::post,
    Json, Router,
};
use base64::Engine;
use daypress_server::{
    create_app,
    crypto::secrets::ENVELOPE_PREFIX,
    email::{
        enqueue_and_dispatch_email, process_due_email_jobs_once, save_site_email_settings,
        send_test_email_sync, EmailMessage, UpdateEmailSettingsRequest,
    },
    CreateFormRequest, Database, FormAttachmentMeta, FormFieldSchema, FormSettings,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
use tokio::net::TcpListener;
use tower::ServiceExt;

#[derive(Clone, Default)]
struct CapturedMailRequest {
    path: String,
    headers: HashMap<String, String>,
    body: Value,
}

#[derive(Clone)]
struct MockProviderState {
    requests: Arc<Mutex<Vec<CapturedMailRequest>>>,
    fail_first_n: Arc<AtomicUsize>,
    fail_status: u16,
    response_body: Value,
}

async fn spawn_mock_provider(
    fail_first_n: usize,
    fail_status: u16,
    response_body: Value,
) -> (String, Arc<Mutex<Vec<CapturedMailRequest>>>) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let state = MockProviderState {
        requests: requests.clone(),
        fail_first_n: Arc::new(AtomicUsize::new(fail_first_n)),
        fail_status,
        response_body,
    };

    async fn handle_mock(
        State(st): State<MockProviderState>,
        req: Request<Body>,
    ) -> (StatusCode, Json<Value>) {
        let path = req.uri().path().to_string();
        let headers: HashMap<String, String> = req
            .headers()
            .iter()
            .filter_map(|(k, v)| {
                v.to_str()
                    .ok()
                    .map(|val| (k.as_str().to_ascii_lowercase(), val.to_string()))
            })
            .collect();
        let bytes = to_bytes(req.into_body(), 1024 * 1024)
            .await
            .unwrap_or_default();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        st.requests.lock().unwrap().push(CapturedMailRequest {
            path,
            headers,
            body,
        });

        let rem = st.fail_first_n.load(Ordering::SeqCst);
        if rem > 0 {
            st.fail_first_n.fetch_sub(1, Ordering::SeqCst);
            let code =
                StatusCode::from_u16(st.fail_status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
            return (
                code,
                Json(json!({ "error": "simulated transient failure" })),
            );
        }
        (StatusCode::OK, Json(st.response_body.clone()))
    }

    let router = Router::new()
        .route("/email", post(handle_mock))
        .route("/emails", post(handle_mock))
        .route("/v2/email/outbound-emails", post(handle_mock))
        .with_state(state);

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    (format!("http://127.0.0.1:{}", addr.port()), requests)
}

fn env_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn admin_basic_auth() -> String {
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode("admin:admin")
    )
}

#[tokio::test]
async fn test_all_native_http_transports_postmark_resend_and_ses_sigv4() {
    let _env_guard = env_lock().lock().await;
    let db = Database::new_in_memory().expect("in-memory db");

    // 1. Postmark Native HTTP API
    let (pm_base, pm_reqs) =
        spawn_mock_provider(0, 503, json!({ "MessageID": "pm-msg-001", "ErrorCode": 0 })).await;
    let status = save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            source: Some("custom".into()),
            provider: Some("postmark".into()),
            delivery_mode: Some("live".into()),
            from_email: Some("noreply@agency.test".into()),
            from_name: Some("OnlyForward".into()),
            reply_to: Some("hello@agency.test".into()),
            postmark_stream: Some("transactional".into()),
            postmark_endpoint: Some(format!("{pm_base}/email")),
            postmark_token: Some("pm-secret-token-987654".into()),
            ..Default::default()
        },
    )
    .expect("save postmark");
    assert!(status.ready);
    assert_eq!(status.effective_provider, "postmark");

    // Verify secret is AEAD encrypted and never returned in plaintext
    let status_json = serde_json::to_string(&status).unwrap();
    assert!(!status_json.contains("pm-secret-token-987654"));
    assert!(!status_json.contains(ENVELOPE_PREFIX));
    assert!(status_json.contains("••••7654"));

    let pm_out = send_test_email_sync(&db, Some("verify@example.com"), Some("Postmark Check"))
        .await
        .expect("postmark test");
    assert!(pm_out.success);
    assert_eq!(pm_out.status, "delivered");
    assert_eq!(pm_out.transport, "postmark");
    assert_eq!(pm_out.provider_message_id.as_deref(), Some("pm-msg-001"));
    {
        let cap = pm_reqs.lock().unwrap();
        assert_eq!(cap.len(), 1);
        assert_eq!(
            cap[0]
                .headers
                .get("x-postmark-server-token")
                .map(String::as_str),
            Some("pm-secret-token-987654")
        );
        assert_eq!(cap[0].body["MessageStream"], "transactional");
        assert_eq!(cap[0].body["ReplyTo"], "hello@agency.test");
    }

    // 2. Resend Native HTTP API
    let (rs_base, rs_reqs) = spawn_mock_provider(0, 503, json!({ "id": "re_msg_42" })).await;
    save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            source: Some("custom".into()),
            provider: Some("resend".into()),
            resend_endpoint: Some(format!("{rs_base}/emails")),
            resend_api_key: Some("re_live_secret_112233".into()),
            ..Default::default()
        },
    )
    .expect("save resend");
    let rs_out = send_test_email_sync(&db, Some("verify@example.com"), Some("Resend Check"))
        .await
        .expect("resend test");
    assert!(rs_out.success);
    assert_eq!(rs_out.transport, "resend");
    assert_eq!(rs_out.provider_message_id.as_deref(), Some("re_msg_42"));
    {
        let cap = rs_reqs.lock().unwrap();
        assert_eq!(cap.len(), 1);
        assert_eq!(
            cap[0].headers.get("authorization").map(String::as_str),
            Some("Bearer re_live_secret_112233")
        );
        assert_eq!(cap[0].body["reply_to"][0], "hello@agency.test");
    }

    // 3. AWS SES v2 Native HTTP API with SigV4
    let (ses_base, ses_reqs) =
        spawn_mock_provider(0, 503, json!({ "MessageId": "ses-eu-west-1-999" })).await;
    save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            source: Some("custom".into()),
            provider: Some("ses".into()),
            ses_region: Some("eu-west-1".into()),
            ses_auth_mode: Some("sigv4".into()),
            ses_endpoint: Some(ses_base.clone()),
            ses_access_key_id: Some("AKIAEXAMPLEKEY1234".into()),
            ses_secret_access_key: Some("SuperSecretAwsKey998877".into()),
            ..Default::default()
        },
    )
    .expect("save ses");
    let ses_out = send_test_email_sync(&db, Some("verify@example.com"), Some("SES SigV4 Check"))
        .await
        .expect("ses test");
    assert!(ses_out.success);
    assert_eq!(ses_out.transport, "ses");
    assert_eq!(
        ses_out.provider_message_id.as_deref(),
        Some("ses-eu-west-1-999")
    );
    {
        let cap = ses_reqs.lock().unwrap();
        assert_eq!(cap.len(), 1);
        assert_eq!(cap[0].path, "/v2/email/outbound-emails");
        let auth_hdr = cap[0]
            .headers
            .get("authorization")
            .cloned()
            .unwrap_or_default();
        assert!(
            auth_hdr.starts_with("AWS4-HMAC-SHA256 Credential=AKIAEXAMPLEKEY1234/"),
            "Expected AWS SigV4 header, got: {auth_hdr}"
        );
        assert!(auth_hdr.contains("/eu-west-1/ses/aws4_request"));
        assert!(cap[0].headers.contains_key("x-amz-date"));
        assert!(cap[0].headers.contains_key("x-amz-content-sha256"));
        assert_eq!(cap[0].body["ReplyToAddresses"][0], "hello@agency.test");
    }
}

#[tokio::test]
async fn test_delivery_modes_log_only_and_catch_all_guards() {
    let _env_guard = env_lock().lock().await;
    let db = Database::new_in_memory().expect("in-memory db");
    let (mock_base, reqs) =
        spawn_mock_provider(0, 503, json!({ "MessageID": "pm-intercept-1" })).await;

    // 1. Log-Only mode: ZERO outbound HTTP requests
    save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            source: Some("custom".into()),
            provider: Some("postmark".into()),
            delivery_mode: Some("log_only".into()),
            from_email: Some("noreply@agency.test".into()),
            postmark_endpoint: Some(format!("{mock_base}/email")),
            postmark_token: Some("pm-token-123456".into()),
            ..Default::default()
        },
    )
    .expect("save log_only");

    let log_out = enqueue_and_dispatch_email(
        &db,
        &EmailMessage {
            to: "real-client@company.nl".into(),
            subject: "Preview Form Submission".into(),
            body_html: "<p>Sensitive lead data</p>".into(),
            body_text: "Sensitive lead data".into(),
            category: Some("form_notification".into()),
            ..Default::default()
        },
    )
    .await
    .expect("log_only dispatch");
    assert!(log_out.success);
    assert_eq!(log_out.status, "logged_only");
    assert_eq!(log_out.delivery_mode, "log_only");
    assert_eq!(
        reqs.lock().unwrap().len(),
        0,
        "Log-Only mode must NEVER make external HTTP calls"
    );

    // 2. Catch-All mode with empty target fails closed (never sends to real client!)
    save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            delivery_mode: Some("catch_all".into()),
            catch_all_to: Some(String::new()),
            ..Default::default()
        },
    )
    .expect("save empty catch_all");
    let fail_closed = send_test_email_sync(&db, Some("real-client@company.nl"), None)
        .await
        .expect("fail closed outcome");
    assert!(!fail_closed.success);
    assert_eq!(
        reqs.lock().unwrap().len(),
        0,
        "Catch-All without target must fail closed without sending to real recipient"
    );

    // 3. Catch-All mode with internal test inbox intercepts cleanly
    save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            delivery_mode: Some("catch_all".into()),
            catch_all_to: Some("qa@onlyforward.nl".into()),
            ..Default::default()
        },
    )
    .expect("save catch_all target");
    let intercept = enqueue_and_dispatch_email(
        &db,
        &EmailMessage {
            to: "real-client@company.nl".into(),
            subject: "Quote Request".into(),
            body_html: "<p>Lead body</p>".into(),
            reply_to: Some("prospect@lead.nl".into()),
            category: Some("form_notification".into()),
            ..Default::default()
        },
    )
    .await
    .expect("intercept dispatch");
    assert!(intercept.success);
    assert_eq!(intercept.status, "intercepted");
    assert_eq!(intercept.effective_recipient, "qa@onlyforward.nl");
    {
        let cap = reqs.lock().unwrap();
        assert_eq!(cap.len(), 1);
        assert_eq!(cap[0].body["To"], "qa@onlyforward.nl");
        assert!(cap[0].body["Subject"]
            .as_str()
            .unwrap()
            .contains("[CATCH-ALL -> real-client@company.nl]"));
        assert!(cap[0].body["HtmlBody"]
            .as_str()
            .unwrap()
            .contains("DAYPRESS CATCH-ALL INTERCEPT"));
    }
}

#[tokio::test]
async fn test_persistent_6x_retry_queue_gdpr_body_wipe_and_30d_retention() {
    let _env_guard = env_lock().lock().await;
    let db = Database::new_in_memory().expect("in-memory db");
    // Fail attempt #1 (503), succeed on retry #2
    let (mock_base, _reqs) =
        spawn_mock_provider(1, 503, json!({ "MessageID": "pm-retry-ok" })).await;

    save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            source: Some("custom".into()),
            provider: Some("postmark".into()),
            delivery_mode: Some("live".into()),
            from_email: Some("noreply@agency.test".into()),
            postmark_endpoint: Some(format!("{mock_base}/email")),
            postmark_token: Some("pm-retry-token-9999".into()),
            retention_days: Some(30),
            ..Default::default()
        },
    )
    .expect("save settings");

    let first = enqueue_and_dispatch_email(
        &db,
        &EmailMessage {
            to: "ops@example.com".into(),
            subject: "Queued Retry Subject".into(),
            body_html: "<p>TOP_SECRET_GDPR_BODY_12345</p>".into(),
            body_text: "TOP_SECRET_GDPR_BODY_12345".into(),
            category: Some("form_notification".into()),
            ..Default::default()
        },
    )
    .await
    .expect("enqueue");
    assert_eq!(first.status, "retrying");
    let qid = first.queue_id.expect("queue id");

    // Verify job is queued with attempts=1 and body not yet wiped while pending
    let q_before = db.list_email_queue(10).expect("list queue");
    assert_eq!(q_before[0].id, qid);
    assert_eq!(q_before[0].status, "pending");
    assert_eq!(q_before[0].attempts, 1);
    assert_eq!(q_before[0].max_attempts, 6);
    assert!(!q_before[0].body_wiped);

    // Retry immediately via retry_email_job_now + execute_claimed_email_job -> succeeds on attempt #2
    let claimed = db.retry_email_job_now(qid).expect("retry now");
    let second = daypress_server::email::execute_claimed_email_job(&db, &claimed).await;
    assert!(second.success);
    assert_eq!(second.status, "delivered");

    // Verify AVG/GDPR body wipe after send!
    let q_after = db.list_email_queue(10).expect("list queue after");
    assert_eq!(q_after[0].status, "sent");
    assert!(
        q_after[0].body_wiped,
        "Body MUST be wiped immediately after delivery"
    );

    // Verify delivery log is strictly metadata-only (never stores message body)
    let logs = db.list_email_logs_full(10).expect("logs");
    let logs_json = serde_json::to_string(&logs).unwrap();
    assert!(!logs_json.contains("TOP_SECRET_GDPR_BODY_12345"));

    // Verify 6x backoff transitions to dead_letter when upstream keeps returning 503
    let (fail_base, _) = spawn_mock_provider(10, 503, json!({})).await;
    save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            postmark_endpoint: Some(format!("{fail_base}/email")),
            ..Default::default()
        },
    )
    .expect("switch to failing mock");
    let d1 = enqueue_and_dispatch_email(
        &db,
        &EmailMessage {
            to: "ops@example.com".into(),
            subject: "Will Dead Letter".into(),
            body_html: "<p>Retry test</p>".into(),
            ..Default::default()
        },
    )
    .await
    .expect("dead letter 1");
    let dl_id = d1.queue_id.unwrap();
    assert_eq!(d1.status, "retrying");

    for expected in 2..=6 {
        let j = db.retry_email_job_now(dl_id).expect("claim for retry");
        let res = daypress_server::email::execute_claimed_email_job(&db, &j).await;
        if expected < 6 {
            assert_eq!(res.status, "retrying");
        } else {
            assert_eq!(res.status, "dead_letter");
        }
    }
    let dl_row = db
        .list_email_queue(20)
        .unwrap()
        .into_iter()
        .find(|q| q.id == dl_id)
        .unwrap();
    assert_eq!(dl_row.status, "dead_letter");
    assert_eq!(dl_row.attempts, 6);

    // Verify 30-day retention pruning
    let processed_zero = process_due_email_jobs_once(&db, 10).await;
    assert_eq!(processed_zero, 0);
    let (pruned_logs, pruned_q) = db.prune_expired_email_records(30).expect("prune");
    assert_eq!(pruned_logs, 0);
    assert_eq!(pruned_q, 0);
}

#[tokio::test]
async fn test_refreshed_form_email_admin_ui_form_builder_badge_and_mcp_tools() {
    let _env_guard = env_lock().lock().await;
    let db = Database::new_in_memory().expect("in-memory db");
    let (mock_base, reqs) =
        spawn_mock_provider(0, 503, json!({ "MessageID": "pm-form-123" })).await;
    let app = create_app(db.clone());
    let auth = admin_basic_auth();

    // 1. Configure email via MCP `daypress_update_email_settings`
    let mcp_update = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 1,
                        "method": "tools/call",
                        "params": {
                            "name": "daypress_update_email_settings",
                            "arguments": {
                                "source": "custom",
                                "provider": "postmark",
                                "delivery_mode": "live",
                                "from_email": "noreply@agency.nl",
                                "from_name": "OnlyForward Site",
                                "postmark_endpoint": format!("{mock_base}/email"),
                                "postmark_token": "pm-mcp-secret-556677"
                            }
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mcp_update.status(), StatusCode::OK);
    let update_body = to_bytes(mcp_update.into_body(), 1024 * 1024).await.unwrap();
    let update_str = String::from_utf8(update_body.to_vec()).unwrap();
    assert!(!update_str.contains("pm-mcp-secret-556677"));
    assert!(update_str.contains("••••6677"));

    // 2. Read status via MCP `daypress_get_email_status`
    let mcp_status = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 2,
                        "method": "tools/call",
                        "params": {
                            "name": "daypress_get_email_status",
                            "arguments": { "logs_limit": 5, "queue_limit": 5 }
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mcp_status.status(), StatusCode::OK);
    let st_text = String::from_utf8(
        to_bytes(mcp_status.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(st_text.contains("postmark"));
    assert!(!st_text.contains("pm-mcp-secret-556677"));

    // 3. Send synchronous test email via MCP `daypress_send_test_email`
    let mcp_test = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 3,
                        "method": "tools/call",
                        "params": {
                            "name": "daypress_send_test_email",
                            "arguments": { "to": "qa@example.com", "subject": "MCP Email Test" }
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mcp_test.status(), StatusCode::OK);
    let test_text = String::from_utf8(
        to_bytes(mcp_test.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(test_text.contains("pm-form-123"));

    // 4. Create a form with Dutch field labels, lead scoring, and submit it
    let mut scores = HashMap::new();
    scores.insert("Enterprise".to_string(), 9);
    let form_id = db
        .save_form_record(&CreateFormRequest {
            id: None,
            title: "Offerte Aanvraag".into(),
            fields: vec![
                FormFieldSchema {
                    name: "full_name".into(),
                    label: "Volledige naam".into(),
                    field_type: "text".into(),
                    required: true,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "lead_email".into(),
                    label: "Zakelijk e-mailadres".into(),
                    field_type: "email".into(),
                    required: true,
                    ..Default::default()
                },
                FormFieldSchema {
                    name: "segment".into(),
                    label: "Bedrijfssegment".into(),
                    field_type: "select".into(),
                    options: vec!["Enterprise".into(), "MKB".into()],
                    option_scores: scores,
                    ..Default::default()
                },
            ],
            settings: FormSettings {
                recipient_email: "sales@client.nl".into(),
                lead_scoring_enabled: true,
                enable_honeypot: false,
                min_submit_seconds: 0,
                ..Default::default()
            },
        })
        .expect("create form");

    let submit_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/wp-json/daypress/v1/forms/{form_id}/submit"))
                .header("Content-Type", "application/json")
                .body(Body::from(
                    json!({
                        "full_name": "Jan Jansen",
                        "lead_email": "jan@bedrijf.nl",
                        "segment": "Enterprise",
                        "_utm_source": "google",
                        "_utm_campaign": "brand_nl",
                        "_gclid": "GCLID_EMAIL_TEST"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(submit_res.status(), StatusCode::OK);
    let submit_val: Value =
        serde_json::from_slice(&to_bytes(submit_res.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(submit_val["email_status"], "sent");
    let entry_id = submit_val["entry_id"].as_i64().unwrap();

    // Inspect the captured Postmark email for refreshed HTML + Smart Reply-To + Lead Score + Attribution
    {
        let cap = reqs.lock().unwrap();
        let form_mail = cap.last().expect("captured form mail");
        assert_eq!(form_mail.body["To"], "sales@client.nl");
        assert_eq!(
            form_mail.body["ReplyTo"], "jan@bedrijf.nl",
            "Smart Reply-To must point to submitter's email field"
        );
        let html = form_mail.body["HtmlBody"].as_str().unwrap();
        assert!(html.contains("Volledige naam"));
        assert!(html.contains("Zakelijk e-mailadres"));
        assert!(html.contains("LEAD SCORE 9/10"));
        assert!(html.contains("GCLID_EMAIL_TEST"));
        assert!(html.contains("brand_nl"));
        assert!(html.contains(&format!("/d-admin/forms/entries?form_id={form_id}")));
        assert!(html.contains(&format!("#{entry_id}")));
    }

    // 5. Verify Lead Vault attachment link generation directly on helper
    let form_rec = db.get_form(form_id).unwrap().unwrap();
    let fields: Vec<FormFieldSchema> = serde_json::from_str(&form_rec.schema_json).unwrap();
    let atts = vec![FormAttachmentMeta {
        field_name: "cv".into(),
        filename: "offerte-plan.pdf".into(),
        original_name: "Offerte Plan.pdf".into(),
        mime_type: "application/pdf".into(),
        size_bytes: 245_760,
        stored_path: "data/form-submissions/offerte-plan.pdf".into(),
    }];
    let mut data_map = serde_json::Map::new();
    data_map.insert("full_name".into(), json!("Jan Jansen"));
    let (att_html, att_text) =
        daypress_server::api::daypress_v1::forms::build_form_notification_email_bodies(
            "OnlyForward Site",
            "https://client.onlyforward.daypress.dev",
            &form_rec,
            &fields,
            entry_id,
            &data_map,
            &atts,
            "/offerte/",
            Some(9),
            &serde_json::Map::new(),
            Some("jan@bedrijf.nl"),
        );
    let expected_vault_link = format!(
        "https://client.onlyforward.daypress.dev/d-admin/forms/attachment/{entry_id}/offerte-plan.pdf"
    );
    assert!(att_html.contains(&expected_vault_link));
    assert!(att_text.contains(&expected_vault_link));
    assert!(att_html.contains("Authenticated Lead Vault Links"));

    // 6. Verify `/d-admin/options-email` SSR and Form Builder live email status badge!
    let email_page = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/d-admin/options-email")
                .header("Authorization", &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(email_page.status(), StatusCode::OK);
    let email_html = String::from_utf8(
        to_bytes(email_page.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(email_html.contains("Email Delivery &amp; Relay"));
    assert!(email_html.contains("Postmark"));
    assert!(email_html.contains("Metadata-Only Delivery Log"));
    assert!(!email_html.contains("pm-mcp-secret-556677"));

    let builder_page = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/d-admin/forms/edit?id={form_id}"))
                .header("Authorization", &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(builder_page.status(), StatusCode::OK);
    let builder_html = String::from_utf8(
        to_bytes(builder_page.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(builder_html.contains("dpfEmailStatusBanner"));
    assert!(builder_html.contains("/d-admin/options-email"));
    assert!(builder_html.contains("Live Delivery"));
}

#[tokio::test]
async fn test_staging_guard_and_30d_gdpr_log_pruner() {
    let _env_guard = env_lock().lock().await;
    struct ClearGuard;
    impl Drop for ClearGuard {
        fn drop(&mut self) {
            std::env::remove_var("DAYPRESS_STAGING_EMAIL_GUARD");
            std::env::remove_var("DAYPRESS_ADMIN_PASSWORD");
        }
    }
    let _clear = ClearGuard;
    std::env::set_var("DAYPRESS_ADMIN_PASSWORD", "admin");
    let (mock_base, captured) =
        spawn_mock_provider(0, 503, json!({ "MessageID": "pm-should-not-send" })).await;
    let tmp_db_path = std::env::temp_dir().join(format!(
        "daypress-email-prune-test-{}.sqlite",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let db = Database::new(&tmp_db_path).expect("temp file db");
    std::env::remove_var("DAYPRESS_ADMIN_PASSWORD");
    {
        let conn = rusqlite::Connection::open(&tmp_db_path).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO options (option_name, option_value) VALUES ('daypress_setup_completed', '1')",
            [],
        )
        .unwrap();
        conn.execute(
            "DELETE FROM usermeta WHERE user_id = 1 AND meta_key = 'role'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO usermeta (user_id, meta_key, meta_value) VALUES (1, 'role', 'Administrator')",
            [],
        )
        .unwrap();
    }
    let app = create_app(db.clone());
    let auth = admin_basic_auth();

    // 1. Configure site with live Postmark pointing to our mock HTTP server
    let save_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/wp-json/daypress/v1/email/settings")
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .body(Body::from(
                    json!({
                        "source": "custom",
                        "provider": "postmark",
                        "delivery_mode": "live",
                        "from_email": "noreply@staging-site.nl",
                        "from_name": "Staging Site",
                        "postmark_token": "pm-live-token",
                        "postmark_endpoint": format!("{mock_base}/email"),
                        "retention_days": 30
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(save_res.status(), StatusCode::OK);

    // 2. Enable DAYPRESS_STAGING_EMAIL_GUARD=1 -> must force log_only even though site set delivery_mode=live!
    std::env::set_var("DAYPRESS_STAGING_EMAIL_GUARD", "1");
    let status_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/wp-json/daypress/v1/email/status")
                .header("Authorization", &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(status_res.status(), StatusCode::OK);
    let status_bytes = to_bytes(status_res.into_body(), 1024 * 1024).await.unwrap();
    let status_json: Value = serde_json::from_slice(&status_bytes).unwrap();
    assert_eq!(status_json["staging_guard"], true);
    assert_eq!(status_json["delivery_mode"], "log_only");

    let test_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/wp-json/daypress/v1/email/test")
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .body(Body::from(
                    json!({ "to": "real-client@example.com" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    std::env::remove_var("DAYPRESS_STAGING_EMAIL_GUARD");
    assert_eq!(test_res.status(), StatusCode::OK);
    let test_bytes = to_bytes(test_res.into_body(), 1024 * 1024).await.unwrap();
    let test_json: Value = serde_json::from_slice(&test_bytes).unwrap();
    assert_eq!(test_json["status"], "logged_only");
    assert_eq!(
        captured.lock().unwrap().len(),
        0,
        "Staging guard must guarantee ZERO outbound HTTP calls!"
    );

    // 3. Insert an aged 45-day-old email log row directly in SQLite and verify /logs/prune removes ONLY the aged row
    {
        let conn = rusqlite::Connection::open(&tmp_db_path).unwrap();
        conn.execute(
            r#"
            INSERT INTO daypress_email_log
                (recipient, effective_recipient, subject, status, transport, delivery_mode, from_email, reply_to, source, category, created_at)
            VALUES
                ('aged@example.com', 'aged@example.com', 'Old GDPR Row', 'delivered', 'postmark', 'live', 'noreply@site.nl', '', 'custom', 'test', datetime('now', '-45 days'))
            "#,
            [],
        )
        .unwrap();
    }

    let prune_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/wp-json/daypress/v1/email/logs/prune")
                .header("Authorization", &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prune_res.status(), StatusCode::OK);
    let prune_bytes = to_bytes(prune_res.into_body(), 1024 * 1024).await.unwrap();
    let prune_json: Value = serde_json::from_slice(&prune_bytes).unwrap();
    assert_eq!(prune_json["pruned_logs"], 1);

    let logs = db.list_email_logs_full(50).unwrap();
    assert!(!logs.iter().any(|l| l.recipient == "aged@example.com"));
    assert!(logs
        .iter()
        .any(|l| l.recipient == "real-client@example.com"));

    drop(app);
    drop(db);
    let _ = std::fs::remove_file(&tmp_db_path);
}

#[tokio::test]
async fn test_agency_safety_ceiling_postmark_error_code_and_quoted_from() {
    let _env_guard = env_lock().lock().await;
    struct ClearAgencyEnv;
    impl Drop for ClearAgencyEnv {
        fn drop(&mut self) {
            for k in [
                "DAYPRESS_AGENCY_EMAIL_ENABLED",
                "DAYPRESS_AGENCY_EMAIL_PROVIDER",
                "DAYPRESS_AGENCY_EMAIL_DELIVERY_MODE",
                "DAYPRESS_AGENCY_EMAIL_CATCH_ALL_TO",
                "DAYPRESS_AGENCY_POSTMARK_TOKEN",
                "DAYPRESS_AGENCY_POSTMARK_ENDPOINT",
                "DAYPRESS_ALLOW_LOCAL_EMAIL_ENDPOINTS",
            ] {
                std::env::remove_var(k);
            }
        }
    }
    let _clear = ClearAgencyEnv;

    let db = Database::new_in_memory().expect("in-memory db");
    let (mock_base, reqs) = spawn_mock_provider(
        0,
        503,
        json!({ "MessageID": "pm-ceiling-1", "ErrorCode": 0 }),
    )
    .await;

    // 1. Multi-tenant Agency Pro mode blocks loopback SSRF override unless explicitly opted in
    std::env::set_var("DAYPRESS_AGENCY_EMAIL_ENABLED", "1");
    std::env::set_var("DAYPRESS_AGENCY_EMAIL_PROVIDER", "postmark");
    std::env::set_var("DAYPRESS_AGENCY_POSTMARK_TOKEN", "pm-agency-tok");
    std::env::set_var(
        "DAYPRESS_AGENCY_POSTMARK_ENDPOINT",
        format!("{mock_base}/email"),
    );
    std::env::set_var("DAYPRESS_AGENCY_EMAIL_DELIVERY_MODE", "log_only");

    let ssrf_res = save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            postmark_endpoint: Some("http://127.0.0.1:9000/internal/secrets".into()),
            ..Default::default()
        },
    );
    assert!(
        ssrf_res.is_err(),
        "Multi-tenant Pro pod must block loopback SSRF endpoint override"
    );

    // 2. Site tries to escalate Agency `log_only` to `live` -> MUST stay capped at `log_only`!
    let status = save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            delivery_mode: Some("live".into()),
            from_name: Some("Bus Whisky B.V., (NL)".into()),
            from_email: Some("noreply@buswhisky.nl".into()),
            ..Default::default()
        },
    )
    .expect("save site settings");
    assert_eq!(
        status.delivery_mode, "log_only",
        "Core site setting must NOT bypass Daypress Pro log_only safety ceiling"
    );

    let out_logged = send_test_email_sync(&db, Some("client@external.nl"), None)
        .await
        .expect("send in capped log_only");
    assert_eq!(out_logged.status, "logged_only");
    assert_eq!(reqs.lock().unwrap().len(), 0);

    // 3. Agency raises ceiling to `catch_all` -> Core `live` stays capped at `catch_all`, AND quotes From name!
    std::env::set_var("DAYPRESS_AGENCY_EMAIL_DELIVERY_MODE", "catch_all");
    std::env::set_var("DAYPRESS_AGENCY_EMAIL_CATCH_ALL_TO", "qa@onlyforward.nl");
    let out_ca = send_test_email_sync(&db, Some("client@external.nl"), None)
        .await
        .expect("send in catch_all ceiling");
    assert!(out_ca.success);
    assert_eq!(out_ca.status, "intercepted");
    assert_eq!(out_ca.effective_recipient, "qa@onlyforward.nl");
    {
        let cap = reqs.lock().unwrap();
        assert_eq!(cap.len(), 1);
        assert_eq!(
            cap[0].body["From"],
            "\"Bus Whisky B.V., (NL)\" <noreply@buswhisky.nl>"
        );
    }

    // 4. Core CAN tighten `catch_all` -> `log_only`
    let tighter = save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            delivery_mode: Some("log_only".into()),
            ..Default::default()
        },
    )
    .expect("tighten to log_only");
    assert_eq!(tighter.delivery_mode, "log_only");

    // 5. Postmark HTTP 200 with non-zero ErrorCode must fail explicitly
    let (err_base, _) = spawn_mock_provider(
        0,
        503,
        json!({ "ErrorCode": 406, "Message": "Inactive recipient" }),
    )
    .await;
    std::env::set_var("DAYPRESS_AGENCY_EMAIL_DELIVERY_MODE", "live");
    std::env::set_var(
        "DAYPRESS_AGENCY_POSTMARK_ENDPOINT",
        format!("{err_base}/email"),
    );
    save_site_email_settings(
        &db,
        &UpdateEmailSettingsRequest {
            delivery_mode: Some("live".into()),
            ..Default::default()
        },
    )
    .expect("set live");
    let err_out = send_test_email_sync(&db, Some("bounced@example.com"), None)
        .await
        .expect("postmark errorcode outcome");
    assert!(!err_out.success);
    assert!(err_out
        .error
        .as_deref()
        .unwrap_or("")
        .contains("ErrorCode 406"));
}
