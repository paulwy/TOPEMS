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
  Typography,
} from '@mui/material';
import { ShieldAlert, Wrench } from 'lucide-react';
import { incomingInspectionApi } from '@/api/scm/incomingInspection';
import type {
  InspectionConsistencyItem,
  InspectionConsistencyOverview,
} from '@/api/scm/incomingInspection';
import { useNotificationStore } from '@/store';

interface InspectionConsistencyDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged: () => void;
}

const qty = (v: number): string => v.toLocaleString('zh-CN', { maximumFractionDigits: 3 });

/**
 * 检验单一致性体检（T75）。
 *
 * 只做两件事：把"数量 / 状态 / 处置 / 入库单"互相矛盾的单据列出来；
 * 能安全自愈的（数量溢出、状态与数量不符）一键重算，涉及库存的只提示不擅动。
 */
const InspectionConsistencyDialog: React.FC<InspectionConsistencyDialogProps> = ({
  open,
  onClose,
  onChanged,
}) => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [loading, setLoading] = useState(false);
  const [data, setData] = useState<InspectionConsistencyOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const response = await incomingInspectionApi.consistency();
      if (response.success && response.data) {
        setData(response.data);
      } else {
        setError(response.message || '体检失败');
      }
    } catch {
      setError('体检失败，请稍后重试');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open) {
      setData(null);
      void load();
    }
  }, [open, load]);

  const handleFix = async (item: InspectionConsistencyItem) => {
    setBusyId(item.id);
    try {
      const response = await incomingInspectionApi.consistencyFix(item.id);
      if (response.success) {
        const detail = response.data;
        addNotification({
          type: 'success',
          message: detail
            ? `${item.inspectionNumber}：不合格 ${qty(detail.beforeFailed)} → ${qty(
                detail.afterFailed
              )}，状态 ${detail.beforeStatus} → ${detail.afterStatus}`
            : `${item.inspectionNumber} 已修复`,
        });
        await load();
        onChanged();
      } else {
        addNotification({ type: 'error', message: response.message || '修复失败' });
      }
    } catch {
      addNotification({ type: 'error', message: '修复失败，请稍后重试' });
    } finally {
      setBusyId(null);
    }
  };

  const summary = data?.summary;
  const items = data?.items ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: '92vw', maxWidth: 1120 } }}
    >
      <DialogTitle>
        检验单一致性体检
        {summary && summary.issueCount === 0 ? '（全部正常）' : ''}
      </DialogTitle>
      <DialogContent dividers>
        {loading && (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        )}
        {error && <Alert severity='error'>{error}</Alert>}
        {!loading && !error && summary && (
          <Stack spacing={2}>
            <Alert
              severity={summary.issueCount === 0 ? 'success' : 'warning'}
              icon={<ShieldAlert size={20} />}
            >
              共 {summary.totalInspections} 张检验单，
              {summary.issueCount === 0
                ? '未发现数量、状态、处置、入库单互相矛盾的情况。'
                : `${summary.issueInspections} 张存在问题（${summary.issueCount} 条），其中 ${
                    summary.highSeverity
                  } 条影响库存、${summary.fixable} 条可自动修复。`}
            </Alert>

            {items.length > 0 && (
              <TableContainer>
                <Table
                  size='small'
                  sx={{ minWidth: 860 }}
                >
                  <TableHead>
                    <TableRow>
                      <TableCell>检验单号</TableCell>
                      <TableCell>物料</TableCell>
                      <TableCell align='right'>检验 / 合格 / 不合格</TableCell>
                      <TableCell>问题</TableCell>
                      <TableCell>处置 / 入库单</TableCell>
                      <TableCell align='right'>操作</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {items.map((item) => (
                      <TableRow key={`${item.id}-${item.issueCode}`}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Typography variant='body2'>{item.inspectionNumber}</Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.status}
                          </Typography>
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Typography variant='body2'>{item.materialCode || '-'}</Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.materialName || ''}
                          </Typography>
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {qty(item.inspectedQuantity)} / {qty(item.passedQuantity)} /{' '}
                          {qty(item.failedQuantity)}
                        </TableCell>
                        <TableCell sx={{ minWidth: 300 }}>
                          <Stack
                            direction='row'
                            spacing={1}
                            sx={{ alignItems: 'center' }}
                          >
                            <Chip
                              size='small'
                              label={item.severity === 'high' ? '影响库存' : '待核对'}
                              color={item.severity === 'high' ? 'error' : 'warning'}
                              variant='outlined'
                            />
                            <Typography variant='body2'>{item.issueLabel}</Typography>
                          </Stack>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.message}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Typography variant='body2'>
                            {item.dispositionType || '未处置'}
                          </Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.inboundOrderNumber
                              ? `${item.inboundOrderNumber}${
                                  item.inboundQuantity != null
                                    ? `（${qty(item.inboundQuantity)}）`
                                    : ''
                                }`
                              : '无入库单'}
                          </Typography>
                        </TableCell>
                        <TableCell align='right'>
                          {item.fixable ? (
                            <Button
                              size='small'
                              startIcon={<Wrench size={14} />}
                              disabled={busyId === item.id}
                              onClick={() => void handleFix(item)}
                            >
                              修复
                            </Button>
                          ) : (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              需人工核对
                            </Typography>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Button
          onClick={() => void load()}
          disabled={loading}
        >
          重新体检
        </Button>
        <Button
          variant='contained'
          onClick={onClose}
        >
          关闭
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default InspectionConsistencyDialog;
