//! Strictly Causal Walk-Forward Feature Selection & Non-Pyramiding Backtest Engine.
//! Zero Look-Ahead Invariant: on day `t`, only pairs `(x[k], y[k])` with `k <= t - h`
//! (where `y[k] = ln(close[k + h] / close[k])`, so `k + h <= t`) are observed for both
//! supplier feature selection AND Ridge regression parameter estimation.

use chrono::NaiveDate;

use crate::features::analytics::smh_predictive::TradeSignal;
use crate::features::analytics::supply_chain_analysis::RecentSignalEvent;

#[derive(Debug, Clone)]
pub struct WalkForwardCandidate {
    pub feature: String,
    pub lag_days: usize,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct WalkForwardOutput {
    pub pred_ret: Vec<Option<f64>>,
    pub pred_px: Vec<Option<f64>>,
    pub sigs: Vec<Option<TradeSignal>>,
    pub positions: Vec<f64>,
    pub events: Vec<RecentSignalEvent>,
    pub strat_daily_rets: Vec<f64>,
    pub bh_daily_rets: Vec<f64>,
    pub oos_p: Vec<f64>,
    pub oos_a: Vec<f64>,
    pub oos_m: Vec<f64>,
    pub total_trades: usize,
    pub backtest_start_date: Option<String>,
    pub active_feature: Option<(String, usize, f64)>,
    pub last_buy_blocked_by_rate_shock: bool,
}

#[derive(Default, Clone, Copy)]
struct RunningStats {
    cnt: usize,
    sx: f64,
    sy: f64,
    sxx: f64,
    sxy: f64,
    syy: f64,
}

impl RunningStats {
    fn push(&mut self, x: f64, y: f64) {
        self.cnt += 1;
        self.sx += x;
        self.sy += y;
        self.sxx += x * x;
        self.sxy += x * y;
        self.syy += y * y;
    }

    fn causal_r_and_ridge(&self, x_today: f64) -> Option<(f64, f64, f64)> {
        if self.cnt < 250 {
            return None;
        }
        let m = self.cnt as f64;
        let mx = self.sx / m;
        let my = self.sy / m;
        let vx_raw = self.sxx - self.sx * mx;
        let vy_raw = self.syy - self.sy * my;
        let cov = self.sxy - self.sx * my;
        if vx_raw <= 1e-12 || vy_raw <= 1e-12 {
            return None;
        }
        let r_causal = cov / (vx_raw * vy_raw).sqrt();
        let p_log = my + (cov / (vx_raw + 120.0)) * (x_today - mx);
        Some((r_causal, p_log, my))
    }
}

pub fn run_causal_walkforward(
    dates: &[NaiveDate],
    close: &[f64],
    y: &[f64],
    h: usize,
    eff_run_start: NaiveDate,
    cands: &[WalkForwardCandidate],
    rate_shock_blocked: &[bool],
) -> WalkForwardOutput {
    let n = dates.len();
    let mut stats = vec![RunningStats::default(); cands.len()];
    let mut pred_ret = vec![None; n];
    let mut pred_px = vec![None; n];
    let mut sigs = vec![None; n];
    let mut positions = vec![0.0_f64; n];
    let mut oos_p = Vec::new();
    let mut oos_a = Vec::new();
    let mut oos_m = Vec::new();
    let mut strat_daily_rets = Vec::new();
    let mut bh_daily_rets = Vec::new();
    let mut events = Vec::new();
    const FEE_BUY: f64 = 0.004;
    const FEE_SELL: f64 = 0.004;
    let mut cur_pos = 0.0_f64;
    let mut total_trades = 0usize;
    let mut backtest_start_date: Option<String> = None;
    let mut active_feature: Option<(String, usize, f64)> = None;
    let mut last_buy_blocked_by_rate_shock = false;

    for t in 0..n {
        last_buy_blocked_by_rate_shock = false;
        let mut fee_today = 0.0_f64;
        let prev_pos_day = cur_pos;
        if t >= h {
            let k = t - h;
            if y[k].is_finite() {
                for (ci, c) in cands.iter().enumerate() {
                    let xv = c.values[k];
                    if xv.is_finite() {
                        stats[ci].push(xv, y[k]);
                    }
                }
            }
        }
        if dates[t] >= eff_run_start {
            let mut best: Option<(usize, f64, f64, f64)> = None;
            for (ci, c) in cands.iter().enumerate() {
                let x_today = c.values[t];
                if !x_today.is_finite() {
                    continue;
                }
                if let Some((r_c, p_log, my)) = stats[ci].causal_r_and_ridge(x_today) {
                    if best.map_or(true, |(_, br, _, _)| r_c.abs() > br.abs()) {
                        best = Some((ci, r_c, p_log, my));
                    }
                }
            }
            if let Some((ci, r_c, p_log, my)) = best {
                if backtest_start_date.is_none() {
                    backtest_start_date = Some(dates[t].format("%Y-%m-%d").to_string());
                }
                active_feature = Some((cands[ci].feature.clone(), cands[ci].lag_days, r_c));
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
                let blocked_buy = rate_shock_blocked.get(t).copied().unwrap_or(false);
                // Strict non-pyramiding state transition: max 1.0x position; block new BUY under t-1 rate shock
                let (eff_sig, action) = match (prev_pos > 0.5, sig) {
                    (false, TradeSignal::Buy) if blocked_buy => {
                        last_buy_blocked_by_rate_shock = true;
                        (TradeSignal::Hold, None)
                    }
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
        }
        if t > 0 && backtest_start_date.is_some() {
            let r_day = close[t] / close[t - 1] - 1.0;
            strat_daily_rets.push(prev_pos_day * r_day - fee_today);
            bh_daily_rets.push(r_day);
        }
    }
    events.reverse();
    WalkForwardOutput {
        pred_ret,
        pred_px,
        sigs,
        positions,
        events,
        strat_daily_rets,
        bh_daily_rets,
        oos_p,
        oos_a,
        oos_m,
        total_trades,
        backtest_start_date,
        active_feature,
        last_buy_blocked_by_rate_shock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_walkforward_has_zero_lookahead_bias() {
        let base = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
        let n = 400usize;
        let dates: Vec<NaiveDate> = (0..n).map(|i| base + chrono::Duration::days(i as i64)).collect();
        let close_a: Vec<f64> = (0..n).map(|i| 100.0 + (i as f64) * 0.2 + ((i as f64) * 0.1).sin()).collect();
        let mut close_b = close_a.clone();
        // Perturb strictly future prices after index 320
        for i in 321..n {
            close_b[i] *= 3.5;
        }
        let h = 21usize;
        let mk_y = |c: &[f64]| -> Vec<f64> {
            (0..n).map(|i| if i + h < n { (c[i + h] / c[i]).ln() } else { f64::NAN }).collect()
        };
        let cands = vec![WalkForwardCandidate {
            feature: "SUP_r21".to_string(),
            lag_days: 5,
            values: (0..n).map(|i| ((i as f64) * 0.05).cos() * 0.04).collect(),
        }];
        let no_shock = vec![false; n];
        let out_a = run_causal_walkforward(&dates, &close_a, &mk_y(&close_a), h, dates[280], &cands, &no_shock);
        let out_b = run_causal_walkforward(&dates, &close_b, &mk_y(&close_b), h, dates[280], &cands, &no_shock);
        for t in 0..=320 {
            assert_eq!(out_a.pred_ret[t], out_b.pred_ret[t], "lookahead leak at t={t}");
            assert_eq!(out_a.sigs[t], out_b.sigs[t], "signal leak at t={t}");
        }
    }

    #[test]
    fn test_rate_shock_guard_blocks_buy_entry() {
        let base = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
        let n = 350usize;
        let dates: Vec<NaiveDate> = (0..n).map(|i| base + chrono::Duration::days(i as i64)).collect();
        let close: Vec<f64> = (0..n).map(|i| 100.0 * (1.005_f64).powi(i as i32)).collect();
        let h = 21usize;
        let y: Vec<f64> = (0..n).map(|i| if i + h < n { (close[i + h] / close[i]).ln() } else { f64::NAN }).collect();
        let cands = vec![WalkForwardCandidate {
            feature: "SUP_r21".to_string(),
            lag_days: 5,
            values: (0..n).map(|i| 0.05 + (i as f64) * 0.0001).collect(),
        }];
        let all_shock = vec![true; n];
        let out = run_causal_walkforward(&dates, &close, &y, h, dates[280], &cands, &all_shock);
        assert_eq!(out.total_trades, 0, "rate-shock guard should block all BUY entries");
        assert!(out.positions.iter().all(|&p| p == 0.0));
    }
}
