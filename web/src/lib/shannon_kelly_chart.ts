import {
  createChart,
  createSeriesMarkers,
  ColorType,
  LineSeries,
  LineStyle,
  PriceScaleMode,
  type IChartApi,
  type ISeriesApi,
  type ISeriesMarkersPluginApi,
  type LineData,
  type SeriesMarker,
  type Time,
} from 'lightweight-charts';
import type { ShannonKellyPoint, ShannonKellyResponse } from './shannon_kelly_api';

export type ActiveStrategyMode = 'BALANCED' | 'GROWTH';

export interface ShannonKellyChartHandle {
  update: (res: ShannonKellyResponse, logScale: boolean, activeMode: ActiveStrategyMode) => void;
  setScaleMode: (logScale: boolean) => void;
  destroy: () => void;
  resize: (w: number, h: number) => void;
}

function buildMarkers(series: ShannonKellyPoint[]): SeriesMarker<Time>[] {
  const markers: SeriesMarker<Time>[] = [];
  for (const p of series) {
    if (!p.event) continue;
    if (p.event.includes('MACRO SHIELD')) {
      markers.push({
        time: p.date as Time,
        position: 'aboveBar',
        color: '#ef4444',
        shape: 'arrowDown',
        text: 'SHIELD',
      });
    } else if (p.event.includes('TREND EXIT')) {
      markers.push({
        time: p.date as Time,
        position: 'aboveBar',
        color: '#f97316',
        shape: 'circle',
        text: 'EXIT',
      });
    } else if (p.event.includes('ENTER') || p.event.includes('REBAL')) {
      markers.push({
        time: p.date as Time,
        position: 'belowBar',
        color: p.event.includes('ENTER') ? '#10b981' : '#38bdf8',
        shape: 'arrowUp',
        text: p.event.includes('ENTER') ? 'ENTER' : 'REBAL',
      });
    }
  }
  return markers;
}

export function createShannonKellyChart(container: HTMLElement): ShannonKellyChartHandle {
  const chart: IChartApi = createChart(container, {
    layout: {
      background: { type: ColorType.Solid, color: '#090d16' },
      textColor: '#94a3b8',
      fontSize: 11,
    },
    grid: {
      vertLines: { color: 'rgba(148,163,184,0.07)' },
      horzLines: { color: 'rgba(148,163,184,0.07)' },
    },
    rightPriceScale: {
      borderColor: 'rgba(148,163,184,0.16)',
      mode: PriceScaleMode.Logarithmic,
    },
    timeScale: {
      borderColor: 'rgba(148,163,184,0.16)',
      timeVisible: true,
    },
    crosshair: {
      vertLine: { color: 'rgba(148,163,184,0.35)' },
      horzLine: { color: 'rgba(148,163,184,0.35)' },
    },
  });

  const highSeries: ISeriesApi<'Line'> = chart.addSeries(LineSeries, {
    color: '#f59e0b',
    lineWidth: 2,
    title: 'Growth 40/40',
  });

  const lowSeries: ISeriesApi<'Line'> = chart.addSeries(LineSeries, {
    color: '#22d3ee',
    lineWidth: 2,
    title: 'Balanced 30/30',
  });

  lowSeries.createPriceLine({
    price: 1.0,
    color: 'rgba(148,163,184,0.45)',
    lineWidth: 1,
    lineStyle: LineStyle.Dashed,
    axisLabelVisible: true,
    title: '1.0x Capital',
  });

  const lowMarkers: ISeriesMarkersPluginApi<Time> = createSeriesMarkers(lowSeries, []);
  const highMarkers: ISeriesMarkersPluginApi<Time> = createSeriesMarkers(highSeries, []);

  return {
    update(res: ShannonKellyResponse, logScale: boolean, activeMode: ActiveStrategyMode) {
      chart.priceScale('right').applyOptions({
        mode: logScale ? PriceScaleMode.Logarithmic : PriceScaleMode.Normal,
      });

      const lowData: LineData[] = res.low_dd.series.map((p) => ({
        time: p.date as Time,
        value: p.equity,
      }));
      const highData: LineData[] = res.high_cagr.series.map((p) => ({
        time: p.date as Time,
        value: p.equity,
      }));

      // Highlight the active strategy line & attach markers strictly to it; keep the other subtle for comparison
      if (activeMode === 'BALANCED') {
        lowSeries.applyOptions({ color: '#22d3ee', lineWidth: 2, lineStyle: LineStyle.Solid });
        highSeries.applyOptions({ color: 'rgba(245, 158, 11, 0.40)', lineWidth: 1, lineStyle: LineStyle.Dashed });
        lowSeries.setData(lowData);
        highSeries.setData(highData);
        lowMarkers.setMarkers(buildMarkers(res.low_dd.series));
        highMarkers.setMarkers([]);
      } else {
        highSeries.applyOptions({ color: '#f59e0b', lineWidth: 2, lineStyle: LineStyle.Solid });
        lowSeries.applyOptions({ color: 'rgba(34, 211, 238, 0.40)', lineWidth: 1, lineStyle: LineStyle.Dashed });
        highSeries.setData(highData);
        lowSeries.setData(lowData);
        highMarkers.setMarkers(buildMarkers(res.high_cagr.series));
        lowMarkers.setMarkers([]);
      }

      chart.timeScale().fitContent();
    },
    setScaleMode(logScale: boolean) {
      chart.priceScale('right').applyOptions({
        mode: logScale ? PriceScaleMode.Logarithmic : PriceScaleMode.Normal,
      });
    },
    resize(w: number, h: number) {
      chart.applyOptions({ width: w, height: h });
    },
    destroy() {
      chart.remove();
    },
  };
}
