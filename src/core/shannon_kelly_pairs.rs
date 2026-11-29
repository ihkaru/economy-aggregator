//! Persistent Shannon's Demon + Macro Shield Pair Registry.
//! Stored atomically in `<lake_dir>/shannon_kelly_pairs.json` and seeded with
//! researched cross-industry complementary pairs for `TSM`.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShannonKellyPair {
    pub asset_a: String,
    pub asset_b: String,
    pub sector_b: String,
    pub notes: String,
    pub pre_2018: bool,
    pub updated_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShannonKellyPairRegistry {
    pub version: String,
    pub default_asset_a: String,
    pub default_asset_b: String,
    pub pairs: Vec<ShannonKellyPair>,
}

pub struct ShannonKellyPairManager {
    file_path: PathBuf,
}

impl ShannonKellyPairManager {
    pub fn new(lake_dir: &Path) -> Self {
        Self {
            file_path: lake_dir.join("shannon_kelly_pairs.json"),
        }
    }

    pub fn load_or_seed(
        &self,
    ) -> Result<ShannonKellyPairRegistry, Box<dyn std::error::Error + Send + Sync>> {
        if !self.file_path.exists() {
            let seeded = Self::default_registry();
            self.save(&seeded)?;
            return Ok(seeded);
        }
        let raw = fs::read_to_string(&self.file_path)?;
        let reg: ShannonKellyPairRegistry = serde_json::from_str(&raw)?;
        Ok(reg)
    }

    pub fn save(
        &self,
        reg: &ShannonKellyPairRegistry,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = self.file_path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(reg)?;
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &self.file_path)?;
        Ok(())
    }

    pub fn upsert_pair(
        &self,
        asset_a: &str,
        asset_b: &str,
        sector_b: &str,
        notes: &str,
        pre_2018: bool,
    ) -> Result<(ShannonKellyPairRegistry, &'static str), Box<dyn std::error::Error + Send + Sync>>
    {
        let mut reg = self.load_or_seed()?;
        let a = asset_a.trim().to_ascii_uppercase();
        let b = asset_b.trim().to_ascii_uppercase();
        if a.is_empty() || b.is_empty() {
            return Err("asset_a and asset_b cannot be empty".into());
        }
        let now = Utc::now().to_rfc3339();
        if let Some(existing) = reg
            .pairs
            .iter_mut()
            .find(|p| p.asset_a.eq_ignore_ascii_case(&a) && p.asset_b.eq_ignore_ascii_case(&b))
        {
            existing.sector_b = sector_b.trim().to_string();
            existing.notes = notes.trim().to_string();
            existing.pre_2018 = pre_2018;
            existing.updated_at_utc = now;
            self.save(&reg)?;
            return Ok((reg, "updated"));
        }
        reg.pairs.push(ShannonKellyPair {
            asset_a: a,
            asset_b: b,
            sector_b: sector_b.trim().to_string(),
            notes: notes.trim().to_string(),
            pre_2018,
            updated_at_utc: now,
        });
        self.save(&reg)?;
        Ok((reg, "created"))
    }

    pub fn delete_pair(
        &self,
        asset_a: &str,
        asset_b: &str,
    ) -> Result<(ShannonKellyPairRegistry, bool), Box<dyn std::error::Error + Send + Sync>> {
        let mut reg = self.load_or_seed()?;
        let before = reg.pairs.len();
        reg.pairs.retain(|p| {
            !(p.asset_a.eq_ignore_ascii_case(asset_a.trim())
                && p.asset_b.eq_ignore_ascii_case(asset_b.trim()))
        });
        let removed = reg.pairs.len() < before;
        if removed {
            self.save(&reg)?;
        }
        Ok((reg, removed))
    }

    pub fn default_registry() -> ShannonKellyPairRegistry {
        let now = Utc::now().to_rfc3339();
        let p = |b: &str, sector: &str, notes: &str, pre_2018: bool| ShannonKellyPair {
            asset_a: "TSM".to_string(),
            asset_b: b.to_string(),
            sector_b: sector.to_string(),
            notes: notes.to_string(),
            pre_2018,
            updated_at_utc: now.clone(),
        };
        ShannonKellyPairRegistry {
            version: "1.0".to_string(),
            default_asset_a: "TSM".to_string(),
            default_asset_b: "BNBUSDT".to_string(),
            pairs: vec![
                p("BNBUSDT", "Crypto Exchange", "#1 Sharpe (1.57) Low-DD & #1 CAGR (+44.36%) 40/40/20", true),
                p("LLY", "Healthcare/Pharma", "Low corr (+0.15), 40/40/20 Sharpe 1.30, MDD -20.78%", true),
                p("PWR", "Power & Grid", "6-Start minCAGR +26.55% under 40/40/20", true),
                p("AMD", "Semiconductors", "High-beta semi peer, 40/40/20 CAGR +35.07%", true),
                p("AXON", "Defense Tech", "Low-DD Sharpe 1.12, MDD -14.18%, CapUW 7d", true),
                p("GLD", "Commodities/Gold", "Ultra-defensive MDD -8.10%, corr +0.15", true),
                p("BTCUSDT", "Crypto Core", "Low-DD Sharpe 1.27, corr +0.19", true),
                p("HWM", "Aerospace", "Low-DD MDD -9.71%, 6-Start minCAGR +7.31%", true),
                p("FICO", "FinTech/Data", "Low-DD Sharpe 1.12, MDD -10.21%, CapUW 3d", true),
                p("COST", "Consumer Staples", "Low-DD Sharpe 1.16, MDD -8.77%", true),
                p("SOLUSDT", "Crypto L1 (2020+)", "Post-2018 Low-DD Sharpe 1.57, CAGR +29.78%", false),
                p("APP", "AdTech/AI (2021+)", "Post-2018 Low-DD Sharpe 1.37, MDD -13.91%", false),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_upsert_and_delete_pairs() {
        let dir = std::env::temp_dir().join(format!(
            "sk_pairs_test_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = ShannonKellyPairManager::new(&dir);
        let seeded = mgr.load_or_seed().unwrap();
        assert!(seeded.pairs.len() >= 10);

        let (after_up, status) = mgr
            .upsert_pair("TSM", "NVDA", "Semis", "GPU leader", true)
            .unwrap();
        assert_eq!(status, "created");
        assert!(after_up.pairs.iter().any(|p| p.asset_b == "NVDA"));

        let (after_del, removed) = mgr.delete_pair("TSM", "NVDA").unwrap();
        assert!(removed);
        assert!(!after_del.pairs.iter().any(|p| p.asset_b == "NVDA"));

        let _ = fs::remove_dir_all(&dir);
    }
}
