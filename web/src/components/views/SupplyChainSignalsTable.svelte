<script lang="ts">
  import type { CrossTickerSignalEvent } from '../../lib/supply_chain_api';

  export let signals: CrossTickerSignalEvent[] = [];
  export let selectedTarget = '';
  export let onSelectTarget: (target: string) => void = () => {};

  type SortKey = 'time' | 'target' | 'action' | 'price' | 'forecast_ret_pct' | 'position_after';

  let searchTicker = '';
  let actionFilter: 'ALL' | 'BUY_ENTRY' | 'SELL_EXIT' = 'ALL';
  let filterFrom = '';
  let filterTo = '';
  let sortKey: SortKey = 'time';
  let sortDir: 'asc' | 'desc' = 'desc';
  let rowLimit: number = 50;

  function toggleSort(key: SortKey) {
    if (sortKey === key) {
      sortDir = sortDir === 'desc' ? 'asc' : 'desc';
    } else {
      sortKey = key;
      sortDir = key === 'target' || key === 'action' ? 'asc' : 'desc';
    }
  }

  function sortIcon(key: SortKey): string {
    if (sortKey !== key) return '';
    return sortDir === 'desc' ? ' ▼' : ' ▲';
  }

  function resetFilters() {
    searchTicker = '';
    actionFilter = 'ALL';
    filterFrom = '';
    filterTo = '';
    sortKey = 'time';
    sortDir = 'desc';
  }

  $: filtered = signals.filter((s) => {
    const q = searchTicker.trim().toUpperCase();
    if (q && !s.target.toUpperCase().includes(q)) return false;
    if (actionFilter !== 'ALL' && s.action !== actionFilter) return false;
    if (filterFrom && s.time < filterFrom) return false;
    if (filterTo && s.time > filterTo) return false;
    return true;
  });

  $: sorted = [...filtered].sort((a, b) => {
    let cmp = 0;
    if (sortKey === 'time') cmp = a.time.localeCompare(b.time) || a.target.localeCompare(b.target);
    else if (sortKey === 'target') cmp = a.target.localeCompare(b.target) || a.time.localeCompare(b.time);
    else if (sortKey === 'action') cmp = a.action.localeCompare(b.action) || a.time.localeCompare(b.time);
    else if (sortKey === 'price') cmp = a.price - b.price;
    else if (sortKey === 'forecast_ret_pct') cmp = a.forecast_ret_pct - b.forecast_ret_pct;
    else cmp = a.position_after - b.position_after;
    return sortDir === 'desc' ? -cmp : cmp;
  });

  $: visible = rowLimit === 0 ? sorted : sorted.slice(0, rowLimit);
</script>

<div class="card">
  <div class="hdr-row">
    <div>
      <div class="lbl">ALL-TICKER SIGNAL LOG (STRICTLY CAUSAL, NEWEST FIRST)</div>
      <div class="sub">
        Showing {visible.length} of {filtered.length} filtered signals ({signals.length} total across 20 tech targets)
      </div>
    </div>
    <div class="flt-row">
      <input
        class="inp"
        style="width:110px"
        placeholder="Ticker..."
        bind:value={searchTicker}
        aria-label="Filter ticker"
      />
      <select class="inp" bind:value={actionFilter} aria-label="Filter action">
        <option value="ALL">All Actions</option>
        <option value="BUY_ENTRY">BUY_ENTRY</option>
        <option value="SELL_EXIT">SELL_EXIT</option>
      </select>
      <label class="dt-lbl">From <input type="date" class="inp" bind:value={filterFrom} /></label>
      <label class="dt-lbl">To <input type="date" class="inp" bind:value={filterTo} /></label>
      <select class="inp" bind:value={rowLimit} aria-label="Rows limit">
        <option value={50}>50 rows</option>
        <option value={150}>150 rows</option>
        <option value={0}>All ({sorted.length})</option>
      </select>
      <button class="btn-sm" on:click={resetFilters}>Clear</button>
    </div>
  </div>

  {#if visible.length === 0}
    <p class="empty">No signals match the active filters.</p>
  {:else}
    <div class="tbl-wrap">
      <table class="tbl">
        <thead>
          <tr>
            <th><button class="th-btn" on:click={() => toggleSort('time')}>Date{sortIcon('time')}</button></th>
            <th><button class="th-btn" on:click={() => toggleSort('target')}>Ticker{sortIcon('target')}</button></th>
            <th><button class="th-btn" on:click={() => toggleSort('action')}>Action{sortIcon('action')}</button></th>
            <th><button class="th-btn" on:click={() => toggleSort('price')}>Price{sortIcon('price')}</button></th>
            <th><button class="th-btn" on:click={() => toggleSort('forecast_ret_pct')}>Forecast{sortIcon('forecast_ret_pct')}</button></th>
            <th><button class="th-btn" on:click={() => toggleSort('position_after')}>Post-Pos{sortIcon('position_after')}</button></th>
          </tr>
        </thead>
        <tbody>
          {#each visible as s (`${s.target}-${s.time}-${s.action}`)}
            <tr class:active-row={s.target === selectedTarget}>
              <td class="mono">{s.time}</td>
              <td>
                <button class="tkr-btn" on:click={() => onSelectTarget(s.target)}>{s.target}</button>
              </td>
              <td>
                <span class="pill" class:buy={s.action === 'BUY_ENTRY'} class:sell={s.action === 'SELL_EXIT'}>
                  {s.action}
                </span>
              </td>
              <td class="mono">${s.price.toFixed(2)}</td>
              <td class="mono" class:pos={s.forecast_ret_pct > 0} class:neg={s.forecast_ret_pct < 0}>
                {s.forecast_ret_pct >= 0 ? '+' : ''}{s.forecast_ret_pct.toFixed(2)}%
              </td>
              <td class="mono">{s.position_after.toFixed(1)}x</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .card { background: #141923; border: 1px solid #262f3f; border-radius: 6px; padding: 12px; display: flex; flex-direction: column; gap: 8px; }
  .hdr-row { display: flex; justify-content: space-between; align-items: flex-end; flex-wrap: wrap; gap: 8px; }
  .lbl { font-size: 11px; color: #8c9bb0; text-transform: uppercase; letter-spacing: .04em; }
  .sub { font-size: 11px; color: #6f7e93; margin-top: 2px; }
  .flt-row { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .dt-lbl { font-size: 11px; color: #8c9bb0; display: flex; align-items: center; gap: 4px; }
  .inp { background: #0d121a; color: #e2e8f0; border: 1px solid #2a3444; border-radius: 4px; padding: 4px 7px; font-size: 12px; }
  .btn-sm { background: #1d2636; color: #cbd5e1; border: 1px solid #2a3444; border-radius: 4px; padding: 4px 9px; font-size: 11px; cursor: pointer; }
  .btn-sm:hover { border-color: #38bdf8; }
  .tbl-wrap { overflow-x: auto; max-height: 360px; overflow-y: auto; }
  .tbl { width: 100%; border-collapse: collapse; font-size: 12px; }
  .tbl th, .tbl td { padding: 6px 8px; border-bottom: 1px solid #1e2736; text-align: left; white-space: nowrap; }
  .tbl th { position: sticky; top: 0; background: #141923; z-index: 1; }
  .th-btn { background: none; border: none; color: #8c9bb0; font-size: 11px; font-weight: 600; cursor: pointer; padding: 0; text-transform: uppercase; }
  .th-btn:hover { color: #38bdf8; }
  .tkr-btn { background: none; border: none; color: #38bdf8; font-weight: 700; cursor: pointer; padding: 0; font-size: 12px; }
  .tkr-btn:hover { text-decoration: underline; }
  .active-row { background: rgba(56, 189, 248, 0.08); }
  .mono { font-family: ui-monospace, monospace; }
  .pos { color: #16c784; }
  .neg { color: #ea3943; }
  .pill { padding: 2px 6px; border-radius: 4px; font-size: 10px; font-weight: 700; background: #262f3f; }
  .pill.buy { background: rgba(22,199,132,.18); color: #16c784; }
  .pill.sell { background: rgba(234,57,67,.18); color: #ea3943; }
  .empty { font-size: 12px; color: #8c9bb0; margin: 4px 0; }
</style>
