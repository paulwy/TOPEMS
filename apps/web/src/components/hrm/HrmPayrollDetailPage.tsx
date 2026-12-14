/**
 * HRM · 工资明细页（/hrm/payroll-details）
 *
 * 后端 `GET/POST /payroll-details` 一直在，前端只有 `payrollItemApi.get()` 里顺带读出 details，
 * 从来没有「补录一条明细」的入口；且 `PayrollDetail` 前端类型字段名与后端完全对不上
 * （payrollitem_id / item_name / is_deduction vs payroll_item_id / item_type / category / description）。
 *
 * 本页只开放新增：后端没有 PUT / DELETE 路由，打开编辑/删除就是假按钮。
 */
import React, { useMemo } from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { PageContainer } from '@/components/common';
import { payrollDetailSchema } from '@/schemas/hrm/payrollDetail';
import { payrollDetailApi, type CreatePayrollDetailRequest, type PayrollDetail } from '@/api/hrm';
import i18n from '@/i18n';

function compact(obj: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  Object.entries(obj).forEach(([k, v]) => {
    if (v === undefined || v === null || v === '') return;
    out[k] = v;
  });
  return out;
}

const HrmPayrollDetailPage: React.FC = () => {
  const apiAdapter = useMemo<CrudApiAdapter<PayrollDetail>>(
    () => ({
      list: async (params) => {
        const res = await payrollDetailApi.list({
          payroll_item_id: params?.payroll_item_id as string | undefined,
          page: params?.page as number | undefined,
          page_size: params?.pageSize as number | undefined,
        });
        const items = res.data?.items ?? [];
        return { data: items, total: res.data?.total ?? items.length };
      },
      create: async (data) => {
        const raw = compact(data as unknown as Record<string, unknown>);
        const res = await payrollDetailApi.create({
          ...raw,
          amount: Number(raw.amount ?? 0),
        } as unknown as CreatePayrollDetailRequest);
        return res.data as PayrollDetail;
      },
      // 后端未提供 PUT / DELETE，页面也不开放这两个动作
      update: async () => {
        throw new Error(i18n.t('hrm.payroll_detail_page.k10'));
      },
      delete: async () => {
        throw new Error(i18n.t('hrm.payroll_detail_page.k11'));
      },
    }),
    []
  );

  return (
    <PageContainer
      title={i18n.t('hrm.payroll_detail_page.k12')}
      subtitle={i18n.t('hrm.payroll_detail_page.k13')}
      maxWidth='xl'
    >
      <CrudPage
        schema={payrollDetailSchema}
        apiAdapter={apiAdapter}
        actions={['create']}
        breadcrumbs={[
          { label: i18n.t('hrm.payroll_detail_page.k14'), href: '/dashboard' },
          { label: i18n.t('hrm.payroll_detail_page.k15'), href: '/hrm' },
          { label: i18n.t('hrm.payroll_detail_page.k16') },
        ]}
      />
    </PageContainer>
  );
};

export default HrmPayrollDetailPage;
