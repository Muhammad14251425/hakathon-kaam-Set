//! API response types. These mirror the contract in `docs/PLAN.md` exactly.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Customer,
    Worker,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct User {
    pub id: Uuid,
    pub phone: String,
    pub name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WorkerProfile {
    pub user_id: Uuid,
    pub trade_slug: String,
    pub trade_name: String,
    pub cnic: Option<String>,
    pub experience_years: Option<i16>,
    pub bio: Option<String>,
    pub base_lat: f64,
    pub base_lng: f64,
    pub base_area_name: String,
    /// 1, 3 or 5
    pub work_radius_km: i16,
    pub is_online: bool,
    pub thumbs_up: i32,
    pub thumbs_down: i32,
    pub jobs_completed: i32,
    /// null when the worker has no ratings yet
    pub pct_positive: Option<f64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WorkerPublic {
    pub id: Uuid,
    pub name: Option<String>,
    pub trade_slug: String,
    pub trade_name: String,
    pub thumbs_up: i32,
    pub thumbs_down: i32,
    pub pct_positive: Option<f64>,
    pub jobs_completed: i32,
    pub experience_years: Option<i16>,
}

/// Page of results with an opaque cursor for the next page.
#[derive(Debug, Serialize, ToSchema)]
pub struct Page<T: ToSchema> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

pub use crate::ai::types::AiIntake;
pub use crate::domain::status::{OfferStatus, RequestStatus};
pub use crate::services::estimate::Estimate;

/// `now`, `this_evening` or `tomorrow`.
pub type WhenSlot = String;

/// An offer as the customer sees it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Offer {
    pub id: Uuid,
    pub request_id: Uuid,
    pub worker: WorkerPublic,
    pub price_pkr: i32,
    pub eta_minutes: i32,
    pub voice_url: Option<String>,
    pub note: Option<String>,
    pub status: OfferStatus,
    pub distance_km: f64,
    pub best_match_score: f64,
    pub is_best_match: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RatingView {
    pub is_positive: bool,
    pub tags: Vec<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WorkerRatingView {
    pub is_positive: bool,
    pub tags: Vec<String>,
}

/// A request as its owner (the customer) sees it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JobRequest {
    pub id: Uuid,
    pub status: RequestStatus,
    pub trade_slug: String,
    pub trade_name: String,
    pub description: Option<String>,
    pub voice_url: Option<String>,
    pub media_urls: Vec<String>,
    pub lat: f64,
    pub lng: f64,
    pub address_text: String,
    pub area_name: String,
    pub search_radius_km: i16,
    pub when_slot: WhenSlot,
    pub ai_estimate: Option<Estimate>,
    /// Confirmed AI intake; null for manual requests.
    pub ai_intake: Option<AiIntake>,
    /// Active and accepted offers, sorted by best_match_score desc.
    pub offers: Vec<Offer>,
    pub accepted_offer: Option<Offer>,
    pub accepted_worker_phone: Option<String>,
    /// Only once accepted, only to the customer.
    pub start_code: Option<String>,
    pub rating: Option<RatingView>,
    pub created_at: DateTime<Utc>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    /// Only on `POST /requests`: how many workers were notified.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dispatched_count: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RequestSummary {
    pub id: Uuid,
    pub status: RequestStatus,
    pub trade_slug: String,
    pub trade_name: String,
    pub area_name: String,
    pub description: Option<String>,
    pub offer_count: i64,
    pub accepted_price_pkr: Option<i32>,
    pub worker_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// The worker's own offer.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MyOffer {
    pub id: Uuid,
    pub price_pkr: i32,
    pub eta_minutes: i32,
    pub note: Option<String>,
    pub voice_url: Option<String>,
    pub status: OfferStatus,
}

/// A request as a worker sees it BEFORE accept: never lat/lng/address_text.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FeedItem {
    pub id: Uuid,
    pub status: RequestStatus,
    pub trade_slug: String,
    pub trade_name: String,
    pub description: Option<String>,
    pub voice_url: Option<String>,
    pub media_urls: Vec<String>,
    pub area_name: String,
    pub distance_km: f64,
    pub when_slot: WhenSlot,
    pub ai_estimate: Option<Estimate>,
    /// Confirmed AI intake; null for manual requests.
    pub ai_intake: Option<AiIntake>,
    pub created_at: DateTime<Utc>,
    pub my_offer: Option<MyOffer>,
}

/// A job as the accepted worker sees it (exact location revealed).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WorkerJob {
    pub id: Uuid,
    pub status: RequestStatus,
    pub trade_slug: String,
    pub trade_name: String,
    pub description: Option<String>,
    pub voice_url: Option<String>,
    pub lat: f64,
    pub lng: f64,
    pub address_text: String,
    pub area_name: String,
    pub customer_first_name: Option<String>,
    pub customer_phone: String,
    pub price_pkr: i32,
    pub eta_minutes: i32,
    pub accepted_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub rating: Option<WorkerRatingView>,
}
