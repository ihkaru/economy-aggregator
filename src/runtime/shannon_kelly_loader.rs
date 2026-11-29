//! Runtime composition loader for Shannon's Demon + Macro Shield analytics and leaderboard.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::core::shannon_kelly_pairs::ShannonKellyPairManager;
use crate::features::analytics::{evaluate_shannon_kelly, ShannonKellyResponse, ShannonPricePoint};
use crate::features::storage::LakeReader;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShannonKellyLeaderboardRow {
    pub asset_a: String,
    pub asset_b: String,
    pub sector_b: String,
    pub pre_2018: bool,
    pub start_date: String,
    pub end_date: String,
    pub low_dd_cagr_pct: f64,
    pub low_dd_sharpe: f64,
    pub low_dd_max_dd_pct: f64,
    pub low_dd_cap_uw_days: usize,
    pub low_dd_signal: String,
    pub high_cagr_pct: f64,
    pub high_sharpe: f64,
    pub high_max_dd_pct: f64,
    pub high_cap_uw_days: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShannonKellyLeaderboardResponse {
    pub data_start_date: Option<String>,
    pub run_start_date: String,
    pub fee_rate_pct: f64,
    pub rows: Vec<ShannonKellyLeaderboardRow>,
}

fn read_symbol_series(lake_dir: &Path, sym: &str, as_of: NaiveDate) -> Vec<ShannonPricePoint> {
    let classes = [Some("equities"), Some("crypto"), Some("commodities"), Some("forex"), None];
    for ac in classes {
        let mut cs = LakeReader::read_candles(lake_dir, ac, sym, "1d", None, None).unwrap_or_default();
        if !cs.is_empty() {
            cs.retain(|c| c.timestamp_utc.date_naive() <= as_of);
            cs.sort_by_key(|c| c.timestamp_utc);
            cs.dedup_by_key(|c| c.timestamp_utc.date_naive());
            return cs
                .into_iter()
                .map(|c| ShannonPricePoint {
                    date: c.timestamp_utc.date_naive(),
                    close: c.close,
                })
                .collect();
        }
    }
    Vec::new()
}

pub fn build_shannon_kelly_analysis(
    lake_dir: &Path,
    asset_a: &str,
    asset_b: &str,
    data_start: Option<NaiveDate>,
    run_start: NaiveDate,
    as_of: NaiveDate,
) -> Result<ShannonKellyResponse, String> {
    let a = asset_a.trim().to_ascii_uppercase();
    let b = asset_b.trim().to_ascii_uppercase();

    let series_a = read_symbol_series(lake_dir, &a, as_of);
    if series_a.is_empty() {
        return Err(format!("No lakehouse daily candles found for '{}'.", a));
    }
    let series_b = read_symbol_series(lake_dir, &b, as_of);
    if series_b.is_empty() {
        return Err(format!("No lakehouse daily candles found for '{}'.", b));
    }

    let move_s = read_symbol_series(lake_dir, "^MOVE", as_of);
    let shy_s = read_symbol_series(lake_dir, "SHY", as_of);
    let hyg_s = read_symbol_series(lake_dir, "HYG", as_of);
    let lqd_s = read_symbol_series(lake_dir, "LQD", as_of);
    let tnx_s = read_symbol_series(lake_dir, "^TNX", as_of);

    evaluate_shannon_kelly(
        &a,
        &b,
        data_start,
        run_start,
        &series_a,
        &series_b,
        &move_s,
        &shy_s,
        &hyg_s,
        &lqd_s,
        &tnx_s,
    )
}

pub fn build_shannon_kelly_leaderboard(
    lake_dir: &Path,
    data_start: Option<NaiveDate>,
    run_start: NaiveDate,
    as_of: NaiveDate,
) -> Result<ShannonKellyLeaderboardResponse, String> {
    let mgr = ShannonKellyPairManager::new(lake_dir);
    let reg = mgr.load_or_seed().map_err(|e| e.to_string())?;

    let move_s = read_symbol_series(lake_dir, "^MOVE", as_of);
    let shy_s = read_symbol_series(lake_dir, "SHY", as_of);
    let hyg_s = read_symbol_series(lake_dir, "HYG", as_of);
    let lqd_s = read_symbol_series(lake_dir, "LQD", as_of);
    let tnx_s = read_symbol_series(lake_dir, "^TNX", as_of);

    let mut rows = Vec::new();
    for pair in reg.pairs {
        let sa = read_symbol_series(lake_dir, &pair.asset_a, as_of);
        let sb = read_symbol_series(lake_dir, &pair.asset_b, as_of);
        if sa.is_empty() || sb.is_empty() {
            continue;
        }
        if let Ok(res) = evaluate_shannon_kelly(
            &pair.asset_a,
            &pair.asset_b,
            data_start,
            run_start,
            &sa,
            &sb,
            &move_s,
            &shy_s,
            &hyg_s,
            &lqd_s,
            &tnx_s,
        ) {
            rows.push(ShannonKellyLeaderboardRow {
                asset_a: res.asset_a,
                asset_b: res.asset_b,
                sector_b: pair.sector_b,
                pre_2018: pair.pre_2018,
                start_date: res.start_date,
                end_date: res.end_date,
                low_dd_cagr_pct: res.low_dd.cagr_pct,
                low_dd_sharpe: res.low_dd.sharpe,
                low_dd_max_dd_pct: res.low_dd.max_drawdown_pct,
                low_dd_cap_uw_days: res.low_dd.cap_underwater_days,
                low_dd_signal: res.low_dd.current_signal,
                high_cagr_pct: res.high_cagr.cagr_pct,
                high_sharpe: res.high_cagr.sharpe,
                high_max_dd_pct: res.high_cagr.max_drawdown_pct,
                high_cap_uw_days: res.high_cagr.cap_underwater_days,
            });
        }
    }

    rows.sort_by(|a, b| {
        b.low_dd_sharpe
            .partial_cmp(&a.low_dd_sharpe)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(ShannonKellyLeaderboardResponse {
        data_start_date: data_start.map(|d| d.format("%Y-%m-%d").to_string()),
        run_start_date: run_start.format("%Y-%m-%d").to_string(),
        fee_rate_pct: 0.4,
        rows,
    })
}
