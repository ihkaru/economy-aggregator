<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import {
    createShannonKellyChart,
    type ShannonKellyChartHandle,
  } from '../../lib/shannon_kelly_chart';
  import {
    deleteShannonKellyPair,
    fetchShannonKellyAnalysis,
    fetchShannonKellyLeaderboard,
    fetchShannonKellyPairs,
    upsertShannonKellyPair,
    type ShannonKellyLeaderboardResponse,
    type ShannonKellyPairRegistry,
    type ShannonKellyResponse,
  } from '../../lib/shannon_kelly_api';

  const PREF_KEY = 'ea_shannon_kelly_prefs_v1';

  const RUN_PRESETS = [
    { label: '2018-01-02 (Full 2018+)', value: '2018-01-02' },
    { label: '2020-02-19 (COVID Peak)', value: '2020-02-19' },
    { label: '2021-11-08 (2021 Top)', value: '2021-11-08' },
    { label: '2022-01-03 (2022 Bear)', value: '2022-01-03' },
    { label: '2024-07-10 (Semi Pullback)', value: '2024-07-10' },
    { label: '2025-02-19 (Tariff Shock)', value: '2025-02-19' },
  ];

  let assetA = 'TSM';
  let assetB = 'BNBUSDT';
  let dataStartDate = '';
  let runStartDate = '2018-01-02';
  let logScale = true;
  let signalFilter: 'ALL' | 'BALANCED' | 'GROWTH' = 'ALL';

  let registry: ShannonKellyPairRegistry | null = null;
  let leaderboard: ShannonKellyLeaderboardResponse | null = null;
  let data: ShannonKellyResponse | null = null;

  let loading = false;
  let lbLoading = false;
  let errorMsg: string | null = null;

  let newAssetB = '';
  let newSector = '';
  let newNotes = '';
  let newPre2018 = true;

  let chartContainer: HTMLElement | null = null;
  let chartHandle: ShannonKellyChartHandle | null = null;
  let resizeObserver: ResizeObserver | null = null;

  function savePrefs() {
    try {
      localStorage.setItem(
        PREF_KEY,
        JSON.stringify({ assetA, assetB, dataStartDate, runStartDate, logScale })
      );
    } catch {}
  }

  function loadPrefs() {
    try {
      const raw = localStorage.getItem(PREF_KEY);
      if (!raw) return;
      const p = JSON.parse(raw);
      if (p?.assetA) assetA = String(p.assetA);
      if (p?.assetB) assetB = String(p.assetB);
      if (typeof p?.dataStartDate === 'string') dataStartDate = p.dataStartDate;
      if (typeof p?.runStartDate === 'string' && p.runStartDate) runStartDate = p.runStartDate;
      if (typeof p?.logScale === 'boolean') logScale = p.logScale;
    } catch {}
  }

  function validateDates(): string | null {
    const earliest = data?.earliest_available_date;
    const latest = data?.latest_available_date;
    if (dataStartDate && earliest && dataStartDate < earliest) {
      return `Data From (${dataStartDate}) is earlier than earliest overlapping bar (${earliest}).`;
    }
    if (dataStartDate && runStartDate && runStartDate < dataStartDate) {
      return `Run From (${runStartDate}) cannot be earlier than Data From (${dataStartDate}).`;
    }
    if (runStartDate && latest && runStartDate > latest) {
      return `Run From (${runStartDate}) exceeds latest available bar (${latest}).`;
    }
    return null;
  }

  function ensureChart() {
    if (chartContainer && !chartHandle) {
      chartHandle = createShannonKellyChart(chartContainer);
      resizeObserver = new ResizeObserver((entries) => {
        for (const entry of entries) {
          const { width, height } = entry.contentRect;
          if (width > 0 && height > 0) chartHandle?.resize(width, height);
        }
      });
      resizeObserver.observe(chartContainer);
    }
  }

  async function loadAnalysis() {
    const err = validateDates();
    if (err) {
      errorMsg = err;
      return;
    }
    loading = true;
    errorMsg = null;
    savePrefs();
    try {
      data = await fetchShannonKellyAnalysis({
        assetA: assetA.trim().toUpperCase(),
        assetB: assetB.trim().toUpperCase(),
        dataStart: dataStartDate || undefined,
        runStart: runStartDate || '2018-01-02',
      });
      await tick();
      ensureChart();
      if (data && chartHandle) {
        chartHandle.update(data, logScale);
      }
    } catch (e: unknown) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  async function loadLeaderboard() {
    lbLoading = true;
    try {
      leaderboard = await fetchShannonKellyLeaderboard({
        dataStart: dataStartDate || undefined,
        runStart: runStartDate || '2018-01-02',
      });
    } catch {
    } finally {
      lbLoading = false;
    }
  }

  async function refreshAll() {
    await Promise.all([loadAnalysis(), loadLeaderboard()]);
  }

  async function handleAddPair() {
    const symB = newAssetB.trim().toUpperCase();
    if (!symB) return;
    errorMsg = null;
    try {
      const res = await upsertShannonKellyPair({
        asset_a: assetA.trim().toUpperCase(),
        asset_b: symB,
        sector_b: newSector.trim() || 'Custom',
        notes: newNotes.trim() || 'Added via UI',
        pre_2018: newPre2018,
      });
      registry = res.registry;
      assetB = symB;
      newAssetB = '';
      newSector = '';
      newNotes = '';
      await refreshAll();
    } catch (e: unknown) {
      errorMsg = e instanceof Error ? e.message : String(e);
    }
  }

  async function handleDeletePair(a: string, b: string) {
    try {
      const res = await deleteShannonKellyPair(a, b);
      registry = res.registry;
      await loadLeaderboard();
    } catch (e: unknown) {
      errorMsg = e instanceof Error ? e.message : String(e);
    }
  }

  function selectPair(a: string, b: string) {
    assetA = a;
    assetB = b;
    loadAnalysis();
  }

  function toggleScale() {
    logScale = !logScale;
    savePrefs();
    chartHandle?.setScaleMode(logScale);
  }

  function signalTone(sig: string): string {
    if (sig.includes('SHIELD') || sig.includes('FLAT') || sig.includes('EXIT')) return 'cash';
    if (sig.includes('DUAL') || sig.includes('ENTER')) return 'active';
    return 'partial';
  }

  onMount(async () => {
    loadPrefs();
    try {
      registry = await fetchShannonKellyPairs();
    } catch {}
    await refreshAll();
  });

  onDestroy(() => {
    resizeObserver?.disconnect();
    chartHandle?.destroy();
  });

  function fmtPct(v: number, digits = 2): string {
    return `${v >= 0 ? '+' : ''}${v.toFixed(digits)}%`;
  }

  $: pairOptions = registry?.pairs.map((p) => p.asset_b) ?? ['BNBUSDT', 'LLY', 'PWR', 'AMD', 'AXON', 'GLD'];
  $: historicalSignals = data
    ? [
        ...data.low_dd.series
          .filter((p) => p.event)
          .map((p) => ({ preset: 'BALANCED', label: 'Balanced 30/30', ...p })),
        ...data.high_cagr.series
          .filter((p) => p.event)
          .map((p) => ({ preset: 'GROWTH', label: 'Growth 40/40', ...p })),
      ]
        .filter((ev) => signalFilter === 'ALL' || ev.preset === signalFilter)
        .sort((a, b) => b.date.localeCompare(a.date))
        .slice(0, 60)
    : [];
</script>

<div class="sk-root">
  <!-- Header & Window Controls -->
  <div class="sk-header">
    <div>
      <h2 class="sk-title">Shannon &amp; Macro-Shield Signals ({assetA} + {assetB})</h2>
      <p class="sk-subtitle">
        Strictly causal (&le; t-1) | 0.4% fee | Dynamic Cash + Macro Shield
        {#if data}
          | Data: {data.earliest_available_date} &rarr; {data.latest_available_date}
        {/if}
      </p>
    </div>

    <div class="sk-controls">
      <label class="sk-field">
        <span>Core</span>
        <input type="text" bind:value={assetA} class="sk-input sm" />
      </label>

      <label class="sk-field">
        <span>Asset X</span>
        <select bind:value={assetB} on:change={loadAnalysis} class="sk-select">
          {#each pairOptions as sym}
            <option value={sym}>{sym}</option>
          {/each}
          {#if !pairOptions.includes(assetB)}
            <option value={assetB}>{assetB}</option>
          {/if}
        </select>
      </label>

      <label class="sk-field">
        <span>Data From</span>
        <input
          type="date"
          bind:value={dataStartDate}
          min={data?.earliest_available_date}
          max={data?.latest_available_date}
          class="sk-input"
        />
      </label>

      <label class="sk-field">
        <span>Run From</span>
        <input
          type="date"
          bind:value={runStartDate}
          min={dataStartDate || data?.earliest_available_date}
          max={data?.latest_available_date}
          class="sk-input"
        />
      </label>

      <label class="sk-field">
        <span>Stress Preset</span>
        <select
          value={runStartDate}
          on:change={(e) => {
            runStartDate = e.currentTarget.value;
            refreshAll();
          }}
          class="sk-select"
        >
          {#each RUN_PRESETS as rp}
            <option value={rp.value}>{rp.label}</option>
          {/each}
        </select>
      </label>

      <button class="sk-btn" on:click={refreshAll} disabled={loading}>
        {loading ? 'LOADING...' : 'APPLY'}
      </button>
    </div>
  </div>

  {#if errorMsg}
    <div class="sk-error">{errorMsg}</div>
  {/if}

  {#if data}
    <!-- 1. SINYAL TERBARU (Latest Actionable Signals + Macro Status) -->
    <div class="macro-strip">
      <span class="macro-badge" class:danger={data.macro_status.shield_active}>
        MACRO SHIELD ({data.macro_status.as_of}): {data.macro_status.shield_active ? 'ACTIVE -> 100% CASH' : 'CLEAR'}
        [{data.macro_status.stress_score}/4]
      </span>
      <span class="macro-chip" class:tripped={data.macro_status.move_high}>^MOVE &gt; 120</span>
      <span class="macro-chip" class:tripped={data.macro_status.shy_weak}>SHY 63d &lt; -1.0%</span>
      <span class="macro-chip" class:tripped={data.macro_status.hyg_lqd_weak}>HYG/LQD 21d &lt; -1.8%</span>
      <span class="macro-chip" class:tripped={data.macro_status.tnx_shock}>^TNX 21d &gt; +0.50</span>
    </div>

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
            <span class="signal-pill {signalTone(card.item.current_signal)}">
              {card.item.current_signal}
            </span>
          </div>

          <div class="alloc-strip tabular-nums">
            <div class="alloc-item">
              <span class="alloc-lbl">{card.item.asset_a}</span>
              <span class="alloc-val">{(card.item.current_w_a * 100).toFixed(1)}%</span>
            </div>
            <div class="alloc-item">
              <span class="alloc-lbl">{card.item.asset_b}</span>
              <span class="alloc-val">{(card.item.current_w_b * 100).toFixed(1)}%</span>
            </div>
            <div class="alloc-item cash">
              <span class="alloc-lbl">CASH</span>
              <span class="alloc-val">{(card.item.current_w_cash * 100).toFixed(1)}%</span>
            </div>
          </div>

          <div class="kpi-strip tabular-nums">
            <div><span>CAGR</span><strong class:pos={card.item.cagr_pct >= 0} class:neg={card.item.cagr_pct < 0}>{fmtPct(card.item.cagr_pct)}</strong></div>
            <div><span>Sharpe</span><strong>{card.item.sharpe.toFixed(2)}</strong></div>
            <div><span>MaxDD</span><strong class="neg">{fmtPct(card.item.max_drawdown_pct)}</strong></div>
            <div><span>CapUW</span><strong>{card.item.cap_underwater_days}d</strong></div>
            <div><span>Equity</span><strong>{card.item.final_equity.toFixed(2)}x</strong></div>
            <div><span>Trades</span><strong>{card.item.trades}</strong></div>
          </div>
        </div>
      {/each}
    </div>

    <!-- 2. EQUITY CURVE WITH SIGNAL MARKERS -->
    <div class="chart-box">
      <div class="chart-head">
        <span>
          Equity Curve &amp; Signal Markers ({data.start_date} &rarr; {data.end_date})
        </span>
        <div class="chart-legend">
          <span class="lg cyan">&mdash; Balanced 30/30</span>
          <span class="lg amber">&mdash; Growth 40/40</span>
          <button class="scale-btn" on:click={toggleScale}>
            Scale: {logScale ? 'LOG' : 'LINEAR'}
          </button>
        </div>
      </div>
      <div class="lw-chart" bind:this={chartContainer}></div>
    </div>

    <!-- 3. RIWAYAT SINYAL TERDAHULU (Primary Signal History Table) -->
    <div class="panel">
      <div class="panel-head-row">
        <div class="panel-title">
          Riwayat Sinyal Terdahulu ({historicalSignals.length} Transisi Terbaru)
        </div>
        <div class="filter-pills">
          <button class="fp-btn" class:active={signalFilter === 'ALL'} on:click={() => (signalFilter = 'ALL')}>ALL</button>
          <button class="fp-btn" class:active={signalFilter === 'BALANCED'} on:click={() => (signalFilter = 'BALANCED')}>BALANCED 30/30</button>
          <button class="fp-btn" class:active={signalFilter === 'GROWTH'} on:click={() => (signalFilter = 'GROWTH')}>GROWTH 40/40</button>
        </div>
      </div>
      <div class="table-wrap max-h">
        <table class="sk-table tabular-nums">
          <thead>
            <tr>
              <th>Tanggal</th>
              <th>Preset</th>
              <th>Sinyal / Aksi</th>
              <th>{data.asset_a}</th>
              <th>{data.asset_b}</th>
              <th>CASH</th>
              <th>Equity</th>
              <th>Macro</th>
            </tr>
          </thead>
          <tbody>
            {#each historicalSignals as ev}
              <tr>
                <td>{ev.date}</td>
                <td>{ev.label}</td>
                <td>
                  <span class="ev-tag {signalTone(ev.event ?? '')}">{ev.event}</span>
                </td>
                <td>{(ev.w_a * 100).toFixed(1)}%</td>
                <td>{(ev.w_b * 100).toFixed(1)}%</td>
                <td>{(ev.w_cash * 100).toFixed(1)}%</td>
                <td>{ev.equity.toFixed(2)}x</td>
                <td>{ev.macro_stress}/4</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </div>

    <!-- 4. 6-BAD-START STRESS SUMMARY -->
    <details class="panel">
      <summary class="panel-title summary-toggle">
        Uji Stres 6 Tanggal Masuk Terburuk (2018&ndash;2026)
      </summary>
      <div class="table-wrap" style="margin-top: 8px;">
        <table class="sk-table tabular-nums">
          <thead>
            <tr>
              <th>Start Date</th>
              <th>Bal CAGR</th>
              <th>Bal Sh</th>
              <th>Bal MDD</th>
              <th>Bal UW</th>
              <th>Grw CAGR</th>
              <th>Grw Sh</th>
              <th>Grw MDD</th>
              <th>Grw UW</th>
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
    </details>
  {/if}

  <!-- 5. PERSISTENT PAIR LEADERBOARD -->
  <div class="panel">
    <div class="panel-head-row">
      <div class="panel-title">
        Persistent Pair Watchlist ({leaderboard?.rows.length ?? 0} Pairs | Run From {runStartDate})
      </div>
      <div class="add-pair-form">
        <input type="text" placeholder="Symbol X (e.g. LEU)" bind:value={newAssetB} class="sk-input sm" />
        <input type="text" placeholder="Sector" bind:value={newSector} class="sk-input sm" />
        <input type="text" placeholder="Notes" bind:value={newNotes} class="sk-input" />
        <label class="chk-lbl">
          <input type="checkbox" bind:checked={newPre2018} />
          <span>Pre-2018</span>
        </label>
        <button class="sk-btn" on:click={handleAddPair}>+ PERSIST &amp; SUBSCRIBE</button>
      </div>
    </div>

    {#if lbLoading}
      <div class="muted-note">Computing persistent pair leaderboard...</div>
    {:else if leaderboard}
      <div class="table-wrap">
        <table class="sk-table tabular-nums">
          <thead>
            <tr>
              <th>Pair</th>
              <th>Sector</th>
              <th>Window</th>
              <th>Bal CAGR</th>
              <th>Bal Sh</th>
              <th>Bal MDD</th>
              <th>Grw CAGR</th>
              <th>Grw Sh</th>
              <th>Grw MDD</th>
              <th>Sinyal Terbaru</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each leaderboard.rows as r}
              <tr
                class="clickable-row"
                class:selected-row={r.asset_a === assetA && r.asset_b === assetB}
                on:click={() => selectPair(r.asset_a, r.asset_b)}
              >
                <td><strong>{r.asset_a} + {r.asset_b}</strong></td>
                <td>{r.sector_b}</td>
                <td>{r.start_date}</td>
                <td class:pos={r.low_dd_cagr_pct >= 0} class:neg={r.low_dd_cagr_pct < 0}>{fmtPct(r.low_dd_cagr_pct)}</td>
                <td>{r.low_dd_sharpe.toFixed(2)}</td>
                <td class="neg">{fmtPct(r.low_dd_max_dd_pct)}</td>
                <td class:pos={r.high_cagr_pct >= 0} class:neg={r.high_cagr_pct < 0}>{fmtPct(r.high_cagr_pct)}</td>
                <td>{r.high_sharpe.toFixed(2)}</td>
                <td class="neg">{fmtPct(r.high_max_dd_pct)}</td>
                <td><span class="ev-tag {signalTone(r.low_dd_signal)}">{r.low_dd_signal}</span></td>
                <td>
                  <button
                    class="del-btn"
                    on:click|stopPropagation={() => handleDeletePair(r.asset_a, r.asset_b)}
                    title="Remove persisted pair"
                  >
                    &times;
                  </button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </div>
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
  .sk-input.sm { width: 92px; }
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
  .preset-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 12px; }
  .preset-card {
    background: #0f172a;
    border: 1px solid #1e293b;
    border-radius: 8px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .preset-card.cyan { border-top: 3px solid #22d3ee; }
  .preset-card.amber { border-top: 3px solid #f59e0b; }
  .preset-top { display: flex; justify-content: space-between; align-items: flex-start; gap: 8px; }
  .preset-name { font-size: 14px; font-weight: 700; color: #f8fafc; }
  .preset-desc { font-size: 11px; color: #94a3b8; margin-top: 2px; }
  .signal-pill, .ev-tag {
    font-size: 10px;
    font-weight: 700;
    padding: 3px 8px;
    border-radius: 4px;
    white-space: nowrap;
  }
  .signal-pill.active, .ev-tag.active { background: rgba(16, 185, 129, 0.18); color: #34d399; border: 1px solid rgba(16, 185, 129, 0.4); }
  .signal-pill.partial, .ev-tag.partial { background: rgba(56, 189, 248, 0.15); color: #38bdf8; border: 1px solid rgba(56, 189, 248, 0.35); }
  .signal-pill.cash, .ev-tag.cash { background: rgba(239, 68, 68, 0.16); color: #fca5a5; border: 1px solid rgba(239, 68, 68, 0.35); }
  .alloc-strip { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; }
  .alloc-item {
    background: #020617;
    border: 1px solid #1e293b;
    border-radius: 6px;
    padding: 8px 10px;
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .alloc-lbl { font-size: 11px; color: #94a3b8; font-weight: 600; }
  .alloc-val { font-size: 15px; font-weight: 700; color: #f8fafc; }
  .kpi-strip {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 6px;
    border-top: 1px solid #1e293b;
    padding-top: 8px;
    font-size: 11px;
  }
  .kpi-strip > div { display: flex; flex-direction: column; gap: 2px; }
  .kpi-strip span { font-size: 10px; color: #64748b; text-transform: uppercase; }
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
  .lw-chart { width: 100%; height: 280px; }
  .panel-title { font-size: 13px; font-weight: 700; color: #f8fafc; }
  .summary-toggle { cursor: pointer; }
  .panel-head-row { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 10px; margin-bottom: 10px; }
  .filter-pills { display: flex; gap: 6px; }
  .fp-btn {
    background: #020617;
    border: 1px solid #334155;
    color: #94a3b8;
    border-radius: 5px;
    padding: 4px 10px;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
  }
  .fp-btn.active { background: #0284c7; border-color: #0284c7; color: #fff; }
  .add-pair-form { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .chk-lbl { display: flex; align-items: center; gap: 4px; font-size: 11px; color: #cbd5e1; }
  .table-wrap { overflow-x: auto; }
  .table-wrap.max-h { max-height: 300px; overflow-y: auto; }
  .sk-table { width: 100%; border-collapse: collapse; font-size: 11px; }
  .sk-table th, .sk-table td { padding: 6px 8px; border-bottom: 1px solid #1e293b; text-align: right; white-space: nowrap; }
  .sk-table th:first-child, .sk-table td:first-child,
  .sk-table th:nth-child(2), .sk-table td:nth-child(2),
  .sk-table th:nth-child(3), .sk-table td:nth-child(3) { text-align: left; }
  .sk-table th { color: #94a3b8; font-weight: 600; position: sticky; top: 0; background: #0f172a; }
  .clickable-row { cursor: pointer; }
  .clickable-row:hover { background: rgba(56, 189, 248, 0.08); }
  .selected-row { background: rgba(34, 211, 238, 0.14); }
  .del-btn { background: transparent; border: 1px solid #334155; color: #94a3b8; border-radius: 4px; padding: 1px 6px; cursor: pointer; }
  .del-btn:hover { color: #f87171; border-color: #f87171; }
  .muted-note { font-size: 12px; color: #94a3b8; padding: 8px 0; }
  .pos { color: #34d399; }
  .neg { color: #f87171; }
</style>
