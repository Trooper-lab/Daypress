//! Axum REST API route handlers for Theme Builder endpoints (nested under `/daypress/v1`).

use super::conditions::resolve_template_for_type;
use super::models::*;
use super::repository::ThemeTemplateRepository;
use crate::adapters::database::Database;
use crate::errors::AppError;
use axum::{
    extract::{Path as AxPath, Query, State},
    http::StatusCode,
    response::Json,
    routing::get,
    Router,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize, Default)]
pub struct ListTemplatesQuery {
    pub template_type: Option<String>,
    #[serde(rename = "type")]
    pub type_alias: Option<String>,
    pub status: Option<String>,
    pub active_only: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
pub struct DeleteTemplateQuery {
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ActiveTemplateQuery {
    pub url: Option<String>,
    pub path: Option<String>,
    pub post_id: Option<i64>,
    pub post_type: Option<String>,
    pub taxonomy: Option<String>,
    pub term_id: Option<i64>,
}

pub fn theme_builder_routes() -> Router<Database> {
    Router::new()
        .route(
            "/templates",
            get(list_templates_handler).post(create_template_handler),
        )
        .route("/templates/matrix", get(get_matrix_handler))
        .route(
            "/templates/assign-page",
            axum::routing::post(assign_page_template_handler),
        )
        .route(
            "/templates/{id}",
            get(get_template_handler)
                .put(update_template_handler)
                .post(update_template_handler)
                .delete(delete_template_handler),
        )
        .route(
            "/templates/{id}/duplicate",
            axum::routing::post(duplicate_template_handler),
        )
        .route(
            "/templates/{id}/conditions",
            get(get_conditions_handler)
                .post(set_conditions_handler)
                .put(set_conditions_handler),
        )
        .route("/templates/active", get(resolve_active_handler))
        .route(
            "/templates/starter",
            get(super::starters::list_starters_handler)
                .post(super::starters::install_starter_handler),
        )
        .route(
            "/templates/preview/{id}",
            get(super::preview::preview_template_handler),
        )
}

pub async fn get_matrix_handler(
    _auth: crate::auth::EditorOrAboveUser,
    State(db): State<Database>,
) -> Result<Json<HeaderFooterMatrixResponse>, AppError> {
    Ok(Json(super::matrix::build_header_footer_matrix(&db)))
}

pub async fn assign_page_template_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    Json(payload): Json<AssignPageTemplateRequest>,
) -> Result<Json<HeaderFooterMatrixResponse>, AppError> {
    super::matrix::assign_page_or_route_templates(&db, &payload)?;
    db.invalidate_hot_cache("theme_template_assigned");
    Ok(Json(super::matrix::build_header_footer_matrix(&db)))
}

pub async fn duplicate_template_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    AxPath(id): AxPath<i64>,
) -> Result<(StatusCode, Json<ThemeTemplateRecord>), AppError> {
    let repo = ThemeTemplateRepository::from_database(&db);
    let cloned = repo
        .duplicate(id)?
        .ok_or_else(|| AppError::NotFound(format!("Template {} not found", id)))?;
    db.invalidate_hot_cache("theme_template_duplicated");
    Ok((StatusCode::CREATED, Json(cloned)))
}

pub async fn list_templates_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    Query(query): Query<ListTemplatesQuery>,
) -> Result<Json<Vec<ThemeTemplateRecord>>, AppError> {
    let repo = ThemeTemplateRepository::from_database(&db);
    let t_str = query.template_type.or(query.type_alias);
    let filter = TemplateFilter {
        template_type: t_str.as_deref().and_then(TemplateType::from_str_loose),
        status: query.status,
        is_active: query.active_only,
    };
    let records = repo.list(&filter)?;
    Ok(Json(records))
}

pub async fn create_template_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    Json(payload): Json<CreateTemplateRequest>,
) -> Result<(StatusCode, Json<ThemeTemplateRecord>), AppError> {
    if payload.title.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Template title cannot be empty".to_string(),
        ));
    }
    if let Some(ref raw_layout) = payload.layout_json {
        super::repository::validate_layout_json_value(raw_layout)
            .map_err(|e| AppError::BadRequest(format!("Invalid layout_json: {e}")))?;
    }
    let repo = ThemeTemplateRepository::from_database(&db);
    let record = repo.create(&payload)?;
    db.invalidate_hot_cache("theme_template_created");
    Ok((StatusCode::CREATED, Json(record)))
}

pub async fn get_template_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    AxPath(id): AxPath<i64>,
) -> Result<Json<ThemeTemplateRecord>, AppError> {
    let repo = ThemeTemplateRepository::from_database(&db);
    let record = repo
        .get_by_id(id)?
        .ok_or_else(|| AppError::NotFound(format!("Template {} not found", id)))?;
    Ok(Json(record))
}

pub async fn update_template_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    AxPath(id): AxPath<i64>,
    Json(payload): Json<UpdateTemplateRequest>,
) -> Result<Json<ThemeTemplateRecord>, AppError> {
    if let Some(ref raw_layout) = payload.layout_json {
        super::repository::validate_layout_json_value(raw_layout)
            .map_err(|e| AppError::BadRequest(format!("Invalid layout_json: {e}")))?;
    }
    let repo = ThemeTemplateRepository::from_database(&db);
    let updated = repo
        .update(id, &payload)?
        .ok_or_else(|| AppError::NotFound(format!("Template {} not found", id)))?;
    db.invalidate_hot_cache("theme_template_updated");
    Ok(Json(updated))
}

pub async fn delete_template_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    AxPath(id): AxPath<i64>,
    Query(query): Query<DeleteTemplateQuery>,
) -> Result<Json<Value>, AppError> {
    let repo = ThemeTemplateRepository::from_database(&db);
    let force = query.force.unwrap_or(false);
    let deleted = repo.delete(id, force)?;
    if !deleted {
        return Err(AppError::NotFound(format!("Template {} not found", id)));
    }
    db.invalidate_hot_cache("theme_template_deleted");
    Ok(Json(serde_json::json!({
        "success": true,
        "id": id,
        "deleted": true,
        "permanent": force
    })))
}

pub async fn get_conditions_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    AxPath(id): AxPath<i64>,
) -> Result<Json<Vec<TemplateCondition>>, AppError> {
    let repo = ThemeTemplateRepository::from_database(&db);
    let _ = repo
        .get_by_id(id)?
        .ok_or_else(|| AppError::NotFound(format!("Template {} not found", id)))?;
    let conditions = repo.get_conditions(id)?;
    Ok(Json(conditions))
}

pub async fn set_conditions_handler(
    _auth: crate::auth::AdminUser,
    State(db): State<Database>,
    AxPath(id): AxPath<i64>,
    Json(payload): Json<SetConditionsPayload>,
) -> Result<Json<Vec<TemplateCondition>>, AppError> {
    let repo = ThemeTemplateRepository::from_database(&db);
    let _ = repo
        .get_by_id(id)?
        .ok_or_else(|| AppError::NotFound(format!("Template {} not found", id)))?;
    let updated = repo.set_conditions(id, &payload.conditions)?;
    db.invalidate_hot_cache("theme_template_conditions_updated");
    Ok(Json(updated))
}

pub async fn resolve_active_handler(
    crate::auth::OptionalAuthUser(auth): crate::auth::OptionalAuthUser,
    State(db): State<Database>,
    Query(query): Query<ActiveTemplateQuery>,
) -> Result<Json<ResolvedTemplatesResponse>, AppError> {
    let context = build_request_context(&db, &query, auth.as_ref())?;
    let repo = ThemeTemplateRepository::from_database(&db);
    let all_active = repo.list(&TemplateFilter {
        template_type: None,
        status: Some("publish".to_string()),
        is_active: Some(true),
    })?;

    let header = resolve_template_for_type(&all_active, TemplateType::Header, &context);
    let footer = resolve_template_for_type(&all_active, TemplateType::Footer, &context);
    let single = if context.post_type.as_deref() == Some("page") {
        resolve_template_for_type(&all_active, TemplateType::SinglePage, &context)
    } else {
        resolve_template_for_type(&all_active, TemplateType::SinglePost, &context)
    };
    let archive = if context.is_archive {
        resolve_template_for_type(&all_active, TemplateType::Archive, &context)
    } else {
        None
    };
    let error_404 = if context.is_404 {
        resolve_template_for_type(&all_active, TemplateType::Error404, &context)
    } else {
        None
    };

    let popups = all_active
        .into_iter()
        .filter(|t| t.template_type == TemplateType::Popup)
        .collect();

    Ok(Json(ResolvedTemplatesResponse {
        header,
        footer,
        single,
        archive,
        error_404,
        popups,
    }))
}

fn build_request_context(
    db: &Database,
    query: &ActiveTemplateQuery,
    auth: Option<&crate::auth::AuthUser>,
) -> Result<RequestContext, AppError> {
    let path = query
        .path
        .clone()
        .or_else(|| query.url.clone())
        .unwrap_or_else(|| "/".to_string());

    let is_front = path == "/" || path.is_empty();

    let mut ctx = RequestContext {
        path: path.clone(),
        post_id: query.post_id,
        post_type: query.post_type.clone(),
        is_front_page: is_front,
        is_archive: false,
        is_404: false,
        is_search: false,
        taxonomy_terms: Vec::new(),
        author_id: None,
    };

    if let (Some(tax), Some(tid)) = (&query.taxonomy, query.term_id) {
        ctx.taxonomy_terms.push(TaxonomyTermRef {
            taxonomy: tax.clone(),
            term_id: tid,
            slug: String::new(),
        });
        ctx.is_archive = true;
    }

    if let Some(pid) = ctx.post_id {
        if ctx.post_type.is_none() {
            if let Ok(Some(post)) = db.get_post_by_id(pid) {
                if crate::auth::can_view_post(&post, auth) {
                    ctx.post_type = Some(post.post_type);
                }
            }
        }
    }

    Ok(ctx)
}

#[cfg(test)]
mod tests {
    use crate::db::Database;
    use crate::models::{CreateRedirectRequest, FormSettings, PrivacySettings};
    use axum::{
        body::Body,
        http::{header, Request, StatusCode},
    };
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_template_routes_reject_invalid_layout_json_400_and_rewrite_200_and_dp_lead_guard()
    {
        let db = Database::new_in_memory().expect("in-memory db");

        // 1. Seed admin auth cookie for /wp-json/daypress/v1/templates
        let secret = db.get_auth_secret().expect("auth secret");
        let token = crate::auth::create_jwt_token(1, "admin", "http://localhost:8090", &secret, 1);

        let app = crate::create_app(db.clone());
        let bad_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/wp-json/daypress/v1/templates")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "title": "Bad Template",
                            "template_type": "header",
                            "layout_json": { "not": "a valid DaypressLayout" }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

        // 2. Test rewrite_200 targeting front page (must return 200 OK without 301 redirect!)
        let home_page = db
            .create_post(&crate::models::CreatePostRequest {
                title: "Home".to_string(),
                slug: Some("home".to_string()),
                content: "<p>Home Content</p>".to_string(),
                status: "publish".to_string(),
                post_type: "page".to_string(),
                ..Default::default()
            })
            .expect("create home");
        db.set_option("show_on_front", "page").unwrap();
        db.set_option("page_on_front", &home_page.id.to_string())
            .unwrap();

        db.create_redirect(&CreateRedirectRequest {
            source_path: "/".to_string(),
            target_url: "/home/".to_string(),
            status_code: 301,
            match_type: "exact".to_string(),
            query_match: "variant=brochure".to_string(),
            preserve_query: false,
            action_type: "rewrite_200".to_string(),
        })
        .expect("create rewrite_200");

        let rw_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/?variant=brochure")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rw_resp.status(), StatusCode::OK);
        let rw_body = String::from_utf8_lossy(
            &axum::body::to_bytes(rw_resp.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .to_string();
        assert!(rw_body.contains("Home Content"));

        // 3. Test dp_lead thank-you guard & Permissions-Policy
        db.update_privacy_settings(&PrivacySettings {
            permissions_policy_payment_origins: vec![
                "self".to_string(),
                "https://buswhisky.com".to_string(),
            ],
            ..Default::default()
        })
        .expect("update privacy");

        let ty_page = db
            .create_post(&crate::models::CreatePostRequest {
                title: "Bedankt".to_string(),
                slug: Some("bedankt".to_string()),
                content: "<p>Bedankt voor uw aanvraag</p>".to_string(),
                status: "publish".to_string(),
                post_type: "page".to_string(),
                ..Default::default()
            })
            .expect("create bedankt");
        db.save_form_record(&crate::models::CreateFormRequest {
            id: Some(5),
            title: "TY Form".to_string(),
            fields: vec![],
            settings: FormSettings {
                redirect_url: "/bedankt/".to_string(),
                thankyou_guard_enabled: true,
                ..Default::default()
            },
        })
        .expect("save form");

        // Missing dp_lead -> 302 to /
        let unauth_ty = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/bedankt/")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth_ty.status(), StatusCode::FOUND);
        assert_eq!(unauth_ty.headers().get(header::LOCATION).unwrap(), "/");

        // Valid dp_lead -> 200 OK with Cache-Control: no-store, private & Permissions-Policy
        let lead_tok = db.create_thankyou_token(5, ty_page.id, 900).expect("token");
        let ok_ty = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/bedankt/?dp_lead={lead_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_ty.status(), StatusCode::OK);
        assert_eq!(
            ok_ty.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store, private"
        );
        let pp = ok_ty
            .headers()
            .get("permissions-policy")
            .unwrap()
            .to_str()
            .unwrap();
        assert!(
            pp.contains(r#"payment=(self "https://buswhisky.com")"#),
            "{pp}"
        );

        // Replay of consumed dp_lead -> 302 to /
        let replay_ty = app
            .oneshot(
                Request::builder()
                    .uri(format!("/bedankt/?dp_lead={lead_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(replay_ty.status(), StatusCode::FOUND);
    }
}
