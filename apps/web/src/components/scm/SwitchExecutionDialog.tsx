import { designTokens } from '@topems/tokens';
import { useEffect, useState } from 'react';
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
  Typography,
} from '@mui/material';
import { GitBranch, RefreshCw } from 'lucide-react';
import { switchExecuteApi } from '@/api/scm/switchExecute';
import type { ExecutionBoard } from '@/api/scm/switchExecute';
import { formatMoney } from '@/utils/format';
import { useTranslation } from 'react-i18next';
import { captionHintSx } from '../sharedSx';

interface SwitchExecutionDialogProps {
  open: boolean;
  onClose: () => void;
  supplierId?: string | null;
  supplierName?: string | null;
}

/**
 * 换供执行回执（T114）
 *
 * 单转走之后，冻结台账上只剩「在途 0 单」，复盘时看不出这家的单去了哪儿。
 * 这里把执行记录摆出来：转了几单、多少金额、配额交接了几个物料、谁签的字。
 */
export default function SwitchExecutionDialog({
  open,
  onClose,
  supplierId,
  supplierName,
}: SwitchExecutionDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<ExecutionBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);

  const load = async () => {
    if (!supplierId) return;
    setLoading(true);
    setErrorText(null);
    try {
      const res = await switchExecuteApi.executions(supplierId);
      setBoard(res.data ?? null);
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setBoard(null);
      void load();
    }
  }, [open, supplierId]);

  const items = board?.items ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 980, maxWidth: 'calc(100vw - 80px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <GitBranch size={20} />
        {t('scm.switch_execute.k28')}
        {supplierName ? (
          <Chip
            size='small'
            color='info'
            variant='outlined'
            label={supplierName}
            sx={{ ml: 1, width: 'fit-content' }}
          />
        ) : null}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<RefreshCw size={16} />}
          disabled={loading}
          onClick={() => void load()}
        >
          {t('scm.supplier_freeze.k4')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        {errorText ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {errorText}
          </Alert>
        ) : null}

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.switch_execute.k29')}
            </Typography>
            <Typography variant='h6'>{board?.totalOrders ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.switch_execute.k30')}
            </Typography>
            <Typography
              variant='h6'
              noWrap
              sx={{ fontSize: 15 }}
            >
              {formatMoney(board?.totalAmount ?? 0)}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.switch_execute.k31')}
            </Typography>
            <Typography
              variant='h6'
              sx={{ fontSize: 15 }}
            >
              {board?.lastAt ?? '-'}
            </Typography>
          </Paper>
        </Stack>

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert severity='info'>{t('scm.switch_execute.k39')}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 420 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.2 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 128 }}>{t('scm.switch_execute.k32')}</TableCell>
                  <TableCell sx={{ width: 200 }}>{t('scm.switch_execute.k33')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 76 }}
                  >
                    {t('scm.switch_execute.k34')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 116 }}
                  >
                    {t('scm.switch_execute.k35')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 84 }}
                  >
                    {t('scm.switch_execute.k36')}
                  </TableCell>
                  <TableCell sx={{ width: 96 }}>{t('scm.switch_execute.k37')}</TableCell>
                  <TableCell>{t('scm.switch_execute.k38')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.id}
                    hover
                  >
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.createdAt ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={row.targetSupplierName ?? ''}
                      >
                        {row.targetSupplierName ?? '-'}
                      </Typography>
                      {row.orderNos.length ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{
                            fontSize: 'var(--type-xs)',
                            display: 'block',
                            whiteSpace: 'nowrap',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                          }}
                          title={row.orderNos.join('、')}
                        >
                          {row.orderNos.join('、')}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.transferredOrders}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {formatMoney(row.transferredAmount)}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.handoverQuota ? row.quotaMaterials : '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {row.owner ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={captionHintSx}
                      >
                        {row.note?.trim() || row.receipt}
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
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, ml: 1 }}
        >
          {t('scm.switch_execute.k40')}
        </Typography>
        <Button onClick={onClose}>{t('scm.supplier_freeze.k34')}</Button>
      </DialogActions>
    </Dialog>
  );
}
