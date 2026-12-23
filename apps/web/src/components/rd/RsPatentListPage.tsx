/**
 * RD · 专利管理页（/rd/patent）
 *
 * 此前 rd 只有 GET /patents（readOps2 里登记），新增/修改/删除三个写端点前端一直没接，
 * 页面也不存在。这里补齐：CrudPage + 真 adapter（列表 / 新增 / 编辑 / 删除全走 patentApi）。
 *
 * 两处请求体整形（后端类型严格）：
 * - inventors 库侧是 JSONB 数组（`Vec<String>`），表单里是逗号分隔文本，提交前 split
 * - created_by 库侧是 uuid（`$13::uuid`），直接取当前用户 id，不传用户名字符串
 */
import React, { useMemo } from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { PageContainer } from '@/components/common';
import { patentSchema } from '@/schemas/rd/patent';
import patentApi, {
  type CreatePatentRequest,
  type Patent,
  type UpdatePatentRequest,
} from '@/api/rd/patent';
import { useAuth } from '@/hooks/useAuth';
import i18n from '@/i18n';

/** 逗号分隔文本 → 数组；已是数组则原样 */
function toInventors(value: unknown): string[] {
  if (Array.isArray(value)) return value.map((v) => String(v)).filter(Boolean);
  return String(value ?? '')
    .split(/[,，、]/)
    .map((s) => s.trim())
    .filter(Boolean);
}

function compact(obj: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  Object.entries(obj).forEach(([k, v]) => {
    if (v === undefined || v === null || v === '') return;
    out[k] = v;
  });
  return out;
}

const RsPatentListPage: React.FC = () => {
  const { user } = useAuth();

  const apiAdapter = useMemo<CrudApiAdapter<Patent>>(
    () => ({
      list: async (params) => {
        const res = await patentApi.listPatents({
          search: params?.search as string | undefined,
          status: params?.status as string | undefined,
          project_id: params?.project_id as string | undefined,
          page: params?.page as number | undefined,
          page_size: params?.pageSize as number | undefined,
        });
        const d = res.data as { patents?: Patent[]; items?: Patent[] } | undefined;
        const items = d?.patents ?? d?.items ?? [];
        return { data: items, total: res.data?.total ?? items.length };
      },
      get: async (id) => {
        const res = await patentApi.getPatent(id);
        return res.data;
      },
      create: async (data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = {
          ...compact(raw),
          inventors: toInventors(raw.inventors),
          status: String(raw.status ?? 'applied'),
          created_by: user?.id ?? '',
        } as unknown as CreatePatentRequest;
        const res = await patentApi.createPatent(payload);
        return res.data as Patent;
      },
      update: async (id, data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = compact({
          ...raw,
          inventors: raw.inventors === undefined ? undefined : toInventors(raw.inventors),
        }) as unknown as UpdatePatentRequest;
        const res = await patentApi.updatePatent(id, payload);
        return res.data as Patent;
      },
      delete: async (id) => {
        await patentApi.deletePatent(id);
      },
    }),
    [user?.id]
  );

  return (
    <PageContainer
      title={i18n.t('rd.rs_patent_list_page.k1')}
      subtitle={i18n.t('rd.rs_patent_list_page.k2')}
      maxWidth='xl'
    >
      <CrudPage
        schema={patentSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[
          { label: i18n.t('rd.rs_patent_list_page.k3'), href: '/dashboard' },
          { label: i18n.t('rd.rs_patent_list_page.k4'), href: '/rs' },
          { label: i18n.t('rd.rs_patent_list_page.k5') },
        ]}
      />
    </PageContainer>
  );
};

export default RsPatentListPage;
