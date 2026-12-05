use axum::{extract::State, Json};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{error::AppResult, state::AppState};

#[derive(Serialize, ToSchema)]
pub struct Trade {
    pub id: i16,
    pub slug: String,
    pub name: String,
}

/// All trades.
#[utoipa::path(get, path = "/api/v1/trades", tag = "meta", responses((status = 200, body = [Trade])))]
pub async fn list(State(st): State<AppState>) -> AppResult<Json<Vec<Trade>>> {
    let trades = sqlx::query_as!(Trade, "select id, slug, name from trades order by id")
        .fetch_all(&st.db)
        .await?;
    Ok(Json(trades))
}
