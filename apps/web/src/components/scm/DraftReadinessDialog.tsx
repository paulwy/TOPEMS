import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useState } from 'react';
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
import { ClipboardCheck, RefreshCw } from 'lucide-react';
import {
  draftFixApi,
  draftLineFillApi,
  draftReadinessApi,
  draftSubmitApi,
} from '@/api/scm/draftReadiness';
import type {
  DraftBatchSubmitReceipt,
  DraftBoard,
  DraftFixReceipt,
  DraftRow,
} from '@/api/scm/draftReadiness';
import { formatMoney } from '@/utils/format';
import DraftSwapSupplierDialog from './DraftSwapSupplierDialog';
import DraftAddLineDialog from './DraftAddLineDialog';
import { useTranslation } from 'react-i18next';
import { captionHintSx } from '../sharedSx';

interface DraftReadinessDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 草稿单提交就绪体检（T120）
 *
 * T119 之后草稿单开始攒（一颗料一张单），但草稿不等于能提交审批：
 * 空壳、表头金额与明细对不上、供应商刚被冻结、单价明显高于历史均价、交期比约定还短。
 * 这里在提交前逐张摆出来，红色是按下去必被拦的，黄色是能过但得有人知道。
 */
export default function DraftReadinessDialog({ open, onClose }: DraftReadinessDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<DraftBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [onlyBlocked, setOnlyBlocked] = useState(false);
  const [fixingId, setFixingId] = useState<string | null>(null);
  const [fixResult, setFixResult] = useState<DraftFixReceipt | null>(null);
  const [swapFor, setSwapFor] = useState<DraftRow | null>(null);
  const [swapMsg, setSwapMsg] = useState<string | null>(null);
  const [addLineFor, setAddLineFor] = useState<DraftRow | null>(null);
  const [extendingId, setExtendingId] = useState<string | null>(null);
  const [submittingId, setSubmittingId] = useState<string | null>(null);
  const [batchBusy, setBatchBusy] = useState(false);
  const [batchResult, setBatchResult] = useState<DraftBatchSubmitReceipt | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await draftReadinessApi.board();
      setBoard(res.data ?? null);
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setBoard(null);
    setOnlyBlocked(false);
    setFixResult(null);
    setSwapMsg(null);
    setBatchResult(null);
    void load();
  }, [open, load]);

  // 能自动修的只有两类：金额对不上、缺到货日；空壳和冻结供应商得人来
  const canAutoFix = (row: DraftRow) =>
    row.issues.some((i) => i.code === 'amount_mismatch' || i.code === 'no_expected_date');
  const canSwap = (row: DraftRow) => row.issues.some((i) => i.code === 'supplier_blocked');
  const canFill = (row: DraftRow) => row.issues.some((i) => i.code === 'no_items');
  const canExtend = (row: DraftRow) => row.issues.some((i) => i.code === 'lead_short');
  const canSubmit = (row: DraftRow) => !row.issues.some((i) => i.level === 'block');

  const submitOne = async (row: DraftRow) => {
    setSubmittingId(row.orderId);
    try {
      const res = await draftSubmitApi.submit(row.orderId);
      setSwapMsg(res.data?.hint ?? null);
      setFixResult(null);
      await load();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmittingId(null);
    }
  };

  const submitAll = async () => {
    setBatchBusy(true);
    setErrorText(null);
    try {
      const res = await draftSubmitApi.submitBatch();
      setBatchResult(res.data ?? null);
      setSwapMsg(null);
      setFixResult(null);
      await load();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setBatchBusy(false);
    }
  };

  const extendOne = async (row: DraftRow) => {
    setExtendingId(row.orderId);
    try {
      const res = await draftLineFillApi.extendExpected(row.orderId);
      setSwapMsg(res.data?.hint ?? null);
      await load();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setExtendingId(null);
    }
  };

  const fixOne = async (row: DraftRow) => {
    setFixingId(row.orderId);
    try {
      const res = await draftFixApi.fix(row.orderId);
      setFixResult(res.data ?? null);
      await load();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setFixingId(null);
    }
  };

  const summary = board?.summary;
  const items: DraftRow[] = board?.items ?? [];
  const shown = onlyBlocked ? items.filter((r) => !r.ready) : items;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 1320, maxWidth: 'calc(100vw - 60px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ClipboardCheck size={20} />
        {t('scm.draft_readiness.k0')}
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
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ display: 'block', mb: 1.5 }}
        >
          {t('scm.draft_readiness.k1')}
        </Typography>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1.5 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.1, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.draft_readiness.k2')}
            </Typography>
            <Typography variant='h6'>{summary?.drafts ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.1, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.draft_readiness.k3')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {summary?.ready ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.1, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.draft_readiness.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {summary?.blocked ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.1, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.draft_readiness.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {summary?.warnOnly ?? 0}
            </Typography>
          </Paper>
        </Stack>

        {board ? (
          <Alert
            severity={(summary?.blocked ?? 0) > 0 ? 'warning' : 'success'}
            sx={{ mb: 1.5, py: 0.5 }}
          >
            {board.hint}
          </Alert>
        ) : null}

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1.5 }}
        >
          <Button
            size='small'
            variant={onlyBlocked ? 'contained' : 'outlined'}
            onClick={() => setOnlyBlocked((v) => !v)}
          >
            {onlyBlocked ? t('scm.draft_readiness.k6') : t('scm.draft_readiness.k7')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            color='success'
            disabled={batchBusy || (board?.summary.ready ?? 0) === 0}
            onClick={() => void submitAll()}
          >
            {batchBusy
              ? t('scm.draft_readiness.k31')
              : t('scm.draft_readiness.k30', { count: board?.summary.ready ?? 0 })}
          </Button>
        </Stack>

        {fixResult ? (
          <Alert
            severity={fixResult.remaining.length === 0 ? 'success' : 'info'}
            sx={{ mb: 1.5, py: 0.5 }}
            onClose={() => setFixResult(null)}
          >
            <Typography
              variant='body2'
              sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
            >
              {fixResult.hint}
            </Typography>
            {fixResult.fixed.map((t) => (
              <Typography
                key={`fx-${t}`}
                variant='caption'
                color='success.main'
                sx={{ display: 'block', fontSize: designTokens.typography.fontSize.xs }}
              >
                ✓ {t}
              </Typography>
            ))}
            {fixResult.remaining.map((t) => (
              <Typography
                key={`rm-${t}`}
                variant='caption'
                color='error.main'
                sx={{ display: 'block', fontSize: designTokens.typography.fontSize.xs }}
              >
                ✕ {t}
              </Typography>
            ))}
          </Alert>
        ) : null}

        {batchResult ? (
          <Alert
            severity={batchResult.skipped === 0 ? 'success' : 'warning'}
            sx={{ mb: 1.5, py: 0.5 }}
            onClose={() => setBatchResult(null)}
          >
            <Typography
              variant='body2'
              sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
            >
              {batchResult.hint}
            </Typography>
            {batchResult.submittedNos.length > 0 ? (
              <Typography
                variant='caption'
                color='success.main'
                sx={{ display: 'block', fontSize: designTokens.typography.fontSize.xs }}
              >
                ✓ {batchResult.submittedNos.join('、')}
              </Typography>
            ) : null}
            {batchResult.skippedDetail.map((d) => (
              <Typography
                key={`bs-${d.orderId}`}
                variant='caption'
                color='error.main'
                sx={{ display: 'block', fontSize: designTokens.typography.fontSize.xs }}
              >
                ✕ {d.orderNo}：{d.reasons.join('；')}
              </Typography>
            ))}
          </Alert>
        ) : null}

        {swapMsg ? (
          <Alert
            severity='success'
            sx={{ mb: 1.5, py: 0.5 }}
            onClose={() => setSwapMsg(null)}
          >
            <Typography
              variant='body2'
              sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
            >
              {swapMsg}
            </Typography>
          </Alert>
        ) : null}

        {errorText ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {errorText}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : shown.length === 0 ? (
          <Alert severity='success'>{t('scm.draft_readiness.k8')}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 440 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 186 }}>{t('scm.draft_readiness.k9')}</TableCell>
                  <TableCell sx={{ width: 200 }}>{t('scm.draft_readiness.k10')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 108 }}
                  >
                    {t('scm.draft_readiness.k11')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 132 }}
                  >
                    {t('scm.draft_readiness.k12')}
                  </TableCell>
                  <TableCell sx={{ width: 96 }}>{t('scm.draft_readiness.k13')}</TableCell>
                  <TableCell sx={{ width: 84 }}>{t('scm.draft_readiness.k14')}</TableCell>
                  <TableCell>{t('scm.draft_readiness.k15')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 96 }}
                  >
                    {t('scm.draft_readiness.k21')}
                  </TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 126 }}
                  >
                    {t('scm.draft_readiness.k25')}
                  </TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 96 }}
                  >
                    {t('scm.draft_readiness.k29')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {shown.map((row) => (
                  <TableRow
                    key={row.orderId}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                        title={row.orderNo}
                      >
                        {row.orderNo}
                      </Typography>
                      {row.firstCode ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          {row.firstCode}
                        </Typography>
                      ) : null}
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
                        title={row.supplierName}
                      >
                        {row.supplierName || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {formatMoney(row.headAmount)}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {formatMoney(row.itemAmount)}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {t('scm.draft_readiness.k16', { n: row.itemCount })}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {row.expectedDate || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={row.ready ? 'success' : 'error'}
                        variant={row.ready ? 'filled' : 'outlined'}
                        label={
                          row.ready ? t('scm.draft_readiness.k17') : t('scm.draft_readiness.k18')
                        }
                        sx={{ width: 'fit-content', height: 20, fontSize: 'var(--type-xs)' }}
                      />
                    </TableCell>
                    <TableCell>
                      {row.issues.length === 0 ? (
                        <Typography
                          variant='caption'
                          color='success.main'
                        >
                          {t('scm.draft_readiness.k19')}
                        </Typography>
                      ) : (
                        <Stack spacing={0.4}>
                          {row.issues.map((issue) => (
                            <Typography
                              key={`${row.orderId}-${issue.code}`}
                              variant='caption'
                              color={issue.level === 'block' ? 'error.main' : 'warning.main'}
                              sx={captionHintSx}
                            >
                              {issue.level === 'block' ? '● ' : '○ '}
                              {issue.text}
                            </Typography>
                          ))}
                        </Stack>
                      )}
                    </TableCell>
                    <TableCell align='center'>
                      <Button
                        size='small'
                        variant='outlined'
                        disabled={!canAutoFix(row) || fixingId === row.orderId}
                        onClick={() => void fixOne(row)}
                        title={canAutoFix(row) ? undefined : t('scm.draft_readiness.k22')}
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          minWidth: 0,
                        }}
                      >
                        {fixingId === row.orderId
                          ? t('scm.draft_readiness.k23')
                          : t('scm.draft_readiness.k21')}
                      </Button>
                    </TableCell>
                    <TableCell align='center'>
                      {canFill(row) || canExtend(row) || canSwap(row) ? (
                        <Stack
                          spacing={0.25}
                          sx={{ alignItems: 'center' }}
                        >
                          {canFill(row) ? (
                            <Button
                              size='small'
                              variant='text'
                              onClick={() => setAddLineFor(row)}
                              sx={{
                                fontSize: designTokens.typography.fontSize.xs,
                                whiteSpace: 'nowrap',
                                minWidth: 0,
                                py: 0,
                              }}
                            >
                              {t('scm.draft_readiness.k26')}
                            </Button>
                          ) : null}
                          {canExtend(row) ? (
                            <Button
                              size='small'
                              variant='text'
                              disabled={extendingId === row.orderId}
                              onClick={() => void extendOne(row)}
                              sx={{
                                fontSize: designTokens.typography.fontSize.xs,
                                whiteSpace: 'nowrap',
                                minWidth: 0,
                                py: 0,
                              }}
                            >
                              {extendingId === row.orderId
                                ? t('scm.draft_readiness.k28')
                                : t('scm.draft_readiness.k27')}
                            </Button>
                          ) : null}
                          {canSwap(row) ? (
                            <Button
                              size='small'
                              variant='text'
                              onClick={() => setSwapFor(row)}
                              sx={{
                                fontSize: designTokens.typography.fontSize.xs,
                                whiteSpace: 'nowrap',
                                minWidth: 0,
                                py: 0,
                              }}
                            >
                              {t('scm.draft_readiness.k24')}
                            </Button>
                          ) : null}
                        </Stack>
                      ) : (
                        <Typography
                          variant='caption'
                          color='text.disabled'
                        >
                          —
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell align='center'>
                      <Button
                        size='small'
                        variant='outlined'
                        color='success'
                        disabled={!canSubmit(row) || submittingId === row.orderId}
                        onClick={() => void submitOne(row)}
                        title={canSubmit(row) ? undefined : t('scm.draft_readiness.k32')}
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          minWidth: 0,
                        }}
                      >
                        {submittingId === row.orderId
                          ? t('scm.draft_readiness.k33')
                          : t('scm.draft_readiness.k29')}
                      </Button>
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
          {t('scm.draft_readiness.k20')}
        </Typography>
        <Button onClick={onClose}>{t('scm.supplier_freeze.k34')}</Button>
      </DialogActions>

      <DraftAddLineDialog
        open={!!addLineFor}
        orderId={addLineFor?.orderId ?? null}
        orderNo={addLineFor?.orderNo}
        onClose={() => setAddLineFor(null)}
        onDone={(receipt) => {
          setSwapMsg(receipt.hint);
          setFixResult(null);
          void load();
        }}
      />

      <DraftSwapSupplierDialog
        open={!!swapFor}
        orderId={swapFor?.orderId ?? null}
        orderNo={swapFor?.orderNo}
        onClose={() => setSwapFor(null)}
        onDone={(msg) => {
          setSwapMsg(msg);
          setFixResult(null);
          void load();
        }}
      />
    </Dialog>
  );
}
