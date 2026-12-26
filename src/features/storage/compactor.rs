//! Lake Compactor: Merges high-frequency micro-parquet chunks into unified, deduplicated Parquet files.
//! Solves the "Small Files Problem" (DEBT-01) without downtime.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use chrono::Utc;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::properties::WriterProperties;
use uuid::Uuid;

use crate::core::types::AggregatorCandle;
use crate::features::storage::arrow_schema::candles_to_record_batch;

#[derive(Debug, Clone)]
pub struct CompactionResult {
    pub partition_dir: PathBuf,
    pub files_compacted: usize,
    pub total_rows_before: usize,
    pub total_rows_after: usize,
    pub compacted_file: Option<PathBuf>,
}

pub struct LakeCompactor {
    compression: Compression,
    row_group_size: usize,
}

impl Default for LakeCompactor {
    fn default() -> Self {
        Self {
            compression: Compression::ZSTD(ZstdLevel::try_new(3).unwrap()),
            row_group_size: 65_536, // Larger row groups for compacted long-term files
        }
    }
}

impl LakeCompactor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Compacts all micro-chunks in a specific partition directory.
    /// If fewer than `min_files` exist, compaction is skipped.
    pub fn compact_partition(
        &self,
        part_dir: &Path,
        min_files: usize,
    ) -> Result<CompactionResult, Box<dyn std::error::Error + Send + Sync>> {
        if !part_dir.exists() {
            return Ok(CompactionResult {
                partition_dir: part_dir.to_path_buf(),
                files_compacted: 0,
                total_rows_before: 0,
                total_rows_after: 0,
                compacted_file: None,
            });
        }

        // 1. Collect all chunk_*.parquet and duplicate compacted_*.parquet files (sorted by d_ino on Unix to cut HDD seeks)
        let mut chunk_entries: Vec<(u64, PathBuf)> = Vec::new();
        for entry in fs::read_dir(part_dir)? {
            let entry = entry?;
            let fname = entry.file_name();
            if let Some(file_name) = fname.to_str() {
                if (file_name.starts_with("chunk_") || file_name.starts_with("compacted_"))
                    && file_name.ends_with(".parquet")
                {
                    #[cfg(unix)]
                    let ino = std::os::unix::fs::DirEntryExt::ino(&entry);
                    #[cfg(not(unix))]
                    let ino = 0u64;
                    chunk_entries.push((ino, entry.path()));
                }
            }
        }
        if chunk_entries.len() < min_files {
            return Ok(CompactionResult {
                partition_dir: part_dir.to_path_buf(),
                files_compacted: 0,
                total_rows_before: 0,
                total_rows_after: 0,
                compacted_file: None,
            });
        }
        chunk_entries.sort_unstable_by_key(|(ino, _)| *ino);
        let chunk_paths: Vec<PathBuf> = chunk_entries.into_iter().map(|(_, p)| p).collect();

        // 2. Read and deserialize candles from each micro-chunk (quarantine corrupt/truncated chunks instead of aborting lake)
        let mut all_candles: Vec<AggregatorCandle> = Vec::new();
        let mut bad_paths: Vec<PathBuf> = Vec::new();
        for path in &chunk_paths {
            let file = match File::open(path) {
                Ok(f) => f,
                Err(_) => {
                    bad_paths.push(path.clone());
                    continue;
                }
            };
            let builder = match ParquetRecordBatchReaderBuilder::try_new(file) {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!("Skipping corrupt Parquet chunk {}: {}", path.display(), e);
                    bad_paths.push(path.clone());
                    continue;
                }
            };
            let mut reader = match builder.build() {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!("Skipping unreadable Parquet chunk {}: {}", path.display(), e);
                    bad_paths.push(path.clone());
                    continue;
                }
            };

            while let Some(batch_res) = reader.next() {
                let batch = match batch_res {
                    Ok(b) => b,
                    Err(e) => {
                        tracing::warn!("Skipping corrupt batch in {}: {}", path.display(), e);
                        bad_paths.push(path.clone());
                        break;
                    }
                };
                if let Ok(candles) = crate::features::storage::arrow_schema::record_batch_to_candles(&batch) {
                    all_candles.extend(candles);
                }
            }
        }

        if all_candles.is_empty() {
            for bad in &bad_paths {
                let _ = fs::remove_file(bad);
            }
            return Ok(CompactionResult {
                partition_dir: part_dir.to_path_buf(),
                files_compacted: bad_paths.len(),
                total_rows_before: 0,
                total_rows_after: 0,
                compacted_file: None,
            });
        }

        let total_rows_before = all_candles.len();

        // 3. Deduplicate in-memory: settled records win over provisional
        let mut dedup_map = std::collections::HashMap::new();
        for candle in all_candles {
            let key = candle.natural_key();
            match dedup_map.entry(key) {
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(candle);
                }
                std::collections::hash_map::Entry::Occupied(mut e) => {
                    if !e.get().is_settled && candle.is_settled {
                        e.insert(candle);
                    }
                }
            }
        }

        let mut deduped_candles: Vec<AggregatorCandle> = dedup_map.into_values().collect();
        // Sort chronologically
        deduped_candles.sort_by_key(|c| c.timestamp_utc);

        let total_rows_after = deduped_candles.len();

        // 4. Write compacted file
        let chunk_id = &Uuid::new_v4().to_string()[..8];
        let ts_str = Utc::now().format("%Y%m%dT%H%M%S");
        let compacted_file = part_dir.join(format!("compacted_{}_{}.parquet", ts_str, chunk_id));
        let tmp_file = part_dir.join(format!("compacted_{}_{}.tmp", ts_str, chunk_id));

        let refs: Vec<&AggregatorCandle> = deduped_candles.iter().collect();
        let batch = candles_to_record_batch(&refs)?;

        let props = WriterProperties::builder()
            .set_compression(self.compression)
            .set_dictionary_enabled(true)
            .set_max_row_group_size(self.row_group_size)
            .build();

        let file = File::create(&tmp_file)?;
        let mut writer = ArrowWriter::try_new(file, batch.schema(), Some(props))?;
        writer.write(&batch)?;
        let file = writer.into_inner()?;
        file.sync_all()?;

        // Atomic file commit
        fs::rename(&tmp_file, &compacted_file)?;

        // 5. Clean up old micro-chunks after successful compaction
        for path in &chunk_paths {
            let _ = fs::remove_file(path);
        }

        Ok(CompactionResult {
            partition_dir: part_dir.to_path_buf(),
            files_compacted: chunk_paths.len(),
            total_rows_before,
            total_rows_after,
            compacted_file: Some(compacted_file),
        })
    }

    /// Recursively scans and compacts candle partitions under a root lake directory
    /// (plus observation partitions when present).
    pub fn compact_all(
        &self,
        root_dir: &Path,
        min_files: usize,
    ) -> Result<Vec<CompactionResult>, Box<dyn std::error::Error + Send + Sync>> {
        let mut results = Vec::new();
        let mut dirs = Vec::new();
        let market_root = root_dir.join("market");
        if market_root.exists() {
            Self::collect_partition_dirs(&market_root, &mut dirs);
        } else {
            Self::collect_partition_dirs(root_dir, &mut dirs);
        }
        tracing::info!("Compactor discovered {} candidate partition dir(s)", dirs.len());

        for dir in dirs {
            if dir.components().any(|c| c.as_os_str() == "observations" || c.as_os_str() == "macro" || c.as_os_str() == "prediction_markets") {
                continue;
            }
            match self.compact_partition(&dir, min_files) {
                Ok(res) if res.files_compacted > 0 => {
                    tracing::info!(
                        "Compacted {} files -> {} rows in {}",
                        res.files_compacted,
                        res.total_rows_after,
                        res.partition_dir.display()
                    );
                    results.push(res);
                }
                Err(e) => tracing::warn!("Compaction failed for {}: {}", dir.display(), e),
                _ => {}
            }
        }
        let obs_writer = crate::features::storage::observation_writer::ObservationWriter::new(
            crate::features::storage::partition::PartitionResolver::new(root_dir.to_path_buf()),
        );
        if let Err(e) = obs_writer.compact_all(min_files) {
            tracing::warn!("Observation compaction error: {}", e);
        }
        Ok(results)
    }

    fn collect_partition_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
        let is_month_leaf = dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|s| s.starts_with("month="));
        if let Ok(entries) = fs::read_dir(dir) {
            let mut has_chunks = false;
            let mut subdirs = Vec::new();
            for entry in entries.flatten() {
                // Use d_type from getdents64 (avoids stat() seeks across thousands of chunk files on HDD)
                let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
                if is_dir {
                    subdirs.push(entry.path());
                } else if !has_chunks {
                    let fname = entry.file_name();
                    if let Some(name) = fname.to_str() {
                        if (name.starts_with("chunk_") || name.starts_with("compacted_"))
                            && name.ends_with(".parquet")
                        {
                            has_chunks = true;
                            if is_month_leaf {
                                break;
                            }
                        }
                    }
                }
            }
            if has_chunks {
                out.push(dir.to_path_buf());
            }
            for sub in subdirs {
                Self::collect_partition_dirs(&sub, out);
            }
        }
    }
}
