import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('../client', () => {
  const mockApsClient = {
    get: vi.fn().mockResolvedValue({ data: {} }),
    post: vi.fn().mockResolvedValue({ data: {} }),
    put: vi.fn().mockResolvedValue({ data: {} }),
    delete: vi.fn().mockResolvedValue({ data: {} }),
  };
  // 2026-11-30：aps 客户端键已并入 mes（同 /api/mes），mock 同步为 mes
  return {
    apiClient: { aps: mockApsClient, mes: mockApsClient },
    default: { aps: mockApsClient, mes: mockApsClient },
  };
});

describe('APS Module API Tests', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  describe('productionPlanApi', () => {
    it('list should call GET /production-plans with params', async () => {
      const { productionPlanApi } = await import('../mes/aps/productionPlan');
      await productionPlanApi.list({ page: 1, pageSize: 10 });
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/production-plans', {
        params: { page: 1, pageSize: 10 },
      });
    });

    it('get should call GET /production-plans/:id', async () => {
      const { productionPlanApi } = await import('../mes/aps/productionPlan');
      await productionPlanApi.get('plan-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/production-plans/plan-001');
    });

    it('create should call POST /production-plans with data', async () => {
      const { productionPlanApi } = await import('../mes/aps/productionPlan');
      const data = { plan_no: 'P-001', plan_name: '2026年1月生产计划', plan_type: 'monthly' };
      await productionPlanApi.create(data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/production-plans', data);
    });

    it('update should call PUT /production-plans/:id with data', async () => {
      const { productionPlanApi } = await import('../mes/aps/productionPlan');
      const data = { plan_name: '更新计划名称' };
      await productionPlanApi.update('plan-001', data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.put).toHaveBeenCalledWith('/production-plans/plan-001', data);
    });

    it('delete should call DELETE /production-plans/:id', async () => {
      const { productionPlanApi } = await import('../mes/aps/productionPlan');
      await productionPlanApi.delete('plan-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.delete).toHaveBeenCalledWith('/production-plans/plan-001');
    });
  });

  describe('scheduleApi', () => {
    it('list should call GET /schedules with params', async () => {
      const { scheduleApi } = await import('../mes/aps/schedule');
      await scheduleApi.list({ page: 1, pageSize: 10 });
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/schedules', {
        params: { page: 1, pageSize: 10 },
      });
    });

    it('get should call GET /schedules/:id', async () => {
      const { scheduleApi } = await import('../mes/aps/schedule');
      await scheduleApi.get('sch-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/schedules/sch-001');
    });

    it('create should call POST /schedules with data', async () => {
      const { scheduleApi } = await import('../mes/aps/schedule');
      const data = { schedule_no: 'SCH-001', plan_id: 'plan-001', product_name: '产品A' };
      await scheduleApi.create(data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/schedules', data);
    });

    it('update should call PUT /schedules/:id with data', async () => {
      const { scheduleApi } = await import('../mes/aps/schedule');
      const data = { priority: 10 };
      await scheduleApi.update('sch-001', data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.put).toHaveBeenCalledWith('/schedules/sch-001', data);
    });

    it('delete should call DELETE /schedules/:id', async () => {
      const { scheduleApi } = await import('../mes/aps/schedule');
      await scheduleApi.delete('sch-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.delete).toHaveBeenCalledWith('/schedules/sch-001');
    });

    it('start should call POST /schedules/:id/start', async () => {
      const { scheduleApi } = await import('../mes/aps/schedule');
      await scheduleApi.start('sch-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/schedules/sch-001/start');
    });

    it('complete should call POST /schedules/:id/complete', async () => {
      const { scheduleApi } = await import('../mes/aps/schedule');
      await scheduleApi.complete('sch-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/schedules/sch-001/complete');
    });

    it('cancel should call POST /schedules/:id/cancel', async () => {
      const { scheduleApi } = await import('../mes/aps/schedule');
      await scheduleApi.cancel('sch-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/schedules/sch-001/cancel');
    });
  });

  describe('capacityApi', () => {
    it('list should call GET /capacities with params', async () => {
      const { capacityApi } = await import('../mes/aps/capacity');
      await capacityApi.list({ page: 1, pageSize: 10 });
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/capacities', {
        params: { page: 1, pageSize: 10 },
      });
    });

    it('get should call GET /capacities/:id', async () => {
      const { capacityApi } = await import('../mes/aps/capacity');
      await capacityApi.get('cap-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/capacities/cap-001');
    });

    it('create should call POST /capacities with data', async () => {
      const { capacityApi } = await import('../mes/aps/capacity');
      const data = { work_center_id: 'wc-001', work_center_name: '车间A', available_hours: 8 };
      await capacityApi.create(data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/capacities', data);
    });

    it('update should call PUT /capacities/:id with data', async () => {
      const { capacityApi } = await import('../mes/aps/capacity');
      const data = { used_hours: 6 };
      await capacityApi.update('cap-001', data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.put).toHaveBeenCalledWith('/capacities/cap-001', data);
    });

    it('delete should call DELETE /capacities/:id', async () => {
      const { capacityApi } = await import('../mes/aps/capacity');
      await capacityApi.delete('cap-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.delete).toHaveBeenCalledWith('/capacities/cap-001');
    });
  });

  describe('materialPlanApi', () => {
    it('list should call GET /material-plans with params', async () => {
      const { materialPlanApi } = await import('../mes/aps/materialPlan');
      await materialPlanApi.list({ page: 1, pageSize: 10 });
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/material-plans', {
        params: { page: 1, pageSize: 10 },
      });
    });

    it('get should call GET /material-plans/:id', async () => {
      const { materialPlanApi } = await import('../mes/aps/materialPlan');
      await materialPlanApi.get('mp-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/material-plans/mp-001');
    });

    it('create should call POST /material-plans with data', async () => {
      const { materialPlanApi } = await import('../mes/aps/materialPlan');
      const data = {
        plan_no: 'MP-001',
        material_code: 'M-001',
        material_name: '原料A',
        required_quantity: 100,
      };
      await materialPlanApi.create(data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/material-plans', data);
    });

    it('update should call PUT /material-plans/:id with data', async () => {
      const { materialPlanApi } = await import('../mes/aps/materialPlan');
      const data = { available_quantity: 80 };
      await materialPlanApi.update('mp-001', data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.put).toHaveBeenCalledWith('/material-plans/mp-001', data);
    });

    it('delete should call DELETE /material-plans/:id', async () => {
      const { materialPlanApi } = await import('../mes/aps/materialPlan');
      await materialPlanApi.delete('mp-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.delete).toHaveBeenCalledWith('/material-plans/mp-001');
    });
  });

  describe('forecastApi', () => {
    it('list should call GET /forecasts with params', async () => {
      const { forecastApi } = await import('../mes/aps/forecast');
      await forecastApi.list({ page: 1, pageSize: 10 });
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/demand-forecasts', {
        params: { page: 1, pageSize: 10 },
      });
    });

    it('normalizes the backend forecasts wrapper into items', async () => {
      const { apiClient } = await import('../client');
      const forecast = {
        id: 'fc-001',
        forecast_no: 'FC-2026-001',
        forecast_period: '2026-12',
        forecast_quantity: 100,
        actual_quantity: 90,
      };
      vi.mocked(apiClient.mes.get).mockResolvedValueOnce({
        code: 200,
        success: true,
        message: 'ok',
        data: {
          forecasts: [forecast],
          total: 1,
          page: 1,
          page_size: 10,
        },
      });

      const { forecastApi } = await import('../mes/aps/forecast');
      const result = await forecastApi.list({ page: 1, pageSize: 10 });

      expect(result.data?.items).toEqual([forecast]);
      expect(result.data?.forecasts).toEqual([forecast]);
      expect(result.data?.total).toBe(1);
    });

    it('get should call GET /forecasts/:id', async () => {
      const { forecastApi } = await import('../mes/aps/forecast');
      await forecastApi.get('fc-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.get).toHaveBeenCalledWith('/demand-forecasts/fc-001');
    });

    it('create should call POST /forecasts with data', async () => {
      const { forecastApi } = await import('../mes/aps/forecast');
      const data = {
        forecast_no: 'F-001',
        product_name: '产品A',
        forecast_quantity: 1000,
        method: 'moving_average',
      };
      await forecastApi.create(data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/demand-forecasts', data);
    });

    it('update should call PUT /forecasts/:id with data', async () => {
      const { forecastApi } = await import('../mes/aps/forecast');
      const data = { forecast_quantity: 1200 };
      await forecastApi.update('fc-001', data);
      const { apiClient } = await import('../client');
      expect(apiClient.mes.put).toHaveBeenCalledWith('/demand-forecasts/fc-001', data);
    });

    it('delete should call DELETE /forecasts/:id', async () => {
      const { forecastApi } = await import('../mes/aps/forecast');
      await forecastApi.delete('fc-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.delete).toHaveBeenCalledWith('/demand-forecasts/fc-001');
    });

    it('calculate should call POST /forecasts/:id/calculate', async () => {
      const { forecastApi } = await import('../mes/aps/forecast');
      await forecastApi.calculate('fc-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/demand-forecasts/fc-001/calculate');
    });

    it('validate should call POST /forecasts/:id/validate', async () => {
      const { forecastApi } = await import('../mes/aps/forecast');
      await forecastApi.validate('fc-001');
      const { apiClient } = await import('../client');
      expect(apiClient.mes.post).toHaveBeenCalledWith('/demand-forecasts/fc-001/validate');
    });
  });
});
