import React, { useCallback, useEffect, useState } from 'react';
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
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  IconButton,
  Tooltip,
  Typography,
} from '@mui/material';
import { Calculator, Check, FilePlus, Pencil, Trash2 } from 'lucide-react';
import { purchaseOrderIntegrity } from '@/api/scm/purchaseOrderIntegrity';
import type { IntegrityItem, IntegrityOverview } from '@/api/scm/purchaseOrderIntegrity';
import { useNotificationStore } from '@/store';

interface PurchaseOrderIntegrityDialogProps {
  open: boolean;
  onClose: () => void;
  /** 跳到「订单明细」补行（复用订单页已有的明细弹窗） */
  onFixLines: (item: IntegrityItem) => void;
  onChanged: () => void;
}

const money = (v: number): string =>
  v.toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

/**
 * 订单明细体检（T71）。
 *
 * 只读清单 + 两个安全动作：按明细重算表头金额、给空壳单按表头生成一条占位明细。
 * 真正录入物料仍然走订单明细弹窗，这里不再造第二套录入表单。
 */
const PurchaseOrderIntegrityDialog: React.FC<PurchaseOrderIntegrityDialogProps> = ({
  open,
  onClose,
  onFixLines,
  onChanged,
}) => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [loading, setLoading] = useState(false);
  const [data, setData] = useState<IntegrityOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  /** 生成占位明细是写操作，先让用户确认一次再执行 */
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [batchConfirm, setBatchConfirm] = useState(false);
  const [batchBusy, setBatchBusy] = useState(false);
  const [purgeConfirm, setPurgeConfirm] = useState(false);
  const [purgeBusy, setPurgeBusy] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.overview();
      if (!res.success || !res.data) {
        throw new Error(res.message || '读取体检结果失败');
      }
      setData(res.data);
    } catch (err) {
      setData(null);
      setError((err as Error)?.message || '读取体检结果失败');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open) void load();
    else {
      setData(null);
      setError(null);
      setBusyId(null);
      setConfirmId(null);
      setBatchConfirm(false);
      setBatchBusy(false);
      setPurgeConfirm(false);
      setPurgeBusy(false);
    }
  }, [load, open]);

  const handleRecalc = async (item: IntegrityItem) => {
    setBusyId(item.id);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.recalcTotal(item.id);
      if (!res.success || !res.data) {
        throw new Error(res.message || '重算失败');
      }
      addNotification({
        title: '金额已对齐',
        message: `${res.data.poNo}：${money(res.data.beforeTotal)} → ${money(res.data.afterTotal)}`,
        type: 'success',
      });
      await load();
      onChanged();
    } catch (err) {
      setError((err as Error)?.message || '重算失败');
    } finally {
      setBusyId(null);
    }
  };

  const handlePlaceholder = async (item: IntegrityItem) => {
    setBusyId(item.id);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.placeholderLine(item.id);
      if (!res.success || !res.data) {
        throw new Error(res.message || '生成占位明细失败');
      }
      addNotification({
        title: '已生成占位明细',
        message: `${res.data.poNo}：1 × ${money(res.data.unitPrice)}，请补全物料信息`,
        type: 'success',
      });
      setConfirmId(null);
      await load();
      onChanged();
    } catch (err) {
      setError((err as Error)?.message || '生成占位明细失败');
    } finally {
      setBusyId(null);
    }
  };

  const shell = data?.summary.shellOrders ?? 0;
  const mismatch = data?.summary.mismatchOrders ?? 0;
  const payableShell = (data?.items ?? []).filter(
    (i) => i.issue === 'shell' && i.totalAmount > 0
  );
  const zeroShell = shell - payableShell.length;

  const draftShell = (data?.items ?? []).filter(
    (i) => i.issue === 'shell' && i.status === 'draft' && i.totalAmount <= 0
  );

  const handlePurgeShellDrafts = async () => {
    setPurgeBusy(true);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.purgeShellDrafts(draftShell.map((i) => i.id));
      if (!res.success || !res.data) {
        throw new Error(res.message || '清理空草稿单失败');
      }
      addNotification({
        title: '已清理空草稿单',
        message: `软删 ${res.data.purged} 张没有明细、没有金额的草稿订单`,
        type: 'success',
      });
      setPurgeConfirm(false);
      await load();
      onChanged();
    } catch (err) {
      setError((err as Error)?.message || '清理空草稿单失败');
    } finally {
      setPurgeBusy(false);
    }
  };

  const handleBatchPlaceholder = async () => {
    setBatchBusy(true);
    setError(null);
    try {
      const res = await purchaseOrderIntegrity.placeholderLines(payableShell.map((i) => i.id));
      if (!res.success || !res.data) {
        throw new Error(res.message || '批量生成占位明细失败');
      }
      const skipped = res.data.skipped.length;
      addNotification({
        title: '已批量生成占位明细',
        message: `处理 ${res.data.processed} 张订单${
          skipped > 0 ? `，跳过 ${skipped} 张（表头金额为 0，需直接补明细）` : ''
        }`,
        type: 'success',
      });
      setBatchConfirm(false);
      await load();
      onChanged();
    } catch (err) {
      setError((err as Error)?.message || '批量生成占位明细失败');
    } finally {
      setBatchBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='lg'
      fullWidth
      sx={{ '& .MuiDialog-paper': { maxWidth: 1180, width: '94vw' } }}
    >
      <DialogTitle>订单明细体检</DialogTitle>
      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            <Alert severity={shell + mismatch > 0 ? 'warning' : 'success'}>
              共 {data?.summary.totalOrders ?? 0} 张采购订单：{shell} 张没有明细行、{mismatch}{' '}
              张明细合计与表头金额不一致。
              {shell > 0
                ? ' 空壳订单转入库单会被拦下，可补明细或按表头生成占位明细；金额不一致可按明细重算对齐。'
                : ''}
            </Alert>
            {error ? <Alert severity='error'>{error}</Alert> : null}
            {data && data.items.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                没有需要处理的订单。
              </Typography>
            ) : null}
            {data && data.items.length > 0 ? (
              <TableContainer>
                <Table
                  size='small'
                  sx={{ tableLayout: 'fixed' }}
                >
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ width: '24%', whiteSpace: 'nowrap' }}>订单号</TableCell>
                      <TableCell sx={{ width: '11%', whiteSpace: 'nowrap' }}>问题</TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: '8%', whiteSpace: 'nowrap' }}
                      >
                        明细行
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: '12%', whiteSpace: 'nowrap' }}
                      >
                        表头金额
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: '12%', whiteSpace: 'nowrap' }}
                      >
                        明细合计
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ width: '9%', whiteSpace: 'nowrap' }}
                      >
                        差额
                      </TableCell>
                      <TableCell
                        align='center'
                        sx={{ width: '24%', whiteSpace: 'nowrap' }}
                      >
                        操作
                      </TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {data.items.map((item) => (
                      <TableRow key={item.id}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Typography
                            variant='body2'
                            noWrap
                            title={item.poNo}
                          >
                            {item.poNo}
                          </Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.status}
                            {item.receivedInbounds > 0
                              ? ` · 已收货 ${item.receivedInbounds} 单`
                              : ''}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            label={item.issue === 'shell' ? '无明细' : '金额不一致'}
                            color={item.issue === 'shell' ? 'error' : 'warning'}
                            variant='outlined'
                            title={item.advice}
                          />
                        </TableCell>
                        <TableCell align='right'>{item.lineCount}</TableCell>
                        <TableCell align='right'>{money(item.totalAmount)}</TableCell>
                        <TableCell align='right'>{money(item.lineSum)}</TableCell>
                        <TableCell align='right'>
                          {item.issue === 'shell' ? '-' : money(item.delta)}
                        </TableCell>
                        <TableCell
                          align='center'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          <Tooltip title={item.advice}>
                            <IconButton
                              size='small'
                              aria-label='补明细'
                              onClick={() => onFixLines(item)}
                            >
                              <Pencil size={16} />
                            </IconButton>
                          </Tooltip>
                          {item.issue === 'shell' ? (
                            confirmId === item.id ? (
                              <Tooltip title='确认生成占位明细'>
                                <span>
                                  <IconButton
                                    size='small'
                                    color='warning'
                                    aria-label='确认生成占位明细'
                                    disabled={busyId === item.id}
                                    onClick={() => void handlePlaceholder(item)}
                                  >
                                    <Check size={16} />
                                  </IconButton>
                                </span>
                              </Tooltip>
                            ) : (
                              <Tooltip
                                title={
                                  item.totalAmount > 0
                                    ? '按表头金额生成占位明细'
                                    : '表头金额为 0，无法生成占位明细，请先补明细行'
                                }
                              >
                                <span>
                                  <IconButton
                                    size='small'
                                    aria-label='生成占位明细'
                                    disabled={busyId === item.id || item.totalAmount <= 0}
                                    onClick={() => setConfirmId(item.id)}
                                  >
                                    <FilePlus size={16} />
                                  </IconButton>
                                </span>
                              </Tooltip>
                            )
                          ) : (
                            <Tooltip title='按明细合计重算表头金额'>
                              <span>
                                <IconButton
                                  size='small'
                                  aria-label='按明细重算'
                                  disabled={busyId === item.id}
                                  onClick={() => void handleRecalc(item)}
                                >
                                  <Calculator size={16} />
                                </IconButton>
                              </span>
                            </Tooltip>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            ) : null}
          </Stack>
        )}
      </DialogContent>
      <DialogActions sx={{ gap: 1 }}>
        {purgeConfirm ? (
          <>
            <Typography
              variant='body2'
              color='text.secondary'
              sx={{ mr: 'auto' }}
            >
              将软删 {draftShell.length} 张「草稿 + 无明细 + 金额为 0」的订单，列表里不再出现；已删除的单据可回溯恢复
            </Typography>
            <Button
              color='error'
              variant='contained'
              disabled={purgeBusy}
              onClick={() => void handlePurgeShellDrafts()}
            >
              确认清理
            </Button>
            <Button
              disabled={purgeBusy}
              onClick={() => setPurgeConfirm(false)}
            >
              取消
            </Button>
          </>
        ) : batchConfirm ? (
          <>
            <Typography
              variant='body2'
              color='text.secondary'
              sx={{ mr: 'auto' }}
            >
              将为 {payableShell.length} 张订单按表头金额生成占位明细
              {zeroShell > 0 ? `；${zeroShell} 张表头金额为 0 会跳过，需直接补明细` : ''}
            </Typography>
            <Button
              color='warning'
              variant='contained'
              disabled={batchBusy}
              onClick={() => void handleBatchPlaceholder()}
            >
              确认批量生成
            </Button>
            <Button
              disabled={batchBusy}
              onClick={() => setBatchConfirm(false)}
            >
              取消
            </Button>
          </>
        ) : (
          <>
            <Button
              startIcon={<FilePlus size={16} />}
              disabled={loading || payableShell.length === 0}
              sx={{ mr: 'auto' }}
              onClick={() => setBatchConfirm(true)}
            >
              批量生成占位（{payableShell.length}）
            </Button>
            <Button
              color='error'
              startIcon={<Trash2 size={16} />}
              disabled={loading || draftShell.length === 0}
              onClick={() => setPurgeConfirm(true)}
            >
              清理空草稿（{draftShell.length}）
            </Button>
            <Button
              onClick={() => void load()}
              disabled={loading}
            >
              刷新
            </Button>
            <Button
              onClick={onClose}
              variant='contained'
            >
              关闭
            </Button>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
};

export default PurchaseOrderIntegrityDialog;
