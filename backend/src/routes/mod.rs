use axum::{
    http::{header, HeaderName, HeaderValue, Method},
    routing::{get, patch, post, put},
    Router,
};
use tower_http::{
    cors::{AllowOrigin, Any, CorsLayer},
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};

use crate::{openapi, state::AppState};

pub mod ai;
pub mod auth;
pub mod estimates;
pub mod health;
pub mod me;
pub mod requests;
pub mod trades;
pub mod uploads;
pub mod worker;
pub mod worker_profile;
pub mod workers;
pub mod ws;

const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// The full HTTP router: `/api/v1/*`, plus `/health` at the root for load balancers.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health::health))
        .route("/trades", get(trades::list))
        .route("/auth/otp/request", post(auth::request_otp))
        .route("/auth/otp/verify", post(auth::verify_otp))
        .route("/auth/refresh", post(auth::refresh))
        .route("/auth/logout", post(auth::logout))
        .route("/me", get(me::get_me).patch(me::patch_me))
        .route("/me/push-token", post(me::push_token))
        .route("/worker/profile", post(worker_profile::upsert_profile))
        .route("/worker/status", patch(worker_profile::set_status))
        .route("/worker/location", post(worker_profile::heartbeat))
        .route("/uploads/presign", post(uploads::presign))
        .route("/estimates", post(estimates::create))
        .route("/requests", post(requests::create))
        .route("/requests/preview-count", get(requests::preview_count))
        .route("/requests/mine", get(requests::mine))
        .route("/requests/{id}", get(requests::get_one))
        .route("/requests/{id}/cancel", post(requests::cancel))
        .route("/worker/feed", get(worker::feed))
        .route("/worker/requests/{id}/skip", post(worker::skip))
        .route("/worker/requests/{id}/offers", post(worker::create_offer))
        .route(
            "/worker/offers/{id}",
            put(worker::update_offer).delete(worker::withdraw_offer),
        )
        .route("/requests/{id}/accept", post(requests::accept))
        .route(
            "/requests/{id}/worker-location",
            get(requests::worker_location),
        )
        .route("/requests/{id}/rating", post(requests::rate))
        .route("/worker/jobs", get(worker::jobs))
        .route("/worker/jobs/{id}", get(worker::job))
        .route("/worker/jobs/{id}/start", post(worker::start))
        .route("/worker/jobs/{id}/complete", post(worker::complete))
        .route("/worker/jobs/{id}/cancel", post(worker::cancel))
        .route("/workers/{id}", get(workers::public_profile))
        .route("/ai/intake", post(ai::intake))
        .route("/ai/price-tier", post(ai::price_tier))
        .route("/ai/confirm", post(ai::confirm))
        .route("/ws", get(ws::ws));

    let cors = cors_layer(&state);

    Router::new()
        .route("/health", get(health::health))
        .nest("/api/v1", api)
        .with_state(state)
        .route("/api-docs/openapi.json", get(openapi::spec))
        .route("/docs", get(openapi::swagger_ui))
        .route("/docs/", get(openapi::swagger_ui))
        .layer(cors)
        .layer(PropagateRequestIdLayer::new(REQUEST_ID))
        .layer(TraceLayer::new_for_http())
        .layer(SetRequestIdLayer::new(REQUEST_ID, MakeRequestUuid))
}

fn cors_layer(state: &AppState) -> CorsLayer {
    if state.cfg.cors_permissive {
        return CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers(Any);
    }
    let origins: Vec<HeaderValue> = state
        .cfg
        .cors_origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
}
