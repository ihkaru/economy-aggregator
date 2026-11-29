//! Serving endpoints for Shannon's Demon + Macro Shield Portfolio Analytics:
//! - `GET /v1/analytics/shannon-kelly?asset_a=TSM&asset_b=BNBUSDT&start_date=2018-01-02`

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::{NaiveDate, Utc};
use serde::Deserialize;
use std::sync::Arc;

use crate::features::serving::rest::AppState;
use crate::runtime::build_shannon_kelly_analysis;

#[derive(Debug, Deserialize)]
pub struct ShannonKellyQuery {
    pub asset_a: Option<String>,
    pub asset_b: Option<String>,
    pub start_date: Option<String>,
    pub as_of: Option<String>,
}

pub async fn query_shannon_kelly_handler(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ShannonKellyQuery>,
) -> impl IntoResponse {
    let asset_a = q
        .asset_a
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("TSM")
        .to_ascii_uppercase();
    let asset_b = q
        .asset_b
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("BNBUSDT")
        .to_ascii_uppercase();
    let start_date = q
        .start_date
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(2018, 1, 2).unwrap());
    let as_of = q
        .as_of
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or_else(|| Utc::now().date_naive());

    let lake_dir = state.config.lake_dir.clone();
    let res = tokio::task::spawn_blocking(move || {
        build_shannon_kelly_analysis(&lake_dir, &asset_a, &asset_b, start_date, as_of)
    })
    .await;

    match res {
        Ok(Ok(data)) => (StatusCode::OK, Json(data)).into_response(),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Task join error: {}", e) })),
        )
            .into_response(),
    }
}
