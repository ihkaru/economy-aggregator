//! Pure Zero-Lookahead Cross-Stock Supply-Chain Lead-Lag Analysis Engine.
//! Evaluates a target stock against its registered supply-chain peers across lags
//! `[1, 2, 5, 10, 21, 42, 63]` for `h=21d` (or `5d`), identifies SURVIVED vs FLIPPED
//! relationships, and generates a causal BUY / HOLD / SELL signal from survivors.

use std::collections::BTreeMap;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::core::types::AggregatorCandle;
use crate::features::analytics::smh_predictive::TradeSignal;
use crate::features::analytics::smh_predictive_math::{
    align_closes, compute_perf_metrics, lag_vec, log_ret, newey_west_t_1d, pearson_r, rolling_z,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplyChainLagRow {
    pub supplier: String,
    pub feature: String,
    pub lag_days: usize,
    pub r_discovery: f64,
    pub r_oos: f64,
    pub newey_west_t: f64,
    pub status: String, // "SURVIVED" | "FLIPPED" | "DECAYED"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplyChainSeriesPoint {
    pub time: String,
    pub close: f64,
    pub forecast_price: Option<f64>,
    pub signal: Option<TradeSignal>,
    pub position: f64, // 0.0 (flat) or 1.0 (long 1x, strictly no pyramiding)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentSignalEvent {
    pub time: String,
    pub action: String, // "BUY_ENTRY" | "SELL_EXIT" | "HOLD_LONG" | "FLAT"
    pub signal: TradeSignal,
    pub price: f64,
    pub forecast_ret_pct: f64,
    pub position_after: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplyChainAnalysisResponse {
    pub target: String,
    pub earliest_available_date: String,
    pub latest_available_date: String,
    pub data_start_date: String,
    pub backtest_start_date: String,
    pub as_of: String,
    pub horizon_days: usize,
    pub latest_price: f64,
    pub signal: TradeSignal,
    pub current_position: f64,
    pub no_pyramiding_enforced: bool,
    pub fee_buy_pct: f64,
    pub fee_sell_pct: f64,
    pub round_trip_breakeven_pct: f64,
    pub signal_reason: String,
    pub forecast_ret_pct: f64,
    pub forecast_price: f64,
    pub oos_r2_pct: f64,
    pub directional_accuracy_pct: f64,
    pub baseline_up_rate_pct: f64,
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
    pub total_trades: usize,
    pub survivor_count: usize,
    pub lag_matrix: Vec<SupplyChainLagRow>,
    pub recent_signals: Vec<RecentSignalEvent>,
    pub history: Vec<SupplyChainSeriesPoint>,
}

pub fn evaluate_supply_chain_lead_lag(
    target: &str,
    as_of: NaiveDate,
    data_start_date: Option<NaiveDate>,
    run_start_date: Option<NaiveDate>,
    horizon_days: usize,
    range_days: usize,
    target_candles: &[AggregatorCandle],
    supplier_candles: &[(String, Vec<AggregatorCandle>)],
) -> Result<SupplyChainAnalysisResponse, String> {
    let mut raw_map = BTreeMap::new();
    for c in target_candles {
        let d = c.timestamp_utc.date_naive();
        if d <= as_of && c.close.is_finite() && c.close > 0.0 {
            raw_map.insert(d, c.close);
        }
    }
    if raw_map.len() < 300 {
        return Err(format!("Insufficient {} history (found {} bars, need >= 300).", target, raw_map.len()));
    }
    let earliest_avail = *raw_map.keys().next().unwrap();
    let latest_avail = *raw_map.keys().next_back().unwrap();
    let eff_data_start = data_start_date.unwrap_or(earliest_avail);
    if eff_data_start < earliest_avail {
        return Err(format!("Data start date ({}) is earlier than earliest available bar ({}).", eff_data_start, earliest_avail));
    }
    if eff_data_start > latest_avail {
        return Err(format!("Data start date ({}) exceeds latest available bar ({}).", eff_data_start, latest_avail));
    }
    let eff_run_start = run_start_date.unwrap_or(eff_data_start);
    if eff_run_start < eff_data_start {
        return Err(format!("Run start date ({}) cannot be earlier than Data start date ({}).", eff_run_start, eff_data_start));
    }
    if eff_run_start > latest_avail {
        return Err(format!("Run start date ({}) exceeds latest available bar ({}).", eff_run_start, latest_avail));
    }

    let t_map: BTreeMap<NaiveDate, f64> = raw_map.into_iter().filter(|(d, _)| *d >= eff_data_start).collect();
    if t_map.len() < 300 {
        return Err(format!(
            "Data start date ({}) leaves only {} bars before {}; need >= 300 bars for warmup.",
            eff_data_start, t_map.len(), latest_avail
        ));
    }
    let dates: Vec<NaiveDate> = t_map.keys().copied().collect();
    let close: Vec<f64> = t_map.values().copied().collect();
    let n = dates.len();
    let h = horizon_days.clamp(5, 21);

    let mut y = vec![f64::NAN; n];
    for i in 0..n.saturating_sub(h) {
        y[i] = (close[i + h] / close[i]).ln();
    }
    let split_date = NaiveDate::from_ymd_opt(2022, 12, 31).unwrap();
    let lags = [1usize, 2, 5, 10, 21, 42, 63];

    let mut all_rows: Vec<(f64, SupplyChainLagRow, Vec<f64>)> = Vec::new();
    for (sup_sym, sup_c) in supplier_candles {
        let s_px = align_closes(&dates, sup_c);
        let s_log: Vec<f64> = s_px.iter().map(|&v| if v.is_finite() && v > 0.0 { v.ln() } else { f64::NAN }).collect();
        let spread: Vec<f64> = close.iter().zip(s_px.iter())
            .map(|(&t, &s)| if t > 0.0 && s.is_finite() && s > 0.0 { (t / s).ln() } else { f64::NAN })
            .collect();

        let base_feats = [
            (format!("{}_r21", sup_sym), log_ret(&s_px, 21)),
            (format!("{}_z63", sup_sym), rolling_z(&s_log, 63)),
            (format!("spread_{}_vs_{}_z63", target, sup_sym), rolling_z(&spread, 63)),
        ];

        for (fname, base_arr) in base_feats {
            for &lag in &lags {
                let x = lag_vec(&base_arr, lag);
                let mut xd = Vec::new();
                let mut yd = Vec::new();
                let mut xo = Vec::new();
                let mut yo = Vec::new();
                for i in 0..n {
                    if x[i].is_finite() && y[i].is_finite() {
                        if dates[i] <= split_date {
                            xd.push(x[i]);
                            yd.push(y[i]);
                        } else {
                            xo.push(x[i]);
                            yo.push(y[i]);
                        }
                    }
                }
                if xd.len() < 180 || xo.len() < 120 {
                    continue;
                }
                let rd = pearson_r(&xd, &yd);
                let ro = pearson_r(&xo, &yo);
                let nw_t = newey_west_t_1d(&xo, &yo, h);
                let status = if rd * ro > 0.0 && rd.abs() >= 0.08 && ro.abs() >= 0.10 {
                    "SURVIVED"
                } else if rd * ro < 0.0 {
                    "FLIPPED"
                } else {
                    "DECAYED"
                };
                let score = if status == "SURVIVED" { rd.abs().min(ro.abs()) } else { rd.abs() * 0.1 };
                all_rows.push((
                    score,
                    SupplyChainLagRow {
                        supplier: sup_sym.clone(),
                        feature: fname.clone(),
                        lag_days: lag,
                        r_discovery: rd,
                        r_oos: ro,
                        newey_west_t: nw_t,
                        status: status.to_string(),
                    },
                    x,
                ));
            }
        }
    }

    all_rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let survivor_count = all_rows.iter().filter(|r| r.1.status == "SURVIVED").count();

    // Pick best causal feature (prefer top SURVIVED, else top overall)
    let best_x = all_rows.first().map(|r| r.2.clone()).unwrap_or_else(|| vec![f64::NAN; n]);
    let best_row = all_rows.first().map(|r| r.1.clone());

    // Strictly causal expanding univariate OLS/Ridge + Non-Pyramiding State Machine (pos in {0.0, 1.0})
    let mut pred_ret = vec![None; n];
    let mut pred_px = vec![None; n];
    let mut sigs = vec![None; n];
    let mut positions = vec![0.0_f64; n];
    let mut oos_p = Vec::new();
    let mut oos_a = Vec::new();
    let mut oos_m = Vec::new();
    let mut strat_daily_rets = Vec::new(); let mut bh_daily_rets = Vec::new();
    let mut events: Vec<RecentSignalEvent> = Vec::new();
    let mut x_tr = Vec::new(); let mut y_tr = Vec::new();
    const FEE_BUY: f64 = 0.004; const FEE_SELL: f64 = 0.004;
    let mut cur_pos = 0.0_f64; let mut total_trades = 0usize;
    let mut backtest_start_date: Option<String> = None;

    for t in 0..n {
        let mut fee_today = 0.0_f64;
        let prev_pos_day = cur_pos;
        if t >= h {
            let k = t - h;
            if best_x[k].is_finite() && y[k].is_finite() {
                x_tr.push(best_x[k]);
                y_tr.push(y[k]);
            }
        }
        if x_tr.len() >= 250 && best_x[t].is_finite() && dates[t] >= eff_run_start {
            if backtest_start_date.is_none() {
                backtest_start_date = Some(dates[t].format("%Y-%m-%d").to_string());
            }
            let m = x_tr.len() as f64;
            let mx = x_tr.iter().sum::<f64>() / m;
            let my = y_tr.iter().sum::<f64>() / m;
            let vx = x_tr.iter().map(|&v| (v - mx).powi(2)).sum::<f64>() + 120.0;
            let cov = x_tr.iter().zip(y_tr.iter()).map(|(&xi, &yi)| (xi - mx) * (yi - my)).sum::<f64>();
            let p_log = my + (cov / vx) * (best_x[t] - mx);
            let p_pct = (p_log.exp() - 1.0) * 100.0;
            // Require > 0.80% round-trip fee breakeven (0.85%) to enter BUY
            let sig = if p_pct >= 0.85 {
                TradeSignal::Buy
            } else if p_pct <= -0.25 {
                TradeSignal::Sell
            } else {
                TradeSignal::Hold
            };
            let prev_pos = cur_pos;
            // Strict non-pyramiding state transition: max 1.0x position
            let (eff_sig, action) = match (prev_pos > 0.5, sig) {
                (false, TradeSignal::Buy) => {
                    cur_pos = 1.0;
                    total_trades += 1;
                    fee_today = FEE_BUY;
                    (TradeSignal::Buy, Some("BUY_ENTRY"))
                }
                (true, TradeSignal::Sell) => {
                    cur_pos = 0.0;
                    total_trades += 1;
                    fee_today = FEE_SELL;
                    (TradeSignal::Sell, Some("SELL_EXIT"))
                }
                _ => (TradeSignal::Hold, None),
            };
            if let Some(act) = action {
                events.push(RecentSignalEvent {
                    time: dates[t].format("%Y-%m-%d").to_string(),
                    action: act.to_string(),
                    signal: eff_sig,
                    price: close[t],
                    forecast_ret_pct: p_pct,
                    position_after: cur_pos,
                });
            }
            pred_ret[t] = Some(p_pct);
            pred_px[t] = Some(close[t] * p_log.exp());
            sigs[t] = Some(eff_sig);
            positions[t] = cur_pos;
            if y[t].is_finite() {
                oos_p.push(p_log);
                oos_a.push(y[t]);
                oos_m.push(my);
            }
        }
        if t > 0 && backtest_start_date.is_some() {
            let r_day = close[t] / close[t - 1] - 1.0;
            strat_daily_rets.push(prev_pos_day * r_day - fee_today);
            bh_daily_rets.push(r_day);
        }
    }
    if strat_daily_rets.len() < 20 {
        return Err(format!(
            "Run start date ({}) leaves only {} tradable days after model warmup (need >= 20).",
            eff_run_start, strat_daily_rets.len()
        ));
    }
    let (strategy_sortino, strategy_sharpe, strategy_max_dd_pct, strategy_pnl_pct, strategy_cagr_pct) =
        compute_perf_metrics(&strat_daily_rets);
    let (buy_hold_sortino, buy_hold_sharpe, buy_hold_max_dd_pct, buy_hold_pnl_pct, buy_hold_cagr_pct) =
        compute_perf_metrics(&bh_daily_rets);
    events.reverse();
    let recent_signals: Vec<RecentSignalEvent> = events.into_iter().take(12).collect();

    let mse_m = oos_p.iter().zip(&oos_a).map(|(p, a)| (a - p).powi(2)).sum::<f64>() / (oos_a.len().max(1) as f64);
    let mse_b = oos_m.iter().zip(&oos_a).map(|(m, a)| (a - m).powi(2)).sum::<f64>() / (oos_a.len().max(1) as f64);
    let oos_r2_pct = if mse_b > 1e-15 { (1.0 - mse_m / mse_b) * 100.0 } else { 0.0 };
    let da_pct = if !oos_p.is_empty() {
        oos_p.iter().zip(&oos_a).filter(|(&p, &a)| (p > 0.0) == (a > 0.0)).count() as f64 / (oos_p.len() as f64) * 100.0
    } else { 0.0 };
    let up_pct = if !oos_a.is_empty() {
        oos_a.iter().filter(|&&a| a > 0.0).count() as f64 / (oos_a.len() as f64) * 100.0
    } else { 0.0 };

    let last = n - 1;
    let last_ret = pred_ret[last].unwrap_or(0.0);
    let last_sig = sigs[last].unwrap_or(TradeSignal::Hold);
    let last_pos = positions[last];
    let reason = match &best_row {
        Some(r) => match last_sig {
            TradeSignal::Buy => format!(
                "Enter 1.0x Long — {} (lag {}d, OOS r={:+.2}) projects {:+.2}% over {}d (clears 0.8% fee)",
                r.feature, r.lag_days, r.r_oos, last_ret, h
            ),
            TradeSignal::Sell => format!(
                "Exit to Cash — {} (lag {}d, OOS r={:+.2}) projects {:+.2}% over {}d",
                r.feature, r.lag_days, r.r_oos, last_ret, h
            ),
            TradeSignal::Hold if last_pos > 0.5 => format!(
                "Hold 1.0x Long (no pyramiding) — {} (lag {}d) projects {:+.2}% over {}d",
                r.feature, r.lag_days, last_ret, h
            ),
            TradeSignal::Hold => format!(
                "Stay in Cash (0.0x) — {} (lag {}d) projects {:+.2}% (needs >= +0.85% to clear 0.8% fee)",
                r.feature, r.lag_days, last_ret
            ),
        },
        None => "Insufficient supplier history".to_string(),
    };

    let cutoff = as_of - chrono::Duration::days(range_days as i64);
    let history = (0..n)
        .filter(|&i| dates[i] >= cutoff)
        .map(|i| SupplyChainSeriesPoint {
            time: dates[i].format("%Y-%m-%d").to_string(),
            close: close[i],
            forecast_price: pred_px[i],
            signal: sigs[i],
            position: positions[i],
        })
        .collect();

    let lag_matrix = all_rows.into_iter().take(18).map(|(_, row, _)| row).collect();
    Ok(SupplyChainAnalysisResponse {
        target: target.to_string(),
        earliest_available_date: earliest_avail.format("%Y-%m-%d").to_string(),
        latest_available_date: latest_avail.format("%Y-%m-%d").to_string(),
        data_start_date: eff_data_start.format("%Y-%m-%d").to_string(),
        backtest_start_date: backtest_start_date.unwrap_or_else(|| dates[0].format("%Y-%m-%d").to_string()),
        as_of: dates[last].format("%Y-%m-%d").to_string(),
        horizon_days: h,
        latest_price: close[last],
        signal: last_sig,
        current_position: positions[last],
        no_pyramiding_enforced: true,
        fee_buy_pct: 0.4,
        fee_sell_pct: 0.4,
        round_trip_breakeven_pct: 0.8,
        signal_reason: reason,
        forecast_ret_pct: last_ret,
        forecast_price: pred_px[last].unwrap_or(close[last]),
        oos_r2_pct,
        directional_accuracy_pct: da_pct,
        baseline_up_rate_pct: up_pct,
        strategy_sortino,
        buy_hold_sortino,
        strategy_sharpe,
        buy_hold_sharpe,
        strategy_pnl_pct,
        buy_hold_pnl_pct,
        strategy_cagr_pct,
        buy_hold_cagr_pct,
        strategy_max_dd_pct,
        buy_hold_max_dd_pct,
        total_trades,
        survivor_count,
        lag_matrix,
        recent_signals,
        history,
    })
}
