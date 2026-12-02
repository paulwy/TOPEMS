import React, { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Chip,
  CircularProgress,
  Dialog,
  DialogContent,
  DialogTitle,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';

import { scmApi } from '@/api/scm';
import type { MrpPlanDetail, MrpSuggestion } from '@/api/scm/types';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';

const ct = designTokens.colors;

interface MrpPlanSuggestionsDialogProps {
  open: boolean;
  planId: string | null;
  onClose: () => void;
}

const statusChip = (status?: string) => {
  const map: Record<
    string,
    { label: string; color: 'default' | 'primary' | 'success' | 'warning' | 'error' }
  > = {
    draft: { label: i18n.t('scm.mrp_plan_page.k31'), color: 'default' },
    pending: { label: i18n.t('scm.mrp_plan_page.k32'), color: 'warning' },
    confirmed: { label: i18n.t('scm.mrp_plan_page.k33'), color: 'success' },
    rejected: { label: i18n.t('scm.mrp_plan_page.k34'), color: 'error' },
    converted: { label: i18n.t('scm.mrp_plan_page.k35'), color: 'primary' },
  };
  const conf = map[status ?? ''] ?? { label: status ?? '-', color: 'default' as const };
  return (
    <Chip
      size='small'
      variant='outlined'
      label={conf.label}
      color={conf.color}
    />
  );
};

/**
 * 某个 MRP 计划名下生成的建议明细
 *
 * 计划只存"这次运算的归档"（期间/参数/结果条数），建议本体在 mrp_suggestions，
 * 这里按 plan_id 拉回来展示，顺带给出"待确认/已确认"的分布，避免用户点开只看到一堆数字。
 */
const MrpPlanSuggestionsDialog: React.FC<MrpPlanSuggestionsDialogProps> = ({
  open,
  planId,
  onClose,
}) => {
  const { t } = useTranslation('scm');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [detail, setDetail] = useState<MrpPlanDetail | null>(null);

  const load = useCallback(async () => {
    if (!planId) return;
    setLoading(true);
    setError('');
    try {
      const res = await scmApi.mrpPlans.get(planId);
      if (res.success && res.data) {
        setDetail(res.data);
      } else {
        setError(res.message || i18n.t('scm.mrp_plan_page.k36'));
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : i18n.t('scm.mrp_plan_page.k36'));
    } finally {
      setLoading(false);
    }
  }, [planId]);

  useEffect(() => {
    if (open) {
      void load();
    } else {
      setDetail(null);
      setError('');
    }
  }, [open, load]);

  const rows: MrpSuggestion[] = detail?.suggestions ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1.5}
          sx={{ alignItems: 'center', flexWrap: 'wrap' }}
        >
          <Typography variant='h6'>{t('scm.mrp_plan_page.k37')}</Typography>
          {detail?.plan && (
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {detail.plan.plan_no} · {detail.plan.plan_name}
            </Typography>
          )}
        </Stack>
      </DialogTitle>
      <DialogContent>
        {loading && (
          <Box
            sx={{ display: 'flex', justifyContent: 'center', py: 4 }}
          >
            <CircularProgress size={24} />
          </Box>
        )}

        {!loading && error && <Alert severity='error'>{error}</Alert>}

        {!loading && !error && detail && (
          <>
            <Stack
              direction='row'
              spacing={3}
              sx={{ mb: 2, flexWrap: 'wrap' }}
            >
              <Typography variant='body2'>
                {t('scm.mrp_plan_page.k38')}: {detail.stats.total}
              </Typography>
              <Typography variant='body2'>
                {t('scm.mrp_plan_page.k32')}: {detail.stats.pending}
              </Typography>
              <Typography variant='body2'>
                {t('scm.mrp_plan_page.k33')}: {detail.stats.confirmed}
              </Typography>
            </Stack>

            {rows.length === 0 ? (
              <Alert severity='info'>{t('scm.mrp_plan_page.k39')}</Alert>
            ) : (
              <TableContainer
                sx={{
                  maxHeight: 460,
                  border: `1px solid ${ct.border.default}`,
                  borderRadius: 1,
                }}
              >
                <Table
                  size='small'
                  stickyHeader
                >
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('scm.mrp_plan_page.k40')}</TableCell>
                      <TableCell>{t('scm.mrp_plan_page.k41')}</TableCell>
                      <TableCell align='right'>{t('scm.mrp_plan_page.k42')}</TableCell>
                      <TableCell align='right'>{t('scm.mrp_plan_page.k43')}</TableCell>
                      <TableCell align='right'>{t('scm.mrp_plan_page.k44')}</TableCell>
                      <TableCell>{t('scm.mrp_plan_page.k45')}</TableCell>
                      <TableCell>{t('scm.mrp_plan_page.k46')}</TableCell>
                      <TableCell>{t('scm.mrp_plan_page.k47')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.map((row) => (
                      <TableRow key={row.id}>
                        <TableCell>{row.material_code}</TableCell>
                        <TableCell>{row.material_name}</TableCell>
                        <TableCell align='right'>{row.current_stock}</TableCell>
                        <TableCell align='right'>{row.required_quantity}</TableCell>
                        <TableCell align='right'>{row.suggested_quantity}</TableCell>
                        <TableCell>{row.supplier_name || '-'}</TableCell>
                        <TableCell>{row.suggested_delivery_date || '-'}</TableCell>
                        <TableCell>{statusChip(row.status)}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </>
        )}
      </DialogContent>
    </Dialog>
  );
};

export default MrpPlanSuggestionsDialog;
