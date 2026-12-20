import React from 'react';
import { Alert } from '@mui/material';
import i18n from '@/i18n';
import { useNotificationStore } from '@/store';
import { Shield } from 'lucide-react';
import { CrudPage, type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { docSchema } from '@/schemas/rd';

interface Doc {
  id: string;
  doc_name: string;
  doc_type: string;
  version: string;
  author: string;
  update_time: string;
  status: string;
}

const unavailableError = () => new Error(i18n.t('rd.rs_doc_page.construction_notice'));

const docApiAdapter: CrudApiAdapter<Doc> = {
  // 正式文档列表接口尚未接入；不能把统计数量包装成文档记录。
  list: async () => ({ data: [], total: 0 }),
  create: async () => {
    throw unavailableError();
  },
  update: async () => {
    throw unavailableError();
  },
  delete: async () => {
    throw unavailableError();
  },
};

const RsDocPage: React.FC = () => {
  const { addNotification } = useNotificationStore();

  const customRowActions: RowAction[] = [
    {
      key: 'permission',
      label: i18n.t('rd.rs_doc_page.k13'),
      icon: <Shield size={16} />,
      onClick: () =>
        addNotification({
          type: 'info',
          title: i18n.t('rd.rs_doc_page.k13'),
          message: i18n.t('rd.rs_doc_page.permission_unavailable'),
        }),
    },
  ];

  return (
    <CrudPage
      schema={docSchema}
      apiAdapter={docApiAdapter}
      readOnly
      customRowActions={customRowActions}
      headerContent={
        <Alert
          severity='info'
          data-testid='rd-doc-construction-notice'
        >
          {i18n.t('rd.rs_doc_page.construction_notice')}
        </Alert>
      }
      breadcrumbs={[
        { label: i18n.t('rd.rs_doc_page.k15'), href: '/rd' },
        { label: i18n.t('rd.rs_doc_page.k14') },
      ]}
    />
  );
};

export default RsDocPage;
