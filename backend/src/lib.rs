//! Kaarigar MVP1 backend.

pub mod ai;
pub mod auth;
pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod extract;
pub mod jobs;
pub mod models;
pub mod openapi;
pub mod routes;
pub mod services;
pub mod state;
pub mod telemetry;

pub use routes::router;
pub use state::AppState;

/// Embedded migrations (`backend/migrations`).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");
