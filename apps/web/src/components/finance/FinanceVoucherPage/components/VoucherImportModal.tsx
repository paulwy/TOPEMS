import { designTokens } from '@topems/tokens';
import React from 'react';
import { Typography, Box } from '@mui/material';
import { AlertCircle, Download } from 'lucide-react';
import { ActionButton, FormField, Dialog } from '@/components/common';
import { useNotificationStore } from '@/store';

import { useTranslation } from 'react-i18next';

interface VoucherImportModalProps {
  open: boolean;
  onClose: () => void;
  onImport: (fileContent: string) => Promise<void>;
}

const VoucherImportModal: React.FC<VoucherImportModalProps> = ({ open, onClose, onImport }) => {
  const { t } = useTranslation();
  const addNotification = useNotificationStore((state) => state.addNotification);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={t('finance.finance_voucher_page_components__voucher_import_modal.import')}
      cancelButton={{
        label: t('finance.finance_voucher_page_components__voucher_import_modal.cancel'),
        onClick: onClose,
      }}
      confirmButton={{
        label: t('finance.finance_voucher_page_components__voucher_import_modal.import_1'),
        onClick: () => {
          const content = (document.getElementById('importData') as HTMLTextAreaElement).value;
          if (!content.trim()) {
            addNotification({
              title: t('finance.finance_voucher_page_components__voucher_import_modal.hint'),
              message: t(
                'finance.finance_voucher_page_components__voucher_import_modal.please_input'
              ),
              type: 'warning',
            });
            return;
          }
          onImport(content);
        },
      }}
    >
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
        <Box sx={{ p: 2, bgcolor: 'blue.50', borderRadius: 'var(--radius-sm, 4px)' }}>
          <AlertCircle sx={{ width: 20, height: 20, color: 'blue.600', mb: 1 }} />
          <Typography
            variant='body2'
            sx={{ color: 'blue.800' }}
          >
            {t('finance.finance_voucher_page_components_voucher_import_modal.e1')}
          </Typography>
        </Box>
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
          <Typography
            variant='body2'
            sx={{ fontWeight: 500 }}
          >
            {t('finance.finance_voucher_page_components_voucher_import_modal.e1')}
          </Typography>
          <FormField
            name='importData'
            id='importData'
            label=''
            multiline
            rows={12}
            placeholder={t(
              'finance.finance_voucher_page_components__voucher_import_modal.placeholder_import_json'
            )}
            sx={{
              fontFamily: 'monospace',
              fontSize: designTokens.typography.fontSize.scale['0.75rem'],
            }}
          />
        </Box>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <ActionButton
            label={t(
              'finance.finance_voucher_page_components__voucher_import_modal.btn_fill_sample'
            )}
            icon={<Download size={16} />}
            variant='secondary'
            onClick={() => {
              const sampleData = JSON.stringify(
                [
                  {
                    voucher_number: t(
                      'finance.finance_voucher_page_components__voucher_import_modal.sample_voucher_number'
                    ),
                    voucher_date: '2024-01-15',
                    period: '2024-01',
                    summary: t(
                      'finance.finance_voucher_page_components__voucher_import_modal.sample_summary_purchase'
                    ),
                    maker: t(
                      'finance.finance_voucher_page_components__voucher_import_modal.sample_maker'
                    ),
                    items: [
                      {
                        line_number: 1,
                        subject_code: '6602',
                        subject_name: t(
                          'finance.finance_voucher_page_components__voucher_import_modal.sample_subject_name_expense'
                        ),
                        summary: t(
                          'finance.finance_voucher_page_components__voucher_import_modal.sample_summary_buy_supplies'
                        ),
                        debit_amount: 500.0,
                        credit_amount: 0,
                      },
                      {
                        line_number: 2,
                        subject_code: '1002',
                        subject_name: t(
                          'finance.finance_voucher_page_components__voucher_import_modal.sample_subject_name_bank'
                        ),
                        summary: '',
                        debit_amount: 0,
                        credit_amount: 500.0,
                      },
                    ],
                  },
                ],
                null,
                2
              );
              (document.getElementById('importData') as HTMLTextAreaElement).value = sampleData;
            }}
          />
        </Box>
      </Box>
    </Dialog>
  );
};

export default VoucherImportModal;
