import React, { useState, useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import {
  TrendingUp,
  TrendingDown,
  DollarSign,
  PieChart,
  Calendar,
  Building2,
  Clock,
  FileText,
  Wallet,
  Activity,
  Download,
} from 'lucide-react';
import { reportApi } from '@/api/finance';
import {
  Box,
  Button,
  FormControl,
  InputLabel,
  Select,
  MenuItem,
  Alert,
  useTheme,
} from '@mui/material';
import { StatsPageTemplate } from '@/components/templates/StatsPageTemplate';
import type { ChartConfig, DataTable, TableColumn } from '@/components/templates/StatsPageTemplate';
import { PageContainer } from '@/components/common';
import { formatMoney } from '@/utils/format';
import { parseMoney } from '@/utils/money';

import { useTranslation } from 'react-i18next';

/** 期间 YYYY-MM → 去年同月；解析不出就不查（后端按 period 字符串直查，不做格式猜测）。 */
const previousYearPeriod = (period: string): string | null => {
  const match = /^(\d{4})-(0[1-9]|1[0-2])$/.exec(period);
  if (!match) return null;
  return `${Number(match[1]) - 1}-${match[2]}`;
};

const FinanceReportsPage: React.FC = () => {
  const { t } = useTranslation();
  const theme = useTheme();

  const [period, setPeriod] = useState<string>('');
  const [activeTab, setActiveTab] = useState('overview');

  const reportsQuery = useQuery({
    queryKey: [...QUERY_KEYS.FINANCE.FINANCIAL_REPORT, { period }],
    queryFn: async () => {
      const previousYear = previousYearPeriod(period);
      const [overview, projects, trends, departments, yearOverYear] = await Promise.all([
        reportApi.getBusinessOverview(period ? { period } : undefined),
        reportApi.getProjectSummary(),
        reportApi.getMonthlyTrend(),
        reportApi.getDepartmentSummary(),
        previousYear
          ? reportApi.getReportYearOverYear({
              current_period: period,
              previous_year_period: previousYear,
            })
          : Promise.resolve(null),
      ]);

      return {
        businessOverview: overview.success && overview.data ? overview.data : null,
        projectSummaries: projects.success && projects.data ? projects.data : [],
        monthlyTrends: trends.success && trends.data ? trends.data : [],
        departmentSummaries: departments.success && departments.data ? departments.data : [],
        yearOverYear:
          yearOverYear && yearOverYear.success && yearOverYear.data ? yearOverYear.data : null,
      };
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const businessOverview = reportsQuery.data?.businessOverview ?? null;
  const projectSummaries = useMemo(
    () =>
      Array.isArray(reportsQuery.data?.projectSummaries) ? reportsQuery.data.projectSummaries : [],
    [reportsQuery]
  );
  const monthlyTrends = useMemo(
    () => (Array.isArray(reportsQuery.data?.monthlyTrends) ? reportsQuery.data.monthlyTrends : []),
    [reportsQuery]
  );
  const departmentSummaries = useMemo(
    () =>
      Array.isArray(reportsQuery.data?.departmentSummaries)
        ? reportsQuery.data.departmentSummaries
        : [],
    [reportsQuery]
  );
  const loading = reportsQuery.isLoading;
  const yearOverYear = reportsQuery.data?.yearOverYear ?? null;
  const error = reportsQuery.error ? t('finance.finance_reports_page.fail') : null;

  const statCards = useMemo(() => {
    if (!businessOverview) return [];

    return [
      {
        id: 'total-assets',
        title: t('finance.finance_reports_page.stat_total_assets'),
        value: formatMoney(businessOverview.total_assets),
        icon: <DollarSign sx={{ width: 24, height: 24 }} />,
        gradient: [theme.palette.primary.dark, theme.palette.primary[800]] as [string, string],
      },
      {
        id: 'total-liabilities',
        title: t('finance.finance_reports_page.stat_total_liabilities'),
        value: formatMoney(businessOverview.total_liabilities),
        icon: <TrendingDown sx={{ width: 24, height: 24 }} />,
        gradient: [theme.palette.warning.main, theme.palette.warning.dark] as [string, string],
      },
      {
        id: 'total-revenue',
        title: t('finance.finance_reports_page.stat_total_revenue'),
        value: formatMoney(businessOverview.total_revenue),
        icon: <TrendingUp sx={{ width: 24, height: 24 }} />,
        gradient: [theme.palette.success.main, theme.palette.success.dark] as [string, string],
      },
      {
        id: 'net-profit',
        title: t('finance.finance_reports_page.stat_net_profit'),
        value: formatMoney(businessOverview.net_profit),
        icon: <Wallet sx={{ width: 24, height: 24 }} />,
        gradient:
          parseMoney(businessOverview.net_profit) >= 0
            ? ([theme.palette.success.main, theme.palette.success.dark] as [string, string])
            : ([theme.palette.error.main, theme.palette.error[700]] as [string, string]),
      },
    ];
  }, [businessOverview, t]);

  const charts = useMemo<ChartConfig[]>(() => {
    const items: ChartConfig[] = [];

    if (monthlyTrends.length) {
      items.push({
        id: 'monthly-trend',
        title: t('finance.finance_reports_page.chart_monthly_trend'),
        type: 'line',
        dataKey: 'value',
        nameKey: 'name',
        data: monthlyTrends.flatMap((m) => [
          { name: m.month, value: Number(m.revenue ?? 0), type: 'revenue' },
          { name: m.month, value: Number(m.expenses ?? 0), type: 'expenses' },
          { name: m.month, value: Number(m.profit ?? 0), type: 'profit' },
        ]),
        height: 280,
      });
    }

    if (yearOverYear) {
      items.push({
        id: 'year-over-year',
        title: t('finance.finance_reports_page.chart_year_over_year', { period }),
        type: 'bar',
        dataKey: 'value',
        nameKey: 'name',
        data: [
          {
            name: t('finance.finance_reports_page.series_current_period'),
            value: Number(yearOverYear.current.net ?? 0),
          },
          {
            name: t('finance.finance_reports_page.series_last_year_period'),
            value: Number(yearOverYear.previous_year.net ?? 0),
          },
        ],
        height: 280,
      });
    }

    return items;
  }, [monthlyTrends, yearOverYear, period, t]);

  const tables = useMemo<DataTable[]>(() => {
    if (activeTab === 'overview') {
      return [];
    }

    if (activeTab === 'projects') {
      const columns: TableColumn[] = [
        {
          id: 'project_name',
          label: t('finance.finance_reports_page.name'),
          field: 'project_name',
        },
        {
          id: 'contract_amount',
          label: t('finance.finance_reports_page.amount'),
          field: 'contract_amount',
          align: 'right',
        },
        {
          id: 'received_amount',
          label: t('finance.finance_reports_page.col_received_amount'),
          field: 'received_amount',
          align: 'right',
        },
        {
          id: 'payable_amount',
          label: t('finance.finance_reports_page.amount_1'),
          field: 'payable_amount',
          align: 'right',
        },
        {
          id: 'paid_amount',
          label: t('finance.finance_reports_page.col_paid_amount'),
          field: 'paid_amount',
          align: 'right',
        },
        {
          id: 'profit',
          label: t('finance.finance_reports_page.col_profit'),
          field: 'profit',
          align: 'right',
        },
        {
          id: 'margin',
          label: t('finance.finance_reports_page.col_margin'),
          field: 'margin',
          align: 'center',
        },
        {
          id: 'status',
          label: t('finance.finance_reports_page.status'),
          field: 'status',
          align: 'center',
        },
      ];

      return [
        {
          id: 'project-table',
          title: t('finance.finance_reports_page.table_project_summary'),
          columns,
          data: (projectSummaries || []).map((p) => ({
            project_name: p.project_name || '-',
            contract_amount: formatMoney(p.contract_amount),
            received_amount: formatMoney(p.received_amount),
            payable_amount: formatMoney(p.payable_amount),
            paid_amount: formatMoney(p.paid_amount),
            profit: formatMoney(p.profit),
            margin: (p.margin || 0).toFixed(2),
            status: p.status,
          })),
          loading,
        },
      ];
    }

    if (activeTab === 'departments') {
      const columns: TableColumn[] = [
        {
          id: 'department_name',
          label: t('finance.finance_reports_page.name_1'),
          field: 'department_name',
        },
        {
          id: 'total_expenses',
          label: t('finance.finance_reports_page.col_total_expenses'),
          field: 'total_expenses',
          align: 'right',
        },
        {
          id: 'budget_amount',
          label: t('finance.finance_reports_page.amount_2'),
          field: 'budget_amount',
          align: 'right',
        },
        {
          id: 'expense_count',
          label: t('finance.finance_reports_page.col_expense_count'),
          field: 'expense_count',
          align: 'center',
        },
        {
          id: 'budget_usage',
          label: t('finance.finance_reports_page.col_budget_usage'),
          field: 'budget_usage',
          align: 'center',
        },
      ];

      return [
        {
          id: 'department-table',
          title: t('finance.finance_reports_page.table_department_expenses'),
          columns,
          data: departmentSummaries.map((d) => ({
            department_name: d.department_name,
            total_expenses: formatMoney(d.total_expenses),
            budget_amount: formatMoney(d.budget_amount),
            expense_count: d.expense_count,
            budget_usage: d.budget_usage.toFixed(2),
          })),
          loading,
        },
      ];
    }

    return [];
  }, [activeTab, projectSummaries, departmentSummaries, loading, t]);

  const tabs = [
    {
      label: t('finance.finance_reports_page.tab_overview'),
      value: 'overview',
      icon: <PieChart sx={{ width: 16, height: 16 }} />,
    },
    {
      label: t('finance.finance_reports_page.tab_projects'),
      value: 'projects',
      icon: <PieChart sx={{ width: 16, height: 16 }} />,
    },
    {
      label: t('finance.finance_reports_page.tab_departments'),
      value: 'departments',
      icon: <Building2 sx={{ width: 16, height: 16 }} />,
    },
    {
      label: t('finance.finance_reports_page.tab_aging'),
      value: 'aging',
      icon: <Clock sx={{ width: 16, height: 16 }} />,
    },
    {
      label: t('finance.finance_reports_page.tab_voucher_summary'),
      value: 'voucher',
      icon: <FileText sx={{ width: 16, height: 16 }} />,
    },
    {
      label: t('finance.finance_reports_page.tab_cashflow'),
      value: 'cashflow',
      icon: <Activity sx={{ width: 16, height: 16 }} />,
    },
    {
      label: t('finance.finance_reports_page.tab_expense'),
      value: 'expense',
      icon: <Wallet sx={{ width: 16, height: 16 }} />,
    },
    {
      label: t('finance.finance_reports_page.tab_profit'),
      value: 'profit',
      icon: <TrendingUp sx={{ width: 16, height: 16 }} />,
    },
  ];

  const customToolbar = (
    <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Calendar
          size={16}
          style={{ color: theme.palette.text.disabled }}
        />
        <FormControl
          size='small'
          sx={{ minWidth: 144 }}
        >
          <InputLabel>{t('finance.finance_reports_page.k0')}</InputLabel>
          <Select
            value={period}
            label={t('finance.finance_reports_page.label_period')}
            onChange={(e) => setPeriod(e.target.value)}
          >
            <MenuItem value=''>{t('finance.finance_reports_page.k1')}</MenuItem>
            <MenuItem value='2024-01'>{t('finance.finance_reports_page.e1')}</MenuItem>
            <MenuItem value='2024-02'>{t('finance.finance_reports_page.e2')}</MenuItem>
            <MenuItem value='2024-03'>{t('finance.finance_reports_page.e3')}</MenuItem>
            <MenuItem value='2024-04'>{t('finance.finance_reports_page.e4')}</MenuItem>
            <MenuItem value='2024-05'>{t('finance.finance_reports_page.e5')}</MenuItem>
            <MenuItem value='2024-06'>{t('finance.finance_reports_page.e6')}</MenuItem>
          </Select>
        </FormControl>
      </Box>
      <Button
        variant='outlined'
        size='small'
        startIcon={<Download size={16} />}
      >
        {t('finance.finance_asset_page.e5')}
      </Button>
    </Box>
  );

  return (
    <PageContainer maxWidth='xl'>
      <StatsPageTemplate
        title={t('finance.finance_reports_page.page_title')}
        subtitle={t('finance.finance_reports_page.page_subtitle')}
        statCards={statCards}
        statColumns={4}
        charts={charts}
        chartColumns={{ xs: 1, lg: 2 }}
        tables={tables}
        loading={loading}
        onRefresh={() => reportsQuery.refetch()}
        showExport={false}
        showRefresh={true}
        showTimeRange={false}
        showSearch={false}
        customToolbar={customToolbar}
        tabs={tabs}
        tabValue={activeTab}
        onTabChange={setActiveTab}
        statCardDirection='row'
      />

      {error && (
        <Box sx={{ p: 3 }}>
          <Alert severity='error'>{error}</Alert>
        </Box>
      )}
    </PageContainer>
  );
};

export default FinanceReportsPage;
