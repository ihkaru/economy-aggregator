//! Runtime composition loader for Shannon's Demon + Macro Shield analytics and leaderboard.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::core::shannon_kelly_pairs::ShannonKellyPairManager;
use crate::features::analytics::{
    evaluate_shannon_kelly, DataSourceInfo, ShannonKellyResponse, ShannonPricePoint,
};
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

fn read_symbol_with_meta(
    lake_dir: &Path,
    sym: &str,
    as_of: NaiveDate,
) -> (Vec<ShannonPricePoint>, String, String) {
    let classes = [Some("equities"), Some("crypto"), Some("commodities"), Some("forex"), None];
    for ac in classes {
        let mut cs = LakeReader::read_candles(lake_dir, ac, sym, "1d", None, None).unwrap_or_default();
        if !cs.is_empty() {
            cs.retain(|c| c.timestamp_utc.date_naive() <= as_of);
            cs.sort_by_key(|c| c.timestamp_utc);
            cs.dedup_by_key(|c| c.timestamp_utc.date_naive());
            let ac_name = ac.unwrap_or("lakehouse").to_string();
            let provider = if ac == Some("crypto") {
                "Binance Lakehouse (1d)"
            } else {
                "Yahoo Finance Lakehouse (1d)"
            }
            .to_string();
            let pts = cs
                .into_iter()
                .map(|c| ShannonPricePoint {
                    date: c.timestamp_utc.date_naive(),
                    close: c.close,
                })
                .collect();
            return (pts, ac_name, provider);
        }
    }
    (Vec::new(), "missing".to_string(), "Unavailable".to_string())
}

fn read_symbol_series(lake_dir: &Path, sym: &str, as_of: NaiveDate) -> Vec<ShannonPricePoint> {
    read_symbol_with_meta(lake_dir, sym, as_of).0
}

fn make_source_info(
    sym: &str,
    role: &str,
    provider: String,
    asset_class: String,
    pts: &[ShannonPricePoint],
) -> DataSourceInfo {
    DataSourceInfo {
        symbol: sym.to_string(),
        role: role.to_string(),
        provider,
        asset_class,
        bars: pts.len(),
        first_date: pts.first().map(|p| p.date.format("%Y-%m-%d").to_string()).unwrap_or_default(),
        last_date: pts.last().map(|p| p.date.format("%Y-%m-%d").to_string()).unwrap_or_default(),
    }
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

    let (series_a, ac_a, prov_a) = read_symbol_with_meta(lake_dir, &a, as_of);
    if series_a.is_empty() {
        return Err(format!("No lakehouse daily candles found for '{}'.", a));
    }
    let (series_b, ac_b, prov_b) = read_symbol_with_meta(lake_dir, &b, as_of);
    if series_b.is_empty() {
        return Err(format!("No lakehouse daily candles found for '{}'.", b));
    }

    let (move_s, ac_m, prov_m) = read_symbol_with_meta(lake_dir, "^MOVE", as_of);
    let (shy_s, ac_s, prov_s) = read_symbol_with_meta(lake_dir, "SHY", as_of);
    let (hyg_s, ac_h, prov_h) = read_symbol_with_meta(lake_dir, "HYG", as_of);
    let (lqd_s, ac_l, prov_l) = read_symbol_with_meta(lake_dir, "LQD", as_of);
    let (tnx_s, ac_t, prov_t) = read_symbol_with_meta(lake_dir, "^TNX", as_of);

    let mut res = evaluate_shannon_kelly(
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
    )?;

    res.data_sources = vec![
        make_source_info(&a, "Core Asset (TSM)", prov_a, ac_a, &series_a),
        make_source_info(&b, "Complementary Asset X", prov_b, ac_b, &series_b),
        make_source_info("^MOVE", "Macro: Bond Volatility (>120)", prov_m, ac_m, &move_s),
        make_source_info("SHY", "Macro: 1-3Y Treasury (63d <-1%)", prov_s, ac_s, &shy_s),
        make_source_info("HYG", "Macro: High-Yield Credit (21d)", prov_h, ac_h, &hyg_s),
        make_source_info("LQD", "Macro: Inv-Grade Credit (21d)", prov_l, ac_l, &lqd_s),
        make_source_info("^TNX", "Macro: 10Y Yield Shock (21d >+0.50)", prov_t, ac_t, &tnx_s),
    ];

    Ok(res)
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
