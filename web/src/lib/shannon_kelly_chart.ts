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
import type { ShannonKellyResponse } from './shannon_kelly_api';

export interface ShannonKellyChartHandle {
  update: (res: ShannonKellyResponse, logScale: boolean) => void;
  setScaleMode: (logScale: boolean) => void;
  resize: (w: number, h: number) => void;
  destroy: () => void;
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

  const markersPlugin: ISeriesMarkersPluginApi<Time> = createSeriesMarkers(lowSeries, []);

  return {
    update(res: ShannonKellyResponse, logScale: boolean) {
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

      const markers: SeriesMarker<Time>[] = [];
      for (const p of res.low_dd.series) {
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
            color: '#22d3ee',
            shape: 'arrowUp',
            text: p.event.includes('ENTER') ? 'ENTER' : 'REBAL',
          });
        }
      }

      highSeries.setData(highData);
      lowSeries.setData(lowData);
      markersPlugin.setMarkers(markers);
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
