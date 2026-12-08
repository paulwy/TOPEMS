/**
 * RD · 变更请求页（/rd/change-request）
 *
 * rd 的 change-requests 此前前端只有「详情 / 流转 / 建变更单」三个调用，没有列表、没有新增页，
 * `POST /change-requests` 这条写端点一直空着。
 *
 * 请求体整形：
 * - tenant_id 由后端从 claims 取，前端不传；
 * - status 由后端 create 写死 submitted，前端不下发；
 * - proposed_by 为 TEXT，缺省填当前用户名（不是 uuid 列）。
 */
import React, { useMemo } from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { PageContainer } from '@/components/common';
import { changeRequestSchema } from '@/schemas/rd/changeRequest';
import changeRequestApi, {
  type ChangeRequest,
  type CreateChangeRequestRequest,
  type UpdateChangeRequestRequest,
} from '@/api/rd/changeRequest';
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

const RsChangeRequestListPage: React.FC = () => {
  const { user } = useAuth();

  const apiAdapter = useMemo<CrudApiAdapter<ChangeRequest>>(
    () => ({
      list: async (params) => {
        const res = await changeRequestApi.listChangeRequests({
          status: params?.status as string | undefined,
          page: params?.page as number | undefined,
          page_size: params?.pageSize as number | undefined,
        });
        const items = res.data?.items ?? [];
        return { data: items, total: res.data?.total ?? items.length };
      },
      get: async (id) => {
        const res = await changeRequestApi.getChangeRequest(id);
        return res.data;
      },
      create: async (data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = compact({
          ...raw,
          proposed_by: raw.proposed_by ?? user?.username,
        }) as unknown as CreateChangeRequestRequest;
        const res = await changeRequestApi.createChangeRequest(payload);
        return res.data as ChangeRequest;
      },
      update: async (id, data) => {
        const raw = data as unknown as Record<string, unknown>;
        const payload = compact(raw) as unknown as UpdateChangeRequestRequest;
        const res = await changeRequestApi.updateChangeRequest(id, payload);
        return res.data as ChangeRequest;
      },
      delete: async (id) => {
        await changeRequestApi.deleteChangeRequest(id);
      },
    }),
    [user?.username]
  );

  return (
    <PageContainer
      title={i18n.t('rd.rs_change_request_list_page.k1')}
      subtitle={i18n.t('rd.rs_change_request_list_page.k2')}
      maxWidth='xl'
    >
      <CrudPage
        schema={changeRequestSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[
          { label: i18n.t('rd.rs_change_request_list_page.k3'), href: '/dashboard' },
          { label: i18n.t('rd.rs_change_request_list_page.k4'), href: '/rs' },
          { label: i18n.t('rd.rs_change_request_list_page.k5') },
        ]}
      />
    </PageContainer>
  );
};

export default RsChangeRequestListPage;
