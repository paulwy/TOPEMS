import React, { useMemo } from 'react';
import styles from './HrmPayrollPage.module.css';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Box, Typography, Button, InputBase, useTheme } from '@mui/material';
import {
  DollarSign,
  FileText,
  TrendingUp,
  Calculator,
  Download,
  Users,
  CreditCard,
  Receipt,
  Clock,
  CheckCircle,
  BadgeDollarSign,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { MuiStatCard as StatCard } from '@/components';
import { StatsChart } from '@/components/bi/StatsChart';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import {
  payrollApi,
  salaryAdjustmentApi,
  type PayrollRun,
  type PayrollRunSummary,
  type SalaryAdjustment,
} from '@/api/hrm';
import { payrollSchema, salaryAdjustmentSchema } from '@/schemas/hrm';

import { QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';
import { designTokens } from '@topems/tokens';

const HrmPayrollPage: React.FC = () => {
  const theme = useTheme();
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();

  // 统计卡走租户级聚合接口：不能拿"当前分页"求和、更不能按比例编造基本工资/奖金
  const summaryQuery = useQuery({
    queryKey: [...QUERY_KEYS.HRM.PAYROLL, 'summary'],
    queryFn: async () => {
      const res = await payrollApi.summary();
      return (res as { data?: PayrollRunSummary }).data ?? null;
    },
    retry: false,
  });
  const summary = summaryQuery.data ?? null;

  const calculateMutation = useMemo(
    () => ({
      mutate: async (runId: string) => {
        try {
          await payrollApi.calculate(runId);
          addNotification({
            type: 'success',
            title: t('hrm.hrm_payroll_page.completed'),
            message: t('hrm.hrm_payroll_page.completed'),
          });
          queryClient.invalidateQueries({
            queryKey: QUERY_KEYS.AD_HOC.HRM_PAYROLL_BASE,
            exact: false,
            refetchType: 'active',
          });
          queryClient.invalidateQueries({ queryKey: [...QUERY_KEYS.HRM.PAYROLL, 'summary'] });
        } catch (error) {
          addNotification({
            type: 'error',
            title: t('hrm.hrm_payroll_page.fail'),
            message: extractErrorMessage(error, t('hrm.hrm_payroll_page.fail')),
          });
        }
      },
    }),
    [addNotification, queryClient, t]
  );

  const payMutation = useMemo(
    () => ({
      mutate: async (runId: string) => {
        try {
          await payrollApi.pay(runId);
          addNotification({
            type: 'success',
            title: t('hrm.hrm_payroll_page.completed_1'),
            message: t('hrm.hrm_payroll_page.completed_1'),
          });
          queryClient.invalidateQueries({
            queryKey: QUERY_KEYS.AD_HOC.HRM_PAYROLL_BASE,
            exact: false,
            refetchType: 'active',
          });
          queryClient.invalidateQueries({ queryKey: [...QUERY_KEYS.HRM.PAYROLL, 'summary'] });
        } catch (error) {
          addNotification({
            type: 'error',
            title: t('hrm.hrm_payroll_page.fail_1'),
            message: extractErrorMessage(error, t('hrm.hrm_payroll_page.fail_1')),
          });
        }
      },
    }),
    [addNotification, queryClient, t]
  );

  const payrollAdapter: CrudApiAdapter<PayrollRun> = {
    list: async (params) => {
      const res = await payrollApi.list(params as unknown as Parameters<typeof payrollApi.list>[0]);
      if (res.success && res.data) {
        return { data: res.data.items, total: res.data.total };
      }
      return { data: [], total: 0 };
    },
    create: async (data) => {
      const res = await payrollApi.create(data as { pay_period: string });
      if (res.success && res.data) {
        addNotification({
          title: t('hrm.hrm_payroll_page.k1'),
          message: t('hrm.hrm_payroll_page.k0'),
          type: 'success',
        });
        return res.data;
      }
      throw new Error(res.message || t('hrm.hrm_payroll_page.k2'));
    },
    update: async (id, data) => {
      const res = await (
        payrollApi as unknown as {
          update: (
            id: string,
            data: unknown
          ) => Promise<{ success?: boolean; data?: PayrollRun; message?: string }>;
        }
      ).update(id, data);
      if (res.success && res.data) {
        addNotification({
          title: t('hrm.hrm_payroll_page.k4'),
          message: t('hrm.hrm_payroll_page.k3'),
          type: 'success',
        });
        return res.data;
      }
      throw new Error(res.message || t('hrm.hrm_payroll_page.k5'));
    },
    delete: async (id) => {
      const res = await payrollApi.delete(id);
      if (res.success) {
        addNotification({
          title: t('hrm.hrm_payroll_page.k7'),
          message: t('hrm.hrm_payroll_page.k6'),
          type: 'success',
        });
      } else {
        throw new Error(res.message || t('hrm.hrm_payroll_page.k8'));
      }
    },
  };

  const salaryAdjustmentAdapter: CrudApiAdapter<SalaryAdjustment> = {
    list: async (params) => {
      const res = await salaryAdjustmentApi.list(
        params as unknown as Parameters<typeof salaryAdjustmentApi.list>[0]
      );
      if (res.success && res.data) {
        return { data: res.data.items, total: res.data.total };
      }
      return { data: [], total: 0 };
    },
    create: async (data) => {
      const res = await salaryAdjustmentApi.create(data as Partial<SalaryAdjustment>);
      if (res.success && res.data) {
        addNotification({
          title: t('hrm.hrm_payroll_page.k10'),
          message: t('hrm.hrm_payroll_page.k9'),
          type: 'success',
        });
        return res.data;
      }
      throw new Error(res.message || t('hrm.hrm_payroll_page.k11'));
    },
    update: async (id, data) => {
      const res = await salaryAdjustmentApi.update(id, data as Partial<SalaryAdjustment>);
      if (res.success && res.data) {
        addNotification({
          title: t('hrm.hrm_payroll_page.k13'),
          message: t('hrm.hrm_payroll_page.k12'),
          type: 'success',
        });
        return res.data;
      }
      throw new Error(res.message || t('hrm.hrm_payroll_page.k14'));
    },
    delete: async (id) => {
      const res = await salaryAdjustmentApi.delete(id);
      if (res.success) {
        addNotification({
          title: t('hrm.hrm_payroll_page.k16'),
          message: t('hrm.hrm_payroll_page.k15'),
          type: 'success',
        });
      } else {
        throw new Error(res.message || t('hrm.hrm_payroll_page.k17'));
      }
    },
  };

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'calculate',
        label: i18n.t('hrm.hrm_payroll_page.calculate_salary'),
        icon: <Calculator size={16} />,
        color: 'success',
        show: (row: Record<string, unknown>) => row.status === 'draft',
        onClick: (row: Record<string, unknown>) => calculateMutation.mutate(row.id as string),
      },
      {
        key: 'pay',
        label: i18n.t('hrm.hrm_payroll_page.execute_disbursement'),
        icon: <CreditCard size={16} />,
        color: 'success',
        show: (row: Record<string, unknown>) => row.status === 'calculated',
        onClick: (row: Record<string, unknown>) => payMutation.mutate(row.id as string),
      },
    ],
    [calculateMutation, payMutation]
  );

  const formatCurrency = (amount: number) => {
    return `¥${amount.toLocaleString()}`;
  };

  const renderHeaderContent = () => {
    // 取不到统计就显示 "-"，不编造 0 或用比例反推
    const totalAmount = summary ? Number(summary.total_amount || 0) : null;
    const totalEmployees = summary ? summary.total_employees : null;
    const avgSalary = totalAmount !== null && totalEmployees ? totalAmount / totalEmployees : null;
    const currency = (v: number | null) => (v === null ? '-' : formatCurrency(v));
    const count = (v: number | null | undefined) => (v === null || v === undefined ? '-' : v);

    const statCards = [
      {
        title: t('hrm.hrm_payroll_page.payment_headcount'),
        value: count(totalEmployees),
        unit: t('hrm.hrm_payroll_page.people_unit'),
        icon: <Users sx={{ width: 20, height: 20 }} />,
        color: 'primary' as const,
      },
      {
        title: t('hrm.hrm_payroll_page.salary_total'),
        value: currency(totalAmount),
        icon: <DollarSign sx={{ width: 20, height: 20 }} />,
        color: 'success' as const,
      },
      {
        title: t('hrm.hrm_payroll_page.avg_wage'),
        value: currency(avgSalary),
        icon: <Receipt sx={{ width: 20, height: 20 }} />,
        color: 'secondary' as const,
      },
      {
        title: t('hrm.hrm_payroll_page.total_runs'),
        value: count(summary?.total_runs),
        icon: <FileText sx={{ width: 20, height: 20 }} />,
        color: 'info' as const,
      },
      {
        title: t('hrm.hrm_payroll_page.pending_calc_batches'),
        value: count(summary?.draft),
        icon: <Clock sx={{ width: 20, height: 20 }} />,
        color: 'warning' as const,
      },
      {
        title: t('hrm.hrm_payroll_page.distributed_batch'),
        value: count(summary?.paid),
        icon: <CheckCircle sx={{ width: 20, height: 20 }} />,
        color: 'success' as const,
      },
    ];

    const payrollStatusData = [
      {
        name: t('hrm.hrm_payroll_page.pending_calculation'),
        value: summary?.draft ?? 0,
        color: 'warning.700',
      },
      {
        name: t('hrm.hrm_payroll_page.calculated'),
        value: summary?.calculated ?? 0,
        color: 'primary.main',
      },
      {
        name: t('hrm.hrm_payroll_page.distributed'),
        value: summary?.paid ?? 0,
        color: 'success.700',
      },
    ];

    return (
      <Box>
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: {
              xs: '1fr',
              sm: 'repeat(2, 1fr)',
              md: 'repeat(4, 1fr)',
            },
            gap: 2,
            mb: 3,
          }}
        >
          {statCards.slice(0, 4).map((stat, index) => (
            <StatCard
              key={index}
              title={stat.title}
              value={stat.value}
              unit={stat.unit}
              icon={stat.icon}
              color={stat.color}
            />
          ))}
        </Box>

        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: {
              xs: '1fr',
              sm: 'repeat(3, 1fr)',
            },
            gap: 2,
            mb: 3,
          }}
        >
          {statCards.slice(4).map((stat, index) => (
            <StatCard
              key={index}
              title={stat.title}
              value={stat.value}
              unit={stat.unit}
              icon={stat.icon}
              color={stat.color}
            />
          ))}
        </Box>

        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', lg: 'repeat(2, 1fr)' },
            gap: 3,
            mb: 3,
          }}
        >
          <Box
            sx={{
              bgcolor: 'background.paper',
              borderRadius: 'var(--radius-lg, 12px)',
              boxShadow: 'var(--elevation-card-flat)',
              p: 3,
            }}
          >
            <Typography
              variant='h6'
              sx={{ mb: 2, color: 'grey.900' }}
            >
              {t('hrm.hrm_payroll_page.e1')}
            </Typography>
            <StatsChart
              type='pie'
              data={[]}
              height={250}
            />
          </Box>
          <Box
            sx={{
              bgcolor: 'background.paper',
              borderRadius: 'var(--radius-lg, 12px)',
              boxShadow: 'var(--elevation-card-flat)',
              p: 3,
            }}
          >
            <Typography
              variant='h6'
              sx={{ mb: 2, color: 'grey.900' }}
            >
              {t('hrm.hrm_payroll_page.e2')}
            </Typography>
            <StatsChart
              type='pie'
              data={payrollStatusData}
              height={250}
            />
          </Box>
        </Box>
      </Box>
    );
  };

  const adjustmentsContent = (
    <CrudPage
      schema={salaryAdjustmentSchema}
      apiAdapter={salaryAdjustmentAdapter}
      customRowActions={[
        {
          key: 'approve',
          label: t('hrm.hrm_payroll_page.k18'),
          icon: <CheckCircle size={16} />,
          color: 'success',
          show: (row) => row.status === 'pending',
          onClick: async (row) => {
            try {
              await salaryAdjustmentApi.approve(row.id as string);
              addNotification({
                title: t('hrm.hrm_payroll_page.k20'),
                message: t('hrm.hrm_payroll_page.k19'),
                type: 'success',
              });
              queryClient.invalidateQueries({
                queryKey: QUERY_KEYS.AD_HOC.HRM_SALARY_ADJUSTMENTS_BASE,
                exact: false,
                refetchType: 'active',
              });
            } catch {
              addNotification({
                title: t('hrm.hrm_payroll_page.k22'),
                message: t('hrm.hrm_payroll_page.k21'),
                type: 'error',
              });
            }
          },
        },
      ]}
      headerContent={
        <Box sx={{ display: 'flex', gap: 2, mb: 2 }}>
          <Button
            variant='outlined'
            startIcon={<Download size={16} />}
            sx={{
              display: 'flex',
              alignItems: 'center',
              px: 2,
              py: 1,
              borderRadius: 'var(--radius-lg, 12px)',
            }}
          >
            {t('hrm.hrm_attendance_page.e1')}
          </Button>
        </Box>
      }
    />
  );

  const calculatorContent = (
    <Box
      sx={{
        bgcolor: 'background.paper',
        borderRadius: 'var(--radius-lg, 12px)',
        boxShadow: 'var(--elevation-card-flat)',
        p: 3,
      }}
    >
      <Typography
        variant='h6'
        sx={{ mb: 3, color: 'grey.900' }}
      >
        {t('hrm.hrm_payroll_page.e4')}
      </Typography>
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: {
            xs: 'repeat(1, 1fr)',
            md: 'repeat(2, 1fr)',
          },
          gap: 3,
        }}
      >
        <Box>
          <Typography
            variant='body2'
            sx={{ mb: 1, fontWeight: 500, color: 'grey.700' }}
          >
            {t('hrm.hrm_payroll_page.e1')}
          </Typography>
          <InputBase
            type='number'
            placeholder={t('hrm.hrm_payroll_page.please_input')}
            sx={{
              width: '100%',
              px: 2,
              py: 1,
              border: 1,
              borderColor: 'grey.300',
              borderRadius: 'var(--radius-lg, 12px)',
            }}
          />
        </Box>
        <Box>
          <Typography
            variant='body2'
            sx={{ mb: 1, fontWeight: 500, color: 'grey.700' }}
          >
            {t('hrm.hrm_payroll_page.e2')}
          </Typography>
          <InputBase
            type='number'
            placeholder={t('hrm.hrm_payroll_page.please_input_1')}
            sx={{
              width: '100%',
              px: 2,
              py: 1,
              border: 1,
              borderColor: 'grey.300',
              borderRadius: 'var(--radius-lg, 12px)',
            }}
          />
        </Box>
        <Box>
          <Typography
            variant='body2'
            sx={{ mb: 1, fontWeight: 500, color: 'grey.700' }}
          >
            {t('hrm.hrm_payroll_page.e3')}
          </Typography>
          <InputBase
            type='number'
            placeholder={t('hrm.hrm_payroll_page.please_input_2')}
            sx={{
              width: '100%',
              px: 2,
              py: 1,
              border: 1,
              borderColor: 'grey.300',
              borderRadius: 'var(--radius-lg, 12px)',
            }}
          />
        </Box>
        <Box sx={{ display: 'flex', alignItems: 'flex-end' }}>
          <Button
            variant='contained'
            sx={{
              width: '100%',
              px: 3,
              py: 1,
              borderRadius: 'var(--radius-lg, 12px)',
              '&:hover': { bgcolor: 'primary.dark' },
            }}
          >
            {t('hrm.hrm_payroll_page.e5')}
          </Button>
        </Box>
      </Box>
    </Box>
  );

  return (
    <PageContainer
      padding={false}
      maxWidth={false}
      title={t('hrm.hrm_payroll_page.k23')}
      subtitle={t('hrm.hrm_payroll_page.k24')}
      autoTitle
      autoBreadcrumbs
      headerProps={{
        pageIcon: <BadgeDollarSign className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.success.main}, ${theme.palette.success.dark})`,
      }}
    >
      <CrudPage
        schema={payrollSchema}
        apiAdapter={payrollAdapter}
        headerContent={renderHeaderContent}
        customRowActions={customRowActions}
        tabs={[
          {
            id: 'payroll',
            label: t('hrm.hrm_payroll_page.payroll_management'),
            icon: <FileText sx={{ width: 20, height: 20 }} />,
            content: null,
          },
          {
            id: 'adjustments',
            label: t('hrm.hrm_payroll_page.promotion_adjust'),
            icon: <TrendingUp sx={{ width: 20, height: 20 }} />,
            content: adjustmentsContent,
          },
          {
            id: 'calculator',
            label: t('hrm.hrm_payroll_page.k25'),
            icon: <Calculator sx={{ width: 20, height: 20 }} />,
            content: calculatorContent,
          },
        ]}
        defaultTab='payroll'
      />
    </PageContainer>
  );
};

export default HrmPayrollPage;
