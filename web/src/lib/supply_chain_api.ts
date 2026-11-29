export type TradeSignal = 'BUY' | 'HOLD' | 'SELL';

export interface SupplyChainEdge {
  target: string;
  supplier: string;
  relationship: string;
  tier: number;
  notes: string;
  updated_at_utc: string;
}

export interface SupplyChainGraph {
  version: string;
  top5_recommended: string[];
  tech20_targets: string[];
  edges: SupplyChainEdge[];
}

export interface SupplyChainLagRow {
  supplier: string;
  feature: string;
  lag_days: number;
  r_discovery: number;
  r_oos: number;
  newey_west_t: number;
  status: string;
}

export interface SupplyChainSeriesPoint {
  time: string;
  close: number;
  forecast_price: number | null;
  signal: TradeSignal | null;
  position: number;
}

export interface RecentSignalEvent {
  time: string;
  action: string;
  signal: TradeSignal;
  price: number;
  forecast_ret_pct: number;
  position_after: number;
}

export interface SupplyChainAnalysisResponse {
  target: string;
  earliest_available_date: string;
  latest_available_date: string;
  data_start_date: string;
  backtest_start_date: string;
  as_of: string;
  horizon_days: number;
  latest_price: number;
  signal: TradeSignal;
  current_position: number;
  no_pyramiding_enforced: boolean;
  fee_buy_pct: number;
  fee_sell_pct: number;
  round_trip_breakeven_pct: number;
  signal_reason: string;
  forecast_ret_pct: number;
  forecast_price: number;
  oos_r2_pct: number;
  directional_accuracy_pct: number;
  baseline_up_rate_pct: number;
  strategy_sortino: number;
  buy_hold_sortino: number;
  strategy_sharpe: number;
  buy_hold_sharpe: number;
  strategy_pnl_pct: number;
  buy_hold_pnl_pct: number;
  strategy_cagr_pct: number;
  buy_hold_cagr_pct: number;
  strategy_max_dd_pct: number;
  buy_hold_max_dd_pct: number;
  strategy_max_underwater_days: number;
  buy_hold_max_underwater_days: number;
  total_trades: number;
  survivor_count: number;
  lag_matrix: SupplyChainLagRow[];
  recent_signals: RecentSignalEvent[];
  history: SupplyChainSeriesPoint[];
}

export interface SupplyChainLeaderboardRow {
  target: string;
  backtest_start_date: string;
  as_of: string;
  latest_price: number;
  signal: TradeSignal;
  current_position: number;
  forecast_ret_pct: number;
  strategy_sortino: number;
  buy_hold_sortino: number;
  strategy_sharpe: number;
  buy_hold_sharpe: number;
  strategy_pnl_pct: number;
  buy_hold_pnl_pct: number;
  strategy_cagr_pct: number;
  buy_hold_cagr_pct: number;
  strategy_max_dd_pct: number;
  buy_hold_max_dd_pct: number;
  strategy_max_underwater_days: number;
  buy_hold_max_underwater_days: number;
  oos_r2_pct: number;
  total_trades: number;
  last_event_date: string;
  last_event_action: string;
}

export interface CrossTickerSignalEvent {
  target: string;
  time: string;
  action: string;
  signal: 'BUY' | 'HOLD' | 'SELL';
  price: number;
  forecast_ret_pct: number;
  position_after: number;
}

export interface SupplyChainLeaderboardResponse {
  horizon_days: number;
  data_start_date?: string | null;
  run_start_date?: string | null;
  fee_buy_pct: number;
  fee_sell_pct: number;
  round_trip_breakeven_pct: number;
  no_pyramiding_enforced: boolean;
  top5_by_sortino: string[];
  rows: SupplyChainLeaderboardRow[];
  all_signals: CrossTickerSignalEvent[];
}

const API_BASE = typeof window !== 'undefined' ? '' : 'http://127.0.0.1:8080';

async function scFetch(url: string, init?: RequestInit): Promise<Response> {
  const res = await fetch(url, { credentials: 'same-origin', ...init });
  if (res.status === 401 && typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent('ea:unauthorized'));
  }
  return res;
}

export async function fetchSupplyChainGraph(): Promise<SupplyChainGraph> {
  const res = await scFetch(`${API_BASE}/v1/supply-chain`);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  const body = await res.json();
  return body.graph as SupplyChainGraph;
}

export async function upsertSupplyChainEdge(payload: {
  target: string;
  supplier: string;
  relationship?: string;
  tier?: number;
  notes?: string;
}): Promise<SupplyChainGraph> {
  const res = await scFetch(`${API_BASE}/v1/supply-chain/edges`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) throw new Error(await res.text());
  const body = await res.json();
  return body.graph as SupplyChainGraph;
}

export async function deleteSupplyChainEdge(target: string, supplier: string): Promise<SupplyChainGraph> {
  const params = new URLSearchParams({ target, supplier });
  const res = await scFetch(`${API_BASE}/v1/supply-chain/edges?${params.toString()}`, {
    method: 'DELETE',
  });
  if (!res.ok) throw new Error(await res.text());
  const body = await res.json();
  return body.graph as SupplyChainGraph;
}

export async function fetchSupplyChainAnalysis(
  target: string,
  horizon: number = 21,
  range: string = '1y',
  dataStart?: string,
  runStart?: string
): Promise<SupplyChainAnalysisResponse> {
  const params = new URLSearchParams({ target, horizon: String(horizon), range });
  if (dataStart?.trim()) params.set('data_start', dataStart.trim());
  if (runStart?.trim()) params.set('run_start', runStart.trim());
  const res = await scFetch(`${API_BASE}/v1/analytics/supply-chain?${params.toString()}`);
  if (!res.ok) throw new Error(await res.text());
  const body = await res.json();
  return body.analysis as SupplyChainAnalysisResponse;
}

export async function fetchSupplyChainLeaderboard(
  horizon: number = 21,
  dataStart?: string,
  runStart?: string
): Promise<SupplyChainLeaderboardResponse> {
  const params = new URLSearchParams({ horizon: String(horizon) });
  if (dataStart?.trim()) params.set('data_start', dataStart.trim());
  if (runStart?.trim()) params.set('run_start', runStart.trim());
  const res = await scFetch(`${API_BASE}/v1/analytics/supply-chain/leaderboard?${params.toString()}`);
  if (!res.ok) throw new Error(await res.text());
  const body = await res.json();
  return body.leaderboard as SupplyChainLeaderboardResponse;
}
