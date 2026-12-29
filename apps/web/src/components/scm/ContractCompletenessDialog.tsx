import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useState } from 'react';
import { formatMoney } from '@/utils/format';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { AlertTriangle, CheckCircle2, RefreshCw, ShieldAlert } from 'lucide-react';
import { contractCompletenessApi } from '@/api/scm/contractCompleteness';
import type {
  CompletenessAudit,
  CompletenessRisk,
  MissingItemKey,
} from '@/api/scm/contractCompleteness';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractCompletenessDialogProps {
  open: boolean;
  onClose: () => void;
}

const FILTERS: (MissingItemKey | '')[] = ['', 'supplier', 'payment', 'delivery', 'file', 'signer'];

const RISK_COLOR: Record<CompletenessRisk, 'error' | 'warning' | 'success'> = {
  high: 'error',
  medium: 'warning',
  ok: 'success',
};

/**
 * 合同要件体检（T160）
 *
 * 生效中的已审批合同是否具备供应商、付款条件、交付条款、附件、签署人五件要件。
 */
export default function ContractCompletenessDialog({
  open,
  onClose,
}: ContractCompletenessDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<CompletenessAudit | null>(null);
  const [loading, setLoading] = useState(false);
  const [item, setItem] = useState<MissingItemKey | ''>('');

  const load = useCallback(
    async (filter: MissingItemKey | '') => {
      setLoading(true);
      try {
        const res = await contractCompletenessApi.audit(filter || undefined);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.contract_completeness.k15', {
            message: err instanceof Error ? err.message : String(err),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  useEffect(() => {
    if (!open) return;
    setItem('');
    void load('');
  }, [open]);

  const rows = data?.rows ?? [];
  const filterLabel = (key: MissingItemKey | '') =>
    key === '' ? t('scm.contract_completeness.k10') : t(`scm.contract_completeness.item.${key}`);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1450 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShieldAlert size={20} />
        {t('scm.contract_completeness.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(item)}
          disabled={loading}
        >
          {t('scm.contract_completeness.k2')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={2}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_completeness.k3')}
            </Typography>
            <Typography variant='h6'>{data?.total ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_completeness.k4')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.high ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.high ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_completeness.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.medium ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.medium ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_completeness.k6')}
            </Typography>
            <Typography variant='h6'>{data?.missingFile ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_completeness.k7')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.amountAtRisk ?? 0)}</Typography>
          </Paper>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, alignItems: 'center', flexWrap: 'wrap' }}
        >
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.contract_completeness.k8')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={item}
            onChange={(_, v: MissingItemKey | '' | null) => {
              const next = v ?? '';
              setItem(next);
              void load(next);
            }}
          >
            {FILTERS.map((key) => (
              <ToggleButton
                key={key || 'all'}
                value={key}
                sx={{ px: 1.5, py: 0.25 }}
              >
                {filterLabel(key)}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
        </Stack>

        {data ? (
          <Alert
            severity={data.high > 0 ? 'error' : data.medium > 0 ? 'warning' : 'success'}
            icon={
              data.high + data.medium > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />
            }
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert
            severity='success'
            icon={<CheckCircle2 size={18} />}
          >
            {t('scm.contract_completeness.k16')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 190, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_completeness.k12')}
                  </TableCell>
                  <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_completeness.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 120, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_completeness.k14')}
                  </TableCell>
                  <TableCell sx={{ width: 190, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_completeness.k17')}
                  </TableCell>
                  <TableCell sx={{ width: 300 }}>{t('scm.contract_completeness.k18')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_completeness.k19')}
                  </TableCell>
                  <TableCell sx={{ width: 100, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_completeness.k20')}
                  </TableCell>
                  <TableCell>{t('scm.contract_completeness.k21')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.contractId}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontFamily: 'monospace',
                          fontSize: designTokens.typography.fontSize.xs,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {row.contractNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        noWrap
                        title={row.title}
                      >
                        {row.title || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{formatMoney(row.totalAmount)}</TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.effectiveDate || '-'} ~ {row.expiryDate || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Stack
                        direction='row'
                        spacing={0.5}
                        sx={{ flexWrap: 'wrap', rowGap: 0.5 }}
                      >
                        {row.missing.length === 0 ? (
                          <Chip
                            size='small'
                            color='success'
                            variant='outlined'
                            label={t('scm.contract_completeness.k22')}
                          />
                        ) : (
                          row.missingLabels.map((label) => (
                            <Chip
                              key={label}
                              size='small'
                              color='error'
                              variant='outlined'
                              label={label}
                            />
                          ))
                        )}
                      </Stack>
                    </TableCell>
                    <TableCell align='right'>
                      <Chip
                        size='small'
                        variant='outlined'
                        color={
                          row.completeness >= 100
                            ? 'success'
                            : row.completeness >= 60
                              ? 'warning'
                              : 'error'
                        }
                        label={`${row.completeness.toFixed(0)}%`}
                      />
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={RISK_COLOR[row.risk]}
                        label={t(`scm.contract_completeness.risk.${row.risk}`)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.hint}
                      >
                        {row.hint}
                      </Typography>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.contract_completeness.k1')}</Button>
      </DialogActions>
    </Dialog>
  );
}
