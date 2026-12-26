//! Serving endpoints for Shannon's Demon + Macro Shield Portfolio Analytics & Persistent Pair Registry:
//! - `GET    /v1/shannon-kelly/pairs`
//! - `POST   /v1/shannon-kelly/pairs` (persists pair AND auto-subscribes both tickers)
//! - `DELETE /v1/shannon-kelly/pairs`
//! - `GET    /v1/analytics/shannon-kelly`
//! - `GET    /v1/analytics/shannon-kelly/leaderboard`

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::{NaiveDate, Utc};
use serde::Deserialize;
use std::sync::Arc;

use crate::core::shannon_kelly_pairs::ShannonKellyPairManager;
use crate::core::subscription::SubscriptionItem;
use crate::features::serving::rest::AppState;
use crate::runtime::{build_shannon_kelly_analysis, build_shannon_kelly_leaderboard};

#[derive(Debug, Deserialize)]
pub struct UpsertShannonKellyPairReq {
    pub asset_a: Option<String>,
    pub asset_b: String,
    pub sector_b: Option<String>,
    pub notes: Option<String>,
    pub pre_2018: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteShannonKellyPairQuery {
    pub asset_a: Option<String>,
    pub asset_b: String,
}

#[derive(Debug, Deserialize)]
pub struct ShannonKellyQuery {
    pub asset_a: Option<String>,
    pub asset_b: Option<String>,
    pub data_start: Option<String>,
    pub run_start: Option<String>,
    pub start_date: Option<String>,
    pub as_of: Option<String>,
}

fn infer_asset_class(sym: &str) -> (&'static str, &'static str) {
    let u = sym.trim().to_ascii_uppercase();
    if u.ends_with("USDT") {
        ("crypto", "binance")
    } else if matches!(u.as_str(), "GLD" | "SLV" | "USO" | "UNG") {
        ("commodities", "yahoo")
    } else {
        ("equities", "yahoo")
    }
}

pub async fn get_shannon_kelly_pairs_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let mgr = ShannonKellyPairManager::new(&state.config.lake_dir);
    match mgr.load_or_seed() {
        Ok(reg) => (StatusCode::OK, Json(reg)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn upsert_shannon_kelly_pair_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<UpsertShannonKellyPairReq>,
) -> impl IntoResponse {
    let a = req
        .asset_a
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("TSM")
        .to_ascii_uppercase();
    let b = req.asset_b.trim().to_ascii_uppercase();
    if b.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "asset_b is required" })),
        )
            .into_response();
    }

    let mgr = ShannonKellyPairManager::new(&state.config.lake_dir);
    let sector = req.sector_b.as_deref().unwrap_or("Custom");
    let notes = req.notes.as_deref().unwrap_or("Added via Shannon Kelly UI");
    let pre_18 = req.pre_2018.unwrap_or(true);

    let (reg, status) = match mgr.upsert_pair(&a, &b, sector, notes, pre_18) {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };

    // Auto-subscribe both tickers in SubscriptionManager so catch-up keeps them fresh
    let mut subscribed = Vec::new();
    for sym in [&a, &b] {
        let (ac, src) = infer_asset_class(sym);
        if state
            .sub_manager
            .subscribe(SubscriptionItem {
                source: src.to_string(),
                symbol: sym.clone(),
                asset_class: ac.to_string(),
                timeframes: vec!["1d".to_string()],
                enabled: true,
                poll_interval_secs: Some(14_400),
                created_at_utc: Utc::now().to_rfc3339(),
            })
            .is_ok()
        {
            subscribed.push(sym.clone());
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": status,
            "subscribed": subscribed,
            "registry": reg,
        })),
    )
        .into_response()
}

pub async fn delete_shannon_kelly_pair_handler(
    State(state): State<Arc<AppState>>,
    Query(q): Query<DeleteShannonKellyPairQuery>,
) -> impl IntoResponse {
    let a = q.asset_a.as_deref().unwrap_or("TSM").trim().to_ascii_uppercase();
    let b = q.asset_b.trim().to_ascii_uppercase();
    let mgr = ShannonKellyPairManager::new(&state.config.lake_dir);
    match mgr.delete_pair(&a, &b) {
        Ok((reg, removed)) => (
            StatusCode::OK,
            Json(serde_json::json!({ "removed": removed, "registry": reg })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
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
    let data_start = q
        .data_start
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok());
    let run_start = q
        .run_start
        .as_deref()
        .or(q.start_date.as_deref())
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(2018, 1, 2).unwrap());
    let as_of = q
        .as_of
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or_else(|| Utc::now().date_naive());

    let lake_dir = state.config.lake_dir.clone();
    let res = tokio::task::spawn_blocking(move || {
        build_shannon_kelly_analysis(&lake_dir, &asset_a, &asset_b, data_start, run_start, as_of)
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

pub async fn query_shannon_kelly_leaderboard_handler(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ShannonKellyQuery>,
) -> impl IntoResponse {
    let data_start = q
        .data_start
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok());
    let run_start = q
        .run_start
        .as_deref()
        .or(q.start_date.as_deref())
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(2018, 1, 2).unwrap());
    let as_of = q
        .as_of
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or_else(|| Utc::now().date_naive());

    let lake_dir = state.config.lake_dir.clone();
    let res = tokio::task::spawn_blocking(move || {
        build_shannon_kelly_leaderboard(&lake_dir, data_start, run_start, as_of)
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
