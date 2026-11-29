import React from 'react';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';

import { incomingNoticeSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import type {
  IncomingNotice,
  CreateIncomingNoticeRequest,
  UpdateIncomingNoticeRequest,
} from '@/api/scm';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

/**
 * 清洗表单空值：
 * - 下拉 / 文本留空时 FormBuilder 会给 ''，直接提交会让后端 serde 反序列化失败；
 * - total_quantity 留空表示"按所关联采购订单的明细数量合计"，必须不传而不是传 0。
 */
const normalizeNoticePayload = (data: Partial<IncomingNotice>): Record<string, unknown> => {
  const payload: Record<string, unknown> = { ...(data as Record<string, unknown>) };
  for (const key of ['purchase_order_id', 'supplier_id', 'warehouse_id']) {
    if (payload[key] === '' || payload[key] === null) delete payload[key];
  }
  for (const key of ['purchase_order_number', 'supplier_name', 'warehouse_name', 'remarks']) {
    if (payload[key] === '') delete payload[key];
  }
  if (payload.total_quantity === '' || payload.total_quantity === null) {
    delete payload.total_quantity;
  }
  return payload;
};

const apiAdapter: CrudApiAdapter<IncomingNotice> = {
  list: async (params) => {
    const response = await scmApi.incomingInspections.listNotices(params);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_notice_page.k0'));
    }
    // 后端 /incoming-notices 的分页体用的是 notices 键（不是通用 items），
    // 早先这里只读 items，导致"共 N 条但列表空白"
    const page = response.data as unknown as {
      notices?: IncomingNotice[];
      items?: IncomingNotice[];
      total?: number;
    };
    return {
      data: page.notices ?? page.items ?? [],
      total: page.total ?? 0,
    };
  },
  create: async (data) => {
    const response = await scmApi.incomingInspections.createNotice(
      normalizeNoticePayload(data) as unknown as CreateIncomingNoticeRequest
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_notice_page.k1'));
    }
    return response.data;
  },
  update: async (id, data) => {
    const response = await scmApi.incomingInspections.updateNotice(
      id,
      data as unknown as UpdateIncomingNoticeRequest
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_notice_page.k2'));
    }
    return response.data;
  },
  delete: async (id) => {
    const response = await scmApi.incomingInspections.deleteNotice(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_notice_page.k3'));
    }
  },
};

const ScmIncomingNoticePage: React.FC = () => {
  const { t } = useTranslation('scm');
  return (
    <CrudPage
      schema={incomingNoticeSchema}
      apiAdapter={apiAdapter}
      // 已到货的通知是收货凭证，不允许再改/删；只有待收货（pending）可操作
      rowActionGuard={(action, row) =>
        action === 'edit' || action === 'delete'
          ? (row as unknown as IncomingNotice).status === 'pending'
          : true
      }
      breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_incoming_notice_page.k4') }]}
    />
  );
};

export default ScmIncomingNoticePage;
