//! Runtime composition loader for Shannon's Demon + Macro Shield analytics.

use chrono::NaiveDate;
use std::path::Path;

use crate::features::analytics::{evaluate_shannon_kelly, ShannonKellyResponse, ShannonPricePoint};
use crate::features::storage::LakeReader;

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
    start_date: NaiveDate,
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
        start_date,
        &series_a,
        &series_b,
        &move_s,
        &shy_s,
        &hyg_s,
        &lqd_s,
        &tnx_s,
    )
}
