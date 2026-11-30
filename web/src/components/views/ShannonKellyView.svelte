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

  const PREF_KEY = 'ea_shannon_kelly_prefs_v2';

  const RUN_PRESETS = [
    { label: 'Full 2018+', value: '2018-01-02' },
    { label: 'COVID 2020', value: '2020-02-19' },
    { label: 'Top 2021', value: '2021-11-08' },
    { label: 'Bear 2022', value: '2022-01-03' },
    { label: 'Semi 2024', value: '2024-07-10' },
    { label: 'Tariff 2025', value: '2025-02-19' },
  ];

  let assetA = 'TSM';
  let assetB = 'BNBUSDT';
  let dataStartDate = '';
  let runStartDate = '2018-01-02';
  let activeMode: 'BALANCED' | 'GROWTH' = 'GROWTH';
  let historyFilter: 'ACTIVE' | 'BOTH' | 'BALANCED' | 'GROWTH' = 'ACTIVE';
  let logScale = true;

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
        JSON.stringify({ assetA, assetB, dataStartDate, runStartDate, activeMode, logScale })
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
      if (p?.activeMode === 'BALANCED' || p?.activeMode === 'GROWTH') activeMode = p.activeMode;
      if (typeof p?.logScale === 'boolean') logScale = p.logScale;
    } catch {}
  }

  function validateDates(): string | null {
    const earliest = data?.earliest_available_date;
    const latest = data?.latest_available_date;
    if (dataStartDate && earliest && dataStartDate < earliest) {
      return `Data From (${dataStartDate}) lebih awal dari bar tersedia (${earliest}).`;
    }
    if (dataStartDate && runStartDate && runStartDate < dataStartDate) {
      return `Run From (${runStartDate}) tidak boleh lebih awal dari Data From (${dataStartDate}).`;
    }
    if (runStartDate && latest && runStartDate > latest) {
      return `Run From (${runStartDate}) melewati tanggal data terbaru (${latest}).`;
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
        chartHandle.update(data, logScale, activeMode);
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

  function setMode(mode: 'BALANCED' | 'GROWTH') {
    activeMode = mode;
    savePrefs();
    if (data && chartHandle) {
      chartHandle.update(data, logScale, activeMode);
    }
  }

  function toggleScale() {
    logScale = !logScale;
    savePrefs();
    chartHandle?.setScaleMode(logScale);
  }

  function actionTone(txt: string): string {
    if (txt.includes('SELL') || txt.includes('CASH') || txt.includes('SHIELD') || txt.includes('EXIT')) return 'cash';
    if (txt.includes('BUY') || txt.includes('ENTER') || txt.includes('HOLD POSITION') || txt.includes('DUAL')) return 'active';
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
  $: activePreset = data ? (activeMode === 'BALANCED' ? data.low_dd : data.high_cagr) : null;
  $: otherPreset = data ? (activeMode === 'BALANCED' ? data.high_cagr : data.low_dd) : null;
  $: activeSignals = data
    ? [
        ...data.low_dd.series
          .filter((p) => p.event)
          .map((p) => ({ mode: 'BALANCED' as const, modeLabel: 'BALANCED 30/30', ...p })),
        ...data.high_cagr.series
          .filter((p) => p.event)
          .map((p) => ({ mode: 'GROWTH' as const, modeLabel: 'GROWTH 40/40', ...p })),
      ]
        .filter((ev) => {
          const effective = historyFilter === 'ACTIVE' ? activeMode : historyFilter;
          return effective === 'BOTH' || ev.mode === effective;
        })
        .sort((a, b) => b.date.localeCompare(a.date))
        .slice(0, 60)
    : [];
</script>

<div class="sk-root">
  <!-- 1. PAIR & STRATEGY BAR -->
  <div class="top-bar">
    <div class="pair-select-group">
      <div class="brand-title">
        <h2>Shannon &amp; Macro-Shield Execution</h2>
        <span class="sub-rule">Causal &le; t-1 &middot; Fee 0.4% beli/jual &middot; SMA50 (+2%/-3%) &middot; Macro Shield &ge;2/4</span>
      </div>
      <div class="pair-inputs">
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
      </div>
    </div>

    <div class="mode-switch">
      <button
        class="mode-btn cyan"
        class:active={activeMode === 'BALANCED'}
        on:click={() => setMode('BALANCED')}
      >
        <strong>Balanced (30/30)</strong>
        <span>Single 35% &middot; MaxDD rendah</span>
      </button>
      <button
        class="mode-btn amber"
        class:active={activeMode === 'GROWTH'}
        on:click={() => setMode('GROWTH')}
      >
        <strong>Growth (40/40)</strong>
        <span>Single 45% &middot; Potensi CAGR tinggi</span>
      </button>
    </div>
  </div>

  <!-- 2. BACKTEST WINDOW BAR (Data From & Run From) -->
  <div class="window-bar">
    <div class="window-fields">
      <label class="sk-field">
        <span>Data From (Awal Data &amp; Warmup)</span>
        <input
          type="date"
          bind:value={dataStartDate}
          min={data?.earliest_available_date}
          max={data?.latest_available_date}
          class="sk-input"
        />
      </label>
      <label class="sk-field">
        <span>Run From (Mulai Simulasi Modal 1.0x)</span>
        <input
          type="date"
          bind:value={runStartDate}
          min={dataStartDate || data?.earliest_available_date}
          max={data?.latest_available_date}
          class="sk-input"
        />
      </label>
      <button class="sk-btn" on:click={refreshAll} disabled={loading}>
        {loading ? 'MENGHITUNG...' : 'TERAPKAN'}
      </button>
    </div>

    <div class="preset-chips">
      <span class="chips-lbl">Uji Tanggal Buruk:</span>
      {#each RUN_PRESETS as rp}
        <button
          class="chip-btn"
          class:active={runStartDate === rp.value}
          on:click={() => { runStartDate = rp.value; refreshAll(); }}
        >
          {rp.label}
        </button>
      {/each}
    </div>
  </div>

  {#if errorMsg}
    <div class="sk-error">{errorMsg}</div>
  {/if}

  {#if data && activePreset}
    <!-- 3. HERO: KEPUTUSAN HARI INI (BUY / SELL / HOLD) + POTENSI -->
    <div class="hero-card">
      <div class="hero-left">
        <div class="hero-kicker">
          KEPUTUSAN HARI INI ({data.latest_available_date}) &middot; {activePreset.label}
        </div>
        <div class="hero-action-row">
          <span class="hero-action-badge {actionTone(activePreset.today_action)}">
            {activePreset.today_action}
          </span>
          <span class="hero-regime">{activePreset.current_signal}</span>
        </div>
        {#if activePreset.last_event_date}
          <div class="hero-last-ev">
            Sinyal eksekusi terakhir: <strong>{activePreset.last_event_date}</strong> ({activePreset.last_event_label})
          </div>
        {/if}

        <!-- Visual Stacked Allocation Bar -->
        <div class="alloc-wrap">
          <div class="alloc-bar">
            {#if activePreset.current_w_a > 0.005}
              <div class="seg a" style="width: {activePreset.current_w_a * 100}%"></div>
            {/if}
            {#if activePreset.current_w_b > 0.005}
              <div class="seg b" style="width: {activePreset.current_w_b * 100}%"></div>
            {/if}
            {#if activePreset.current_w_cash > 0.005}
              <div class="seg c" style="width: {activePreset.current_w_cash * 100}%"></div>
            {/if}
          </div>
          <div class="alloc-legend tabular-nums">
            <span class="dot a">{activePreset.asset_a}: <strong>{(activePreset.current_w_a * 100).toFixed(1)}%</strong></span>
            <span class="dot b">{activePreset.asset_b}: <strong>{(activePreset.current_w_b * 100).toFixed(1)}%</strong></span>
            <span class="dot c">CASH: <strong>{(activePreset.current_w_cash * 100).toFixed(1)}%</strong></span>
          </div>
        </div>
      </div>

      <div class="hero-right">
        <div class="kpi-grid tabular-nums">
          <div class="kpi-box">
            <span>Potensi Akhir</span>
            <strong>{activePreset.final_equity.toFixed(2)}x</strong>
          </div>
          <div class="kpi-box">
            <span>CAGR</span>
            <strong class:pos={activePreset.cagr_pct >= 0} class:neg={activePreset.cagr_pct < 0}>
              {fmtPct(activePreset.cagr_pct)}
            </strong>
          </div>
          <div class="kpi-box">
            <span>Sharpe</span>
            <strong>{activePreset.sharpe.toFixed(2)}</strong>
          </div>
          <div class="kpi-box">
            <span>Max Drawdown</span>
            <strong class="neg">{fmtPct(activePreset.max_drawdown_pct)}</strong>
          </div>
          <div class="kpi-box">
            <span>CapUW (&lt;1.0x)</span>
            <strong>{activePreset.cap_underwater_days}d</strong>
          </div>
          <div class="kpi-box">
            <span>Total Trade</span>
            <strong>{activePreset.trades}</strong>
          </div>
        </div>

        {#if otherPreset}
          <div class="compare-note tabular-nums">
            Pembanding ({otherPreset.label}): <strong>{otherPreset.final_equity.toFixed(2)}x</strong>
            &middot; CAGR {fmtPct(otherPreset.cagr_pct)} &middot; Sharpe {otherPreset.sharpe.toFixed(2)} &middot; MDD {fmtPct(otherPreset.max_drawdown_pct)}
          </div>
        {/if}

        <div class="macro-strip">
          <span class="macro-badge" class:danger={data.macro_status.shield_active}>
            MACRO SHIELD: {data.macro_status.shield_active ? 'AKTIF (100% CASH)' : 'AMAN'} [{data.macro_status.stress_score}/4]
          </span>
          <span class="macro-chip" class:tripped={data.macro_status.move_high}>^MOVE&gt;120</span>
          <span class="macro-chip" class:tripped={data.macro_status.shy_weak}>SHY&lt;-1%</span>
          <span class="macro-chip" class:tripped={data.macro_status.hyg_lqd_weak}>HYG/LQD&lt;-1.8%</span>
          <span class="macro-chip" class:tripped={data.macro_status.tnx_shock}>^TNX&gt;+0.50</span>
        </div>
      </div>
    </div>

    <!-- 4. CHART & RIWAYAT SINYAL TERDAHULU -->
    <div class="main-split">
      <div class="chart-box">
        <div class="chart-head">
          <span>Kurva Equity &amp; Penanda Sinyal ({data.start_date} &rarr; {data.end_date})</span>
          <div class="chart-legend">
            <span class="lg cyan">&mdash; Balanced 30/30 {activeMode === 'BALANCED' ? '(Marker Aktif)' : '(Pembanding)'}</span>
            <span class="lg amber">&mdash; Growth 40/40 {activeMode === 'GROWTH' ? '(Marker Aktif)' : '(Pembanding)'}</span>
            <button class="scale-btn" on:click={toggleScale}>
              Scale: {logScale ? 'LOG' : 'LINEAR'}
            </button>
          </div>
        </div>
        <div class="lw-chart" bind:this={chartContainer}></div>
      </div>

      <div class="panel">
        <div class="panel-head-row" style="margin-bottom: 8px;">
          <div class="panel-title">
            Riwayat Sinyal Terdahulu ({activeSignals.length} Aksi)
          </div>
          <div class="filter-pills">
            <button class="fp-btn" class:active={historyFilter === 'ACTIVE'} on:click={() => (historyFilter = 'ACTIVE')}>
              Aktif ({activeMode === 'BALANCED' ? '30/30' : '40/40'})
            </button>
            <button class="fp-btn" class:active={historyFilter === 'BOTH'} on:click={() => (historyFilter = 'BOTH')}>
              Keduanya
            </button>
            <button class="fp-btn" class:active={historyFilter === 'BALANCED'} on:click={() => (historyFilter = 'BALANCED')}>
              Balanced
            </button>
            <button class="fp-btn" class:active={historyFilter === 'GROWTH'} on:click={() => (historyFilter = 'GROWTH')}>
              Growth
            </button>
          </div>
        </div>
        <div class="table-wrap max-h">
          <table class="sk-table tabular-nums">
            <thead>
              <tr>
                <th>Tanggal</th>
                <th>Strategi</th>
                <th>Sinyal / Aksi</th>
                <th>{data.asset_a}</th>
                <th>{data.asset_b}</th>
                <th>CASH</th>
                <th>Equity</th>
                <th>Makro</th>
              </tr>
            </thead>
            <tbody>
              {#each activeSignals as ev}
                <tr>
                  <td>{ev.date}</td>
                  <td>
                    <span class="strat-pill {ev.mode === 'BALANCED' ? 'cyan' : 'amber'}">
                      {ev.modeLabel}
                    </span>
                  </td>
                  <td><span class="ev-tag {actionTone(ev.event ?? '')}">{ev.event}</span></td>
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
    </div>

    <!-- 5. SUMBER DATA (DATA PROVENANCE) -->
    {#if data.data_sources && data.data_sources.length > 0}
      <div class="panel">
        <div class="panel-title" style="margin-bottom: 8px;">
          Sumber Data yang Dimanfaatkan (Lakehouse Lokal, Strictly &le; t-1)
        </div>
        <div class="table-wrap">
          <table class="sk-table tabular-nums">
            <thead>
              <tr>
                <th>Simbol</th>
                <th>Peran di Strategi</th>
                <th>Sumber / Provider</th>
                <th>Kelas Aset</th>
                <th>Jumlah Bar</th>
                <th>Rentang Data</th>
              </tr>
            </thead>
            <tbody>
              {#each data.data_sources as src}
                <tr>
                  <td><strong>{src.symbol}</strong></td>
                  <td>{src.role}</td>
                  <td>{src.provider}</td>
                  <td>{src.asset_class}</td>
                  <td>{src.bars}</td>
                  <td>{src.first_date} &rarr; {src.last_date}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    {/if}

    <!-- 6. UJI STRES & WATCHLIST PASANGAN PERSISTEN -->
    <div class="panel">
      <div class="panel-head-row">
        <div class="panel-title">
          Watchlist Pasangan Persisten ({leaderboard?.rows.length ?? 0} Pasangan &middot; Klik untuk Simulasi)
        </div>
        <div class="add-pair-form">
          <input type="text" placeholder="Symbol X (e.g. LEU)" bind:value={newAssetB} class="sk-input sm" />
          <input type="text" placeholder="Sector" bind:value={newSector} class="sk-input sm" />
          <input type="text" placeholder="Notes" bind:value={newNotes} class="sk-input" />
          <label class="chk-lbl">
            <input type="checkbox" bind:checked={newPre2018} />
            <span>Pre-2018</span>
          </label>
          <button class="sk-btn" on:click={handleAddPair}>+ SIMPAN &amp; SUBSCRIBE</button>
        </div>
      </div>

      {#if lbLoading}
        <div class="muted-note">Menghitung perbandingan pasangan persisten...</div>
      {:else if leaderboard}
        <div class="table-wrap">
          <table class="sk-table tabular-nums">
            <thead>
              <tr>
                <th>Pasangan</th>
                <th>Sektor</th>
                <th>Mulai</th>
                <th>Bal CAGR</th>
                <th>Bal Sh</th>
                <th>Bal MDD</th>
                <th>Grw CAGR</th>
                <th>Grw Sh</th>
                <th>Grw MDD</th>
                <th>Sinyal Aktif</th>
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
                  <td><span class="ev-tag {actionTone(r.low_dd_signal)}">{r.low_dd_signal}</span></td>
                  <td>
                    <button
                      class="del-btn"
                      on:click|stopPropagation={() => handleDeletePair(r.asset_a, r.asset_b)}
                      title="Hapus pasangan"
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
  {/if}
</div>

<style>
  .sk-root {
    padding: 16px;
    color: #e2e8f0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
  }
  .top-bar {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    border-bottom: 1px solid #1e293b;
    padding-bottom: 12px;
  }
  .pair-select-group { display: flex; flex-wrap: wrap; align-items: center; gap: 16px; }
  .brand-title h2 { margin: 0; font-size: 17px; font-weight: 700; color: #f8fafc; }
  .sub-rule { font-size: 11px; color: #94a3b8; }
  .pair-inputs { display: flex; gap: 8px; }
  .mode-switch { display: flex; gap: 8px; flex-wrap: wrap; }
  .mode-btn {
    background: #0f172a;
    border: 1px solid #334155;
    border-radius: 8px;
    padding: 7px 12px;
    color: #cbd5e1;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    cursor: pointer;
    font-size: 12px;
  }
  .mode-btn span { font-size: 10px; color: #94a3b8; }
  .mode-btn.cyan.active { border-color: #22d3ee; background: rgba(34, 211, 238, 0.12); color: #f8fafc; }
  .mode-btn.amber.active { border-color: #f59e0b; background: rgba(245, 158, 11, 0.12); color: #f8fafc; }

  .window-bar {
    background: #0f172a;
    border: 1px solid #1e293b;
    border-radius: 8px;
    padding: 10px 12px;
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: flex-end;
    gap: 12px;
  }
  .window-fields { display: flex; flex-wrap: wrap; gap: 10px; align-items: flex-end; }
  .preset-chips { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .chips-lbl { font-size: 11px; color: #94a3b8; margin-right: 4px; }
  .chip-btn {
    background: #020617;
    border: 1px solid #334155;
    color: #cbd5e1;
    border-radius: 999px;
    padding: 4px 10px;
    font-size: 11px;
    cursor: pointer;
  }
  .chip-btn.active { background: #0284c7; border-color: #0284c7; color: #fff; font-weight: 600; }

  .sk-field { display: flex; flex-direction: column; gap: 4px; font-size: 11px; color: #94a3b8; }
  .sk-input, .sk-select {
    background: #020617;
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

  .hero-card {
    background: #0f172a;
    border: 1px solid #1e293b;
    border-left: 4px solid #38bdf8;
    border-radius: 8px;
    padding: 14px;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 16px;
  }
  .hero-kicker { font-size: 11px; color: #94a3b8; font-weight: 700; letter-spacing: 0.04em; }
  .hero-action-row { display: flex; align-items: center; gap: 10px; margin-top: 8px; flex-wrap: wrap; }
  .hero-action-badge {
    font-size: 15px;
    font-weight: 800;
    padding: 6px 14px;
    border-radius: 6px;
  }
  .hero-action-badge.active { background: rgba(16, 185, 129, 0.2); color: #34d399; border: 1px solid #10b981; }
  .hero-action-badge.partial { background: rgba(56, 189, 248, 0.18); color: #38bdf8; border: 1px solid #38bdf8; }
  .hero-action-badge.cash { background: rgba(239, 68, 68, 0.2); color: #fca5a5; border: 1px solid #ef4444; }
  .hero-regime { font-size: 12px; color: #cbd5e1; font-weight: 600; }
  .hero-last-ev { font-size: 11px; color: #94a3b8; margin-top: 6px; }

  .alloc-wrap { margin-top: 12px; display: flex; flex-direction: column; gap: 6px; }
  .alloc-bar { height: 12px; border-radius: 999px; overflow: hidden; display: flex; background: #020617; }
  .seg.a { background: #22d3ee; }
  .seg.b { background: #f59e0b; }
  .seg.c { background: #475569; }
  .alloc-legend { display: flex; gap: 14px; flex-wrap: wrap; font-size: 12px; }
  .dot::before { content: ''; display: inline-block; width: 8px; height: 8px; border-radius: 50%; margin-right: 5px; }
  .dot.a::before { background: #22d3ee; }
  .dot.b::before { background: #f59e0b; }
  .dot.c::before { background: #475569; }

  .hero-right { display: flex; flex-direction: column; gap: 10px; justify-content: space-between; }
  .kpi-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; }
  .kpi-box { background: #020617; border: 1px solid #1e293b; border-radius: 6px; padding: 8px 10px; display: flex; flex-direction: column; }
  .kpi-box span { font-size: 10px; color: #64748b; text-transform: uppercase; }
  .kpi-box strong { font-size: 15px; margin-top: 2px; }
  .compare-note { font-size: 11px; color: #94a3b8; }

  .macro-strip { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .macro-badge {
    font-size: 11px; font-weight: 700; padding: 3px 9px; border-radius: 999px;
    background: rgba(16, 185, 129, 0.15); border: 1px solid #10b981; color: #6ee7b7;
  }
  .macro-badge.danger { background: rgba(239, 68, 68, 0.2); border-color: #ef4444; color: #fca5a5; }
  .macro-chip { font-size: 10px; padding: 2px 7px; border-radius: 5px; background: #020617; border: 1px solid #334155; color: #94a3b8; }
  .macro-chip.tripped { border-color: #f59e0b; color: #fcd34d; background: rgba(245, 158, 11, 0.12); }

  .main-split { display: grid; grid-template-columns: 1.25fr 1fr; gap: 12px; }
  @media (max-width: 1024px) { .main-split { grid-template-columns: 1fr; } }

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
  .lw-chart { width: 100%; height: 290px; }

  .panel-title { font-size: 13px; font-weight: 700; color: #f8fafc; }
  .panel-head-row { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 10px; margin-bottom: 10px; }
  .add-pair-form { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .chk-lbl { display: flex; align-items: center; gap: 4px; font-size: 11px; color: #cbd5e1; }
  .table-wrap { overflow-x: auto; }
  .table-wrap.max-h { max-height: 290px; overflow-y: auto; }
  .sk-table { width: 100%; border-collapse: collapse; font-size: 11px; }
  .sk-table th, .sk-table td { padding: 6px 8px; border-bottom: 1px solid #1e293b; text-align: right; white-space: nowrap; }
  .sk-table th:first-child, .sk-table td:first-child,
  .sk-table th:nth-child(2), .sk-table td:nth-child(2) { text-align: left; }
  .sk-table th { color: #94a3b8; font-weight: 600; position: sticky; top: 0; background: #0f172a; }
  .ev-tag { font-size: 10px; font-weight: 700; padding: 2px 7px; border-radius: 4px; white-space: nowrap; }
  .ev-tag.active { background: rgba(16, 185, 129, 0.18); color: #34d399; border: 1px solid rgba(16, 185, 129, 0.4); }
  .ev-tag.partial { background: rgba(56, 189, 248, 0.15); color: #38bdf8; border: 1px solid rgba(56, 189, 248, 0.35); }
  .ev-tag.cash { background: rgba(239, 68, 68, 0.16); color: #fca5a5; border: 1px solid rgba(239, 68, 68, 0.35); }
  .filter-pills { display: flex; gap: 5px; flex-wrap: wrap; }
  .fp-btn {
    background: #020617;
    border: 1px solid #334155;
    color: #94a3b8;
    border-radius: 5px;
    padding: 3px 8px;
    font-size: 10px;
    font-weight: 600;
    cursor: pointer;
  }
  .fp-btn.active { background: #0284c7; border-color: #0284c7; color: #fff; }
  .strat-pill {
    font-size: 9px;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 4px;
    white-space: nowrap;
  }
  .strat-pill.cyan { background: rgba(34, 211, 238, 0.14); color: #22d3ee; border: 1px solid rgba(34, 211, 238, 0.35); }
  .strat-pill.amber { background: rgba(245, 158, 11, 0.14); color: #f59e0b; border: 1px solid rgba(245, 158, 11, 0.35); }
  .clickable-row { cursor: pointer; }
  .clickable-row:hover { background: rgba(56, 189, 248, 0.08); }
  .selected-row { background: rgba(34, 211, 238, 0.14); }
  .del-btn { background: transparent; border: 1px solid #334155; color: #94a3b8; border-radius: 4px; padding: 1px 6px; cursor: pointer; }
  .del-btn:hover { color: #f87171; border-color: #f87171; }
  .muted-note { font-size: 12px; color: #94a3b8; padding: 8px 0; }
  .pos { color: #34d399; }
  .neg { color: #f87171; }
</style>
