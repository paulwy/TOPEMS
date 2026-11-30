import React from 'react';
import { CheckCircle, PackageCheck, XCircle } from 'lucide-react';
import { useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';

import { incomingInspectionSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import type {
  IncomingInspection,
  CreateIncomingInspectionRequest,
  UpdateIncomingInspectionRequest,
} from '@/api/scm';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

const apiAdapter: CrudApiAdapter<IncomingInspection> = {
  list: async (params) => {
    const response = await scmApi.incomingInspections.list(params);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_inspection_page.k0'));
    }
    // 后端返回 { inspections, total, page, page_size }（非共享 items 结构）
    const data = response.data as unknown as {
      inspections?: IncomingInspection[];
      total?: number;
    };
    return {
      data: data.inspections || [],
      total: data.total || 0,
    };
  },
  create: async (data) => {
    const response = await scmApi.incomingInspections.create(
      data as unknown as CreateIncomingInspectionRequest
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_inspection_page.k1'));
    }
    return response.data;
  },
  update: async (id, data) => {
    const response = await scmApi.incomingInspections.update(
      id,
      data as unknown as UpdateIncomingInspectionRequest
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_inspection_page.k2'));
    }
    return response.data;
  },
  delete: async (id) => {
    const response = await scmApi.incomingInspections.delete(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_inspection_page.k3'));
    }
  },
};

const ScmIncomingInspectionPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((s) => s.addNotification);

  const invalidate = () => {
    queryClient.invalidateQueries({
      queryKey: [incomingInspectionSchema.entity],
      refetchType: 'active',
    });
  };

  const customRowActions: RowAction[] = [
    {
      key: 'pass',
      label: t('scm.scm_incoming_inspection_page.k4'),
      icon: <CheckCircle size={16} />,
      color: 'success',
      show: (row) => (row as unknown as IncomingInspection).status === 'pending',
      confirm: true,
      confirmMessage: t('scm.scm_incoming_inspection_page.k5'),
      onClick: async (row) => {
        const item = row as unknown as IncomingInspection;
        const response = await scmApi.incomingInspections.pass(item.id, {
          passed_quantity: item.inspected_quantity ?? 0,
          remarks: t('scm.scm_incoming_inspection_page.k8'),
        });
        if (response.success) {
          addNotification({
            type: 'success',
            message: t('scm.scm_incoming_inspection_page.k6'),
          });
          invalidate();
        } else {
          addNotification({
            type: 'error',
            message: response.message || t('scm.scm_incoming_inspection_page.k7'),
          });
        }
      },
    },
    {
      key: 'toInbound',
      label: t('scm.scm_incoming_inspection_page.k15'),
      icon: <PackageCheck size={16} />,
      color: 'primary',
      // 只有「检验合格且还没入过库」的单据能转质检入库
      show: (row) => {
        const item = row as unknown as IncomingInspection;
        return item.status === 'passed' && !item.inbound_order_number;
      },
      confirm: true,
      confirmMessage: t('scm.scm_incoming_inspection_page.k16'),
      onClick: async (row) => {
        const item = row as unknown as IncomingInspection;
        const response = await scmApi.incomingInspections.toInbound(item.id);
        if (response.success && response.data) {
          addNotification({
            type: 'success',
            message: t('scm.scm_incoming_inspection_page.k19', {
              number: response.data.inboundOrderNumber,
              quantity: response.data.quantity,
            }),
          });
          invalidate();
        } else {
          addNotification({
            type: 'error',
            message: response.message || t('scm.scm_incoming_inspection_page.k20'),
          });
        }
      },
    },
    {
      key: 'reject',
      label: t('scm.scm_incoming_inspection_page.k9'),
      icon: <XCircle size={16} />,
      color: 'error',
      show: (row) => (row as unknown as IncomingInspection).status === 'pending',
      confirm: true,
      confirmMessage: t('scm.scm_incoming_inspection_page.k10'),
      onClick: async (row) => {
        const item = row as unknown as IncomingInspection;
        const response = await scmApi.incomingInspections.reject(item.id, {
          passed_quantity: 0,
          failed_quantity: item.inspected_quantity ?? 0,
          remarks: t('scm.scm_incoming_inspection_page.k11'),
        });
        if (response.success) {
          addNotification({
            type: 'success',
            message: t('scm.scm_incoming_inspection_page.k12'),
          });
          invalidate();
        } else {
          addNotification({
            type: 'error',
            message: response.message || t('scm.scm_incoming_inspection_page.k13'),
          });
        }
      },
    },
  ];

  return (
    <CrudPage
      schema={incomingInspectionSchema}
      apiAdapter={apiAdapter}
      customRowActions={customRowActions}
      // 已出检验结论（passed/failed）的单据是质量追溯凭证，不允许删除
      rowActionGuard={(action, row) =>
        action === 'delete' ? (row as unknown as IncomingInspection).status === 'pending' : true
      }
      breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_incoming_inspection_page.k14') }]}
    />
  );
};

export default ScmIncomingInspectionPage;
