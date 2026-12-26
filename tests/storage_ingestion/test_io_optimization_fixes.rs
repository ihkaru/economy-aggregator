//! Regression tests for HDD I/O amplification, micro-chunk explosion, watermark, and compaction fixes.

use std::fs;
use chrono::{NaiveDate, TimeZone, Utc};
use tempfile::tempdir;

use economy_aggregator::core::types::{AggregatorCandle, AssetClass, IngestionMode, TimeFrame};
use economy_aggregator::features::ingestion::orchestrator::should_run_compaction;
use economy_aggregator::features::ingestion::watermark::{WatermarkCache, WatermarkScanner};
use economy_aggregator::features::storage::{
    LakeCompactor, LakeReader, LakeWriter, PartitionResolver,
};

fn make_candle(symbol: &str, date: &str, close: f64, is_settled: bool) -> AggregatorCandle {
    let dt = chrono::DateTime::parse_from_rfc3339(&format!("{}T00:00:00Z", date))
        .unwrap()
        .with_timezone(&Utc);
    AggregatorCandle {
        time: dt.timestamp(),
        timestamp_utc: dt,
        canonical_symbol: symbol.to_string(),
        timeframe: TimeFrame::D1,
        open: close - 1.0,
        high: close + 2.0,
        low: close - 2.0,
        close,
        volume_base: 100.0,
        volume_quote: close * 100.0,
        source: "yahoo".to_string(),
        raw_symbol: symbol.to_string(),
        ingestion_mode: IngestionMode::RestBatch,
        is_settled,
        sequence_id: None,
        taker_buy_volume_base: None,
        taker_buy_volume_quote: None,
        vwap: None,
        trade_count: None,
        price_type: "last".to_string(),
        raw_metadata: None,
    }
}

fn count_parquet_files(dir: &std::path::Path) -> usize {
    if !dir.exists() {
        return 0;
    }
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("parquet"))
        .count()
}

#[test]
fn test_write_candles_incremental_skips_unchanged_and_consolidates() {
    let tmp = tempdir().unwrap();
    let resolver = PartitionResolver::new(tmp.path().to_path_buf());
    let writer = LakeWriter::new(resolver.clone());

    let c1 = make_candle("SPY", "2026-12-23", 500.0, true);
    let c2 = make_candle("SPY", "2026-12-24", 505.0, false);
    let (added1, paths1) = writer
        .write_candles_incremental(&[c1.clone(), c2.clone()], AssetClass::Equities)
        .unwrap();
    assert_eq!(added1, 2);
    assert_eq!(paths1.len(), 1);
    let part_dir = paths1[0].parent().unwrap().to_path_buf();
    assert_eq!(count_parquet_files(&part_dir), 1);

    // Identical re-fetch must write ZERO files and report 0 changes
    let (added2, paths2) = writer
        .write_candles_incremental(&[c1.clone(), c2.clone()], AssetClass::Equities)
        .unwrap();
    assert_eq!(added2, 0);
    assert!(paths2.is_empty());
    assert_eq!(count_parquet_files(&part_dir), 1);
    assert!(paths1[0].exists());

    // Provisional -> settled upgrade + new bar must consolidate into 1 file total
    let c2_settled = make_candle("SPY", "2026-12-24", 506.0, true);
    let c3 = make_candle("SPY", "2026-12-28", 510.0, true);
    let (added3, paths3) = writer
        .write_candles_incremental(&[c1, c2_settled, c3], AssetClass::Equities)
        .unwrap();
    assert_eq!(added3, 2);
    assert_eq!(paths3.len(), 1);
    assert_eq!(count_parquet_files(&part_dir), 1);
    assert!(!paths1[0].exists(), "old file should be replaced after atomic rename");

    let rows = LakeReader::read_candles(tmp.path(), Some("equities"), "SPY", "1d", None, None).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1].close, 506.0);
    assert!(rows[1].is_settled);
    assert_eq!(rows[2].close, 510.0);
}

#[test]
fn test_read_metadata_bounds_and_latest_candle_exact_across_multiple_files() {
    let tmp = tempdir().unwrap();
    let resolver = PartitionResolver::new(tmp.path().to_path_buf());
    let writer = LakeWriter::new(resolver);

    // Write newer date first and older date second so filename sort order could invert dates
    writer
        .write_candles(&[make_candle("XLE", "2026-12-24", 95.0, true)], AssetClass::Equities)
        .unwrap();
    writer
        .write_candles(&[make_candle("XLE", "2026-11-10", 90.0, true)], AssetClass::Equities)
        .unwrap();
    writer
        .write_candles(&[make_candle("XLE", "2026-12-05", 91.0, true)], AssetClass::Equities)
        .unwrap();

    let (total, first, last) =
        LakeReader::read_metadata_bounds(tmp.path(), Some("equities"), "XLE", "1d").unwrap();
    assert_eq!(total, 3);
    assert_eq!(first.as_deref(), Some("2026-11-10"));
    assert_eq!(last.as_deref(), Some("2026-12-24"));

    let latest = LakeReader::read_latest_candle(tmp.path(), Some("equities"), "XLE", "1d")
        .unwrap()
        .expect("latest candle exists");
    assert_eq!(latest.close, 95.0);
    assert_eq!(latest.timestamp_utc.format("%Y-%m-%d").to_string(), "2026-12-24");
}

#[test]
fn test_compactor_merges_duplicate_compacted_files_too() {
    let tmp = tempdir().unwrap();
    let resolver = PartitionResolver::new(tmp.path().to_path_buf());
    let writer = LakeWriter::new(resolver.clone());

    let c1 = make_candle("TLT", "2026-12-01", 92.0, true);
    let c2 = make_candle("TLT", "2026-12-02", 93.0, true);
    let (_, p1) = writer.write_candles_incremental(&[c1], AssetClass::Equities).unwrap();
    let part_dir = p1[0].parent().unwrap().to_path_buf();
    let extra = part_dir.join("compacted_20261201T000000_deadbeef.parquet");
    let created = writer.write_candles(&[c2], AssetClass::Equities).unwrap();
    fs::rename(&created[0], &extra).unwrap();
    assert_eq!(count_parquet_files(&part_dir), 2);

    let res = LakeCompactor::new().compact_partition(&part_dir, 2).unwrap();
    assert_eq!(res.files_compacted, 2);
    assert_eq!(res.total_rows_after, 2);
    assert_eq!(count_parquet_files(&part_dir), 1);
}

#[test]
fn test_watermark_gap_respects_weekends_and_holidays() {
    let dec24 = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    let sat_dec26 = Utc.with_ymd_and_hms(2026, 12, 26, 10, 0, 0).unwrap();
    let sun_dec27 = Utc.with_ymd_and_hms(2026, 12, 27, 10, 0, 0).unwrap();
    let mon_dec28 = Utc.with_ymd_and_hms(2026, 12, 28, 10, 0, 0).unwrap();

    // Non-crypto: Thu Dec 24 close across Christmas Fri + weekend should NOT trigger gap storms
    assert!(!WatermarkScanner::evaluate_gap(Some(dec24), "equities", "1d", sat_dec26).0);
    assert!(!WatermarkScanner::evaluate_gap(Some(dec24), "forex", "1d", sun_dec27).0);
    assert!(!WatermarkScanner::evaluate_gap(Some(dec24), "commodities", "1d", mon_dec28).0);

    // Crypto trades 24/7: 2-day lag IS a gap
    assert!(WatermarkScanner::evaluate_gap(Some(dec24), "crypto", "1d", sat_dec26).0);

    // Real 5-day gap on Monday MUST still trigger catch-up
    let dec22 = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
    assert!(WatermarkScanner::evaluate_gap(Some(dec22), "equities", "1d", mon_dec28).0);
}

#[test]
fn test_watermark_cache_and_wall_clock_compaction_helper() {
    let tmp = tempdir().unwrap();
    let writer = LakeWriter::new(PartitionResolver::new(tmp.path().to_path_buf()));
    let cache = WatermarkCache::new();

    writer
        .write_candles_incremental(&[make_candle("GLD", "2026-12-23", 240.0, true)], AssetClass::Commodities)
        .unwrap();
    let s1 = cache.scan(tmp.path(), "commodities", "GLD", "1d");
    assert_eq!(s1.total_rows, 1);

    // Write another candle without invalidating cache -> cached count remains 1
    writer
        .write_candles_incremental(&[make_candle("GLD", "2026-12-24", 242.0, true)], AssetClass::Commodities)
        .unwrap();
    assert_eq!(cache.scan(tmp.path(), "commodities", "GLD", "1d").total_rows, 1);

    // After invalidating -> sees updated count 2
    cache.invalidate("commodities", "GLD", "1d");
    let s2 = cache.scan(tmp.path(), "commodities", "GLD", "1d");
    assert_eq!(s2.total_rows, 2);
    assert_eq!(s2.latest_date, NaiveDate::from_ymd_opt(2026, 12, 24));

    let t0 = Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap();
    assert!(!should_run_compaction(t0, t0 + chrono::Duration::hours(5)));
    assert!(should_run_compaction(t0, t0 + chrono::Duration::hours(6)));
}

#[test]
fn test_compactor_skips_and_removes_zero_byte_corrupt_chunk() {
    let tmp = tempdir().unwrap();
    let resolver = PartitionResolver::new(tmp.path().to_path_buf());
    let writer = LakeWriter::new(resolver);

    let files = writer
        .write_candles(&[make_candle("WMT", "2026-12-24", 92.0, true)], AssetClass::Equities)
        .unwrap();
    let part_dir = files[0].parent().unwrap().to_path_buf();
    let corrupt_path = part_dir.join("chunk_20261215T143127_deadbeef.parquet");
    fs::write(&corrupt_path, b"").unwrap();
    assert_eq!(count_parquet_files(&part_dir), 2);

    let res = LakeCompactor::new().compact_partition(&part_dir, 2).unwrap();
    assert_eq!(res.files_compacted, 2);
    assert_eq!(res.total_rows_after, 1);
    assert!(!corrupt_path.exists(), "corrupt 0-byte chunk must be removed");
    assert_eq!(count_parquet_files(&part_dir), 1);
}
