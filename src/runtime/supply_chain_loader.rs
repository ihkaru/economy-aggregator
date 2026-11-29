//! Runtime Loader for the Persistent Supply-Chain Graph & Lead-Lag Analysis.

use std::path::Path;
use chrono::NaiveDate;

use serde::{Deserialize, Serialize};
use crate::core::supply_chain::SupplyChainManager;
use crate::core::types::AggregatorCandle;
use crate::features::analytics::{
    evaluate_supply_chain_lead_lag, SupplyChainAnalysisResponse, TradeSignal,
};
use crate::features::storage::LakeReader;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplyChainLeaderboardRow {
    pub target: String,
    pub backtest_start_date: String,
    pub as_of: String,
    pub latest_price: f64,
    pub signal: TradeSignal,
    pub current_position: f64,
    pub forecast_ret_pct: f64,
    pub strategy_sortino: f64,
    pub buy_hold_sortino: f64,
    pub strategy_sharpe: f64,
    pub buy_hold_sharpe: f64,
    pub strategy_pnl_pct: f64,
    pub buy_hold_pnl_pct: f64,
    pub strategy_cagr_pct: f64,
    pub buy_hold_cagr_pct: f64,
    pub strategy_max_dd_pct: f64,
    pub buy_hold_max_dd_pct: f64,
    pub strategy_max_underwater_days: usize,
    pub buy_hold_max_underwater_days: usize,
    pub oos_r2_pct: f64,
    pub total_trades: usize,
    pub last_event_date: String,
    pub last_event_action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossTickerSignalEvent {
    pub target: String,
    pub time: String,
    pub action: String, // "BUY_ENTRY" | "SELL_EXIT"
    pub signal: TradeSignal,
    pub price: f64,
    pub forecast_ret_pct: f64,
    pub position_after: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplyChainLeaderboardResponse {
    pub horizon_days: usize,
    pub data_start_date: Option<String>,
    pub run_start_date: Option<String>,
    pub fee_buy_pct: f64,
    pub fee_sell_pct: f64,
    pub round_trip_breakeven_pct: f64,
    pub no_pyramiding_enforced: bool,
    pub top5_by_sortino: Vec<String>,
    pub rows: Vec<SupplyChainLeaderboardRow>,
    pub all_signals: Vec<CrossTickerSignalEvent>,
}

pub fn build_supply_chain_leaderboard(
    lake_dir: &Path,
    as_of: NaiveDate,
    data_start_date: Option<NaiveDate>,
    run_start_date: Option<NaiveDate>,
    horizon_days: usize,
) -> Result<SupplyChainLeaderboardResponse, String> {
    if let (Some(ds), Some(rs)) = (data_start_date, run_start_date) {
        if rs < ds {
            return Err(format!(
                "Run start date ({}) cannot be earlier than Data start date ({}).",
                rs, ds
            ));
        }
    }
    let mgr = SupplyChainManager::new(lake_dir);
    let targets = mgr
        .load_or_seed()
        .map(|g| g.tech20_targets)
        .unwrap_or_default();

    let mut rows = Vec::new();
    let mut all_signals = Vec::new();
    let mut first_err: Option<String> = None;
    for t in targets {
        match build_supply_chain_analysis(lake_dir, &t, as_of, data_start_date, run_start_date, horizon_days, 365) {
            Ok(res) => {
                let (last_date, last_act) = res
                    .recent_signals
                    .first()
                    .map(|e| (e.time.clone(), e.action.clone()))
                    .unwrap_or_else(|| (res.as_of.clone(), "NONE".to_string()));
                for ev in &res.recent_signals {
                    all_signals.push(CrossTickerSignalEvent {
                        target: res.target.clone(),
                        time: ev.time.clone(),
                        action: ev.action.clone(),
                        signal: ev.signal,
                        price: ev.price,
                        forecast_ret_pct: ev.forecast_ret_pct,
                        position_after: ev.position_after,
                    });
                }
                rows.push(SupplyChainLeaderboardRow {
                    target: res.target,
                    backtest_start_date: res.backtest_start_date,
                    as_of: res.as_of,
                    latest_price: res.latest_price,
                    signal: res.signal,
                    current_position: res.current_position,
                    forecast_ret_pct: res.forecast_ret_pct,
                    strategy_sortino: res.strategy_sortino,
                    buy_hold_sortino: res.buy_hold_sortino,
                    strategy_sharpe: res.strategy_sharpe,
                    buy_hold_sharpe: res.buy_hold_sharpe,
                    strategy_pnl_pct: res.strategy_pnl_pct,
                    buy_hold_pnl_pct: res.buy_hold_pnl_pct,
                    strategy_cagr_pct: res.strategy_cagr_pct,
                    buy_hold_cagr_pct: res.buy_hold_cagr_pct,
                    strategy_max_dd_pct: res.strategy_max_dd_pct,
                    buy_hold_max_dd_pct: res.buy_hold_max_dd_pct,
                    strategy_max_underwater_days: res.strategy_max_underwater_days,
                    buy_hold_max_underwater_days: res.buy_hold_max_underwater_days,
                    oos_r2_pct: res.oos_r2_pct,
                    total_trades: res.total_trades,
                    last_event_date: last_date,
                    last_event_action: last_act,
                });
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }
    if rows.is_empty() {
        return Err(first_err.unwrap_or_else(|| "No targets satisfied date range sanity check.".to_string()));
    }
    rows.sort_by(|a, b| {
        b.strategy_sortino
            .partial_cmp(&a.strategy_sortino)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    all_signals.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.target.cmp(&b.target)));
    all_signals.truncate(500);
    let top5_by_sortino = rows.iter().take(5).map(|r| r.target.clone()).collect();
    Ok(SupplyChainLeaderboardResponse {
        horizon_days,
        data_start_date: data_start_date.map(|d| d.format("%Y-%m-%d").to_string()),
        run_start_date: run_start_date.map(|d| d.format("%Y-%m-%d").to_string()),
        fee_buy_pct: 0.4,
        fee_sell_pct: 0.4,
        round_trip_breakeven_pct: 0.8,
        no_pyramiding_enforced: true,
        top5_by_sortino,
        rows,
        all_signals,
    })
}

pub fn build_supply_chain_analysis(
    lake_dir: &Path,
    target: &str,
    as_of: NaiveDate,
    data_start_date: Option<NaiveDate>,
    run_start_date: Option<NaiveDate>,
    horizon_days: usize,
    range_days: usize,
) -> Result<SupplyChainAnalysisResponse, String> {
    let tgt = target.trim().to_ascii_uppercase();
    let mgr = SupplyChainManager::new(lake_dir);
    let suppliers = mgr.suppliers_for(&tgt);

    let read_px = |sym: &str| -> Vec<AggregatorCandle> {
        let mut cs = LakeReader::read_candles(lake_dir, Some("equities"), sym, "1d", None, None)
            .unwrap_or_default();
        cs.retain(|c| c.timestamp_utc.date_naive() <= as_of);
        cs.sort_by_key(|c| c.timestamp_utc);
        cs
    };

    let target_candles = read_px(&tgt);
    if target_candles.is_empty() {
        return Err(format!("No lakehouse candles found for target '{}'.", tgt));
    }
    let supplier_candles: Vec<(String, Vec<AggregatorCandle>)> = suppliers
        .into_iter()
        .filter(|s| !s.eq_ignore_ascii_case(&tgt))
        .map(|s| {
            let cs = read_px(&s);
            (s, cs)
        })
        .filter(|(_, cs)| !cs.is_empty())
        .collect();

    let tnx_candles = read_px("^TNX");
    let shy_candles = read_px("SHY");
    evaluate_supply_chain_lead_lag(
        &tgt,
        as_of,
        data_start_date,
        run_start_date,
        horizon_days,
        range_days,
        &target_candles,
        &supplier_candles,
        &tnx_candles,
        &shy_candles,
    )
}
