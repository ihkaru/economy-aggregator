import {
  createChart,
  createSeriesMarkers,
  ColorType,
  LineSeries,
  LineStyle,
  type IChartApi,
  type ISeriesApi,
  type ISeriesMarkersPluginApi,
  type LineData,
  type SeriesMarker,
  type Time,
} from 'lightweight-charts';
import type { SupplyChainAnalysisResponse } from './supply_chain_api';

export interface SupplyChainChartHandle {
  update: (res: SupplyChainAnalysisResponse) => void;
  resize: (w: number, h: number) => void;
  destroy: () => void;
}

export function createSupplyChainChart(container: HTMLElement): SupplyChainChartHandle {
  const chart: IChartApi = createChart(container, {
    layout: { background: { type: ColorType.Solid, color: '#090d16' }, textColor: '#94a3b8', fontSize: 11 },
    grid: { vertLines: { color: 'rgba(148,163,184,0.07)' }, horzLines: { color: 'rgba(148,163,184,0.07)' } },
    rightPriceScale: { borderColor: 'rgba(148,163,184,0.16)' },
    timeScale: { borderColor: 'rgba(148,163,184,0.16)', timeVisible: true },
  });
  const priceSeries: ISeriesApi<'Line'> = chart.addSeries(LineSeries, { color: '#38bdf8', lineWidth: 2, title: 'Target Close' });
  const markersPlugin: ISeriesMarkersPluginApi<Time> = createSeriesMarkers(priceSeries, []);
  const fcSeries: ISeriesApi<'Line'> = chart.addSeries(LineSeries, { color: '#f59e0b', lineWidth: 2, lineStyle: LineStyle.Dashed, title: 'Forecast' });

  return {
    update(res: SupplyChainAnalysisResponse) {
      const pxData: LineData[] = res.history.map((p) => ({ time: p.time as Time, value: p.close }));
      const fData: LineData[] = [];
      const markers: SeriesMarker<Time>[] = [];
      let prevPos = res.history.length > 0 ? res.history[0].position : 0;
      for (const p of res.history) {
        if (p.forecast_price !== null) fData.push({ time: p.time as Time, value: p.forecast_price });
        if (prevPos < 0.5 && p.position > 0.5) {
          markers.push({ time: p.time as Time, position: 'belowBar', color: '#10b981', shape: 'arrowUp', text: 'BUY' });
        } else if (prevPos > 0.5 && p.position < 0.5) {
          markers.push({ time: p.time as Time, position: 'aboveBar', color: '#f43f5e', shape: 'arrowDown', text: 'SELL' });
        }
        prevPos = p.position;
      }
      priceSeries.setData(pxData);
      markersPlugin.setMarkers(markers);
      fcSeries.setData(fData);
      chart.timeScale().fitContent();
    },
    resize(w: number, h: number) {
      chart.applyOptions({ width: w, height: h });
    },
    destroy() {
      chart.remove();
    },
  };
}
