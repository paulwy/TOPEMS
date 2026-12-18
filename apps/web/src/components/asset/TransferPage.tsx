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
import { assetApi, assetTransferApi } from '@/api/asset/asset';
import { departmentApi } from '@/api/hrm/department';
import type { CreateAssetTransferRequest } from '@/api/erp/types';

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

  // 资产下拉：真实 /assets（取资产编号+名称）。
  const assetsQuery = useQuery({
    queryKey: [...QUERY_KEYS.ERP.ASSETS, 'transfer-options'],
    queryFn: async () => {
      try {
        const res = await assetApi.list({ page: 1, page_size: 200 });
        return res.data?.items ?? [];
      } catch (error) {
        logger.error('Failed to load assets for transfer:', error);
        return [];
      }
    },
    staleTime: 5 * 60 * 1000,
  });

  // 部门下拉：真实 HRM 部门。
  const departmentsQuery = useQuery({
    queryKey: ['hrm', 'departments', 'transfer-options'],
    queryFn: async () => {
      try {
        const res = await departmentApi.list({ page: 1, pageSize: 500 });
        return res.data?.items ?? [];
      } catch (error) {
        logger.error('Failed to load departments for transfer:', error);
        return [];
      }
    },
    staleTime: 5 * 60 * 1000,
  });

  const assetOptions = useMemo(
    () =>
      (assetsQuery.data ?? []).map((asset) => ({
        value: asset.id,
        label: [asset.asset_number, asset.name].filter(Boolean).join(' - '),
      })),
    [assetsQuery.data]
  );

  const departmentOptions = useMemo(
    () =>
      (departmentsQuery.data ?? []).map((dept) => ({
        value: dept.id,
        label: dept.name,
      })),
    [departmentsQuery.data]
  );

  const departmentNameById = useCallback(
    (id?: string): string | undefined => {
      if (!id) return undefined;
      return departmentOptions.find((option) => option.value === id)?.label;
    },
    [departmentOptions]
  );

  const createMutation = useMutation({
    mutationFn: async (data: TransferFormData) => {
      const payload: CreateAssetTransferRequest = {
        asset_id: data.asset_id,
        from_department_id: data.from_department || undefined,
        from_department: departmentNameById(data.from_department),
        from_location: data.from_location?.trim() || undefined,
        to_department_id: data.to_department || undefined,
        to_department: departmentNameById(data.to_department),
        to_location: data.to_location?.trim() || undefined,
        responsible_person: data.responsible_person?.trim() || undefined,
        transfer_date: data.transfer_date,
        reason: data.reason.trim(),
        description: data.description?.trim() || undefined,
      };
      const res = await assetTransferApi.create(payload);
      if (!res.success) {
        throw new Error(res.message || 'transfer failed');
      }
      return res.data;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        title: t('asset.transfer_page.success'),
        message: t('asset.transfer_page.submit'),
      });
      queryClient.invalidateQueries({
        queryKey: [QUERY_KEYS.ERP.ASSETS],
        exact: false,
        refetchType: 'active',
      });
      navigate(ASSET_PATHS.list);
    },
    onError: (error) => {
      logger.error('Failed to create transfer:', error);
      addNotification({
        type: 'error',
        title: t('asset.transfer_page.fail'),
        message: t('asset.transfer_page.submit_1'),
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
