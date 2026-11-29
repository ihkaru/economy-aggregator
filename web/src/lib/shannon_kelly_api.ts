const API_BASE = typeof window !== 'undefined' ? '' : 'http://127.0.0.1:8080';

async function skFetch(url: string): Promise<Response> {
  const res = await fetch(url, { credentials: 'same-origin' });
  if (res.status === 401 && typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent('ea:unauthorized'));
  }
  return res;
}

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
  current_macro_stress: number;
  series: ShannonKellyPoint[];
  bad_start_stress: BadStartStressRow[];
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
  fee_rate_pct: number;
  low_dd: ShannonKellyPresetResult;
  high_cagr: ShannonKellyPresetResult;
  macro_status: MacroStatusSnapshot;
}

export async function fetchShannonKellyAnalysis(params: {
  assetA?: string;
  assetB?: string;
  startDate?: string;
}): Promise<ShannonKellyResponse> {
  const qs = new URLSearchParams();
  if (params.assetA) qs.set('asset_a', params.assetA);
  if (params.assetB) qs.set('asset_b', params.assetB);
  if (params.startDate) qs.set('start_date', params.startDate);
  const res = await skFetch(`${API_BASE}/v1/analytics/shannon-kelly?${qs.toString()}`);
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: `HTTP ${res.status}` }));
    throw new Error(err.error || `HTTP ${res.status}`);
  }
  return res.json();
}
