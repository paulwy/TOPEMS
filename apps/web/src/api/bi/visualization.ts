import apiClient from '../client';

export async function rollUp(data: Record<string, unknown>) {
  return await apiClient.bi.post('/drilldown/roll-up', data);
}

export interface GenerateGaugeChartInput {
  value: number;
  min: number;
  max: number;
  title?: string;
}

export interface GaugePoint {
  x: string;
  y: number[];
  label?: string | null;
}

export interface GaugeSeries {
  name: string;
  data: GaugePoint[];
  color?: string | null;
  type_?: string | null;
}

/** 后端 ChartResult：donut/gauge 类图表返回的结构，summary 里带 min/max/avg/sum。 */
export interface GaugeChartResult {
  chart_type: string;
  title?: string | null;
  datasets: GaugeSeries[];
  x_axis_label?: string | null;
  y_axis_label?: string | null;
  legend: string[];
  summary: {
    total_count: number;
    min_value: number;
    max_value: number;
    avg_value: number;
    sum_value: number;
    generated_at: string;
  };
}

export async function generateGaugeChart(data: GenerateGaugeChartInput) {
  return await apiClient.bi.post('/visualization/gauge', data);
}
