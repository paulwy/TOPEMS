import { designTokens } from '@topems/tokens';
import React, { useState } from 'react';
import styles from './BudgetManagementPage.module.css';
import { Box, Tabs, Tab, useTheme } from '@mui/material';
import { Wallet, Receipt, AlertTriangle, Clock, CheckCircle } from 'lucide-react';
import { PageContainer } from '@/components/common';
import { formatMoney } from '@/utils/format';
import CrudPage from '@/components/templates/CrudPage';
import { budgetSchema, expenseSchema } from '@/schemas/erp';
import { budgetApi, expenseApi } from '@/api/finance';
import type { Budget } from '@/api/finance';
import type { Expense } from '@/api/finance/expense';
import i18n from '@/i18n';

const budgetAdapter = {
  list: async (params?: { page?: number; pageSize?: number; search?: string; status?: string }) => {
    const response = await budgetApi.list({
      page: params?.page,
      page_size: params?.pageSize,
      search: params?.search,
      status: params?.status && params.status !== 'all' ? params.status : undefined,
    });
    if (response.success && response.data) {
      return {
        data: response.data.items || [],
        total: response.data.total || 0,
      };
    }
    return { data: [], total: 0 };
  },
  create: async (data: Partial<Budget>) => {
    const response = await budgetApi.create(data);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('erp.budget_management_page.k0'));
    }
    return response.data;
  },
  update: async (id: string, data: Partial<Budget>) => {
    const response = await budgetApi.update(id, data);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('erp.budget_management_page.k1'));
    }
    return response.data;
  },
  delete: async (id: string) => {
    const response = await budgetApi.delete(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('erp.budget_management_page.k2'));
    }
  },
};
const expenseAdapter = {
  list: async (params?: { page?: number; pageSize?: number; search?: string; status?: string }) => {
    const response = await expenseApi.list({
      page: params?.page,
      page_size: params?.pageSize,
      search: params?.search,
      status: params?.status && params.status !== 'all' ? params.status : undefined,
    });
    if (response.success && response.data) {
      return {
        data: response.data.items || [],
        total: response.data.total || 0,
      };
    }
    return { data: [], total: 0 };
  },
  create: async (data: Partial<Expense>) => {
    const response = await expenseApi.create(data);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('erp.budget_management_page.k3'));
    }
    return response.data;
  },
  update: async (id: string, data: Partial<Expense>) => {
    const response = await expenseApi.update(id, data);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('erp.budget_management_page.k4'));
    }
    return response.data;
  },
  delete: async (id: string) => {
    const response = await expenseApi.delete(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('erp.budget_management_page.k5'));
    }
  },
};
const StatCard: React.FC<{
  label: string;
  value: number | string;
  icon: React.ReactNode;
  bgColor?: string;
  iconColor?: string;
}> = ({ label, value, icon, bgColor, iconColor }) => (
  <Box
    sx={{
      // 浅色实心底 + 灰字在暗色里只有 1.0:1，改中性底 + 语义左边框
      p: 2,
      bgcolor: 'var(--surface-2)',
      borderLeft: '3px solid',
      borderColor: bgColor || 'secondary.main',
      borderRadius: 'var(--radius-lg, 12px)',
    }}
  >
    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
      <Box sx={{ display: 'flex', color: iconColor || 'secondary.700' }}>{icon}</Box>
      <Box
        component='span'
        sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
      >
        {label}
      </Box>
    </Box>
    <Box
      sx={{
        fontWeight: 700,
        fontSize: designTokens.typography.fontSize['2xl'],
        color: 'var(--text-primary)',
      }}
    >
      {value}
    </Box>
  </Box>
);
const BudgetManagementPage: React.FC = () => {
  const theme = useTheme();
  const [activeTab, setActiveTab] = useState(0);
  const budgetHeaderContent = (rows: Record<string, unknown>[], total: number) => {
    const budgets = rows as unknown as Budget[];
    // 后端金额字段返回 JSON 字符串（如 "88888.00"），须显式转 number 再汇总，
    // 否则字符串拼接后 .toFixed 崩溃整页
    const totalAmount = budgets.reduce((sum, item) => sum + Number(item.total_budget || 0), 0);
    const spentAmount = budgets.reduce((sum, item) => sum + Number(item.used_amount || 0), 0);
    const exceededCount = budgets.filter(
      (b) => Number(b.used_amount || 0) > Number(b.total_budget || 0)
    ).length;
    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        <StatCard
          label={i18n.t('erp.budget_management_page.k6')}
          value={total}
          icon={<Wallet size={18} />}
          bgColor={theme.palette.secondary[100]}
          iconColor='secondary.700'
        />
        <StatCard
          label={i18n.t('erp.budget_management_page.k7')}
          value={formatMoney(totalAmount)}
          icon={<Wallet size={18} />}
          bgColor='success.50'
          iconColor='success.700'
        />
        <StatCard
          label={i18n.t('erp.budget_management_page.k8')}
          value={formatMoney(spentAmount)}
          icon={<Receipt size={18} />}
          bgColor='warning.light'
          iconColor='warning.700'
        />
        <StatCard
          label={i18n.t('erp.budget_management_page.k9')}
          value={exceededCount}
          icon={<AlertTriangle size={18} />}
          bgColor='error.50'
          iconColor='error.dark'
        />
      </Box>
    );
  };
  const expenseHeaderContent = (rows: Record<string, unknown>[], total: number) => {
    const expenses = rows as unknown as Expense[];
    // 同 budget：amount 为 JSON 字符串，须显式转 number
    const totalAmount = expenses.reduce((sum, item) => sum + Number(item.amount || 0), 0);
    const pendingCount = expenses.filter((e) => e.status === 'pending').length;
    const completedCount = expenses.filter((e) => e.status === 'completed').length;
    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        <StatCard
          label={i18n.t('erp.budget_management_page.k10')}
          value={total}
          icon={<Receipt size={18} />}
          bgColor={theme.palette.secondary[100]}
          iconColor='secondary.700'
        />
        <StatCard
          label={i18n.t('erp.budget_management_page.k11')}
          value={formatMoney(totalAmount)}
          icon={<Receipt size={18} />}
          bgColor='success.50'
          iconColor='success.700'
        />
        <StatCard
          label={i18n.t('erp.budget_management_page.k12')}
          value={pendingCount}
          icon={<Clock size={18} />}
          bgColor='warning.light'
          iconColor='warning.700'
        />
        <StatCard
          label={i18n.t('erp.budget_management_page.k13')}
          value={completedCount}
          icon={<CheckCircle size={18} />}
          bgColor='error.50'
          iconColor='error.dark'
        />
      </Box>
    );
  };
  return (
    <PageContainer
      autoTitle
      autoBreadcrumbs
      headerProps={{
        pageIcon:
          activeTab === 0 ? <Wallet className={styles.il1} /> : <Receipt className={styles.il2} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.primary.main} 0%, ${theme.palette.primary.dark} 100%)`,
      }}
    >
      <Tabs
        value={activeTab}
        onChange={(_, v) => setActiveTab(v)}
        sx={{ mb: 3 }}
      >
        <Tab
          label={i18n.t('erp.budget_management_page.k14')}
          icon={<Wallet size={16} />}
        />
        <Tab
          label={i18n.t('erp.budget_management_page.k15')}
          icon={<Receipt size={16} />}
        />
      </Tabs>
      {activeTab === 0 && (
        <CrudPage
          schema={budgetSchema}
          apiAdapter={budgetAdapter}
          headerContent={budgetHeaderContent}
        />
      )}
      {activeTab === 1 && (
        <CrudPage
          schema={expenseSchema}
          apiAdapter={expenseAdapter}
          headerContent={expenseHeaderContent}
        />
      )}
    </PageContainer>
  );
};
export default BudgetManagementPage;
