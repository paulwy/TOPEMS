import React, { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, X, FileText, Clock, CheckCircle, XCircle } from 'lucide-react';
import { Card, CardContent } from '@mui/material';
import { PageContainer, StatCardGroup } from '@/components';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { leaveSchema } from '@/schemas/hrm';
import { leaveApi, type LeaveSummary } from '@/api/hrm';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

const leaveApiAdapter = createCrudPageAdapter(leaveApi);
const QUERY_KEY = ['hrm', 'leave'] as const;

const HrmLeavePage: React.FC = () => {
  const { t } = useTranslation();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();

  // 统计卡走租户级聚合接口：不能拿"当前分页"求和冒充总览
  const summaryQuery = useQuery({
    queryKey: [...QUERY_KEY, 'summary'],
    queryFn: async () => {
      const res = await leaveApi.summary();
      return (res as { data?: LeaveSummary }).data ?? null;
    },
    retry: false,
  });
  const summary = summaryQuery.data ?? null;
  // 取不到就显示 "-"，不编造 0
  const stat = (key: keyof LeaveSummary): number | string => (summary ? summary[key] : '-');

  const handleApprove = useCallback(
    async (row: Record<string, unknown>) => {
      const id = row.id as string;
      try {
        const response = await leaveApi.approve(id);
        if (response.code === 200) {
          await queryClient.invalidateQueries({ queryKey: ['hrm'] });
          addNotification({
            type: 'success',
            title: t('common.success'),
            message: t('hrm.hrm_leave_page.approved_val'),
          });
        }
      } catch (error) {
        addNotification({
          type: 'error',
          title: t('common.fail'),
          message: extractErrorMessage(error, t('hrm.hrm_leave_page.operation_failed')),
        });
      }
    },
    [addNotification, queryClient, t]
  );

  const handleReject = useCallback(
    async (row: Record<string, unknown>) => {
      const id = row.id as string;
      try {
        const response = await leaveApi.reject(id, t('hrm.hrm_leave_page.rejected'));
        if (response.code === 200) {
          await queryClient.invalidateQueries({ queryKey: ['hrm'] });
          addNotification({
            type: 'success',
            title: t('common.success'),
            message: t('hrm.hrm_leave_page.rejected'),
          });
        }
      } catch (error) {
        addNotification({
          type: 'error',
          title: t('common.fail'),
          message: extractErrorMessage(error, t('hrm.hrm_leave_page.operation_failed')),
        });
      }
    },
    [addNotification, queryClient, t]
  );

  const customRowActions: RowAction[] = [
    {
      label: t('hrm.hrm_leave_page.approve'),
      icon: <Check size={16} />,
      onClick: handleApprove,
      color: 'success',
      show: (row: Record<string, unknown>) => row.status === 'pending',
    },
    {
      label: t('hrm.hrm_leave_page.reject'),
      icon: <X size={16} />,
      onClick: handleReject,
      color: 'error',
      show: (row: Record<string, unknown>) => row.status === 'pending',
      divider: true,
    },
  ];

  return (
    <PageContainer
      autoTitle
      autoBreadcrumbs
      padding={false}
      maxWidth={false}
    >
      <CrudPage
        schema={leaveSchema}
        apiAdapter={leaveApiAdapter}
        customRowActions={customRowActions}
        headerContent={() => {
          return (
            <Card sx={{ mb: 3, borderRadius: 'var(--radius-lg, 12px)' }}>
              <CardContent sx={{ p: 2 }}>
                <StatCardGroup
                  stats={[
                    {
                      title: t('hrm.hrm_leave_page.total_applications'),
                      value: stat('total'),
                      icon: <FileText size={20} />,
                      color: 'primary' as const,
                    },
                    {
                      title: t('hrm.hrm_leave_page.pending_approval'),
                      value: stat('pending'),
                      icon: <Clock size={20} />,
                      color: 'warning' as const,
                    },
                    {
                      title: t('hrm.hrm_leave_page.approved_val'),
                      value: stat('approved'),
                      icon: <CheckCircle size={20} />,
                      color: 'success' as const,
                    },
                    {
                      title: t('hrm.hrm_leave_page.rejected'),
                      value: stat('rejected'),
                      icon: <XCircle size={20} />,
                      color: 'error' as const,
                    },
                  ]}
                  columns={4}
                />
              </CardContent>
            </Card>
          );
        }}
      />
    </PageContainer>
  );
};

export default HrmLeavePage;
