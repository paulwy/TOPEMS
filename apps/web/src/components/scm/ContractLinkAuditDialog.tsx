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
import { AlertTriangle, CheckCircle2, Link, RefreshCw } from 'lucide-react';
import { contractLinkAuditApi } from '@/api/scm/contractLinkAudit';
import type { LinkAudit, LinkAuditRow, LinkIssue } from '@/api/scm/contractLinkAudit';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface ContractLinkAuditDialogProps {
  open: boolean;
  onClose: () => void;
}

const WINDOWS = [30, 90, 180, 365];

const ISSUE_COLOR: Record<LinkIssue, 'error' | 'warning' | 'info' | 'default'> = {
  no_contract: 'error',
  contract_missing: 'error',
  contract_invalid: 'warning',
  supplier_mismatch: 'warning',
};

/**
 * 合同挂接体检（T158）
 *
 * 已审批订单里挑出未挂合同、合同不存在、合同非生效中、供应商不一致的单。
 */
export default function ContractLinkAuditDialog({ open, onClose }: ContractLinkAuditDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<LinkAudit | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(180);
  const [issue, setIssue] = useState<LinkIssue | ''>('');

  const load = useCallback(
    async (windowDays: number, onlyIssue: LinkIssue | '') => {
      setLoading(true);
      try {
        const res = await contractLinkAuditApi.audit(windowDays, onlyIssue || undefined);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.contract_link.k15', {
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
    setIssue('');
    void load(days, '');
  }, [open]);

  const rows = data?.rows ?? [];

  const issueLabel = (row: LinkAuditRow) =>
    t(`scm.contract_link.issue.${row.issue}`, { defaultValue: row.issue });

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1450 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Link size={20} />
        {t('scm.contract_link.k0')}
        <Box sx={{ flex: 1 }} />
        <ToggleButtonGroup
          size='small'
          exclusive
          value={days}
          onChange={(_, v: number | null) => {
            if (!v) return;
            setDays(v);
            void load(v, issue);
          }}
          sx={{ mr: 1 }}
        >
          {WINDOWS.map((d) => (
            <ToggleButton
              key={d}
              value={d}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_link.k20', { days: d })}
            </ToggleButton>
          ))}
        </ToggleButtonGroup>
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(days, issue)}
          disabled={loading}
        >
          {t('scm.contract_link.k2')}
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
              {t('scm.contract_link.k3')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.total ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.total ?? 0}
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
              {t('scm.contract_link.k4')}
            </Typography>
            <Typography variant='h6'>{data?.noContract ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_link.k5')}
            </Typography>
            <Typography variant='h6'>{data?.contractInvalid ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.contract_link.k6')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.supplierMismatch ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.supplierMismatch ?? 0}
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
              {t('scm.contract_link.k7')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.affectedAmount ?? 0)}</Typography>
          </Paper>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, alignItems: 'center' }}
        >
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.contract_link.k8')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={issue}
            onChange={(_, v: LinkIssue | '') => {
              setIssue(v ?? '');
              void load(days, v ?? '');
            }}
          >
            <ToggleButton
              value=''
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_link.k9')}
            </ToggleButton>
            <ToggleButton
              value='no_contract'
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_link.issue.no_contract')}
            </ToggleButton>
            <ToggleButton
              value='contract_missing'
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_link.issue.contract_missing')}
            </ToggleButton>
            <ToggleButton
              value='contract_invalid'
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_link.issue.contract_invalid')}
            </ToggleButton>
            <ToggleButton
              value='supplier_mismatch'
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.contract_link.issue.supplier_mismatch')}
            </ToggleButton>
          </ToggleButtonGroup>
        </Stack>

        {data ? (
          <Alert
            severity={data.total > 0 ? 'error' : 'success'}
            icon={data.total > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />}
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
            {t('scm.contract_link.k16')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 170, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_link.k10')}
                  </TableCell>
                  <TableCell sx={{ width: 180, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_link.k11')}
                  </TableCell>
                  <TableCell sx={{ width: 170, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_link.k12')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 110, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.contract_link.k13')}
                  </TableCell>
                  <TableCell sx={{ width: 120, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_link.k17')}
                  </TableCell>
                  <TableCell sx={{ width: 110, whiteSpace: 'nowrap' }}>
                    {t('scm.contract_link.k14')}
                  </TableCell>
                  <TableCell>{t('scm.contract_link.k18')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={`${row.orderId}-${row.issue}`}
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
                        {row.orderNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.orderStatus}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.supplierName ?? row.supplierId ?? ''}
                      >
                        {row.supplierName ||
                          (row.supplierId ? `${row.supplierId.slice(0, 8)}…` : '-')}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        sx={{
                          fontFamily: 'monospace',
                          display: 'block',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {row.contractNo || '-'}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.contractStatus || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.orderAmount)}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.createdAt || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={ISSUE_COLOR[row.issue]}
                        label={issueLabel(row)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.hint}
                        sx={{
                          display: '-webkit-box',
                          WebkitLineClamp: 2,
                          WebkitBoxOrient: 'vertical',
                          overflow: 'hidden',
                          lineHeight: 1.4,
                        }}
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
        <Button onClick={onClose}>{t('scm.contract_link.k21')}</Button>
      </DialogActions>
    </Dialog>
  );
}
