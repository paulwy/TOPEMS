import React, { useCallback, useMemo } from 'react';
import styles from './TransferPage.module.css';
import { useNavigate } from 'react-router-dom';
import { z } from 'zod';
import { Building2, MapPin, Calendar } from 'lucide-react';
import FormPageTemplate from '@/components/templates/FormPageTemplate';
import type { FormSection } from '@/components/templates/FormPageTemplate';
import { PageContainer } from '@/components/common';
import { logger } from '@/utils/logger';
import { ASSET_PATHS } from '@/module-configs/asset/config';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store';
import { fixedAssetApi } from '@/api/erp/core/fixedAsset';
import { hrProxyApi } from '@/api/erp/core/hrProxy';

import { useTranslation } from 'react-i18next';

type TransferFormData = {
  asset_id: string;
  asset_name?: string;
  from_department: string;
  to_department: string;
  from_location?: string;
  to_location?: string;
  responsible_person?: string;
  transfer_date: string;
  reason: string;
  description?: string;
};

const TransferPage: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();

  const transferSchema = useMemo(
    () =>
      z.object({
        asset_id: z.string().min(1, t('asset:transfer.validation_select_asset')),
        asset_name: z.string().optional(),
        from_department: z.string().min(1, t('asset:transfer.validation_select_from_dept')),
        to_department: z.string().min(1, t('asset:transfer.validation_select_to_dept')),
        from_location: z.string().optional(),
        to_location: z.string().optional(),
        responsible_person: z.string().optional(),
        transfer_date: z.string().min(1, t('asset:transfer.validation_select_date')),
        reason: z.string().min(1, t('asset:transfer.validation_fill_reason')),
        description: z.string().optional(),
      }),
    [t]
  );

  // 资产与部门都取真实数据：原来这里是硬编码的 AST-001~008 与六个部门拼音值，
  // 提交到后端（UUID 主键）必然对不上，等于一个永远发不出去的假表单。
  const { data: assetsResponse } = useQuery({
    queryKey: [...QUERY_KEYS.ERP.FIXED_ASSETS, 'transfer-options'],
    queryFn: () => fixedAssetApi.list({ page_size: 200 }),
  });

  // 走 ERP 自己的 HR 代理（/api/erp/hr/departments），避免资产模块直接依赖 hrm 服务。
  const { data: departmentsResponse } = useQuery({
    queryKey: ['erp', 'hr-departments', 'transfer-options'],
    queryFn: () => hrProxyApi.listDepartments({ pageSize: 200 }),
  });

  const assetOptions = useMemo(
    () =>
      (assetsResponse?.data?.items ?? [])
        .filter((asset) => !['disposed', 'scrapped', 'sold'].includes(asset.status))
        .map((asset) => ({
          value: asset.id,
          label: `${asset.asset_code} ${asset.asset_name}`,
        })),
    [assetsResponse]
  );

  const departmentOptions = useMemo(
    () =>
      (departmentsResponse?.data?.items ?? []).map((dept) => ({
        value: dept.id,
        label: dept.name,
      })),
    [departmentsResponse]
  );

  const createMutation = useMutation({
    mutationFn: async (data: TransferFormData) => {
      const response = await fixedAssetApi.transfer(data.asset_id, {
        to_department_id: data.to_department,
        to_location: data.to_location,
        reason: data.reason,
        transfer_date: data.transfer_date,
      });
      if (!response.success) {
        throw new Error(response.message || t('asset.transfer_page.fail'));
      }
      return response.data;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        title: t('asset.transfer_page.success'),
        message: t('asset.transfer_page.submit'),
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.ERP.FIXED_ASSETS,
        exact: false,
        refetchType: 'active',
      });
      navigate(ASSET_PATHS.list);
    },
    onError: (error: unknown) => {
      logger.error('Failed to create transfer:', error);
      addNotification({
        type: 'error',
        title: t('asset.transfer_page.fail'),
        // 后端对「部门与位置均未变化」「已处置资产」等返回可读原因，直接透出。
        message:
          error instanceof Error && error.message
            ? error.message
            : t('asset.transfer_page.submit_1'),
      });
    },
  });

  const handleSubmit = useCallback(
    async (data: unknown) => {
      const formData = data as TransferFormData;
      try {
        await createMutation.mutateAsync(formData);
      } catch (err: unknown) {
        logger.error('Failed to submit transfer:', err);
      }
    },
    [createMutation]
  );

  const handleCancel = () => {
    navigate(ASSET_PATHS.list);
  };

  const sections: FormSection[] = [
    {
      id: 'asset',
      title: t('asset.transfer_page.info'),
      description: t('asset.transfer_page.transfer'),
      icon: <Building2 className={styles.il1} />,
      collapsible: false,
      color: 'primary',
      fields: [
        {
          name: 'asset_id',
          label: t('asset.transfer_page.asset'),
          type: 'select',
          options: assetOptions,
          required: true,
          placeholder: t('asset.transfer_page.please_select'),
        },
      ],
    },
    {
      id: 'department',
      title: t('asset.transfer_page.info_1'),
      description: t('asset.transfer_page.description'),
      icon: <MapPin className={styles.il2} />,
      collapsible: false,
      color: 'secondary',
      fields: [
        {
          name: 'from_department',
          label: t('asset.transfer_page.transfer_out_dept'),
          type: 'select',
          options: departmentOptions,
          required: true,
          placeholder: t('asset.transfer_page.please_select_1'),
        },
        {
          name: 'to_department',
          label: t('asset.transfer_page.transfer_in_dept'),
          type: 'select',
          options: departmentOptions,
          required: true,
          placeholder: t('asset.transfer_page.please_select_2'),
        },
        {
          name: 'from_location',
          label: t('asset.transfer_page.transfer_out_location'),
          type: 'text',
          placeholder: t('asset.transfer_page.please_input'),
        },
        {
          name: 'to_location',
          label: t('asset.transfer_page.transfer_in_location'),
          type: 'text',
          placeholder: t('asset.transfer_page.please_input_1'),
        },
      ],
    },
    {
      id: 'transfer',
      title: t('asset.transfer_page.info_2'),
      description: t('asset.transfer_page.responsible_person'),
      icon: <Calendar className={styles.il3} />,
      collapsible: false,
      color: 'info',
      fields: [
        {
          name: 'transfer_date',
          label: t('asset.transfer_page.date'),
          type: 'date',
          required: true,
        },
        {
          name: 'responsible_person',
          label: t('asset.transfer_page.responsible_person_1'),
          type: 'text',
          placeholder: t('asset.transfer_page.please_input_2'),
        },
        {
          name: 'reason',
          label: t('asset.transfer_page.transfer_1'),
          type: 'textarea',
          rows: 3,
          required: true,
          placeholder: t('asset.transfer_page.please_fill_1'),
        },
        {
          name: 'description',
          label: t('asset.transfer_page.remark'),
          type: 'textarea',
          rows: 2,
          placeholder: t('asset.transfer_page.please_fill_2'),
        },
      ],
    },
  ];

  return (
    <PageContainer
      title={t('asset.transfer_page.transfer_2')}
      subtitle={t('asset.transfer_page.submit_2')}
      autoTitle
      autoBreadcrumbs
    >
      <FormPageTemplate
        title=''
        subtitle=''
        backHref={ASSET_PATHS.transfers}
        breadcrumbs={[
          { label: t('asset.transfer_page.home'), href: '/dashboard' },
          { label: t('asset.transfer_page.asset_management'), href: ASSET_PATHS.root },
          { label: t('asset.transfer_page.list'), href: ASSET_PATHS.list },
          { label: t('asset.transfer_page.transfer_2') },
        ]}
        sections={sections}
        schema={transferSchema}
        submitting={createMutation.isPending}
        onSubmit={handleSubmit}
        onCancel={handleCancel}
        submitText={t('asset.transfer_page.submit_3')}
        cancelText={t('asset.transfer_page.cancel')}
        columns={2}
        stickyFooter={true}
        showProgress={true}
      />
    </PageContainer>
  );
};

export default TransferPage;
