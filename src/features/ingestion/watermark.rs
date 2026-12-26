//! High-watermark timestamp detector and gap calculator for analytical Lakehouse partitions.

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;
use chrono::{DateTime, Datelike, NaiveDate, Utc, Weekday};
use tracing::debug;

use crate::features::storage::LakeReader;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatermarkStatus {
    pub symbol: String,
    pub asset_class: String,
    pub timeframe: String,
    pub earliest_date: Option<NaiveDate>,
    pub latest_timestamp_utc: Option<DateTime<Utc>>,
    pub latest_date: Option<NaiveDate>,
    pub total_rows: usize,
    pub has_gap: bool,
    pub gap_duration_days: i64,
}

#[derive(Debug, Clone, Copy)]
struct CachedBounds {
    total_rows: usize,
    earliest_date: Option<NaiveDate>,
    latest_date: Option<NaiveDate>,
}

/// Thread-safe in-memory cache of lake partition bounds to avoid rescanning disk on every poll.
#[derive(Default)]
pub struct WatermarkCache {
    entries: RwLock<HashMap<(String, String, String), CachedBounds>>,
}

impl WatermarkCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scan(
        &self,
        lake_dir: &Path,
        asset_class: &str,
        symbol: &str,
        timeframe: &str,
    ) -> WatermarkStatus {
        let key = (
            asset_class.to_ascii_lowercase(),
            symbol.to_ascii_uppercase(),
            timeframe.to_string(),
        );
        let cached = self.entries.read().ok().and_then(|m| m.get(&key).copied());
        let bounds = match cached {
            Some(b) => b,
            None => {
                let raw = LakeReader::read_metadata_bounds(lake_dir, Some(asset_class), symbol, timeframe)
                    .unwrap_or((0, None, None));
                let b = CachedBounds {
                    total_rows: raw.0,
                    earliest_date: raw.1.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()),
                    latest_date: raw.2.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()),
                };
                if let Ok(mut m) = self.entries.write() {
                    m.insert(key, b);
                }
                b
            }
        };
        WatermarkScanner::build_status(asset_class, symbol, timeframe, bounds, Utc::now())
    }

    pub fn invalidate(&self, asset_class: &str, symbol: &str, timeframe: &str) {
        let key = (
            asset_class.to_ascii_lowercase(),
            symbol.to_ascii_uppercase(),
            timeframe.to_string(),
        );
        if let Ok(mut m) = self.entries.write() {
            m.remove(&key);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut m) = self.entries.write() {
            m.clear();
        }
    }
}

pub struct WatermarkScanner;

impl WatermarkScanner {
    /// Scans the lake partition metadata of a symbol to determine its high-watermark timestamp.
    pub fn scan_watermark(
        lake_dir: &Path,
        asset_class: &str,
        symbol: &str,
        timeframe: &str,
    ) -> WatermarkStatus {
        let raw = LakeReader::read_metadata_bounds(lake_dir, Some(asset_class), symbol, timeframe)
            .unwrap_or((0, None, None));
        let bounds = CachedBounds {
            total_rows: raw.0,
            earliest_date: raw.1.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()),
            latest_date: raw.2.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()),
        };
        Self::build_status(asset_class, symbol, timeframe, bounds, Utc::now())
    }

    /// Evaluates whether `latest_date` represents a genuine gap relative to `now`,
    /// accounting for weekends and 1-day market holiday/timezone lag on non-crypto 1d series.
    pub fn evaluate_gap(
        latest_date: Option<NaiveDate>,
        asset_class: &str,
        timeframe: &str,
        now: DateTime<Utc>,
    ) -> (bool, i64) {
        let Some(d) = latest_date else {
            return (true, 3650);
        };
        let today = now.date_naive();
        let diff = (today - d).num_days();
        if timeframe != "1d" {
            return (diff >= 1, diff.max(0));
        }
        let is_crypto = asset_class.eq_ignore_ascii_case("crypto");
        let max_expected_lag = if is_crypto {
            1
        } else {
            match today.weekday() {
                Weekday::Mon => 4,
                Weekday::Sun => 3,
                _ => 2, // Covers Sat after Fri holiday & Tue-Fri before close/1-day holiday
            }
        };
        (diff > max_expected_lag, diff.max(0))
    }

    fn build_status(
        asset_class: &str,
        symbol: &str,
        timeframe: &str,
        bounds: CachedBounds,
        now: DateTime<Utc>,
    ) -> WatermarkStatus {
        let latest_timestamp_utc = bounds.latest_date.and_then(|d| {
            d.and_hms_opt(0, 0, 0).map(|dt| DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc))
        });
        let (has_gap, gap_duration_days) =
            Self::evaluate_gap(bounds.latest_date, asset_class, timeframe, now);

        debug!(
            "Watermark scan for {}: latest={:?}, total_rows={}, has_gap={}, days={}",
            symbol, bounds.latest_date, bounds.total_rows, has_gap, gap_duration_days
        );

        WatermarkStatus {
            symbol: symbol.to_string(),
            asset_class: asset_class.to_string(),
            timeframe: timeframe.to_string(),
            earliest_date: bounds.earliest_date,
            latest_timestamp_utc,
            latest_date: bounds.latest_date,
            total_rows: bounds.total_rows,
            has_gap,
            gap_duration_days,
        }
    }
}
