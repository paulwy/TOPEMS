import { designTokens } from '@topems/tokens';
import React from 'react';
import { Typography, Box } from '@mui/material';
import { Dialog } from '@/components/common';
import type { FinancialVoucher } from '@/api/finance';
import type { VoucherEntry } from '@/types/finance';

import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

interface VoucherDetailModalProps {
  open: boolean;
  onClose: () => void;
  currentVoucher: FinancialVoucher | null;
  voucherItems: VoucherEntry[];
  getStatusBadge: (status: string) => React.ReactNode;
  formatCurrency: (amount: number) => string;
}

const VoucherDetailModal: React.FC<VoucherDetailModalProps> = ({
  open,
  onClose,
  currentVoucher,
  voucherItems,
  getStatusBadge,
  formatCurrency,
}) => {
  const { t } = useTranslation();
  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={i18n.t('finance.finance_voucher_page_components__voucher_detail_modal.detail')}
    >
      {currentVoucher && (
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: 'repeat(2, 1fr)',
              gap: 2,
            }}
          >
            <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-sm, 4px)' }}>
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('finance.finance_voucher_page_components_voucher_detail_modal.e1')}
              </Typography>
              <Typography
                variant='h6'
                sx={{ color: 'indigo.600', fontWeight: 'bold' }}
              >
                {currentVoucher.voucher_no || currentVoucher.voucher_number}
              </Typography>
            </Box>
            <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-sm, 4px)' }}>
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('finance.finance_voucher_page_components_voucher_detail_modal.e2')}
              </Typography>
              <Typography
                variant='h6'
                sx={{ fontWeight: 'bold' }}
              >
                {currentVoucher.voucher_date?.split('T')[0]}
              </Typography>
            </Box>
            <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-sm, 4px)' }}>
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('finance.finance_voucher_page_components_voucher_detail_modal.e3')}
              </Typography>
              <Typography
                variant='h6'
                sx={{ fontWeight: 'bold' }}
              >
                {currentVoucher.period}
              </Typography>
            </Box>
            <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-sm, 4px)' }}>
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('finance.finance_approval_config_page.e2')}
              </Typography>
              {getStatusBadge(currentVoucher.status)}
            </Box>
          </Box>
          <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-sm, 4px)' }}>
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {t('finance.finance_voucher_page_components_voucher_detail_modal.e5')}
            </Typography>
            <Typography
              variant='body1'
              sx={{ fontWeight: 500 }}
            >
              {currentVoucher.summary || '-'}
            </Typography>
          </Box>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: 'repeat(2, 1fr)',
              gap: 2,
            }}
          >
            <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-sm, 4px)' }}>
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('finance.finance_voucher_page_components_voucher_detail_modal.e6')}
              </Typography>
              <Typography
                variant='body1'
                sx={{ fontWeight: 500 }}
              >
                {currentVoucher.maker_name || '-'}
              </Typography>
            </Box>
            <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-sm, 4px)' }}>
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {t('finance.finance_voucher_page_components_voucher_detail_modal.e7')}
              </Typography>
              <Typography
                variant='body1'
                sx={{ fontWeight: 500 }}
              >
                {currentVoucher.checker_name || '-'}
              </Typography>
            </Box>
          </Box>
          <Box sx={{ borderTop: 1, borderColor: 'divider', pt: 2 }}>
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600 }}
            >
              {t('finance.finance_voucher_page_components_voucher_detail_modal.e8')}
            </Typography>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              {voucherItems.map((item) => (
                <Box
                  key={item.id}
                  sx={{
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    p: 1.5,
                    bgcolor: 'var(--surface-2)',
                    borderRadius: 'var(--radius-sm, 4px)',
                  }}
                >
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                    <Typography
                      sx={{
                        width: 24,
                        textAlign: 'center',
                        color: 'text.secondary',
                        fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      }}
                    >
                      {item.line_number}
                    </Typography>
                    <Typography sx={{ fontWeight: 500 }}>{item.subject_code}</Typography>
                    <Typography>{item.subject_name}</Typography>
                    <Typography
                      variant='body2'
                      sx={{ color: 'text.secondary' }}
                    >
                      {item.summary}
                    </Typography>
                  </Box>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <Typography sx={{ color: 'error.main', fontWeight: 'bold' }}>
                      {item.debit_amount > 0 ? formatCurrency(item.debit_amount) : ''}
                    </Typography>
                    <Typography sx={{ color: 'success.700', fontWeight: 'bold' }}>
                      {item.credit_amount > 0 ? formatCurrency(item.credit_amount) : ''}
                    </Typography>
                  </Box>
                </Box>
              ))}
            </Box>
            <Box
              sx={{
                display: 'flex',
                justifyContent: 'flex-end',
                gap: 8,
                mt: 3,
                borderTop: 1,
                borderColor: 'divider',
                pt: 2,
              }}
            >
              <Box sx={{ textAlign: 'right' }}>
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {t('finance.finance_voucher_page_components_voucher_detail_modal.e9')}
                </Typography>
                <Typography
                  variant='h6'
                  sx={{ color: 'error.main', fontWeight: 'bold' }}
                >
                  {formatCurrency(currentVoucher.total_debit)}
                </Typography>
              </Box>
              <Box sx={{ textAlign: 'right' }}>
                <Typography
                  variant='body2'
                  sx={{ color: 'text.secondary' }}
                >
                  {t('finance.finance_voucher_page_components_voucher_detail_modal.e10')}
                </Typography>
                <Typography
                  variant='h6'
                  sx={{ color: 'success.700', fontWeight: 'bold' }}
                >
                  {formatCurrency(currentVoucher.total_credit)}
                </Typography>
              </Box>
            </Box>
          </Box>
        </Box>
      )}
    </Dialog>
  );
};

export default VoucherDetailModal;
