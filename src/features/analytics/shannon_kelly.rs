//! Strictly causal (`<= t - 1`) Shannon's Demon + Macro-Gated Portfolio Engine.
//!
//! Exposes the two production presets selected for `TSM + Asset X + Cash`:
//! 1. `low_dd_macro_shield`: `SMA50` with `+2% / -3%` hysteresis, `w = 0.20` per asset,
//!    12% rebalance band, and `>= 2-of-4` macro stress shield (`^MOVE`, `SHY`, `HYG/LQD`, `^TNX`).
//! 2. `high_cagr_shannon_40_40_20`: Discrete Shannon's Demon `40% TSM / 40% Asset X / 20% Cash`
//!    with a `5%` drift rebalance band.
//!
//! All signals use strictly `<= t - 1` observations and apply `0.4%` fee on both buy and sell
//! turnover (`fee_rate = 0.004`). `cap_underwater_days` counts consecutive days with
//! `equity < 1.0` (below initial capital).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const FEE_RATE: f64 = 0.004;

pub const BAD_START_DATES: [&str; 6] = [
    "2018-01-02",
    "2020-02-19",
    "2021-11-08",
    "2022-01-03",
    "2024-07-10",
    "2025-02-19",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricePoint {
    pub date: NaiveDate,
    pub close: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroPoint {
    pub date: NaiveDate,
    pub score: u8,
    pub move_high: bool,
    pub shy_weak: bool,
    pub hyg_lqd_weak: bool,
    pub tnx_shock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShannonKellyPoint {
    pub date: String,
    pub equity: f64,
    pub drawdown_pct: f64,
    pub w_a: f64,
    pub w_b: f64,
    pub w_cash: f64,
    pub macro_stress: u8,
    pub event: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BadStartStressRow {
    pub start_date: String,
    pub cagr_pct: f64,
    pub sharpe: f64,
    pub max_drawdown_pct: f64,
    pub cap_underwater_days: usize,
    pub trades: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShannonKellyPresetResult {
    pub preset_id: String,
    pub label: String,
    pub description: String,
    pub asset_a: String,
    pub asset_b: String,
    pub start_date: String,
    pub end_date: String,
    pub cagr_pct: f64,
    pub sharpe: f64,
    pub max_drawdown_pct: f64,
    pub cap_underwater_days: usize,
    pub trades: usize,
    pub final_equity: f64,
    pub current_w_a: f64,
    pub current_w_b: f64,
    pub current_w_cash: f64,
    pub current_signal: String,
    pub current_macro_stress: u8,
    pub series: Vec<ShannonKellyPoint>,
    pub bad_start_stress: Vec<BadStartStressRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShannonKellyResponse {
    pub asset_a: String,
    pub asset_b: String,
    pub start_date: String,
    pub end_date: String,
    pub earliest_available_date: String,
    pub latest_available_date: String,
    pub data_start_date: Option<String>,
    pub run_start_date: String,
    pub fee_rate_pct: f64,
    pub low_dd: ShannonKellyPresetResult,
    pub high_cagr: ShannonKellyPresetResult,
    pub macro_status: MacroStatusSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroStatusSnapshot {
    pub as_of: String,
    pub stress_score: u8,
    pub shield_active: bool,
    pub move_high: bool,
    pub shy_weak: bool,
    pub hyg_lqd_weak: bool,
    pub tnx_shock: bool,
}

/// Aligns asset A and asset B onto asset A's trading calendar using last-known close of B (`<= d`)
/// and drops dates prior to B's first observation.
pub fn align_assets(a: &[PricePoint], b: &[PricePoint]) -> (Vec<NaiveDate>, Vec<f64>, Vec<f64>) {
    if a.is_empty() || b.is_empty() {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let mut b_map = HashMap::with_capacity(b.len());
    for pt in b {
        if pt.close > 0.0 {
            b_map.insert(pt.date, pt.close);
        }
    }
    let first_b = b[0].date;
    let mut last_b = b[0].close;

    let mut dates = Vec::new();
    let mut pa = Vec::new();
    let mut pb = Vec::new();

    for pt in a {
        if pt.close <= 0.0 {
            continue;
        }
        if let Some(&cb) = b_map.get(&pt.date) {
            last_b = cb;
        }
        if pt.date < first_b || last_b <= 0.0 {
            continue;
        }
        dates.push(pt.date);
        pa.push(pt.close);
        pb.push(last_b);
    }
    (dates, pa, pb)
}

/// Computes strictly causal (`< d`) 4-indicator macro stress flags aligned to `dates`.
pub fn compute_causal_macro(
    dates: &[NaiveDate],
    move_s: &[PricePoint],
    shy_s: &[PricePoint],
    hyg_s: &[PricePoint],
    lqd_s: &[PricePoint],
    tnx_s: &[PricePoint],
) -> Vec<MacroPoint> {
    let map_t1 = |src: &[PricePoint]| -> Vec<Option<usize>> {
        let mut out = Vec::with_capacity(dates.len());
        let mut j: isize = -1;
        for &d in dates {
            while (j + 1) < src.len() as isize && src[(j + 1) as usize].date < d {
                j += 1;
            }
            out.push(if j >= 0 { Some(j as usize) } else { None });
        }
        out
    };

    let im_m = map_t1(move_s);
    let im_s = map_t1(shy_s);
    let im_h = map_t1(hyg_s);
    let im_l = map_t1(lqd_s);
    let im_t = map_t1(tnx_s);

    dates
        .iter()
        .enumerate()
        .map(|(t, &d)| {
            let move_high = im_m[t]
                .map(|j| move_s[j].close > 120.0)
                .unwrap_or(false);
            let shy_weak = im_s[t]
                .filter(|&j| j >= 63 && shy_s[j - 63].close > 0.0)
                .map(|j| (shy_s[j].close / shy_s[j - 63].close - 1.0) < -0.010)
                .unwrap_or(false);
            let hyg_lqd_weak = match (im_h[t], im_l[t]) {
                (Some(jh), Some(jl))
                    if jh >= 21
                        && jl >= 21
                        && hyg_s[jh - 21].close > 0.0
                        && lqd_s[jl - 21].close > 0.0
                        && lqd_s[jl].close > 0.0 =>
                {
                    let ratio_now = hyg_s[jh].close / hyg_s[jh - 21].close;
                    let ratio_lqd = lqd_s[jl].close / lqd_s[jl - 21].close;
                    (ratio_now / ratio_lqd - 1.0) < -0.018
                }
                _ => false,
            };
            let tnx_shock = im_t[t]
                .filter(|&j| j >= 21)
                .map(|j| (tnx_s[j].close - tnx_s[j - 21].close) > 0.50)
                .unwrap_or(false);

            let score = move_high as u8 + shy_weak as u8 + hyg_lqd_weak as u8 + tnx_shock as u8;
            MacroPoint {
                date: d,
                score,
                move_high,
                shy_weak,
                hyg_lqd_weak,
                tnx_shock,
            }
        })
        .collect()
}

fn simulate_low_dd_window(
    dates: &[NaiveDate],
    pa: &[f64],
    pb: &[f64],
    macro_pts: &[MacroPoint],
    start_date: NaiveDate,
    collect_series: bool,
) -> Option<(BadStartStressRow, Vec<ShannonKellyPoint>, f64, f64, f64, String, u8)> {
    let n = dates.len();
    if n < 110 {
        return None;
    }

    let sma_len = 50usize;
    let w_target = 0.20f64;
    let band = 0.12f64;
    let max_stress = 2u8;

    let mut ra = vec![0.0; n];
    let mut rb = vec![0.0; n];
    for i in 1..n {
        ra[i] = pa[i] / pa[i - 1] - 1.0;
        rb[i] = pb[i] / pb[i - 1] - 1.0;
    }

    let mut wa = 0.0f64;
    let mut wb = 0.0f64;
    let mut in_a = false;
    let mut in_b = false;
    let mut eq = 1.0f64;
    let mut peak = 1.0f64;
    let mut mdd = 0.0f64;
    let mut cur_uw = 0usize;
    let mut max_uw = 0usize;
    let mut trades = 0usize;
    let mut rets = Vec::new();
    let mut series = Vec::new();
    let mut first_used: Option<NaiveDate> = None;
    let mut last_signal = "100% CASH".to_string();
    let mut last_stress = 0u8;

    for t in 105..n {
        if dates[t] < start_date {
            continue;
        }
        if first_used.is_none() {
            first_used = Some(dates[t]);
        }

        let s_a: f64 = pa[(t - sma_len)..t].iter().sum::<f64>() / sma_len as f64;
        let s_b: f64 = pb[(t - sma_len)..t].iter().sum::<f64>() / sma_len as f64;
        let stress = macro_pts[t].score;
        last_stress = stress;

        if stress >= max_stress {
            in_a = false;
            in_b = false;
        } else {
            if !in_a && pa[t - 1] > s_a * 1.02 {
                in_a = true;
            } else if in_a && pa[t - 1] < s_a * 0.97 {
                in_a = false;
            }
            if !in_b && pb[t - 1] > s_b * 1.02 {
                in_b = true;
            } else if in_b && pb[t - 1] < s_b * 0.97 {
                in_b = false;
            }
        }

        let twa = if in_a { w_target } else { 0.0 };
        let twb = if in_b { w_target } else { 0.0 };

        let state_chg = ((twa > 0.0) != (wa > 0.0)) || ((twb > 0.0) != (wb > 0.0));
        let band_chg = (twa - wa).abs() >= band || (twb - wb).abs() >= band;
        let mut ev: Option<String> = None;

        if state_chg || band_chg {
            let turn = (twa - wa).abs() + (twb - wb).abs();
            if turn > 1e-6 {
                eq *= (1.0 - turn * FEE_RATE).max(0.0);
                trades += 1;
                ev = Some(if twa == 0.0 && twb == 0.0 {
                    if stress >= max_stress {
                        "MACRO SHIELD -> CASH".to_string()
                    } else {
                        "TREND EXIT -> CASH".to_string()
                    }
                } else {
                    format!("REBAL {:.0}%/{:.0}%", twa * 100.0, twb * 100.0)
                });
            }
            wa = twa;
            wb = twb;
        }

        let pr = wa * ra[t] + wb * rb[t];
        eq *= 1.0 + pr;
        rets.push(pr);
        if eq > peak {
            peak = eq;
        }
        let dd = eq / peak - 1.0;
        if dd < mdd {
            mdd = dd;
        }
        if eq < 1.0 {
            cur_uw += 1;
            if cur_uw > max_uw {
                max_uw = cur_uw;
            }
        } else {
            cur_uw = 0;
        }

        let den = 1.0 + pr;
        if den > 1e-9 {
            wa = wa * (1.0 + ra[t]) / den;
            wb = wb * (1.0 + rb[t]) / den;
        }

        last_signal = if stress >= max_stress {
            "MACRO SHIELD (100% CASH)".to_string()
        } else if wa > 0.0 && wb > 0.0 {
            "DUAL ACTIVE (20/20/60)".to_string()
        } else if wa > 0.0 {
            "ONLY A ACTIVE (20/0/80)".to_string()
        } else if wb > 0.0 {
            "ONLY B ACTIVE (0/20/80)".to_string()
        } else {
            "TREND FLAT (100% CASH)".to_string()
        };

        if collect_series {
            series.push(ShannonKellyPoint {
                date: dates[t].format("%Y-%m-%d").to_string(),
                equity: eq,
                drawdown_pct: dd * 100.0,
                w_a: wa,
                w_b: wb,
                w_cash: (1.0 - wa - wb).max(0.0),
                macro_stress: stress,
                event: ev,
            });
        }
    }

    let stats = compute_stats(first_used?, &rets, eq, mdd, max_uw, trades)?;
    Some((
        stats,
        series,
        wa,
        wb,
        (1.0 - wa - wb).max(0.0),
        last_signal,
        last_stress,
    ))
}

fn simulate_high_cagr_window(
    dates: &[NaiveDate],
    pa: &[f64],
    pb: &[f64],
    macro_pts: &[MacroPoint],
    start_date: NaiveDate,
    collect_series: bool,
) -> Option<(BadStartStressRow, Vec<ShannonKellyPoint>, f64, f64, f64, String, u8)> {
    let n = dates.len();
    if n < 110 {
        return None;
    }

    let twa = 0.40f64;
    let twb = 0.40f64;
    let band = 0.05f64;

    let mut ra = vec![0.0; n];
    let mut rb = vec![0.0; n];
    for i in 1..n {
        ra[i] = pa[i] / pa[i - 1] - 1.0;
        rb[i] = pb[i] / pb[i - 1] - 1.0;
    }

    let mut wa = 0.0f64;
    let mut wb = 0.0f64;
    let mut eq = 1.0f64;
    let mut peak = 1.0f64;
    let mut mdd = 0.0f64;
    let mut cur_uw = 0usize;
    let mut max_uw = 0usize;
    let mut trades = 0usize;
    let mut rets = Vec::new();
    let mut series = Vec::new();
    let mut first_used: Option<NaiveDate> = None;
    let mut last_stress = 0u8;

    for t in 105..n {
        if dates[t] < start_date {
            continue;
        }
        if first_used.is_none() {
            first_used = Some(dates[t]);
        }
        last_stress = macro_pts[t].score;

        let mut ev: Option<String> = None;
        if (twa - wa).abs() >= band || (twb - wb).abs() >= band {
            let turn = (twa - wa).abs() + (twb - wb).abs();
            if turn > 1e-6 {
                eq *= (1.0 - turn * FEE_RATE).max(0.0);
                trades += 1;
                ev = Some(if wa == 0.0 && wb == 0.0 {
                    "INIT 40/40/20".to_string()
                } else {
                    "SHANNON REBAL".to_string()
                });
            }
            wa = twa;
            wb = twb;
        }

        let pr = wa * ra[t] + wb * rb[t];
        eq *= 1.0 + pr;
        rets.push(pr);
        if eq > peak {
            peak = eq;
        }
        let dd = eq / peak - 1.0;
        if dd < mdd {
            mdd = dd;
        }
        if eq < 1.0 {
            cur_uw += 1;
            if cur_uw > max_uw {
                max_uw = cur_uw;
            }
        } else {
            cur_uw = 0;
        }

        let den = 1.0 + pr;
        if den > 1e-9 {
            wa = wa * (1.0 + ra[t]) / den;
            wb = wb * (1.0 + rb[t]) / den;
        }

        if collect_series {
            series.push(ShannonKellyPoint {
                date: dates[t].format("%Y-%m-%d").to_string(),
                equity: eq,
                drawdown_pct: dd * 100.0,
                w_a: wa,
                w_b: wb,
                w_cash: (1.0 - wa - wb).max(0.0),
                macro_stress: macro_pts[t].score,
                event: ev,
            });
        }
    }

    let stats = compute_stats(first_used?, &rets, eq, mdd, max_uw, trades)?;
    Some((
        stats,
        series,
        wa,
        wb,
        (1.0 - wa - wb).max(0.0),
        "SHANNON 40/40/20 (5% BAND)".to_string(),
        last_stress,
    ))
}

fn compute_stats(
    start_date: NaiveDate,
    rets: &[f64],
    eq: f64,
    mdd: f64,
    max_uw: usize,
    trades: usize,
) -> Option<BadStartStressRow> {
    if rets.len() < 20 {
        return None;
    }
    let years = rets.len() as f64 / 252.0;
    let cagr = (eq.powf(1.0 / years) - 1.0) * 100.0;
    let mean = rets.iter().sum::<f64>() / rets.len() as f64;
    let var = rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rets.len() as f64;
    let sd = var.sqrt();
    let sharpe = if sd > 1e-12 {
        mean / sd * 252.0f64.sqrt()
    } else {
        0.0
    };
    Some(BadStartStressRow {
        start_date: start_date.format("%Y-%m-%d").to_string(),
        cagr_pct: cagr,
        sharpe,
        max_drawdown_pct: mdd * 100.0,
        cap_underwater_days: max_uw,
        trades,
    })
}

pub fn evaluate_shannon_kelly(
    asset_a: &str,
    asset_b: &str,
    data_start: Option<NaiveDate>,
    run_start: NaiveDate,
    series_a: &[PricePoint],
    series_b: &[PricePoint],
    move_s: &[PricePoint],
    shy_s: &[PricePoint],
    hyg_s: &[PricePoint],
    lqd_s: &[PricePoint],
    tnx_s: &[PricePoint],
) -> Result<ShannonKellyResponse, String> {
    let (raw_dates, _, _) = align_assets(series_a, series_b);
    if raw_dates.is_empty() {
        return Err(format!("No overlapping bars for {} + {}.", asset_a, asset_b));
    }
    let earliest_avail = raw_dates.first().unwrap().format("%Y-%m-%d").to_string();
    let latest_avail = raw_dates.last().unwrap().format("%Y-%m-%d").to_string();

    if let Some(ds) = data_start {
        if run_start < ds {
            return Err(format!(
                "Run From ({}) cannot be earlier than Data From ({}).",
                run_start, ds
            ));
        }
    }

    let filt_a: Vec<PricePoint>;
    let filt_b: Vec<PricePoint>;
    let (sa_slice, sb_slice) = if let Some(ds) = data_start {
        filt_a = series_a.iter().filter(|p| p.date >= ds).cloned().collect();
        filt_b = series_b.iter().filter(|p| p.date >= ds).cloned().collect();
        (&filt_a[..], &filt_b[..])
    } else {
        (series_a, series_b)
    };

    let (dates, pa, pb) = align_assets(sa_slice, sb_slice);
    if dates.len() < 120 {
        return Err(format!(
            "Insufficient overlapping bars for {} + {} ({} bars, need >= 120 for warmup).",
            asset_a,
            asset_b,
            dates.len()
        ));
    }
    let macro_pts = compute_causal_macro(&dates, move_s, shy_s, hyg_s, lqd_s, tnx_s);

    let (low_row, low_series, lwa, lwb, lwc, lsig, lstress) =
        simulate_low_dd_window(&dates, &pa, &pb, &macro_pts, run_start, true)
            .ok_or_else(|| "Low-DD simulation window too short".to_string())?;
    let (hi_row, hi_series, hwa, hwb, hwc, hsig, hstress) =
        simulate_high_cagr_window(&dates, &pa, &pb, &macro_pts, run_start, true)
            .ok_or_else(|| "High-CAGR simulation window too short".to_string())?;

    let mut low_stress = Vec::new();
    let mut hi_stress = Vec::new();
    for sd_str in BAD_START_DATES {
        if let Ok(sd) = NaiveDate::parse_from_str(sd_str, "%Y-%m-%d") {
            if let Some((r, ..)) = simulate_low_dd_window(&dates, &pa, &pb, &macro_pts, sd, false) {
                low_stress.push(r);
            }
            if let Some((r, ..)) = simulate_high_cagr_window(&dates, &pa, &pb, &macro_pts, sd, false)
            {
                hi_stress.push(r);
            }
        }
    }

    let last_m = macro_pts.last().cloned().unwrap_or(MacroPoint {
        date: *dates.last().unwrap(),
        score: 0,
        move_high: false,
        shy_weak: false,
        hyg_lqd_weak: false,
        tnx_shock: false,
    });
    let end_str = dates.last().unwrap().format("%Y-%m-%d").to_string();
    let start_str = low_row.start_date.clone();

    Ok(ShannonKellyResponse {
        asset_a: asset_a.to_string(),
        asset_b: asset_b.to_string(),
        start_date: start_str.clone(),
        end_date: end_str.clone(),
        earliest_available_date: earliest_avail,
        latest_available_date: latest_avail,
        data_start_date: data_start.map(|d| d.format("%Y-%m-%d").to_string()),
        run_start_date: run_start.format("%Y-%m-%d").to_string(),
        fee_rate_pct: FEE_RATE * 100.0,
        low_dd: ShannonKellyPresetResult {
            preset_id: "low_dd_macro_shield".to_string(),
            label: "Low-DD Macro Shield (20/20/60)".to_string(),
            description: "SMA50 +2%/-3% hysteresis, 20% target/asset, 12% band, >=2/4 macro shield -> 100% Cash".to_string(),
            asset_a: asset_a.to_string(),
            asset_b: asset_b.to_string(),
            start_date: start_str.clone(),
            end_date: end_str.clone(),
            cagr_pct: low_row.cagr_pct,
            sharpe: low_row.sharpe,
            max_drawdown_pct: low_row.max_drawdown_pct,
            cap_underwater_days: low_row.cap_underwater_days,
            trades: low_row.trades,
            final_equity: low_series.last().map(|p| p.equity).unwrap_or(1.0),
            current_w_a: lwa,
            current_w_b: lwb,
            current_w_cash: lwc,
            current_signal: lsig,
            current_macro_stress: lstress,
            series: low_series,
            bad_start_stress: low_stress,
        },
        high_cagr: ShannonKellyPresetResult {
            preset_id: "high_cagr_shannon_40_40_20".to_string(),
            label: "High-CAGR Shannon (40/40/20)".to_string(),
            description: "Discrete Shannon's Demon 40% TSM / 40% Asset X / 20% Cash with 5% drift rebalance band".to_string(),
            asset_a: asset_a.to_string(),
            asset_b: asset_b.to_string(),
            start_date: start_str,
            end_date: end_str.clone(),
            cagr_pct: hi_row.cagr_pct,
            sharpe: hi_row.sharpe,
            max_drawdown_pct: hi_row.max_drawdown_pct,
            cap_underwater_days: hi_row.cap_underwater_days,
            trades: hi_row.trades,
            final_equity: hi_series.last().map(|p| p.equity).unwrap_or(1.0),
            current_w_a: hwa,
            current_w_b: hwb,
            current_w_cash: hwc,
            current_signal: hsig,
            current_macro_stress: hstress,
            series: hi_series,
            bad_start_stress: hi_stress,
        },
        macro_status: MacroStatusSnapshot {
            as_of: last_m.date.format("%Y-%m-%d").to_string(),
            stress_score: last_m.score,
            shield_active: last_m.score >= 2,
            move_high: last_m.move_high,
            shy_weak: last_m.shy_weak,
            hyg_lqd_weak: last_m.hyg_lqd_weak,
            tnx_shock: last_m.tnx_shock,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_series(start: NaiveDate, n: usize, base: f64, step: f64) -> Vec<PricePoint> {
        (0..n)
            .map(|i| PricePoint {
                date: start + chrono::Duration::days(i as i64),
                close: base * (1.0 + step).powi(i as i32),
            })
            .collect()
    }

    #[test]
    fn causal_invariance_and_fee_application() {
        let start = NaiveDate::from_ymd_opt(2017, 1, 1).unwrap();
        let run_start = NaiveDate::from_ymd_opt(2018, 1, 1).unwrap();
        let a1 = synth_series(start, 500, 100.0, 0.002);
        let b1 = synth_series(start, 500, 50.0, 0.0015);
        let empty = Vec::new();

        let res1 = evaluate_shannon_kelly(
            "TSM",
            "BNBUSDT",
            None,
            run_start,
            &a1,
            &b1,
            &empty,
            &empty,
            &empty,
            &empty,
            &empty,
        )
        .unwrap();

        // Perturb only the very last bar and verify prior equity/weights at t-1 are strictly unchanged
        let mut a2 = a1.clone();
        a2.last_mut().unwrap().close *= 0.5;
        let res2 = evaluate_shannon_kelly(
            "TSM",
            "BNBUSDT",
            None,
            run_start,
            &a2,
            &b1,
            &empty,
            &empty,
            &empty,
            &empty,
            &empty,
        )
        .unwrap();

        let idx = res1.low_dd.series.len() - 2;
        assert!((res1.low_dd.series[idx].equity - res2.low_dd.series[idx].equity).abs() < 1e-12);
        assert!(res1.high_cagr.trades >= 1);
        assert_eq!(res1.fee_rate_pct, 0.4);
    }
}
