//! Subscription configuration management for autonomous multi-source data ingestion.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubscriptionItem {
    pub source: String,
    #[serde(alias = "raw_symbol")]
    pub symbol: String,
    pub asset_class: String,
    #[serde(default = "default_timeframes")]
    pub timeframes: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_interval_secs: Option<u64>,
    pub created_at_utc: String,
}

fn default_timeframes() -> Vec<String> {
    vec!["1d".to_string()]
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionsConfig {
    pub version: u32,
    pub updated_at_utc: String,
    pub subscriptions: Vec<SubscriptionItem>,
}

pub struct SubscriptionManager {
    file_path: PathBuf,
    cache: RwLock<Option<Vec<SubscriptionItem>>>,
}

impl SubscriptionManager {
    pub fn new(file_path: PathBuf) -> Self {
        Self {
            file_path,
            cache: RwLock::new(None),
        }
    }

    pub fn default_path(base_dir: &Path) -> PathBuf {
        base_dir.join("config").join("subscriptions.json")
    }

    /// Loads active subscriptions from persistent storage or returns in-memory cache.
    pub fn load(&self) -> Result<Vec<SubscriptionItem>, Box<dyn std::error::Error + Send + Sync>> {
        if let Ok(guard) = self.cache.read() {
            if let Some(items) = &*guard {
                return Ok(items.clone());
            }
        }

        if !self.file_path.exists() {
            let defaults = self.generate_core_defaults();
            self.save(&defaults)?;
            return Ok(defaults);
        }

        let content = fs::read_to_string(&self.file_path)?;
        let mut parsed: SubscriptionsConfig = serde_json::from_str(&content)?;
        let defaults = self.generate_core_defaults();
        let mut changed = false;
        for def in defaults {
            let exists = parsed.subscriptions.iter().any(|s| {
                s.source.eq_ignore_ascii_case(&def.source) && s.symbol.eq_ignore_ascii_case(&def.symbol)
            });
            if !exists {
                parsed.subscriptions.push(def);
                changed = true;
            }
        }
        if changed {
            let _ = self.save(&parsed.subscriptions);
        }
        
        if let Ok(mut guard) = self.cache.write() {
            *guard = Some(parsed.subscriptions.clone());
        }

        Ok(parsed.subscriptions)
    }

    /// Atomically writes subscriptions list to persistent JSON file.
    pub fn save(&self, items: &[SubscriptionItem]) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let config = SubscriptionsConfig {
            version: 1,
            updated_at_utc: Utc::now().to_rfc3339(),
            subscriptions: items.to_vec(),
        };

        let json = serde_json::to_string_pretty(&config)?;
        let temp_path = self.file_path.with_extension("tmp");
        {
            let mut file = File::create(&temp_path)?;
            file.write_all(json.as_bytes())?;
            file.flush()?;
        }
        fs::rename(temp_path, &self.file_path)?;

        if let Ok(mut guard) = self.cache.write() {
            *guard = Some(items.to_vec());
        }

        Ok(())
    }

    /// Adds or updates a subscription idempotently by composite key (source, symbol).
    pub fn subscribe(&self, mut item: SubscriptionItem) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let mut current = self.load()?;
        item.created_at_utc = Utc::now().to_rfc3339();
        
        let mut replaced = false;
        for existing in current.iter_mut() {
            if existing.symbol.eq_ignore_ascii_case(&item.symbol)
                && existing.source.eq_ignore_ascii_case(&item.source)
            {
                *existing = item.clone();
                replaced = true;
                break;
            }
        }

        if !replaced {
            current.push(item);
        }

        self.save(&current)?;
        Ok(replaced)
    }

    /// Removes an existing subscription by symbol, optionally filtered by source.
    /// If source is None, removes all subscriptions matching symbol across all sources.
    pub fn unsubscribe(
        &self,
        source: Option<&str>,
        symbol: &str,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let mut current = self.load()?;
        let initial_len = current.len();

        current.retain(|s| {
            if !s.symbol.eq_ignore_ascii_case(symbol) {
                return true; // Keep other symbols
            }
            if let Some(src) = source {
                // Keep if source does not match
                !s.source.eq_ignore_ascii_case(src)
            } else {
                // If no source specified, remove all matches for this symbol
                false
            }
        });

        if current.len() != initial_len {
            self.save(&current)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Lists only active/enabled subscriptions.
    pub fn list_active(&self) -> Result<Vec<SubscriptionItem>, Box<dyn std::error::Error + Send + Sync>> {
        let all = self.load()?;
        Ok(all.into_iter().filter(|s| s.enabled).collect())
    }

    /// Generates core default subscriptions covering all asset classes and sources
    /// (OHLCV candles: Yahoo, Binance, TradingView; non-candle: Macro Calendar, Polymarket, Kalshi).
    fn generate_core_defaults(&self) -> Vec<SubscriptionItem> {
        let now = Utc::now().to_rfc3339();
        let make = |source: &str, symbol: &str, asset_class: &str, tfs: &[&str], poll: Option<u64>| {
            SubscriptionItem {
                source: source.to_string(),
                symbol: symbol.to_string(),
                asset_class: asset_class.to_string(),
                timeframes: tfs.iter().map(|t| t.to_string()).collect(),
                enabled: true,
                poll_interval_secs: poll,
                created_at_utc: now.clone(),
            }
        };
        vec![
            // 1. Yahoo Finance — Global & IDX Equities, Bonds, FX, Commodities (OHLCV Candles)
            make("yahoo", "BBCA.JK", "equities", &["1d"], Some(14_400)),
            make("yahoo", "^GSPC", "equities", &["1d"], Some(14_400)),
            make("yahoo", "TLT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "USDIDR=X", "forex", &["1d"], Some(14_400)),
            make("yahoo", "GC=F", "commodities", &["1d"], Some(14_400)),
            // 2. Binance — Spot Crypto (OHLCV Candles)
            make("binance", "BTCUSDT", "crypto", &["1d", "1h"], Some(3_600)),
            // 3. TradingView — Multi-Venue Equities, Crypto & Gold (OHLCV Candles)
            make("tradingview", "IDX:BBCA", "equities", &["1d"], Some(14_400)),
            make("tradingview", "COINBASE:BTCUSD", "crypto", &["1d", "4h"], Some(3_600)),
            make("tradingview", "OANDA:XAUUSD", "commodities", &["1d"], Some(14_400)),
            // 4. Biquote — Macroeconomic Calendar Releases (Non-Candle Events)
            make("biquote", "US,ID,EU,GB", "macro", &["events"], Some(1_800)),
            // 5. Polymarket & Kalshi — Prediction Market Contracts & Implied Probabilities (Non-Candle)
            make("polymarket", "TOP_ACTIVE", "prediction_markets", &["1h"], Some(1_800)),
            make("kalshi", "TOP_ACTIVE", "prediction_markets", &["1h"], Some(1_800)),
            // 6. Yahoo Finance Liquidity Proxies & Benchmark Indices (^MOVE Bond Vol, DXY, ETFs)
            make("yahoo", "DX-Y.NYB", "forex", &["1d"], Some(14_400)),
            make("yahoo", "^MOVE", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SPY", "equities", &["1d"], Some(14_400)),
            make("yahoo", "QQQ", "equities", &["1d"], Some(14_400)),
            make("yahoo", "GLD", "commodities", &["1d"], Some(14_400)),
            make("yahoo", "IAU", "commodities", &["1d"], Some(14_400)),
            make("yahoo", "IBIT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "BIL", "equities", &["1d"], Some(14_400)),
            make("yahoo", "JNK", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SPTL", "equities", &["1d"], Some(14_400)),
            // 6b. SMH Predictive & Cross-Asset Vol/Rates/FX Universe
            make("yahoo", "SMH", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SOXX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "^SOX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "^VXN", "equities", &["1d"], Some(14_400)),
            make("yahoo", "^VIX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ZT=F", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ZQ=F", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SHY", "equities", &["1d"], Some(14_400)),
            make("yahoo", "IEF", "equities", &["1d"], Some(14_400)),
            make("yahoo", "HYG", "equities", &["1d"], Some(14_400)),
            make("yahoo", "LQD", "equities", &["1d"], Some(14_400)),
            make("yahoo", "^FVX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "^TNX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "^IRX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "HG=F", "commodities", &["1d"], Some(14_400)),
            make("yahoo", "CL=F", "commodities", &["1d"], Some(14_400)),
            make("yahoo", "JPY=X", "forex", &["1d"], Some(14_400)),
            make("yahoo", "TWD=X", "forex", &["1d"], Some(14_400)),
            make("yahoo", "KRW=X", "forex", &["1d"], Some(14_400)),
            // 6c. 20 Tech Targets & Global Semiconductor Supply-Chain Graph
            make("yahoo", "NVDA", "equities", &["1d"], Some(14_400)),
            make("yahoo", "TSM", "equities", &["1d"], Some(14_400)),
            make("yahoo", "MU", "equities", &["1d"], Some(14_400)),
            make("yahoo", "AVGO", "equities", &["1d"], Some(14_400)),
            make("yahoo", "AMD", "equities", &["1d"], Some(14_400)),
            make("yahoo", "QCOM", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ADI", "equities", &["1d"], Some(14_400)),
            make("yahoo", "NXPI", "equities", &["1d"], Some(14_400)),
            make("yahoo", "INTC", "equities", &["1d"], Some(14_400)),
            make("yahoo", "TXN", "equities", &["1d"], Some(14_400)),
            make("yahoo", "MRVL", "equities", &["1d"], Some(14_400)),
            make("yahoo", "AAPL", "equities", &["1d"], Some(14_400)),
            make("yahoo", "MSFT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "GOOGL", "equities", &["1d"], Some(14_400)),
            make("yahoo", "META", "equities", &["1d"], Some(14_400)),
            make("yahoo", "AMZN", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ORCL", "equities", &["1d"], Some(14_400)),
            make("yahoo", "CRM", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ANET", "equities", &["1d"], Some(14_400)),
            make("yahoo", "DELL", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SMCI", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ASML", "equities", &["1d"], Some(14_400)),
            make("yahoo", "AMAT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "LRCX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "KLAC", "equities", &["1d"], Some(14_400)),
            make("yahoo", "TER", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SNPS", "equities", &["1d"], Some(14_400)),
            make("yahoo", "CDNS", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ONTO", "equities", &["1d"], Some(14_400)),
            make("yahoo", "CAMT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ASX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "VRT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "8035.T", "equities", &["1d"], Some(14_400)),
            make("yahoo", "6857.T", "equities", &["1d"], Some(14_400)),
            make("yahoo", "4063.T", "equities", &["1d"], Some(14_400)),
            make("yahoo", "000660.KS", "equities", &["1d"], Some(14_400)),
            make("yahoo", "005930.KS", "equities", &["1d"], Some(14_400)),
            make("yahoo", "3037.TW", "equities", &["1d"], Some(14_400)),
            make("yahoo", "2317.TW", "equities", &["1d"], Some(14_400)),
            // 6d. Shannon's Demon & Cross-Asset Diversification Universe
            make("binance", "ETHUSDT", "crypto", &["1d"], Some(14_400)),
            make("binance", "SOLUSDT", "crypto", &["1d"], Some(14_400)),
            make("binance", "BNBUSDT", "crypto", &["1d"], Some(14_400)),
            make("binance", "XRPUSDT", "crypto", &["1d"], Some(14_400)),
            make("yahoo", "SLV", "commodities", &["1d"], Some(14_400)),
            make("yahoo", "GDX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "USO", "commodities", &["1d"], Some(14_400)),
            make("yahoo", "UNG", "commodities", &["1d"], Some(14_400)),
            make("yahoo", "TQQQ", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SOXL", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SQQQ", "equities", &["1d"], Some(14_400)),
            make("yahoo", "SOXS", "equities", &["1d"], Some(14_400)),
            make("yahoo", "TMF", "equities", &["1d"], Some(14_400)),
            make("yahoo", "VIXY", "equities", &["1d"], Some(14_400)),
            make("yahoo", "XLE", "equities", &["1d"], Some(14_400)),
            make("yahoo", "XLU", "equities", &["1d"], Some(14_400)),
            make("yahoo", "XLP", "equities", &["1d"], Some(14_400)),
            make("yahoo", "XLV", "equities", &["1d"], Some(14_400)),
            make("yahoo", "LLY", "equities", &["1d"], Some(14_400)),
            make("yahoo", "LMT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "XOM", "equities", &["1d"], Some(14_400)),
            make("yahoo", "MSTR", "equities", &["1d"], Some(14_400)),
            make("yahoo", "COIN", "equities", &["1d"], Some(14_400)),
            make("yahoo", "PLTR", "equities", &["1d"], Some(14_400)),
            // 6e. Cross-Industry Equities (Power/Grid, Defense/Space, Insurance, MedTech, Retail, Software)
            make("yahoo", "CEG", "equities", &["1d"], Some(14_400)),
            make("yahoo", "VST", "equities", &["1d"], Some(14_400)),
            make("yahoo", "PWR", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ETN", "equities", &["1d"], Some(14_400)),
            make("yahoo", "HWM", "equities", &["1d"], Some(14_400)),
            make("yahoo", "NOC", "equities", &["1d"], Some(14_400)),
            make("yahoo", "RTX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "RKLB", "equities", &["1d"], Some(14_400)),
            make("yahoo", "PGR", "equities", &["1d"], Some(14_400)),
            make("yahoo", "GS", "equities", &["1d"], Some(14_400)),
            make("yahoo", "COST", "equities", &["1d"], Some(14_400)),
            make("yahoo", "WMT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ORLY", "equities", &["1d"], Some(14_400)),
            make("yahoo", "ISRG", "equities", &["1d"], Some(14_400)),
            make("yahoo", "VRTX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "NVO", "equities", &["1d"], Some(14_400)),
            make("yahoo", "CAT", "equities", &["1d"], Some(14_400)),
            make("yahoo", "URI", "equities", &["1d"], Some(14_400)),
            make("yahoo", "FCX", "equities", &["1d"], Some(14_400)),
            make("yahoo", "NEM", "equities", &["1d"], Some(14_400)),
            make("yahoo", "AXON", "equities", &["1d"], Some(14_400)),
            make("yahoo", "APP", "equities", &["1d"], Some(14_400)),
            make("yahoo", "FICO", "equities", &["1d"], Some(14_400)),
            make("yahoo", "MELI", "equities", &["1d"], Some(14_400)),
            make("yahoo", "NFLX", "equities", &["1d"], Some(14_400)),
            // 7. Closed-System Liquidity & Flow Observations (Frequency-Aware Cadence)
            make("liquidity_macro", "US_MACRO_LIQUIDITY", "observations", &["1d"], Some(21_600)),
            make("tradfi_flows", "TRADFI_FLOWS_COT", "observations", &["1d"], Some(21_600)),
            make("crypto_flows", "CRYPTO_FLOWS_OI", "observations", &["1d"], Some(3_600)),
        ]
    }
}
