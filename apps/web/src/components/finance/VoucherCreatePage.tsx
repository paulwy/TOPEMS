import { designTokens } from '@topems/tokens';
import { FINANCE_PATHS } from '@/module-configs/finance/config';
import {
  Card,
  CardContent,
  TextField,
  Typography,
  Box,
  IconButton,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Paper,
  Autocomplete,
  Chip,
  Alert,
  Button,
} from '@mui/material';
import React, { useState, useEffect, useCallback } from 'react';
import { useNavigate } from 'react-router-dom';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import { Plus, Trash2, Calculator, AlertCircle } from 'lucide-react';
import { FormPageTemplate } from '@/components/templates';
import { PageContainer } from '@/components/common';
import { formatMoney } from '@/utils/format';
import { voucherApi } from '@/api/finance/voucher';
import { accountApi } from '@/api/finance/account';
import { auxAccountApi } from '@/api/finance/auxAccount';
import type { Account } from '@/types/finance';
import type { VoucherItemRequest, AuxAccount, CashFlowItem } from '@/api/finance';
import { initCashAccountPrefixes, isCashAccount } from '@/utils/finance/cashFlow';
import { localizedName } from '@/utils/i18n';
import { useNotificationStore } from '@/store';

import { useTranslation } from 'react-i18next';

const VoucherCreatePage: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();

  const [submitting, setSubmitting] = useState(false);

  // 现金类科目前缀以科目映射配置为准，进页面拉一次（失败沿用默认兜底）
  useEffect(() => {
    void initCashAccountPrefixes();
  }, []);

  const [formData, setFormData] = useState({
    voucher_number: '',
    voucher_date: '',
    period: '',
    attachment_count: 0,
    summary: '',
  });

  const [voucherItems, setVoucherItems] = useState<VoucherItemRequest[]>([]);

  const subjectsQuery = useQuery<Account[]>({
    queryKey: QUERY_KEYS.FINANCE.ACCOUNTS,
    queryFn: async () => {
      // 凭证科目必须读 finance.core_finance_accounts（与后端凭证校验同源），
      // 不能读 finance.accounting_subjects：两表并行存在，后者无新租户播种。
      const result = await accountApi.list({ page_size: 1000, status: 'active' });
      if (result.success && result.data) {
        // 后端 /accounts 当前返回裸数组，accountApi 也兼容 {items} 信封，两种都收。
        const data = result.data as unknown as Account[] | { items?: Account[] };
        if (Array.isArray(data)) return data;
        return data.items || [];
      }
      return [];
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const subjects = subjectsQuery.data || [];

  const bootstrapMutation = useMutation({
    mutationFn: () => accountApi.bootstrap(),
    onSuccess: async (result) => {
      if (!result.success) {
        addNotification({
          type: 'error',
          title: t('finance.voucher_create_page.bootstrap_error_title'),
          message: result.message || t('finance.voucher_create_page.bootstrap_error_fallback'),
        });
        return;
      }
      await subjectsQuery.refetch();
      addNotification({
        type: 'success',
        title: t('finance.voucher_create_page.bootstrap_success_title'),
        message: t('finance.voucher_create_page.bootstrap_success_message', {
          count: result.data?.backfilled_tenants ?? 0,
        }),
      });
    },
    onError: (error: Error) => {
      addNotification({
        type: 'error',
        title: t('finance.voucher_create_page.bootstrap_error_title'),
        message: error.message,
      });
    },
  });

  // 辅助核算类型选项（对应后端 aux_type 枚举）
  const auxTypes: { value: string; label: string }[] = [
    { value: 'customer', label: t('finance.voucher_create_page.aux_customer') },
    { value: 'supplier', label: t('finance.voucher_create_page.aux_supplier') },
    { value: 'project', label: t('finance.voucher_create_page.aux_project') },
    { value: 'department', label: t('finance.voucher_create_page.aux_department') },
    { value: 'employee', label: t('finance.voucher_create_page.aux_employee') },
  ];

  const cashFlowOptions: { value: CashFlowItem; label: string }[] = [
    { value: 'operating', label: t('finance.voucher_create_page.cash_flow_operating') },
    { value: 'investing', label: t('finance.voucher_create_page.cash_flow_investing') },
    { value: 'financing', label: t('finance.voucher_create_page.cash_flow_financing') },
  ];

  const auxAccountsQuery = useQuery<AuxAccount[]>({
    queryKey: QUERY_KEYS.FINANCE.AUX_ACCOUNTS,
    queryFn: async () => {
      // 后端 /aux-accounts 要求 aux_type 必填，按 5 种类型并行查询后合并
      const typeList = ['customer', 'supplier', 'project', 'department', 'employee'];
      const results = await Promise.all(typeList.map((t) => auxAccountApi.list({ aux_type: t })));
      const all: AuxAccount[] = [];
      for (const r of results) {
        if (r.success && r.data) {
          const d = r.data as { items?: AuxAccount[]; data?: AuxAccount[] } | AuxAccount[];
          if (Array.isArray(d)) all.push(...d);
          else all.push(...(d.items || d.data || []));
        }
      }
      return all;
    },
    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const auxAccounts = auxAccountsQuery.data || [];

  const addVoucherItem = useCallback(() => {
    setVoucherItems((prev) => {
      const newItem: VoucherItemRequest = {
        line_number: prev.length + 1,
        subject_code: '',
        subject_name: '',
        summary: '',
        debit_amount: 0,
        credit_amount: 0,
        aux_type: '',
        aux_id: '',
        cash_flow_item: '',
      };
      return [...prev, newItem];
    });
  }, []);

  const initializeForm = useCallback(() => {
    const today = new Date();
    const period = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}`;
    setFormData((prev) => ({
      ...prev,
      period,
    }));

    // 添加两行空白的凭证明细
    addVoucherItem();
    addVoucherItem();
  }, [addVoucherItem]);

  useEffect(() => {
    initializeForm();
  }, [initializeForm]);

  const handleFieldChange = (
    field: keyof typeof formData,
    value: (typeof formData)[keyof typeof formData]
  ) => {
    setFormData((prev) => ({
      ...prev,
      [field]: value,
    }));
  };

  const updateVoucherItem = (
    index: number,
    field: keyof VoucherItemRequest,
    value: VoucherItemRequest[keyof VoucherItemRequest]
  ) => {
    const items = [...voucherItems];

    if (field === 'subject_code') {
      const subject = subjects.find((s) => s.code === value);
      const code = String(value);
      items[index] = {
        ...items[index],
        subject_code: code,
        subject_name: subject?.name || '',
        // 换成非现金科目时清掉现金流量项目，避免把标记挂在无关科目上。
        cash_flow_item: isCashAccount(code) ? items[index].cash_flow_item : '',
      };
    } else if (field === 'aux_type') {
      // 切换核算类型时清空已选对象，防止类型不匹配
      items[index] = { ...items[index], aux_type: String(value), aux_id: '' };
    } else {
      items[index] = { ...items[index], [field]: value };
    }

    setVoucherItems(items);
  };

  const removeVoucherItem = (index: number) => {
    const items = voucherItems.filter((_, i) => i !== index);
    setVoucherItems(items.map((item, i) => ({ ...item, line_number: i + 1 })));
  };

  const validateForm = (): boolean => {
    if (!formData.voucher_number?.trim()) {
      addNotification({
        title: t('finance.voucher_create_page.error'),
        message: t('finance.voucher_create_page.please_input'),
        type: 'warning',
      });
      return false;
    }

    if (!formData.voucher_date) {
      addNotification({
        title: t('finance.voucher_create_page.error'),
        message: t('finance.voucher_create_page.please_input_1'),
        type: 'warning',
      });
      return false;
    }

    if (!formData.period?.trim()) {
      addNotification({
        title: t('finance.voucher_create_page.error'),
        message: t('finance.voucher_create_page.please_input_2'),
        type: 'warning',
      });
      return false;
    }

    if (voucherItems.length < 2) {
      addNotification({
        title: t('finance.voucher_create_page.error'),
        message: t('finance.voucher_create_page.error_min_two_items'),
        type: 'warning',
      });
      return false;
    }

    const totalDebit = voucherItems.reduce(
      (sum, item) => sum + (Number(item.debit_amount) || 0),
      0
    );
    const totalCredit = voucherItems.reduce(
      (sum, item) => sum + (Number(item.credit_amount) || 0),
      0
    );

    if (totalDebit !== totalCredit || totalDebit === 0) {
      addNotification({
        title: t('finance.voucher_create_page.error'),
        message: t('finance.voucher_create_page.amount'),
        type: 'error',
      });
      return false;
    }

    return true;
  };

  const createMutation = useMutation({
    mutationFn: async (data: Record<string, unknown>) => {
      const result = await voucherApi.create(data);
      if (!result.success) {
        throw new Error(result.message || t('finance.voucher_create_page.create'));
      }
      return result;
    },
    onSuccess: () => {
      setSubmitting(false);
      addNotification({
        title: t('finance.voucher_create_page.success'),
        message: t('finance.voucher_create_page.create_1'),
        type: 'success',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.FINANCE.VOUCHERS,
        exact: false,
        refetchType: 'active',
      });
      navigate(FINANCE_PATHS.vouchers);
    },
    onError: (err: Error) => {
      setSubmitting(false);
      addNotification({
        title: t('finance.voucher_create_page.error_1'),
        message: err.message || t('finance.voucher_create_page.create'),
        type: 'error',
      });
    },
  });

  const handleSubmit = () => {
    if (!validateForm()) return;
    setSubmitting(true);
    createMutation.mutate(
      {
        voucher_date: formData.voucher_date,
        voucher_type: 'general',
        description: formData.summary,
        lines: voucherItems
          .filter(
            (item) =>
              item.subject_code &&
              ((Number(item.debit_amount) || 0) > 0 || (Number(item.credit_amount) || 0) > 0)
          )
          .map((item) => ({
            account_code: item.subject_code,
            description: item.summary,
            debit: Number(item.debit_amount) || 0,
            credit: Number(item.credit_amount) || 0,
            ...(item.aux_type ? { aux_type: item.aux_type } : {}),
            ...(item.aux_id ? { aux_id: item.aux_id } : {}),
            ...(item.cash_flow_item ? { cash_flow_item: item.cash_flow_item } : {}),
          })),
      },
      {
        onSettled: () => setSubmitting(false),
      }
    );
  };

  const handleCancel = () => {
    navigate(FINANCE_PATHS.vouchers);
  };

  const totalDebit = voucherItems.reduce((sum, item) => sum + (Number(item.debit_amount) || 0), 0);
  const totalCredit = voucherItems.reduce(
    (sum, item) => sum + (Number(item.credit_amount) || 0),
    0
  );
  const isBalanced = totalDebit === totalCredit && totalDebit > 0;
  // 现金行没打现金流量项目标记时，后端会让整张合并现金流量表不可用；这里提前提示。
  const cashRowsMissingTag = voucherItems.filter(
    (item) =>
      isCashAccount(item.subject_code) &&
      ((Number(item.debit_amount) || 0) > 0 || (Number(item.credit_amount) || 0) > 0) &&
      !item.cash_flow_item
  ).length;

  const basicInfoSection = (
    <Card>
      <CardContent>
        <Typography
          variant='h6'
          sx={{ fontWeight: 600, mb: 3 }}
        >
          {t('finance.voucher_create_page.e1')}
        </Typography>
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', md: 'repeat(3, 1fr)' },
            gap: 3,
          }}
        >
          <TextField
            label={t('finance.voucher_create_page.field_voucher_number')}
            value={formData.voucher_number}
            onChange={(e) => handleFieldChange('voucher_number', e.target.value)}
            placeholder={t('finance.voucher_create_page.placeholder_voucher_number')}
            required
            fullWidth
            size='small'
          />
          <TextField
            label={t('finance.voucher_create_page.date')}
            type='date'
            value={formData.voucher_date}
            onChange={(e) => handleFieldChange('voucher_date', e.target.value)}
            required
            fullWidth
            size='small'
            slotProps={{ inputLabel: { shrink: true } } as const}
          />
          <TextField
            label={t('finance.voucher_create_page.field_period')}
            value={formData.period}
            onChange={(e) => handleFieldChange('period', e.target.value)}
            placeholder={t('finance.voucher_create_page.placeholder_select_period')}
            required
            fullWidth
            size='small'
            helperText={t('finance.voucher_create_page.helper_period_required')}
          />
          <TextField
            label={t('finance.voucher_create_page.quantity')}
            type='number'
            value={formData.attachment_count}
            onChange={(e) => {
              const val = parseInt(e.target.value);
              if (!isNaN(val) && val >= 0) {
                handleFieldChange('attachment_count', val);
              } else if (e.target.value === '') {
                handleFieldChange('attachment_count', 0);
              }
            }}
            fullWidth
            size='small'
          />
          <Box sx={{ gridColumn: 'span 2' }}>
            <TextField
              label={t('finance.voucher_create_page.field_summary')}
              value={formData.summary}
              onChange={(e) => handleFieldChange('summary', e.target.value)}
              placeholder={t('finance.voucher_create_page.placeholder_summary')}
              fullWidth
              size='small'
              multiline
              rows={1}
            />
          </Box>
        </Box>
      </CardContent>
    </Card>
  );

  const voucherItemsSection = (
    <Card>
      <CardContent>
        {subjects.length === 0 && !subjectsQuery.isLoading && (
          <Alert
            severity='warning'
            sx={{ mb: 2 }}
            action={
              <Button
                color='warning'
                size='small'
                variant='outlined'
                disabled={bootstrapMutation.isPending}
                onClick={() => bootstrapMutation.mutate()}
              >
                {bootstrapMutation.isPending
                  ? t('finance.voucher_create_page.bootstrap_pending')
                  : t('finance.voucher_create_page.bootstrap_action')}
              </Button>
            }
          >
            {t('finance.voucher_create_page.bootstrap_empty_hint')}
          </Alert>
        )}
        <Box
          sx={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            mb: 3,
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <Typography
              variant='h6'
              sx={{ fontWeight: 600 }}
            >
              {t('finance.finance_voucher_page_components_voucher_detail_modal.e8')}
            </Typography>
            {!isBalanced && totalDebit > 0 && (
              <Chip
                size='small'
                icon={<AlertCircle size={14} />}
                label={t('finance.voucher_create_page.chip_imbalanced')}
                color='warning'
                variant='outlined'
              />
            )}
          </Box>
          <Button
            variant='outlined'
            size='small'
            startIcon={<Plus size={16} />}
            onClick={addVoucherItem}
          >
            {t('finance.voucher_create_page.e3')}
          </Button>
        </Box>

        {cashRowsMissingTag > 0 && (
          <Alert
            severity='warning'
            sx={{ mb: 2 }}
          >
            {t('finance.voucher_create_page.cash_flow_missing')}
          </Alert>
        )}

        <TableContainer
          component={Paper}
          variant='outlined'
        >
          <Table>
            <TableHead>
              <TableRow sx={{ bgcolor: 'var(--surface-2)' }}>
                <TableCell sx={{ fontWeight: 600, width: 80 }}>
                  {t('finance.voucher_create_page.k0')}
                </TableCell>
                <TableCell sx={{ fontWeight: 600 }}>
                  {t('finance.voucher_create_page.k1')}
                </TableCell>
                <TableCell sx={{ fontWeight: 600 }}>
                  {t('finance.voucher_create_page.k2')}
                </TableCell>
                <TableCell sx={{ fontWeight: 600, width: 140 }}>
                  {t('finance.voucher_create_page.aux_type')}
                </TableCell>
                <TableCell sx={{ fontWeight: 600, width: 180 }}>
                  {t('finance.voucher_create_page.aux_object')}
                </TableCell>
                <TableCell sx={{ fontWeight: 600, width: 140 }}>
                  {t('finance.voucher_create_page.cash_flow_item')}
                </TableCell>
                <TableCell sx={{ fontWeight: 600, width: 180, textAlign: 'right' }}>
                  {t('finance.voucher_create_page.e4')}
                </TableCell>
                <TableCell sx={{ fontWeight: 600, width: 180, textAlign: 'right' }}>
                  {t('finance.voucher_create_page.e5')}
                </TableCell>
                <TableCell sx={{ fontWeight: 600, width: 80 }}>
                  {t('finance.voucher_create_page.k3')}
                </TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {voucherItems.map((item, index) => (
                <TableRow key={index}>
                  <TableCell>
                    <Typography sx={{ fontWeight: 600, color: 'text.secondary' }}>
                      {item.line_number}
                    </Typography>
                  </TableCell>
                  <TableCell>
                    <Autocomplete
                      size='small'
                      options={subjects}
                      getOptionLabel={(option) =>
                        `${option.code} - ${localizedName(option.name, option.name_en)}`
                      }
                      value={subjects.find((s) => s.code === item.subject_code) || null}
                      onChange={(_, newValue) => {
                        updateVoucherItem(index, 'subject_code', newValue?.code || '');
                      }}
                      renderInput={(params) => (
                        <TextField
                          {...params}
                          placeholder={t('finance.voucher_create_page.search')}
                          size='small'
                        />
                      )}
                    />
                  </TableCell>
                  <TableCell>
                    <TextField
                      size='small'
                      placeholder={t('finance.voucher_create_page.placeholder_item_summary')}
                      value={item.summary}
                      onChange={(e) => updateVoucherItem(index, 'summary', e.target.value)}
                    />
                  </TableCell>
                  <TableCell>
                    <Autocomplete
                      size='small'
                      options={auxTypes}
                      getOptionLabel={(option) => option.label}
                      value={auxTypes.find((a) => a.value === item.aux_type) || null}
                      onChange={(_, newValue) => {
                        updateVoucherItem(index, 'aux_type', newValue?.value || '');
                      }}
                      renderInput={(params) => (
                        <TextField
                          {...params}
                          placeholder={t('finance.voucher_create_page.aux_type_placeholder')}
                          size='small'
                        />
                      )}
                    />
                  </TableCell>
                  <TableCell>
                    <Autocomplete
                      size='small'
                      options={auxAccounts.filter((a) => a.aux_type === item.aux_type)}
                      getOptionLabel={(option) =>
                        `${option.code} - ${localizedName(option.name, option.name_en)}`
                      }
                      value={auxAccounts.find((a) => a.id === item.aux_id) || null}
                      onChange={(_, newValue) => {
                        updateVoucherItem(index, 'aux_id', newValue?.id || '');
                      }}
                      disabled={!item.aux_type}
                      renderInput={(params) => (
                        <TextField
                          {...params}
                          placeholder={t('finance.voucher_create_page.aux_object_placeholder')}
                          size='small'
                        />
                      )}
                    />
                  </TableCell>
                  <TableCell>
                    <Autocomplete
                      size='small'
                      options={cashFlowOptions}
                      getOptionLabel={(option) => option.label}
                      value={cashFlowOptions.find((o) => o.value === item.cash_flow_item) || null}
                      onChange={(_, newValue) => {
                        updateVoucherItem(index, 'cash_flow_item', newValue?.value || '');
                      }}
                      disabled={!isCashAccount(item.subject_code)}
                      renderInput={(params) => (
                        <TextField
                          {...params}
                          placeholder={
                            isCashAccount(item.subject_code)
                              ? t('finance.voucher_create_page.cash_flow_placeholder')
                              : ''
                          }
                          size='small'
                        />
                      )}
                    />
                  </TableCell>
                  <TableCell>
                    <TextField
                      size='small'
                      type='number'
                      placeholder='0.00'
                      value={item.debit_amount || ''}
                      onChange={(e) =>
                        updateVoucherItem(index, 'debit_amount', parseFloat(e.target.value) || 0)
                      }
                      sx={{
                        '& input': {
                          textAlign: 'right',
                          color: 'error.main',
                          fontWeight: 500,
                        },
                      }}
                      slotProps={{
                        input: {
                          startAdornment: (
                            <Typography
                              sx={{
                                color: 'error.main',
                                mr: 0.5,
                                fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                              }}
                            >
                              ¥
                            </Typography>
                          ),
                        },
                      }}
                    />
                  </TableCell>
                  <TableCell>
                    <TextField
                      size='small'
                      type='number'
                      placeholder='0.00'
                      value={item.credit_amount || ''}
                      onChange={(e) =>
                        updateVoucherItem(index, 'credit_amount', parseFloat(e.target.value) || 0)
                      }
                      sx={{
                        '& input': {
                          textAlign: 'right',
                          color: 'success.700',
                          fontWeight: 500,
                        },
                      }}
                      slotProps={{
                        input: {
                          startAdornment: (
                            <Typography
                              sx={{
                                color: 'success.700',
                                mr: 0.5,
                                fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                              }}
                            >
                              ¥
                            </Typography>
                          ),
                        },
                      }}
                    />
                  </TableCell>
                  <TableCell>
                    <IconButton
                      size='small'
                      color='error'
                      onClick={() => removeVoucherItem(index)}
                      disabled={voucherItems.length <= 1}
                      aria-label={t('finance.voucher_create_page.k4')}
                    >
                      <Trash2 size={16} />
                    </IconButton>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </TableContainer>

        <Box
          sx={{
            display: 'flex',
            justifyContent: 'flex-end',
            gap: 4,
            mt: 3,
            pt: 2,
            borderTop: 2,
            borderColor: 'divider',
          }}
        >
          <Box sx={{ textAlign: 'right' }}>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {t('finance.finance_voucher_page_components_voucher_detail_modal.e9')}
            </Typography>
            <Typography
              variant='h6'
              sx={{
                fontWeight: 'bold',
                color: isBalanced ? 'error.main' : 'error.main',
              }}
            >
              {formatMoney(totalDebit)}
            </Typography>
          </Box>
          <Box sx={{ textAlign: 'right' }}>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {t('finance.finance_voucher_page_components_voucher_detail_modal.e10')}
            </Typography>
            <Typography
              variant='h6'
              sx={{
                fontWeight: 'bold',
                color: isBalanced ? 'success.main' : 'error.main',
              }}
            >
              {formatMoney(totalCredit)}
            </Typography>
          </Box>
        </Box>

        {!isBalanced && totalDebit > 0 && (
          <Alert
            severity='warning'
            icon={<Calculator size={20} />}
            sx={{ mt: 2 }}
          >
            <Typography variant='body2'>
              {t('finance.voucher_create_page.balance_alert', {
                v1: t('finance.voucher_create_page.m1'),
                v2: formatMoney(totalDebit),
                v3: formatMoney(totalCredit),
                v4: formatMoney(Math.abs(totalDebit - totalCredit)),
              })}
            </Typography>
          </Alert>
        )}

        {isBalanced && (
          <Alert
            severity='success'
            icon={<Calculator size={20} />}
            sx={{ mt: 2 }}
          >
            <Typography variant='body2'>
              {t('finance.voucher_create_page.balance_ok', {
                v1: t('finance.voucher_create_page.k5'),
              })}
              {formatMoney(totalDebit)}
            </Typography>
          </Alert>
        )}
      </CardContent>
    </Card>
  );

  const sections = [
    {
      id: 'basic',
      title: t('finance.voucher_create_page.info'),
      content: basicInfoSection,
      collapsible: false,
      fields: [],
    },
    {
      id: 'items',
      title: t('finance.voucher_create_page.section_items'),
      content: voucherItemsSection,
      collapsible: false,
      fields: [],
    },
  ];

  return (
    <PageContainer backButton={{ href: FINANCE_PATHS.vouchers }}>
      <FormPageTemplate
        title=''
        backHref={FINANCE_PATHS.vouchers}
        sections={sections}
        onSubmit={handleSubmit}
        onCancel={handleCancel}
        submitText={t('finance.voucher_create_page.save')}
        submitting={submitting}
      />
    </PageContainer>
  );
};

export default VoucherCreatePage;
