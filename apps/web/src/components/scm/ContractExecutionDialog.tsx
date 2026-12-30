import { designTokens } from '@topems/tokens';
import React, { useCallback, useEffect, useState } from 'react';
import { formatNumber } from '@/utils/format';
import {
  Alert,
  Box,
  CircularProgress,
  Dialog,
  DialogContent,
  DialogTitle,
  IconButton,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Paper,
  Typography,
} from '@mui/material';
import { X } from 'lucide-react';
import { scmApi } from '@/api/scm';
import type { ContractExecution, PurchaseContract } from '@/api/scm';
import i18n from '@/i18n';

interface ContractExecutionDialogProps {
  open: boolean;
  contract: PurchaseContract | null;
  onClose: () => void;
}

/**
 * 采购合同执行情况（T56）。
 *
 * 合同与订单本来就有 `purchase_orders.contract_id` 这条关系，但页面上从来没展示过，
 * 采购员要看「这份合同下了多少单、还剩多少额度」只能自己回订单页按供应商翻。
 * 这里读 `GET /purchase-contracts/{id}/execution` 把合同额 / 已下单额 / 剩余额度 /
 * 执行率 / 关联订单一次性摆出来。
 */
const ContractExecutionDialog: React.FC<ContractExecutionDialogProps> = ({
  open,
  contract,
  onClose,
}) => {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [execution, setExecution] = useState<ContractExecution | null>(null);

  const load = useCallback(async () => {
    if (!contract?.id) return;
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.contractExecution.execution(String(contract.id));
      if (res && res.success === false) {
        throw new Error(res.message || i18n.t('scm.purchase_contract.k75'));
      }
      setExecution((res?.data ?? null) as ContractExecution | null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e ?? ''));
      setExecution(null);
    } finally {
      setLoading(false);
    }
  }, [contract?.id]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const metrics = execution
    ? [
        {
          label: i18n.t('scm.purchase_contract.k76'),
          value: formatNumber(execution.contract_amount),
          color: 'text.primary',
        },
        {
          label: i18n.t('scm.purchase_contract.k77'),
          value: formatNumber(execution.ordered_amount),
          color: 'primary.main',
        },
        {
          label: i18n.t('scm.purchase_contract.k78'),
          value: formatNumber(execution.remaining_amount),
          color: 'success.main',
        },
        {
          label: i18n.t('scm.purchase_contract.k79'),
          value: `${execution.execution_rate}%`,
          color: execution.over_quota ? 'error.main' : 'info.main',
        },
      ]
    : [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Box sx={{ flex: 1 }}>
          {i18n.t('scm.purchase_contract.k75')}
          {contract?.contract_no ? ` · ${contract.contract_no}` : ''}
        </Box>
        <IconButton
          size='small'
          onClick={onClose}
          aria-label={i18n.t('scm.purchase_contract.k52')}
        >
          <X size={18} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {error ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {error}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : !execution ? (
          <Alert severity='info'>{i18n.t('scm.purchase_contract.k75')}</Alert>
        ) : (
          <>
            <Stack
              direction='row'
              spacing={2}
              sx={{ mb: 2 }}
            >
              {metrics.map((m) => (
                <Paper
                  key={m.label}
                  elevation={0}
                  sx={{
                    p: 1.5,
                    flex: 1,
                    border: '1px solid',
                    borderColor: 'divider',
                    borderRadius: 'var(--radius-lg, 12px)',
                  }}
                >
                  <Box
                    sx={{
                      color: 'text.secondary',
                      fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                    }}
                  >
                    {m.label}
                  </Box>
                  <Box sx={{ fontSize: 22, fontWeight: 600, color: m.color }}>{m.value}</Box>
                </Paper>
              ))}
            </Stack>

            {execution.over_quota ? (
              <Alert
                severity='warning'
                sx={{ mb: 2 }}
              >
                {i18n.t('scm.purchase_contract.k86')}
              </Alert>
            ) : null}

            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {i18n.t('scm.purchase_contract.k80')}（{execution.order_count}）
            </Typography>

            {execution.orders.length === 0 ? (
              <Alert severity='info'>{i18n.t('scm.purchase_contract.k81')}</Alert>
            ) : (
              <TableContainer>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('scm.purchase_contract.k82')}</TableCell>
                      <TableCell>{i18n.t('scm.purchase_contract.k83')}</TableCell>
                      <TableCell align='right'>{i18n.t('scm.purchase_contract.k84')}</TableCell>
                      <TableCell>{i18n.t('scm.purchase_contract.k85')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {execution.orders.map((order) => (
                      <TableRow
                        key={order.id}
                        hover
                      >
                        <TableCell>{order.po_no || '-'}</TableCell>
                        <TableCell>{order.status || '-'}</TableCell>
                        <TableCell align='right'>{formatNumber(order.total_amount)}</TableCell>
                        <TableCell>{order.order_date || '-'}</TableCell>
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

export default ContractExecutionDialog;
