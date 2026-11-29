<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { createSupplyChainChart, type SupplyChainChartHandle } from '../../lib/supply_chain_chart';
  import SupplyChainSignalsTable from './SupplyChainSignalsTable.svelte';
  import {
    deleteSupplyChainEdge,
    fetchSupplyChainAnalysis,
    fetchSupplyChainGraph,
    fetchSupplyChainLeaderboard,
    upsertSupplyChainEdge,
    type SupplyChainAnalysisResponse,
    type SupplyChainGraph,
    type SupplyChainLeaderboardResponse,
  } from '../../lib/supply_chain_api';

  const PREF_KEY = 'ea_supply_chain_prefs_v1';
  let graph: SupplyChainGraph | null = null;
  let leaderboard: SupplyChainLeaderboardResponse | null = null;
  let analysis: SupplyChainAnalysisResponse | null = null;
  let selectedTarget = 'GOOGL';
  let horizon = 21;
  let range = '1y';
  let dataStartDate = '';
  let runStartDate = '';
  let loading = false;
  let errorMsg: string | null = null;

  let newSupplier = '';
  let newRel = 'supplier';
  let newNotes = '';

  let chartContainer: HTMLElement | null = null;
  let chartHandle: SupplyChainChartHandle | null = null;
  let resizeObserver: ResizeObserver | null = null;

  function savePrefs() {
    try {
      localStorage.setItem(PREF_KEY, JSON.stringify({ target: selectedTarget, horizon, range, dataStartDate, runStartDate }));
    } catch {}
  }

  function loadPrefs() {
    try {
      const raw = localStorage.getItem(PREF_KEY);
      if (!raw) return false;
      const p = JSON.parse(raw);
      if (p?.target) selectedTarget = String(p.target);
      if (p?.horizon === 5 || p?.horizon === 21) horizon = p.horizon;
      if (typeof p?.range === 'string') range = p.range;
      if (typeof p?.dataStartDate === 'string') dataStartDate = p.dataStartDate;
      if (typeof p?.runStartDate === 'string') runStartDate = p.runStartDate;
      return Boolean(p?.target);
    } catch {
      return false;
    }
  }

  function validateDates(): string | null {
    const earliest = analysis?.earliest_available_date;
    const latest = analysis?.latest_available_date;
    if (dataStartDate && earliest && dataStartDate < earliest) {
      return `Sanity check failed: Data Start (${dataStartDate}) is earlier than earliest available bar (${earliest}).`;
    }
    if (dataStartDate && runStartDate && runStartDate < dataStartDate) {
      return `Sanity check failed: Run Start (${runStartDate}) cannot be earlier than Data Start (${dataStartDate}).`;
    }
    if (runStartDate && latest && runStartDate > latest) {
      return `Sanity check failed: Run Start (${runStartDate}) exceeds latest available bar (${latest}).`;
    }
    return null;
  }

  function ensureChart() {
    if (chartContainer && !chartHandle) {
      chartHandle = createSupplyChainChart(chartContainer);
      resizeObserver = new ResizeObserver((entries) => {
        for (const entry of entries) {
          const { width, height } = entry.contentRect;
          if (width > 0 && height > 0) chartHandle?.resize(width, height);
        }
      });
      resizeObserver.observe(chartContainer);
    }
  }

  async function loadAnalysis(target = selectedTarget) {
    selectedTarget = target;
    const clientErr = validateDates();
    if (clientErr) {
      errorMsg = clientErr;
      return;
    }
    savePrefs();
    loading = true;
    errorMsg = null;
    try {
      const res = await fetchSupplyChainAnalysis(selectedTarget, horizon, range, dataStartDate, runStartDate);
      analysis = res;
      if (!dataStartDate) dataStartDate = res.data_start_date;
      if (!runStartDate) runStartDate = res.backtest_start_date;
      await tick();
      ensureChart();
      chartHandle?.update(res);
    } catch (e: any) {
      errorMsg = e?.message || 'Failed to load supply-chain analysis';
    } finally {
      loading = false;
    }
  }

  function resetDates() {
    dataStartDate = '';
    runStartDate = '';
    loadLeaderboard();
    loadAnalysis(selectedTarget);
  }

  async function addSupplier() {
    if (!newSupplier.trim()) return;
    try {
      graph = await upsertSupplyChainEdge({
        target: selectedTarget,
        supplier: newSupplier.trim(),
        relationship: newRel.trim() || 'supplier',
        notes: newNotes.trim(),
      });
      newSupplier = '';
      newNotes = '';
      await loadAnalysis(selectedTarget);
    } catch (e: any) {
      errorMsg = e?.message || 'Failed to add edge';
    }
  }

  async function removeSupplier(sup: string) {
    try {
      graph = await deleteSupplyChainEdge(selectedTarget, sup);
      await loadAnalysis(selectedTarget);
    } catch (e: any) {
      errorMsg = e?.message || 'Failed to remove edge';
    }
  }

  async function loadLeaderboard() {
    const clientErr = validateDates();
    if (clientErr) {
      errorMsg = clientErr;
      return;
    }
    try {
      leaderboard = await fetchSupplyChainLeaderboard(horizon, dataStartDate, runStartDate);
    } catch (e: any) {
      errorMsg = e?.message || 'Failed to load leaderboard';
    }
  }

  onMount(async () => {
    const hasSavedTarget = loadPrefs();
    try {
      const [g, lb] = await Promise.all([
        fetchSupplyChainGraph(),
        fetchSupplyChainLeaderboard(horizon, dataStartDate, runStartDate),
      ]);
      graph = g;
      leaderboard = lb;
      if (!hasSavedTarget) {
        if (lb.top5_by_sortino.length > 0) selectedTarget = lb.top5_by_sortino[0];
        else if (g.top5_recommended.length > 0) selectedTarget = g.top5_recommended[0];
      }
    } catch (e: any) {
      errorMsg = e?.message || 'Failed to load supply chain graph';
    }
    await loadAnalysis(selectedTarget);
  });

  onDestroy(() => {
    resizeObserver?.disconnect();
    chartHandle?.destroy();
  });

  $: currentEdges = graph?.edges.filter((e) => e.target === selectedTarget) ?? [];
  $: sigClass = analysis?.signal === 'BUY' ? 'sig-buy' : analysis?.signal === 'SELL' ? 'sig-sell' : 'sig-hold';
</script>

<div class="sc-shell">
  <div class="sc-header">
    <div>
      <div class="eyebrow">SUPPLY-CHAIN LEAD-LAG ANALYZER · TOP 5 BY NET SORTINO</div>
      <h2 class="title">Cross-Stock Supply-Chain Signal — {selectedTarget}</h2>
    </div>
    <div class="controls">
      <div class="btn-group">
        {#each (leaderboard?.top5_by_sortino || graph?.top5_recommended || ['ADI', 'NXPI', 'INTC', 'AAPL', 'ORCL']) as t}
          <button class="ctrl-btn top-btn" class:active={selectedTarget === t} on:click={() => loadAnalysis(t)}>
            ★ {t}
          </button>
        {/each}
      </div>
      {#if graph}
        <select class="target-select" bind:value={selectedTarget} on:change={() => loadAnalysis(selectedTarget)}>
          {#each graph.tech20_targets as t}
            <option value={t}>{t}</option>
          {/each}
        </select>
      {/if}
      <div class="btn-group">
        <button class="ctrl-btn" class:active={horizon === 5} on:click={() => { horizon = 5; loadLeaderboard(); loadAnalysis(); }}>5D</button>
        <button class="ctrl-btn" class:active={horizon === 21} on:click={() => { horizon = 21; loadLeaderboard(); loadAnalysis(); }}>21D</button>
      </div>
      <div class="btn-group">
        {#each ['3m', '6m', '1y', '3y', 'all'] as r}
          <button class="ctrl-btn" class:active={range === r} on:click={() => { range = r; loadAnalysis(); }}>{r.toUpperCase()}</button>
        {/each}
      </div>
      <div class="btn-group">
        <span class="tag">Data From</span>
        <input type="date" class="inp" bind:value={dataStartDate} min={analysis?.earliest_available_date} max={analysis?.latest_available_date} />
        <span class="tag">Run From</span>
        <input type="date" class="inp" bind:value={runStartDate} min={dataStartDate || analysis?.earliest_available_date} max={analysis?.latest_available_date} />
        <button class="add-btn" on:click={() => { loadLeaderboard(); loadAnalysis(selectedTarget); }}>APPLY</button>
        <button class="ctrl-btn" on:click={resetDates}>RESET</button>
      </div>
    </div>
  </div>

  {#if loading}<div class="loading-bar"></div>{/if}
  {#if errorMsg}<div class="err-box">{errorMsg}</div>{/if}

  {#if analysis}
    <div class="decision-banner {sigClass}">
      <div class="signal-pill">{analysis.signal}</div>
      <div class="decision-main">
        <div class="decision-top">
          <span class="price-now">{analysis.target} ${analysis.latest_price.toFixed(2)}</span>
          <span class="tag">Position: {analysis.current_position > 0.5 ? '1.0x Long (No Pyramiding)' : '0.0x Cash / Flat'}</span>
          <span class="tag">Fees: {analysis.fee_buy_pct.toFixed(1)}% Buy + {analysis.fee_sell_pct.toFixed(1)}% Sell ({analysis.round_trip_breakeven_pct.toFixed(1)}% Breakeven)</span>
          <span class="tag">Backtest: {analysis.backtest_start_date} &rarr; {analysis.as_of}</span>
        </div>
        <div class="decision-reason">{analysis.signal_reason}</div>
      </div>
      <div class="forecast-box">
        <div class="fc-label">{analysis.horizon_days}-DAY MODEL TARGET</div>
        <div class="fc-val">${analysis.forecast_price.toFixed(2)} ({analysis.forecast_ret_pct >= 0 ? '+' : ''}{analysis.forecast_ret_pct.toFixed(2)}%)</div>
      </div>
    </div>

    <div class="kpi-strip">
      <div class="kpi-card">
        <div class="kpi-lbl">NET PNL (AFTER 0.8% FEES)</div>
        <div class="kpi-val {analysis.strategy_pnl_pct >= 0 ? 'st-ok' : 'st-bad'}">{analysis.strategy_pnl_pct >= 0 ? '+' : ''}{analysis.strategy_pnl_pct.toFixed(1)}%</div>
        <div class="kpi-sub">Buy &amp; Hold: {analysis.buy_hold_pnl_pct >= 0 ? '+' : ''}{analysis.buy_hold_pnl_pct.toFixed(1)}% · {analysis.total_trades} trades</div>
      </div>
      <div class="kpi-card">
        <div class="kpi-lbl">CAGR (ANNUALIZED)</div>
        <div class="kpi-val {analysis.strategy_cagr_pct >= 0 ? 'st-ok' : 'st-bad'}">{analysis.strategy_cagr_pct >= 0 ? '+' : ''}{analysis.strategy_cagr_pct.toFixed(1)}%</div>
        <div class="kpi-sub">Buy &amp; Hold: {analysis.buy_hold_cagr_pct >= 0 ? '+' : ''}{analysis.buy_hold_cagr_pct.toFixed(1)}% / yr</div>
      </div>
      <div class="kpi-card">
        <div class="kpi-lbl">SORTINO RATIO (NET)</div>
        <div class="kpi-val">{analysis.strategy_sortino.toFixed(2)}</div>
        <div class="kpi-sub">Buy &amp; Hold: {analysis.buy_hold_sortino.toFixed(2)}</div>
      </div>
      <div class="kpi-card">
        <div class="kpi-lbl">SHARPE RATIO (NET)</div>
        <div class="kpi-val">{analysis.strategy_sharpe.toFixed(2)}</div>
        <div class="kpi-sub">Buy &amp; Hold: {analysis.buy_hold_sharpe.toFixed(2)}</div>
      </div>
      <div class="kpi-card">
        <div class="kpi-lbl">MAX DRAWDOWN &amp; UNDERWATER</div>
        <div class="kpi-val st-bad">{analysis.strategy_max_dd_pct.toFixed(1)}% · {analysis.strategy_max_underwater_days}d</div>
        <div class="kpi-sub">B&amp;H: {analysis.buy_hold_max_dd_pct.toFixed(1)}% · {analysis.buy_hold_max_underwater_days}d underwater</div>
      </div>
    </div>

    <div class="chart-card">
      <div class="tag" style="margin-bottom:6px;display:inline-block;">Blue: {analysis.target} Close · Amber Dashed: {analysis.horizon_days}D Model Forecast · Arrows: Non-Pyramiding BUY / SELL Transitions</div>
      <div class="chart-canvas" bind:this={chartContainer}></div>
    </div>
    <div class="bottom-grid">
      <div class="panel-card">
        <div class="p-title">SUPPLY-CHAIN DRIVERS FOR {selectedTarget} (AUTO-SAVED &amp; SUBSCRIBED)</div>
        <div class="edge-form">
          <input class="inp" placeholder="Supplier ticker (e.g. 4063.T)" bind:value={newSupplier} />
          <input class="inp" placeholder="Role (e.g. foundry, wafers)" bind:value={newRel} />
          <input class="inp" placeholder="Notes (optional)" bind:value={newNotes} />
          <button class="add-btn" on:click={addSupplier}>+ ADD</button>
        </div>
        <div class="edge-list">
          {#if currentEdges.length === 0}<div class="kpi-sub">No suppliers registered yet. Add one above to auto-subscribe.</div>{/if}
          {#each currentEdges as edge}
            <div class="edge-row">
              <span><b>{edge.supplier}</b> <small>({edge.relationship})</small> {edge.notes}</span>
              <button class="del-btn" on:click={() => removeSupplier(edge.supplier)}>×</button>
            </div>
          {/each}
        </div>
      </div>

      <div class="panel-card">
        <div class="p-title">LEAD-LAG STABILITY MATRIX (IN-SAMPLE &le;2022 vs OOS 2023+)</div>
        <div class="table-wrap">
          <table>
            <thead><tr><th>Driver</th><th>Lag</th><th>In-Sample r</th><th>OOS r</th><th>t-Stat</th><th>Regime</th></tr></thead>
            <tbody>
              {#each analysis.lag_matrix.slice(0, 10) as row}
                <tr>
                  <td>{row.feature}</td>
                  <td>{row.lag_days}d</td>
                  <td>{row.r_discovery.toFixed(3)}</td>
                  <td>{row.r_oos.toFixed(3)}</td>
                  <td>{row.newey_west_t.toFixed(2)}</td>
                  <td class={row.status === 'SURVIVED' ? 'st-ok' : row.status === 'FLIPPED' ? 'st-bad' : 'st-warn'}>{row.status === 'SURVIVED' ? 'CONSISTENT' : row.status === 'FLIPPED' ? 'REVERSED' : 'WEAK'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
      <div class="panel-card">
        <div class="p-title">RECENT TRADE TRANSITIONS — {selectedTarget} (NO PYRAMIDING)</div>
        <div class="table-wrap">
          <table>
            <thead><tr><th>Date</th><th>Action</th><th>Price</th><th>{analysis.horizon_days}D Forecast</th><th>Position</th></tr></thead>
            <tbody>
              {#if analysis.recent_signals.length === 0}<tr><td colspan="5">No trade transitions in history.</td></tr>{/if}
              {#each analysis.recent_signals as ev}
                <tr>
                  <td>{ev.time}</td>
                  <td class={ev.action === 'BUY_ENTRY' ? 'st-ok' : 'st-bad'}>{ev.action === 'BUY_ENTRY' ? 'BUY (Enter 1x)' : 'SELL (Exit)'}</td>
                  <td>${ev.price.toFixed(2)}</td>
                  <td>{ev.forecast_ret_pct >= 0 ? '+' : ''}{ev.forecast_ret_pct.toFixed(2)}%</td>
                  <td>{ev.position_after > 0.5 ? '1.0x Long' : '0.0x Cash'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>

      {#if leaderboard}
        <div class="panel-card">
          <div class="p-title">20 TECH LEADERBOARD · RANKED BY NET SORTINO ({leaderboard.horizon_days}D · {leaderboard.round_trip_breakeven_pct.toFixed(1)}% RT FEE)</div>
          <div class="table-wrap">
            <table>
              <thead><tr><th>#</th><th>Target</th><th>Signal</th><th>Sortino</th><th>Sharpe</th><th>CAGR</th><th>MaxDD</th><th>Underwater</th><th>Net PnL</th><th>B&amp;H PnL</th><th>Run From</th><th>Last Trade</th></tr></thead>
              <tbody>
                {#each leaderboard.rows as r, idx}
                  <tr class="click-row" class:sel-row={r.target === selectedTarget} on:click={() => loadAnalysis(r.target)}>
                    <td>{idx < 5 ? `★${idx + 1}` : idx + 1}</td>
                    <td><b>{r.target}</b></td>
                    <td class={r.signal === 'BUY' ? 'st-ok' : r.signal === 'SELL' ? 'st-bad' : 'st-warn'}>{r.signal}</td>
                    <td><b>{r.strategy_sortino.toFixed(2)}</b></td>
                    <td>{r.strategy_sharpe.toFixed(2)}</td>
                    <td class={r.strategy_cagr_pct >= 0 ? 'st-ok' : 'st-bad'}>{r.strategy_cagr_pct >= 0 ? '+' : ''}{r.strategy_cagr_pct.toFixed(1)}%</td>
                    <td>{r.strategy_max_dd_pct.toFixed(1)}%</td>
                    <td title={`B&H: ${r.buy_hold_max_underwater_days}d`}>{r.strategy_max_underwater_days}d</td>
                    <td class={r.strategy_pnl_pct >= 0 ? 'st-ok' : 'st-bad'}>{r.strategy_pnl_pct >= 0 ? '+' : ''}{r.strategy_pnl_pct.toFixed(1)}%</td>
                    <td>{r.buy_hold_pnl_pct >= 0 ? '+' : ''}{r.buy_hold_pnl_pct.toFixed(1)}%</td>
                    <td>{r.backtest_start_date}</td>
                    <td>{r.last_event_date} ({r.last_event_action === 'BUY_ENTRY' ? 'BUY' : r.last_event_action === 'SELL_EXIT' ? 'SELL' : r.last_event_action})</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>
      {/if}
      <SupplyChainSignalsTable signals={leaderboard?.all_signals ?? []} {selectedTarget} onSelectTarget={(t) => loadAnalysis(t)} />
    </div>
  {/if}
</div>

<style>
  .sc-shell { padding: 14px 18px; color: #e2e8f0; display: flex; flex-direction: column; gap: 12px; height: 100%; overflow-y: auto; background: #060911; }
  .sc-header { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 10px; }
  .eyebrow { font-size: 10px; letter-spacing: 0.08em; color: #38bdf8; font-weight: 700; } .title { margin: 2px 0 0; font-size: 16px; font-weight: 700; color: #f8fafc; }
  .controls, .decision-top, .edge-form { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .btn-group { display: flex; gap: 4px; background: #0f172a; padding: 3px; border-radius: 6px; border: 1px solid #1e293b; }
  .ctrl-btn { background: transparent; color: #94a3b8; border: none; padding: 4px 8px; font-size: 11px; font-weight: 600; border-radius: 4px; cursor: pointer; }
  .ctrl-btn.active, .ctrl-btn:hover { background: #1e293b; color: #f8fafc; } .top-btn.active { background: #0ea5e9; color: #082f49; }
  .target-select, .inp { background: #0f172a; color: #f8fafc; border: 1px solid #1e293b; padding: 4px 8px; border-radius: 5px; font-size: 11px; font-weight: 600; } .inp { flex: 1; min-width: 90px; font-weight: 400; }
  .loading-bar { height: 2px; background: linear-gradient(90deg, transparent, #38bdf8, transparent); }
  .err-box { background: rgba(244,63,94,0.14); border: 1px solid rgba(244,63,94,0.4); padding: 8px 12px; border-radius: 6px; color: #fda4af; font-size: 12px; }
  .decision-banner { display: flex; flex-wrap: wrap; align-items: center; gap: 14px; padding: 12px 16px; border-radius: 8px; border: 1px solid #1e293b; background: #0b1220; }
  .sig-buy { border-color: rgba(16,185,129,0.5); background: rgba(16,185,129,0.08); } .sig-hold { border-color: rgba(245,158,11,0.5); background: rgba(245,158,11,0.08); } .sig-sell { border-color: rgba(244,63,94,0.5); background: rgba(244,63,94,0.08); }
  .signal-pill { font-size: 18px; font-weight: 800; padding: 7px 14px; border-radius: 6px; min-width: 82px; text-align: center; }
  .sig-buy .signal-pill { background: #10b981; color: #022c22; } .sig-hold .signal-pill { background: #f59e0b; color: #271502; } .sig-sell .signal-pill { background: #f43f5e; color: #fff1f2; }
  .decision-main { flex: 1; min-width: 240px; } .decision-top { font-size: 12px; font-weight: 700; } .price-now { font-size: 15px; color: #f8fafc; } .tag { background: #1e293b; color: #cbd5e1; padding: 2px 7px; border-radius: 4px; font-size: 10px; }
  .decision-reason { margin-top: 4px; font-size: 12px; color: #cbd5e1; } .forecast-box { text-align: right; } .fc-label { font-size: 10px; color: #94a3b8; font-weight: 700; } .fc-val { font-size: 15px; font-weight: 700; color: #f8fafc; }
  .chart-card { background: #090d16; border: 1px solid #1e293b; border-radius: 8px; padding: 8px; } .chart-canvas { width: 100%; height: 290px; }
  .bottom-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 12px; }
  .panel-card, .kpi-card { background: #0b1220; border: 1px solid #1e293b; border-radius: 8px; padding: 10px 12px; font-size: 11px; display: flex; flex-direction: column; gap: 6px; }
  .p-title, .kpi-lbl { font-size: 10px; font-weight: 700; color: #38bdf8; letter-spacing: 0.06em; } .kpi-lbl { color: #94a3b8; }
  .add-btn { background: #0ea5e9; color: #082f49; border: none; padding: 4px 10px; border-radius: 4px; font-weight: 700; cursor: pointer; font-size: 11px; }
  .edge-list { display: flex; flex-direction: column; gap: 4px; max-height: 180px; overflow-y: auto; } .edge-row { display: flex; justify-content: space-between; align-items: center; background: #0f172a; padding: 5px 8px; border-radius: 4px; } .del-btn { background: transparent; border: none; color: #fb7185; font-size: 14px; cursor: pointer; }
  .table-wrap { overflow-x: auto; } table { width: 100%; border-collapse: collapse; font-size: 11px; } th, td { text-align: left; padding: 4px 6px; border-bottom: 1px solid #1e293b; } th { color: #94a3b8; font-size: 10px; }
  .st-ok { color: #34d399; font-weight: 700; } .st-bad { color: #fb7185; font-weight: 700; } .st-warn { color: #fbbf24; }
  .click-row { cursor: pointer; } .click-row:hover { background: #1e293b; } .sel-row { background: rgba(56, 189, 248, 0.14); }
  .kpi-strip { display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr)); gap: 10px; } .kpi-val { font-size: 18px; font-weight: 800; color: #f8fafc; } .kpi-sub { font-size: 11px; color: #94a3b8; }
</style>
