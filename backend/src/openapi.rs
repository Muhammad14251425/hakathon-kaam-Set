//! OpenAPI document (served as JSON at `/api-docs/openapi.json`, Swagger UI at `/docs`).

use axum::{response::Html, Json};
use utoipa::{
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
    Modify, OpenApi,
};

use crate::{error, models, routes, services};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "KAAMSET API",
        version = "1.0.0",
        description = "MVP1 API for KAAMSET, a marketplace for home and vehicle repair work in Karachi. \
            All routes are under `/api/v1`. Errors: `{\"error\":{\"code\",\"message\"}}`. \
            Realtime events: WebSocket `/api/v1/ws?token=<access token>` (see docs/API.md)."
    ),
    paths(
        routes::health::health,
        routes::trades::list,
        routes::auth::request_otp,
        routes::auth::verify_otp,
        routes::auth::refresh,
        routes::auth::logout,
        routes::me::get_me,
        routes::me::patch_me,
        routes::me::push_token,
        routes::worker_profile::upsert_profile,
        routes::worker_profile::set_status,
        routes::worker_profile::heartbeat,
        routes::uploads::presign,
        routes::estimates::create,
        routes::requests::preview_count,
        routes::requests::create,
        routes::requests::mine,
        routes::requests::get_one,
        routes::requests::cancel,
        routes::requests::accept,
        routes::requests::worker_location,
        routes::requests::rate,
        routes::worker::feed,
        routes::worker::skip,
        routes::worker::create_offer,
        routes::worker::update_offer,
        routes::worker::withdraw_offer,
        routes::worker::jobs,
        routes::worker::job,
        routes::worker::start,
        routes::worker::complete,
        routes::worker::cancel,
        routes::workers::public_profile,
        routes::ws::ws,
        routes::ai::intake,
        routes::ai::price_tier,
        routes::ai::confirm,
    ),
    components(schemas(
        error::ErrorBody,
        error::ErrorDetail,
        models::Role,
        models::User,
        models::WorkerProfile,
        models::WorkerPublic,
        models::Offer,
        models::JobRequest,
        models::RequestSummary,
        models::MyOffer,
        models::FeedItem,
        models::WorkerJob,
        models::RatingView,
        models::WorkerRatingView,
        models::RequestStatus,
        models::OfferStatus,
        services::estimate::Estimate,
        services::storage::UploadKind,
        crate::ai::types::Problem,
        crate::ai::types::PriceTier,
        crate::ai::types::AiIntake,
        crate::ai::types::Turn,
        crate::ai::types::MediaRef,
    )),
    modifiers(&BearerAuth),
    tags(
        (name = "meta"), (name = "auth"), (name = "me"), (name = "uploads"),
        (name = "requests", description = "Customer side"),
        (name = "worker", description = "Worker side"),
        (name = "realtime"),
        (name = "ai", description = "AI problem intake")
    )
)]
pub struct ApiDoc;

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            ),
        );
    }
}

/// `GET /api-docs/openapi.json`
pub async fn spec() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}

/// `GET /docs`: Swagger UI loaded from a CDN (keeps the image small) pointed at our spec.
pub async fn swagger_ui() -> Html<&'static str> {
    Html(
        r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>KAAMSET API</title>
  <link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist@5/swagger-ui.css" />
</head>
<body>
  <div id="swagger-ui"></div>
  <script src="https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js" crossorigin></script>
  <script>
    window.ui = SwaggerUIBundle({ url: "/api-docs/openapi.json", dom_id: "#swagger-ui", persistAuthorization: true });
  </script>
</body>
</html>"##,
    )
}
