<script lang="ts">
  import { onMount } from 'svelte';
  import HeaderBar from './components/HeaderBar.svelte';
  import CandleChart from './components/CandleChart.svelte';
  import TickerModal from './components/TickerModal.svelte';
  import MacroCalendarDrawer from './components/MacroCalendarDrawer.svelte';
  import PredictionMarketModal from './components/PredictionMarketModal.svelte';
  import InspectionBar from './components/InspectionBar.svelte';
  import AppLauncherModal from './components/AppLauncherModal.svelte';
  import ApiKeyModal from './components/ApiKeyModal.svelte';
  import MacroHubView from './components/views/MacroHubView.svelte';
  import LiquidityAtlasView from './components/views/LiquidityAtlasView.svelte';
  import SmhPredictiveView from './components/views/SmhPredictiveView.svelte';
  import SupplyChainView from './components/views/SupplyChainView.svelte';
  import ShannonKellyView from './components/views/ShannonKellyView.svelte';
  import PredictionMarketsView from './components/views/PredictionMarketsView.svelte';
  import ConsensusMatrixView from './components/views/ConsensusMatrixView.svelte';
  import LakehouseExplorerView from './components/views/LakehouseExplorerView.svelte';
  import IntegrityGauntletView from './components/views/IntegrityGauntletView.svelte';
  import SubscriptionsView from './components/views/SubscriptionsView.svelte';
  import Icons from './components/Icons.svelte';
  import { fetchAuthSession, fetchInstruments, fetchCandles, logoutSession } from './lib/api';
  import type { AuthSessionState } from './lib/api';
  import type { InstrumentSummary, TimeframeOption, AggregatorCandle, ChartLegendData, AppViewId } from './lib/types';

  let instruments: InstrumentSummary[] = [];
  let selectedInstrument: InstrumentSummary = {
    symbol: 'BBCA',
    canonical_symbol: 'BBCA',
    name: 'Bank Central Asia',
    asset_class: 'equities',
    source: 'yahoo',
    timeframes: ['1d'],
  };
  let selectedTimeframe: TimeframeOption = '1d';
  let candles: AggregatorCandle[] = [];
  let legendData: ChartLegendData | null = null;
  let activeView: AppViewId = (typeof window !== 'undefined' && window.location.hash === '#atlas')
    ? 'atlas'
    : (typeof window !== 'undefined' && window.location.hash === '#smh')
      ? 'smh'
      : (typeof window !== 'undefined' && window.location.hash === '#supply-chain')
        ? 'supply_chain'
        : (typeof window !== 'undefined' && window.location.hash === '#shannon-kelly')
          ? 'shannon_kelly'
          : 'terminal';
  let isLauncherOpen: boolean = false;
  let isModalOpen: boolean = false;
  let isCalendarOpen: boolean = false;
  let isPredictionModalOpen: boolean = false;
  let isApiKeyModalOpen: boolean = false;
  let authSession: AuthSessionState = {
    authenticated: false,
    auth_required: false,
    user: null,
  };
  let isLoading: boolean = false;
  let isBackfilling: boolean = false;
  let errorMsg: string | null = null;

  $: supportedTimeframes = (selectedInstrument.supported_timeframes as TimeframeOption[]) || ['1d', '1w', '1M'];
  $: pricePrecision = typeof selectedInstrument.price_precision === 'number' ? selectedInstrument.price_precision : 2;
  $: minMove = typeof selectedInstrument.min_tick === 'number' ? selectedInstrument.min_tick : 0.01;

  async function bootstrapTerminalData() {
    instruments = await fetchInstruments();
    if (instruments.length > 0) selectedInstrument = instruments[0];
    await loadCandles();
  }

  async function handleLogout() {
    await logoutSession();
    authSession = await fetchAuthSession();
    if (authSession.auth_required && !authSession.authenticated) {
      isApiKeyModalOpen = true;
    }
  }

  onMount(async () => {
    try {
      authSession = await fetchAuthSession();
      if (authSession.auth_required && !authSession.authenticated) {
        isApiKeyModalOpen = true;
      } else {
        await bootstrapTerminalData();
      }
    } catch (e: any) {
      errorMsg = e.message || 'Failed to initialize terminal';
    }

    const handleKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if (e.key === 'r' || e.key === 'R') {
        if (activeView === 'terminal') loadCandles();
      } else if (e.key === 'd' || e.key === 'D') {
        handleTimeframeChange('1d');
      } else if (e.key === 'w' || e.key === 'W') {
        handleTimeframeChange('1w');
      } else if (e.key === 'm' || e.key === 'M') {
        handleTimeframeChange('1M');
      }
    };
    const handleUnauthorized = () => {
      isApiKeyModalOpen = true;
    };
    window.addEventListener('ea:unauthorized', handleUnauthorized);
    window.addEventListener('keydown', handleKey);
    return () => {
      window.removeEventListener('ea:unauthorized', handleUnauthorized);
      window.removeEventListener('keydown', handleKey);
    };
  });

  async function loadCandles() {
    isLoading = true;
    errorMsg = null;
    try {
      candles = await fetchCandles(
        selectedInstrument.canonical_symbol || selectedInstrument.symbol,
        selectedInstrument.asset_class,
        selectedTimeframe
      );
    } catch (err: any) {
      errorMsg = err.message || 'Error loading candle series';
    } finally {
      isLoading = false;
    }
  }

  function handleSelectInstrument(inst: InstrumentSummary) {
    selectedInstrument = inst;
    const supported = (inst.supported_timeframes as TimeframeOption[]) || ['1d', '1w', '1M'];
    if (!supported.includes(selectedTimeframe)) {
      selectedTimeframe = (inst.default_timeframe as TimeframeOption) || '1d';
    }
    loadCandles();
  }

  function handleTimeframeChange(tf: TimeframeOption) {
    if (!supportedTimeframes.includes(tf)) return;
    selectedTimeframe = tf;
    loadCandles();
  }

  async function handleLoadMoreHistory(oldestTime: number): Promise<AggregatorCandle[]> {
    try {
      return await fetchCandles(
        selectedInstrument.canonical_symbol || selectedInstrument.symbol,
        selectedInstrument.asset_class,
        selectedTimeframe,
        500,
        oldestTime
      );
    } catch {
      return [];
    }
  }
</script>

<main class="terminal-container">
  <HeaderBar
    {selectedInstrument}
    {selectedTimeframe}
    {supportedTimeframes}
    {pricePrecision}
    {legendData}
    {isLoading}
    {activeView}
    onSelectTimeframe={handleTimeframeChange}
    onOpenSearch={() => (isModalOpen = true)}
    onOpenAtlas={() => {
      activeView = activeView === 'atlas' ? 'terminal' : 'atlas';
      if (typeof window !== 'undefined') {
        window.location.hash = activeView === 'atlas' ? '#atlas' : '';
      }
    }}
    onOpenSmh={() => {
      activeView = activeView === 'smh' ? 'terminal' : 'smh';
      if (typeof window !== 'undefined') {
        window.location.hash = activeView === 'smh' ? '#smh' : '';
      }
    }}
    onOpenSupplyChain={() => {
      activeView = activeView === 'supply_chain' ? 'terminal' : 'supply_chain';
      if (typeof window !== 'undefined') {
        window.location.hash = activeView === 'supply_chain' ? '#supply-chain' : '';
      }
    }}
    onOpenShannonKelly={() => {
      activeView = activeView === 'shannon_kelly' ? 'terminal' : 'shannon_kelly';
      if (typeof window !== 'undefined') {
        window.location.hash = activeView === 'shannon_kelly' ? '#shannon-kelly' : '';
      }
    }}
    onOpenCalendar={() => (isCalendarOpen = !isCalendarOpen)}
    onOpenPredictions={() => (isPredictionModalOpen = true)}
    onOpenLauncher={() => (isLauncherOpen = true)}
    authRequired={authSession.auth_required}
    authenticatedUser={authSession.user?.name || authSession.user?.sub || null}
    onLogout={handleLogout}
    onRefresh={loadCandles}
  />

  {#if activeView === 'terminal'}
    <div class="chart-viewport" class:dimmed={isLoading}>
      {#if isBackfilling}
        <div class="backfill-hud tabular-nums">
          <span class="backfill-dot"></span>
          <span>FETCHING OLDER BARS...</span>
        </div>
      {/if}

      {#if isLoading}
        <div class="progress-bar-container"><div class="progress-bar-indicator"></div></div>
        <div class="loading-hud-overlay">
          <div class="loading-hud-box tabular-nums">
            <div class="hud-spinner"><Icons name="loader" size={15} classNames="spin-icon" /></div>
            <div class="hud-content">
              <span class="hud-title">SYNCING LAKEHOUSE</span>
              <span class="hud-meta">{selectedInstrument.symbol} · {selectedTimeframe.toUpperCase()} [PARQUET PARTITIONS]</span>
            </div>
          </div>
        </div>
      {/if}

      {#if !isLoading && candles.length === 0 && !errorMsg}
        <div class="empty-state-overlay">
          <div class="empty-state-box tabular-nums">
            <span class="empty-title">NO LAKE DATA FOUND</span>
            <span class="empty-desc">No Parquet chunks found for {selectedInstrument.canonical_symbol || selectedInstrument.symbol} [{selectedTimeframe.toUpperCase()}].</span>
            <button class="empty-action-btn" on:click={() => (isModalOpen = true)}>SELECT OTHER INSTRUMENT [/]</button>
          </div>
        </div>
      {/if}

      {#if errorMsg}
        <div class="error-banner">
          <span>ERROR: {errorMsg}</span>
          <button on:click={loadCandles} class="retry-btn">RETRY</button>
        </div>
      {/if}

      <CandleChart
        {candles}
        symbol={selectedInstrument.canonical_symbol || selectedInstrument.symbol}
        {pricePrecision}
        {minMove}
        timeframe={selectedTimeframe}
        onCrosshairData={(data) => (legendData = data)}
        onLoadMoreHistory={handleLoadMoreHistory}
        onBackfillStateChange={(b) => (isBackfilling = b)}
      />
    </div>
  {:else if activeView === 'atlas'}
    <div class="view-viewport"><LiquidityAtlasView /></div>
  {:else if activeView === 'smh'}
    <div class="view-viewport"><SmhPredictiveView /></div>
  {:else if activeView === 'supply_chain'}
    <div class="view-viewport"><SupplyChainView /></div>
  {:else if activeView === 'shannon_kelly'}
    <div class="view-viewport"><ShannonKellyView /></div>
  {:else if activeView === 'macro'}
    <div class="view-viewport"><MacroHubView /></div>
  {:else if activeView === 'predictions'}
    <div class="view-viewport"><PredictionMarketsView /></div>
  {:else if activeView === 'consensus'}
    <div class="view-viewport"><ConsensusMatrixView /></div>
  {:else if activeView === 'lakehouse'}
    <div class="view-viewport"><LakehouseExplorerView /></div>
  {:else if activeView === 'integrity'}
    <div class="view-viewport"><IntegrityGauntletView /></div>
  {:else if activeView === 'subscriptions'}
    <div class="view-viewport"><SubscriptionsView /></div>
  {/if}

  <InspectionBar
    instrument={selectedInstrument}
    {candles}
    timeframe={selectedTimeframe}
    {isLoading}
  />

  <TickerModal
    {instruments}
    isOpen={isModalOpen}
    onSelect={handleSelectInstrument}
    onClose={() => (isModalOpen = false)}
  />

  <MacroCalendarDrawer
    isOpen={isCalendarOpen}
    onClose={() => (isCalendarOpen = false)}
  />

  <PredictionMarketModal
    isOpen={isPredictionModalOpen}
    onClose={() => (isPredictionModalOpen = false)}
  />

  <AppLauncherModal
    isOpen={isLauncherOpen}
    {activeView}
    onSelectView={(v) => {
      activeView = v;
      if (typeof window !== 'undefined') {
        window.location.hash = v === 'atlas' ? '#atlas' : v === 'smh' ? '#smh' : v === 'supply_chain' ? '#supply-chain' : v === 'shannon_kelly' ? '#shannon-kelly' : '';
      }
    }}
    onClose={() => (isLauncherOpen = false)}
  />

  <ApiKeyModal
    isOpen={isApiKeyModalOpen}
    on:authenticated={async (e) => {
      authSession = e.detail;
      await bootstrapTerminalData();
    }}
    on:close={() => (isApiKeyModalOpen = false)}
  />
</main>

<style>
  .terminal-container { display: flex; flex-direction: column; width: 100vw; height: 100vh; background-color: var(--bg-main); overflow: hidden; }
  .chart-viewport { position: relative; flex: 1; width: 100%; min-height: 0; display: flex; flex-direction: column; overflow: hidden; }
  .view-viewport { position: relative; flex: 1; width: 100%; min-height: 0; display: flex; flex-direction: column; overflow: hidden; }
  .chart-viewport.dimmed :global(.chart-canvas) { opacity: 0.55; pointer-events: none; transition: opacity 0.15s ease-out; }
  :global(.chart-canvas) { transition: opacity 0.15s ease-out; }
  .progress-bar-container { position: absolute; top: 0; left: 0; width: 100%; height: 2px; background: rgba(41, 98, 255, 0.12); z-index: 50; overflow: hidden; }
  .progress-bar-indicator { position: absolute; top: 0; left: 0; height: 100%; width: 35%; background: linear-gradient(90deg, transparent, #2962ff, #089981, #2962ff, transparent); animation: scan-line 1.2s cubic-bezier(0.4, 0, 0.2, 1) infinite; }
  @keyframes scan-line { 0% { transform: translateX(-100%); } 100% { transform: translateX(350%); } }
  .loading-hud-overlay { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; z-index: 40; pointer-events: none; }
  .loading-hud-box { display: flex; align-items: center; gap: 12px; background: rgba(8, 9, 13, 0.88); backdrop-filter: blur(4px); border: 1px solid #2962ff; padding: 8px 14px; box-shadow: 0 4px 20px rgba(0, 0, 0, 0.7); }
  .hud-spinner { display: flex; align-items: center; justify-content: center; color: #2962ff; }
  :global(.spin-icon) { animation: spin 1s linear infinite; }
  @keyframes spin { from { transform: rotate(0deg); } to { transform: rotate(360deg); } }
  .hud-content { display: flex; flex-direction: column; gap: 2px; }
  .hud-title { font-size: 11px; font-weight: 700; letter-spacing: 0.8px; color: #60a5fa; }
  .hud-meta { font-size: 9.5px; font-weight: 500; color: var(--text-muted); letter-spacing: 0.4px; }
  .backfill-hud { position: absolute; top: 8px; right: 12px; z-index: 30; display: flex; align-items: center; gap: 6px; background: rgba(15, 18, 26, 0.88); border: 1px solid #3b82f6; padding: 3px 8px; font-size: 10px; font-weight: 600; color: #60a5fa; letter-spacing: 0.5px; }
  .backfill-dot { width: 6px; height: 6px; background: #3b82f6; animation: pulse 0.8s infinite alternate; }
  @keyframes pulse { from { opacity: 0.2; } to { opacity: 1; } }
  .empty-state-overlay { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; z-index: 35; background: rgba(8, 9, 13, 0.7); }
  .empty-state-box { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 8px; background: #0f121a; border: 1px solid var(--border-contrast); padding: 20px 28px; max-width: 360px; }
  .empty-title { font-size: 13px; font-weight: 700; color: var(--accent-amber); letter-spacing: 0.8px; }
  .empty-desc { font-size: 11px; color: var(--text-muted); line-height: 1.4; }
  .empty-action-btn { margin-top: 6px; background: #2962ff; color: white; border: none; padding: 6px 14px; font-size: 11px; font-weight: 600; cursor: pointer; letter-spacing: 0.5px; }
  .empty-action-btn:hover { background: #1e4bd8; }
  .error-banner { position: absolute; top: 8px; left: 50%; transform: translateX(-50%); background: rgba(242, 54, 69, 0.9); color: white; padding: 4px 12px; font-size: 11px; font-weight: 600; z-index: 100; display: flex; align-items: center; gap: 12px; border: 1px solid #f87171; }
  .retry-btn { background: #000; color: #fff; border: 1px solid #fff; padding: 2px 6px; font-size: 10px; cursor: pointer; }
</style>