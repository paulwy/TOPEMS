/**
 * RD · 研发费用页（/rd/research-cost）
 *
 * rd 的 research-costs 此前只有 GET（readOps / readOps2 里只有两条读路由），
 * POST /research-costs 与 PUT/DELETE /research-costs/{id} 三个写端点前端一直没接，页面也不存在。
 *
 * 请求体整形：
 * - created_by 库列是 uuid，取当前用户 id；
 * - cost_date 后端只认 RFC3339，schema 已按 iso-datetime 提交，这里再做一次兜底；
 * - status 由后端 create 写死 pending，新增时不下发。
 */
import React, { useMemo } from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { PageContainer } from '@/components/common';
import { researchCostSchema } from '@/schemas/rd/researchCost';
import researchCostApi, {
  type CreateResearchCostRequest,
  type ResearchCost,
  type UpdateResearchCostRequest,
} from '@/api/rd/researchCost';
import { useAuth } from '@/hooks/useAuth';
import i18n from '@/i18n';

function compact(obj: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  Object.entries(obj).forEach(([k, v]) => {
    if (v === undefined || v === null || v === '') return;
    out[k] = v;
  });
  return out;
}

/** 纯日期补成 RFC3339（后端只接受 rfc3339，否则静默落当前时间） */
function toRfc3339(value: unknown): string | undefined {
  const raw = String(value ?? '').trim();
  if (!raw) return undefined;
  if (/^\d{4}-\d{2}-\d{2}$/.test(raw)) return `${raw}T00:00:00Z`;
  return raw;
}

const RsResearchCostListPage: React.FC = () => {
  const { user } = useAuth();

  const apiAdapter = useMemo<CrudApiAdapter<ResearchCost>>(
    () => ({
      list: async (params) => {
        const res = await researchCostApi.list({
          search: params?.search as string | undefined,
          status: params?.status as string | undefined,
          category: params?.category as string | undefined,
          project_id: params?.project_id as string | undefined,
          page: params?.page as number | undefined,
          page_size: params?.pageSize as number | undefined,
        });
        const d = res.data as { costs?: ResearchCost[]; items?: ResearchCost[] } | undefined;
        const items = d?.costs ?? d?.items ?? [];
        return { data: items, total: res.data?.total ?? items.length };
      },
      get: async (id) => {
        const res = await researchCostApi.get(id);
        return res.data;
      },
      create: async (data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = {
          ...compact(raw),
          amount: Number(raw.amount ?? 0),
          currency: String(raw.currency ?? 'CNY'),
          cost_date: toRfc3339(raw.cost_date),
          created_by: user?.id ?? '',
        } as unknown as CreateResearchCostRequest;
        const res = await researchCostApi.create(payload);
        return res.data as ResearchCost;
      },
      update: async (id, data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = compact({
          ...raw,
          cost_date: toRfc3339(raw.cost_date),
        }) as unknown as UpdateResearchCostRequest;
        const res = await researchCostApi.update(id, payload);
        return res.data as ResearchCost;
      },
      delete: async (id) => {
        await researchCostApi.delete(id);
      },
    }),
    [user?.id]
  );

  return (
    <PageContainer
      title={i18n.t('rd.rs_research_cost_list_page.k1')}
      subtitle={i18n.t('rd.rs_research_cost_list_page.k2')}
      maxWidth='xl'
    >
      <CrudPage
        schema={researchCostSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[
          { label: i18n.t('rd.rs_research_cost_list_page.k3'), href: '/dashboard' },
          { label: i18n.t('rd.rs_research_cost_list_page.k4'), href: '/rs' },
          { label: i18n.t('rd.rs_research_cost_list_page.k5') },
        ]}
      />
    </PageContainer>
  );
};

export default RsResearchCostListPage;
