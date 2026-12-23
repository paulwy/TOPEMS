/**
 * RD · 材料试验页（/rd/material-test）
 *
 * rd 的 material-tests 此前前端只有 GET（readOps 里登记列表 / 按项目 / 详情），
 * POST /material-tests 一直没接，也没有页面承载（实验详情页没有材料试验区块）。
 *
 * 请求体整形：
 * - tested_by 库侧是 uuid（`$9::uuid`）且后端拒绝空串 → 取当前用户 id；
 * - test_results 是 JSONB（`serde_json::Value`）→ 表单里的 JSON 文本解析成对象，非法 JSON 直接报错，
 *   不静默提交成字符串（否则后端 400 或落成字符串字面量）。
 */
import React, { useMemo } from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { PageContainer } from '@/components/common';
import { materialTestSchema } from '@/schemas/rd/materialTest';
import materialTestApi, {
  type CreateMaterialTestRequest,
  type MaterialTest,
  type MaterialTestResults,
  type UpdateMaterialTestRequest,
} from '@/api/rd/materialTest';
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

/** 表单文本 → JSON 对象；空值给 {}（后端该字段必填） */
function toTestResults(value: unknown): MaterialTestResults {
  if (value && typeof value === 'object') return value as MaterialTestResults;
  const raw = String(value ?? '').trim();
  if (!raw) return {};
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    throw new Error(i18n.t('rd.material_test.k17'));
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error(i18n.t('rd.material_test.k17'));
  }
  return parsed as MaterialTestResults;
}

const RsMaterialTestListPage: React.FC = () => {
  const { user } = useAuth();

  const apiAdapter = useMemo<CrudApiAdapter<MaterialTest>>(
    () => ({
      list: async (params) => {
        const res = await materialTestApi.list({
          search: params?.search as string | undefined,
          project_id: params?.project_id as string | undefined,
          page: params?.page as number | undefined,
          page_size: params?.pageSize as number | undefined,
        });
        const d = res.data as
          { material_tests?: MaterialTest[]; items?: MaterialTest[] } | undefined;
        const items = d?.material_tests ?? d?.items ?? [];
        return { data: items, total: res.data?.total ?? items.length };
      },
      get: async (id) => {
        const res = await materialTestApi.get(id);
        return res.data;
      },
      create: async (data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = {
          ...compact(raw),
          test_results: toTestResults(raw.test_results),
          tested_by: user?.id ?? '',
        } as unknown as CreateMaterialTestRequest;
        const res = await materialTestApi.create(payload);
        return res.data as MaterialTest;
      },
      update: async (id, data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = compact({
          ...raw,
          test_results:
            raw.test_results === undefined ? undefined : toTestResults(raw.test_results),
        }) as unknown as UpdateMaterialTestRequest;
        const res = await materialTestApi.update(id, payload);
        return res.data as MaterialTest;
      },
      delete: async (id) => {
        await materialTestApi.delete(id);
      },
    }),
    [user?.id]
  );

  return (
    <PageContainer
      title={i18n.t('rd.rs_material_test_list_page.k1')}
      subtitle={i18n.t('rd.rs_material_test_list_page.k2')}
      maxWidth='xl'
    >
      <CrudPage
        schema={materialTestSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[
          { label: i18n.t('rd.rs_material_test_list_page.k3'), href: '/dashboard' },
          { label: i18n.t('rd.rs_material_test_list_page.k4'), href: '/rs' },
          { label: i18n.t('rd.rs_material_test_list_page.k5') },
        ]}
      />
    </PageContainer>
  );
};

export default RsMaterialTestListPage;
