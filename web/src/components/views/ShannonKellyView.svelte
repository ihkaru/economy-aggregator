<script lang="ts">
  import { onMount } from 'svelte';
  import {
    fetchShannonKellyAnalysis,
    type ShannonKellyPresetResult,
    type ShannonKellyResponse,
  } from '../../lib/shannon_kelly_api';

  const PAIR_CANDIDATES = [
    'BNBUSDT',
    'NVDA',
    'AMD',
    'LLY',
    'AXON',
    'BTCUSDT',
    'TQQQ',
    'SOXL',
    'GLD',
    'NFLX',
    'PWR',
    'COST',
    'ORLY',
    'SOLUSDT',
  ];

  const START_PRESETS = [
    { label: '2018-01-02 (Full 2018+)', value: '2018-01-02' },
    { label: '2020-02-19 (COVID Peak)', value: '2020-02-19' },
    { label: '2021-11-08 (2021 Top)', value: '2021-11-08' },
    { label: '2022-01-03 (2022 Bear)', value: '2022-01-03' },
    { label: '2024-07-10 (Semi Pullback)', value: '2024-07-10' },
    { label: '2025-02-19 (Tariff Shock)', value: '2025-02-19' },
  ];

  let assetA = 'TSM';
  let assetB = 'BNBUSDT';
  let customAssetB = '';
  let startDate = '2018-01-02';
  let logScale = true;
  let loading = false;
  let errorMsg: string | null = null;
  let data: ShannonKellyResponse | null = null;
  let hoverIdx: number | null = null;

  async function loadData() {
    loading = true;
    errorMsg = null;
    hoverIdx = null;
    try {
      const targetB = (customAssetB.trim() || assetB).toUpperCase();
      data = await fetchShannonKellyAnalysis({
        assetA: assetA.trim().toUpperCase(),
        assetB: targetB,
        startDate,
      });
    } catch (e: unknown) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  onMount(loadData);

  function fmtPct(v: number, digits = 2): string {
    return `${v >= 0 ? '+' : ''}${v.toFixed(digits)}%`;
  }

  function buildPaths(
    low: ShannonKellyPresetResult,
    hi: ShannonKellyPresetResult,
    useLog: boolean
  ) {
    const w = 900;
    const h = 240;
    const padX = 44;
    const padY = 18;
    const n = Math.min(low.series.length, hi.series.length);
    if (n < 2) return { lowPath: '', hiPath: '', yOne: h / 2, minVal: 1, maxVal: 1, w, h };

    const valsLow = low.series.slice(0, n).map((p) => (useLog ? Math.log10(Math.max(p.equity, 0.05)) : p.equity));
    const valsHi = hi.series.slice(0, n).map((p) => (useLog ? Math.log10(Math.max(p.equity, 0.05)) : p.equity));
    const baseVal = useLog ? 0 : 1;

    let minV = Math.min(baseVal, ...valsLow, ...valsHi);
    let maxV = Math.max(baseVal, ...valsLow, ...valsHi);
    if (Math.abs(maxV - minV) < 1e-6) {
      maxV += 0.1;
      minV -= 0.1;
    }

    const toX = (i: number) => padX + (i / (n - 1)) * (w - padX * 1.3);
    const toY = (v: number) => padY + (1 - (v - minV) / (maxV - minV)) * (h - padY * 2);

    const lowPath = valsLow.map((v, i) => `${i === 0 ? 'M' : 'L'}${toX(i).toFixed(1)},${toY(v).toFixed(1)}`).join(' ');
    const hiPath = valsHi.map((v, i) => `${i === 0 ? 'M' : 'L'}${toX(i).toFixed(1)},${toY(v).toFixed(1)}`).join(' ');

    return {
      lowPath,
      hiPath,
      yOne: toY(baseVal),
      minVal: useLog ? Math.pow(10, minV) : minV,
      maxVal: useLog ? Math.pow(10, maxV) : maxV,
      w,
      h,
    };
  }

  $: chart = data ? buildPaths(data.low_dd, data.high_cagr, logScale) : null;
  $: recentEvents = data
    ? [
        ...data.low_dd.series
          .filter((p) => p.event)
          .map((p) => ({ preset: 'LOW-DD', ...p })),
        ...data.high_cagr.series
          .filter((p) => p.event)
          .map((p) => ({ preset: 'SHANNON 40/40/20', ...p })),
      ]
        .sort((a, b) => b.date.localeCompare(a.date))
        .slice(0, 20)
    : [];
</script>

<div class="sk-root">
  <div class="sk-header">
    <div>
      <h2 class="sk-title">Shannon's Demon &amp; Macro-Shield Portfolio</h2>
      <p class="sk-subtitle">
        Strictly causal (&le; t-1) | 0.4% buy &amp; sell fee | No min trades/month | 100% Cash escape enabled
      </p>
    </div>

    <div class="sk-controls">
      <label class="sk-field">
        <span>Core</span>
        <input type="text" bind:value={assetA} class="sk-input sm" />
      </label>

      <label class="sk-field">
        <span>Asset X</span>
        <select bind:value={assetB} on:change={() => { customAssetB = ''; loadData(); }} class="sk-select">
          {#each PAIR_CANDIDATES as sym}
            <option value={sym}>{sym}</option>
          {/each}
        </select>
      </label>

      <label class="sk-field">
        <span>Custom X</span>
        <input
          type="text"
          placeholder="e.g. CEG"
          bind:value={customAssetB}
          on:keydown={(e) => e.key === 'Enter' && loadData()}
          class="sk-input sm"
        />
      </label>

      <label class="sk-field">
        <span>Start</span>
        <select bind:value={startDate} on:change={loadData} class="sk-select">
          {#each START_PRESETS as sp}
            <option value={sp.value}>{sp.label}</option>
          {/each}
        </select>
      </label>

      <button class="sk-btn" on:click={loadData} disabled={loading}>
        {loading ? 'RUNNING...' : 'RUN'}
      </button>
    </div>
  </div>

  {#if errorMsg}
    <div class="sk-error">{errorMsg}</div>
  {/if}

  {#if data}
    <!-- Live Macro Shield Status -->
    <div class="macro-strip">
      <span class="macro-badge" class:danger={data.macro_status.shield_active}>
        MACRO SHIELD ({data.macro_status.as_of}): {data.macro_status.shield_active ? 'ACTIVE -> 100% CASH' : 'CLEAR'}
        [Score {data.macro_status.stress_score}/4]
      </span>
      <span class="macro-chip" class:tripped={data.macro_status.move_high}>^MOVE &gt; 120</span>
      <span class="macro-chip" class:tripped={data.macro_status.shy_weak}>SHY 63d &lt; -1.0%</span>
      <span class="macro-chip" class:tripped={data.macro_status.hyg_lqd_weak}>HYG/LQD 21d &lt; -1.8%</span>
      <span class="macro-chip" class:tripped={data.macro_status.tnx_shock}>^TNX 21d &gt; +0.50</span>
    </div>

    <!-- Dual Preset Cards -->
    <div class="preset-grid">
      {#each [
        { item: data.low_dd, accent: 'cyan' },
        { item: data.high_cagr, accent: 'amber' }
      ] as card}
        <div class="preset-card {card.accent}">
          <div class="preset-top">
            <div>
              <div class="preset-name">{card.item.label}</div>
              <div class="preset-desc">{card.item.description}</div>
            </div>
            <span class="signal-pill">{card.item.current_signal}</span>
          </div>

          <div class="kpi-row tabular-nums">
            <div class="kpi">
              <span class="k-lbl">CAGR</span>
              <span class="k-val" class:pos={card.item.cagr_pct >= 0} class:neg={card.item.cagr_pct < 0}>
                {fmtPct(card.item.cagr_pct)}
              </span>
            </div>
            <div class="kpi">
              <span class="k-lbl">Sharpe</span>
              <span class="k-val">{card.item.sharpe.toFixed(2)}</span>
            </div>
            <div class="kpi">
              <span class="k-lbl">MaxDD</span>
              <span class="k-val neg">{fmtPct(card.item.max_drawdown_pct)}</span>
            </div>
            <div class="kpi">
              <span class="k-lbl">CapUW (&lt;1.0x)</span>
              <span class="k-val">{card.item.cap_underwater_days}d</span>
            </div>
            <div class="kpi">
              <span class="k-lbl">Final Equity</span>
              <span class="k-val">{card.item.final_equity.toFixed(2)}x</span>
            </div>
            <div class="kpi">
              <span class="k-lbl">Trades</span>
              <span class="k-val">{card.item.trades}</span>
            </div>
          </div>

          <div class="weights-bar">
            <span>Current Target Weights:</span>
            <strong>{card.item.asset_a} {(card.item.current_w_a * 100).toFixed(1)}%</strong>
            <strong>{card.item.asset_b} {(card.item.current_w_b * 100).toFixed(1)}%</strong>
            <strong>CASH {(card.item.current_w_cash * 100).toFixed(1)}%</strong>
          </div>
        </div>
      {/each}
    </div>

    <!-- Equity Curve Comparison -->
    {#if chart}
      <div class="chart-box">
        <div class="chart-head">
          <span>Equity Curve ({data.start_date} &rarr; {data.end_date})</span>
          <div class="chart-legend">
            <span class="lg cyan">&mdash; Low-DD Macro Shield</span>
            <span class="lg amber">&mdash; High-CAGR Shannon 40/40/20</span>
            <button class="scale-btn" on:click={() => (logScale = !logScale)}>
              Scale: {logScale ? 'LOG' : 'LINEAR'}
            </button>
          </div>
        </div>
        <svg viewBox="0 0 {chart.w} {chart.h}" class="eq-svg">
          <line x1="44" y1={chart.yOne} x2={chart.w - 15} y2={chart.yOne} stroke="#475569" stroke-dasharray="4 4" />
          <text x="4" y={chart.yOne + 4} fill="#94a3b8" font-size="10">1.0x</text>
          <text x="4" y="18" fill="#94a3b8" font-size="10">{chart.maxVal.toFixed(1)}x</text>
          <text x="4" y={chart.h - 8} fill="#94a3b8" font-size="10">{chart.minVal.toFixed(2)}x</text>
          <path d={chart.hiPath} fill="none" stroke="#f59e0b" stroke-width="1.8" />
          <path d={chart.lowPath} fill="none" stroke="#22d3ee" stroke-width="2.0" />
        </svg>
      </div>
    {/if}

    <!-- 6-Bad-Start Stress Matrix -->
    <div class="tables-grid">
      <div class="panel">
        <div class="panel-title">6-Worst-Start Stress Test (2018&ndash;2026)</div>
        <div class="table-wrap">
          <table class="sk-table tabular-nums">
            <thead>
              <tr>
                <th>Start Date</th>
                <th>Low-DD CAGR</th>
                <th>Low-DD Sh</th>
                <th>Low-DD MDD</th>
                <th>Low-DD CapUW</th>
                <th>40/40/20 CAGR</th>
                <th>40/40/20 Sh</th>
                <th>40/40/20 MDD</th>
                <th>40/40/20 CapUW</th>
              </tr>
            </thead>
            <tbody>
              {#each data.low_dd.bad_start_stress as row, i}
                {@const hi = data.high_cagr.bad_start_stress[i]}
                <tr>
                  <td>{row.start_date}</td>
                  <td class:pos={row.cagr_pct >= 0} class:neg={row.cagr_pct < 0}>{fmtPct(row.cagr_pct)}</td>
                  <td>{row.sharpe.toFixed(2)}</td>
                  <td class="neg">{fmtPct(row.max_drawdown_pct)}</td>
                  <td>{row.cap_underwater_days}d</td>
                  {#if hi}
                    <td class:pos={hi.cagr_pct >= 0} class:neg={hi.cagr_pct < 0}>{fmtPct(hi.cagr_pct)}</td>
                    <td>{hi.sharpe.toFixed(2)}</td>
                    <td class="neg">{fmtPct(hi.max_drawdown_pct)}</td>
                    <td>{hi.cap_underwater_days}d</td>
                  {/if}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>

      <div class="panel">
        <div class="panel-title">Latest Rebalance &amp; Macro-Shield Events</div>
        <div class="table-wrap">
          <table class="sk-table tabular-nums">
            <thead>
              <tr>
                <th>Date</th>
                <th>Preset</th>
                <th>Event</th>
                <th>Equity</th>
                <th>Macro</th>
              </tr>
            </thead>
            <tbody>
              {#each recentEvents as ev}
                <tr>
                  <td>{ev.date}</td>
                  <td>{ev.preset}</td>
                  <td>{ev.event}</td>
                  <td>{ev.equity.toFixed(2)}x</td>
                  <td>{ev.macro_stress}/4</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .sk-root {
    padding: 16px;
    color: #e2e8f0;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
  }
  .sk-header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    border-bottom: 1px solid #1e293b;
    padding-bottom: 12px;
  }
  .sk-title { margin: 0; font-size: 17px; font-weight: 700; color: #f8fafc; }
  .sk-subtitle { margin: 4px 0 0; font-size: 12px; color: #94a3b8; }
  .sk-controls { display: flex; flex-wrap: wrap; gap: 10px; align-items: flex-end; }
  .sk-field { display: flex; flex-direction: column; gap: 4px; font-size: 11px; color: #94a3b8; }
  .sk-input, .sk-select {
    background: #0f172a;
    border: 1px solid #334155;
    color: #f8fafc;
    border-radius: 6px;
    padding: 6px 8px;
    font-size: 12px;
  }
  .sk-input.sm { width: 88px; }
  .sk-btn {
    background: #0284c7;
    color: #fff;
    border: none;
    border-radius: 6px;
    padding: 7px 14px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .sk-btn:disabled { opacity: 0.5; cursor: not-allowed; }
  .sk-error {
    background: rgba(239, 68, 68, 0.14);
    border: 1px solid #ef4444;
    color: #fca5a5;
    padding: 10px 12px;
    border-radius: 6px;
    font-size: 12px;
  }
  .macro-strip { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .macro-badge {
    font-size: 11px;
    font-weight: 700;
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(16, 185, 129, 0.15);
    border: 1px solid #10b981;
    color: #6ee7b7;
  }
  .macro-badge.danger {
    background: rgba(239, 68, 68, 0.2);
    border-color: #ef4444;
    color: #fca5a5;
  }
  .macro-chip {
    font-size: 11px;
    padding: 3px 8px;
    border-radius: 6px;
    background: #0f172a;
    border: 1px solid #334155;
    color: #94a3b8;
  }
  .macro-chip.tripped {
    border-color: #f59e0b;
    color: #fcd34d;
    background: rgba(245, 158, 11, 0.12);
  }
  .preset-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 12px; }
  .preset-card {
    background: #0f172a;
    border: 1px solid #1e293b;
    border-radius: 8px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .preset-card.cyan { border-top: 3px solid #22d3ee; }
  .preset-card.amber { border-top: 3px solid #f59e0b; }
  .preset-top { display: flex; justify-content: space-between; align-items: flex-start; gap: 8px; }
  .preset-name { font-size: 14px; font-weight: 700; color: #f8fafc; }
  .preset-desc { font-size: 11px; color: #94a3b8; margin-top: 2px; }
  .signal-pill {
    font-size: 10px;
    font-weight: 700;
    padding: 3px 8px;
    border-radius: 4px;
    background: #1e293b;
    color: #e2e8f0;
    white-space: nowrap;
  }
  .kpi-row { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; }
  .kpi { background: #020617; border: 1px solid #1e293b; border-radius: 6px; padding: 8px; display: flex; flex-direction: column; }
  .k-lbl { font-size: 10px; color: #64748b; text-transform: uppercase; }
  .k-val { font-size: 14px; font-weight: 700; margin-top: 2px; }
  .weights-bar { display: flex; flex-wrap: wrap; gap: 10px; font-size: 11px; color: #cbd5e1; border-top: 1px solid #1e293b; padding-top: 8px; }
  .chart-box, .panel {
    background: #0f172a;
    border: 1px solid #1e293b;
    border-radius: 8px;
    padding: 12px;
  }
  .chart-head { display: flex; justify-content: space-between; align-items: center; font-size: 12px; font-weight: 600; margin-bottom: 8px; flex-wrap: wrap; gap: 8px; }
  .chart-legend { display: flex; gap: 12px; align-items: center; font-size: 11px; }
  .lg.cyan { color: #22d3ee; }
  .lg.amber { color: #f59e0b; }
  .scale-btn { background: #1e293b; color: #cbd5e1; border: 1px solid #334155; border-radius: 4px; padding: 2px 8px; font-size: 11px; cursor: pointer; }
  .eq-svg { width: 100%; height: 220px; display: block; }
  .tables-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(360px, 1fr)); gap: 12px; }
  .panel-title { font-size: 13px; font-weight: 700; margin-bottom: 8px; color: #f8fafc; }
  .table-wrap { overflow-x: auto; }
  .sk-table { width: 100%; border-collapse: collapse; font-size: 11px; }
  .sk-table th, .sk-table td { padding: 6px 8px; border-bottom: 1px solid #1e293b; text-align: right; white-space: nowrap; }
  .sk-table th:first-child, .sk-table td:first-child { text-align: left; }
  .sk-table th { color: #94a3b8; font-weight: 600; }
  .pos { color: #34d399; }
  .neg { color: #f87171; }
</style>
