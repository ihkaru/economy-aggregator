export interface ShannonKellyPoint {
  date: string;
  equity: number;
  drawdown_pct: number;
  w_a: number;
  w_b: number;
  w_cash: number;
  macro_stress: number;
  event: string | null;
}

export interface BadStartStressRow {
  start_date: string;
  cagr_pct: number;
  sharpe: number;
  max_drawdown_pct: number;
  cap_underwater_days: number;
  trades: number;
}

export interface ShannonKellyPresetResult {
  preset_id: string;
  label: string;
  description: string;
  asset_a: string;
  asset_b: string;
  start_date: string;
  end_date: string;
  cagr_pct: number;
  sharpe: number;
  max_drawdown_pct: number;
  cap_underwater_days: number;
  trades: number;
  final_equity: number;
  current_w_a: number;
  current_w_b: number;
  current_w_cash: number;
  current_signal: string;
  today_action: string;
  last_event_date: string | null;
  last_event_label: string | null;
  current_macro_stress: number;
  series: ShannonKellyPoint[];
  bad_start_stress: BadStartStressRow[];
}

export interface DataSourceInfo {
  symbol: string;
  role: string;
  provider: string;
  asset_class: string;
  bars: number;
  first_date: string;
  last_date: string;
}

export interface MacroStatusSnapshot {
  as_of: string;
  stress_score: number;
  shield_active: boolean;
  move_high: boolean;
  shy_weak: boolean;
  hyg_lqd_weak: boolean;
  tnx_shock: boolean;
}

export interface ShannonKellyResponse {
  asset_a: string;
  asset_b: string;
  start_date: string;
  end_date: string;
  earliest_available_date: string;
  latest_available_date: string;
  data_start_date: string | null;
  run_start_date: string;
  fee_rate_pct: number;
  low_dd: ShannonKellyPresetResult;
  high_cagr: ShannonKellyPresetResult;
  macro_status: MacroStatusSnapshot;
  data_sources?: DataSourceInfo[];
}

export interface ShannonKellyPair {
  asset_a: string;
  asset_b: string;
  sector_b: string;
  notes: string;
  pre_2018: boolean;
  updated_at_utc: string;
}

export interface ShannonKellyPairRegistry {
  version: string;
  default_asset_a: string;
  default_asset_b: string;
  pairs: ShannonKellyPair[];
}

export interface ShannonKellyLeaderboardRow {
  asset_a: string;
  asset_b: string;
  sector_b: string;
  pre_2018: boolean;
  start_date: string;
  end_date: string;
  low_dd_cagr_pct: number;
  low_dd_sharpe: number;
  low_dd_max_dd_pct: number;
  low_dd_cap_uw_days: number;
  low_dd_signal: string;
  high_cagr_pct: number;
  high_sharpe: number;
  high_max_dd_pct: number;
  high_cap_uw_days: number;
}

export interface ShannonKellyLeaderboardResponse {
  data_start_date: string | null;
  run_start_date: string;
  fee_rate_pct: number;
  rows: ShannonKellyLeaderboardRow[];
}

const API_BASE = typeof window !== 'undefined' ? '' : 'http://127.0.0.1:8080';

async function skFetch(url: string, init?: RequestInit): Promise<Response> {
  const res = await fetch(url, { credentials: 'same-origin', ...init });
  if (res.status === 401 && typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent('ea:unauthorized'));
  }
  return res;
}

export async function fetchShannonKellyAnalysis(params: {
  assetA?: string;
  assetB?: string;
  dataStart?: string;
  runStart?: string;
}): Promise<ShannonKellyResponse> {
  const qs = new URLSearchParams();
  if (params.assetA) qs.set('asset_a', params.assetA);
  if (params.assetB) qs.set('asset_b', params.assetB);
  if (params.dataStart) qs.set('data_start', params.dataStart);
  if (params.runStart) qs.set('run_start', params.runStart);
  const res = await skFetch(`${API_BASE}/v1/analytics/shannon-kelly?${qs.toString()}`);
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: `HTTP ${res.status}` }));
    throw new Error(err.error || `HTTP ${res.status}`);
  }
  return res.json();
}

export async function fetchShannonKellyPairs(): Promise<ShannonKellyPairRegistry> {
  const res = await skFetch(`${API_BASE}/v1/shannon-kelly/pairs`);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function upsertShannonKellyPair(body: {
  asset_a?: string;
  asset_b: string;
  sector_b?: string;
  notes?: string;
  pre_2018?: boolean;
}): Promise<{ status: string; subscribed: string[]; registry: ShannonKellyPairRegistry }> {
  const res = await skFetch(`${API_BASE}/v1/shannon-kelly/pairs`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: `HTTP ${res.status}` }));
    throw new Error(err.error || `HTTP ${res.status}`);
  }
  return res.json();
}

export async function deleteShannonKellyPair(
  assetA: string,
  assetB: string
): Promise<{ removed: boolean; registry: ShannonKellyPairRegistry }> {
  const qs = new URLSearchParams({ asset_a: assetA, asset_b: assetB });
  const res = await skFetch(`${API_BASE}/v1/shannon-kelly/pairs?${qs.toString()}`, {
    method: 'DELETE',
  });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

export async function fetchShannonKellyLeaderboard(params: {
  dataStart?: string;
  runStart?: string;
}): Promise<ShannonKellyLeaderboardResponse> {
  const qs = new URLSearchParams();
  if (params.dataStart) qs.set('data_start', params.dataStart);
  if (params.runStart) qs.set('run_start', params.runStart);
  const res = await skFetch(`${API_BASE}/v1/analytics/shannon-kelly/leaderboard?${qs.toString()}`);
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: `HTTP ${res.status}` }));
    throw new Error(err.error || `HTTP ${res.status}`);
  }
  return res.json();
}
