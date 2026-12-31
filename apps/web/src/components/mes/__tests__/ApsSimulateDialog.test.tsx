import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, screen, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';

import ApsSimulateDialog from '@/components/mes/ApsSimulateDialog';
import { renderWithProviders } from '@/__tests__/test-utils';

const mesApi = vi.hoisted(() => ({
  simulate: vi.fn(),
  list: vi.fn(),
}));

const translate = vi.hoisted(() => {
  const messages: Record<string, string> = {
    'pages.aps_simulate_page.title': 'APS 排程试算',
    'pages.aps_simulate_page.default_scenario': '试算',
    'pages.aps_simulate_page.button': '排程模拟',
    'pages.aps_simulate_page.description': '只计算、不写库',
    'pages.aps_simulate_page.orders_title': '待排程订单',
    'pages.aps_simulate_page.orders_hint': '口径：pending + released',
    'pages.aps_simulate_page.field.scenario': '场景名称',
    'pages.aps_simulate_page.field.strategy': '排程策略',
    'pages.aps_simulate_page.field.start_time': '排程起始时间',
    'pages.aps_simulate_page.strategy.forward': '前向排程',
    'pages.aps_simulate_page.strategy.backward': '后向排程',
    'pages.aps_simulate_page.strategy.bidirectional': '双向排程',
    'pages.aps_simulate_page.strategy.bottleneck_driven': '瓶颈驱动',
    'pages.aps_simulate_page.col.select_all': '全选订单',
    'pages.aps_simulate_page.col.order_no': '订单号',
    'pages.aps_simulate_page.col.product': '产品',
    'pages.aps_simulate_page.col.quantity': '数量',
    'pages.aps_simulate_page.col.due': '计划交期',
    'pages.aps_simulate_page.col.priority_override': '试算优先级',
    'pages.aps_simulate_page.col.station': '工位',
    'pages.aps_simulate_page.col.planned_start': '计划开始',
    'pages.aps_simulate_page.col.planned_end': '计划结束',
    'pages.aps_simulate_page.col.priority': '优先级',
    'pages.aps_simulate_page.col.risk': '风险',
    'pages.aps_simulate_page.priority.inherit': '按库内',
    'pages.aps_simulate_page.priority.low': '低',
    'pages.aps_simulate_page.priority.normal': '普通',
    'pages.aps_simulate_page.priority.high': '高',
    'pages.aps_simulate_page.priority.urgent': '加急',
    'pages.aps_simulate_page.risk.low': '低风险',
    'pages.aps_simulate_page.risk.medium': '中风险',
    'pages.aps_simulate_page.risk.high': '高风险',
    'pages.aps_simulate_page.risk.critical': '严重风险',
    'pages.aps_simulate_page.result.title': '试算结果：{{scenario}}',
    'pages.aps_simulate_page.result.makespan': '总完工 {{value}}',
    'pages.aps_simulate_page.result.on_time_rate': '准时率 {{value}}%',
    'pages.aps_simulate_page.result.scheduled': '已排 {{scheduled}} / 未排 {{unscheduled}}',
    'pages.aps_simulate_page.result.tardy': '延期 {{count}} 单',
    'pages.aps_simulate_page.result.warnings': '引擎告警 {{count}} 条',
    'pages.aps_simulate_page.result.utilization': '工位占用',
    'pages.aps_simulate_page.action.run': '运行试算',
    'pages.aps_simulate_page.action.close': '关闭',
    'pages.aps_simulate_page.message.empty_orders': '没有可试算的生产订单',
    'pages.aps_simulate_page.message.running': '正在试算…',
  };

  const t = (key: string, options?: Record<string, unknown>) => {
    let out = messages[key] ?? key;
    if (options) {
      for (const [name, value] of Object.entries(options)) {
        out = out.replace(`{{${name}}}`, String(value));
      }
    }
    return out;
  };

  return t;
});

vi.mock('@/api/mes', () => ({
  apsOptimizationApi: { simulate: mesApi.simulate },
  productionOrderApi: { list: mesApi.list },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector: (state: { addNotification: () => void }) => unknown) =>
    selector({ addNotification: vi.fn() }),
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: translate, i18n: { language: 'zh' } }),
}));

const makeOrder = (id: string, orderNo: string, status: string) => ({
  id,
  order_no: orderNo,
  product_name: `产品-${orderNo}`,
  quantity: 10,
  status,
  planned_end_date: '2027-01-05T00:00:00Z',
});

describe('ApsSimulateDialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mesApi.list.mockImplementation((params: { status: string }) =>
      Promise.resolve({
        success: true,
        data: {
          orders:
            params.status === 'pending'
              ? [makeOrder('o1', 'MO-001', 'pending')]
              : [makeOrder('o2', 'MO-002', 'released')],
          total: 1,
          page: 1,
          page_size: 200,
        },
      })
    );
    mesApi.simulate.mockResolvedValue({
      success: true,
      data: {
        scenario_name: '试算-A',
        simulated_schedules: [
          {
            order_id: 'o1',
            order_no: 'MO-001',
            product_id: 'p1',
            product_name: '产品-MO-001',
            quantity: 10,
            priority: 'high',
            work_station_id: 'w1',
            work_station_name: '总装一线',
            equipment_id: null,
            equipment_name: null,
            planned_start: '2026-12-28T08:00:00Z',
            planned_end: '2026-12-28T16:00:00Z',
            processing_time_hours: 8,
            risk_level: 'medium',
            feasibility_score: 82,
          },
        ],
        total_makespan_hours: 9.5,
        on_time_rate: 92.5,
        resource_utilization: { 总装一线: 78.4 },
        scheduled_orders: 1,
        unscheduled_orders: 0,
        tardy_count: 1,
        warnings: ['工位 总装一线 负荷超过 75%'],
      },
    });
  });

  it('把 pending 与 released 订单合成一个订单池', async () => {
    renderWithProviders(
      <ApsSimulateDialog
        open
        onClose={vi.fn()}
        defaultStrategy='forward'
      />
    );

    expect(await screen.findByText('MO-001')).toBeInTheDocument();
    expect(screen.getByText('MO-002')).toBeInTheDocument();
    expect(mesApi.list).toHaveBeenCalledWith({ status: 'pending', page_size: 200, page: 1 });
    expect(mesApi.list).toHaveBeenCalledWith({ status: 'released', page_size: 200, page: 1 });
  });

  it('运行试算后调用真实端点并渲染结果', async () => {
    renderWithProviders(
      <ApsSimulateDialog
        open
        onClose={vi.fn()}
        defaultStrategy='forward'
      />
    );

    const runButton = await screen.findByRole('button', { name: '运行试算' });
    await waitFor(() => expect(runButton).toBeEnabled());
    fireEvent.click(runButton);

    await waitFor(() => expect(mesApi.simulate).toHaveBeenCalledTimes(1));
    const payload = mesApi.simulate.mock.calls[0][0] as {
      strategy: string;
      orders: { order_id: string }[];
    };
    expect(payload.strategy).toBe('forward');
    expect(payload.orders.map((o) => o.order_id).sort()).toEqual(['o1', 'o2']);

    expect(await screen.findByText('试算结果：试算-A')).toBeInTheDocument();
    expect(screen.getByText('准时率 92.5%')).toBeInTheDocument();
    expect(screen.getByText('延期 1 单')).toBeInTheDocument();
    expect(screen.getByText(/负荷超过 75%/)).toBeInTheDocument();
    expect(screen.getByText('总装一线: 78.4%')).toBeInTheDocument();
    expect(screen.getAllByText('总装一线').length).toBeGreaterThan(0);
  });

  it('没有可排程订单时禁用运行按钮并给出空态', async () => {
    mesApi.list.mockResolvedValue({
      success: true,
      data: { orders: [], total: 0, page: 1, page_size: 200 },
    });

    renderWithProviders(
      <ApsSimulateDialog
        open
        onClose={vi.fn()}
        defaultStrategy='forward'
      />
    );

    expect(await screen.findByText('没有可试算的生产订单')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '运行试算' })).toBeDisabled();
  });
});
