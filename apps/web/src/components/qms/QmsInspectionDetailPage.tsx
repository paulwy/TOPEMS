/**
 * 检验单详情页
 *
 * 包含：基本信息、检验结果项、审核日志
 * 使用 StatusBadge + FSMActionButtons 组件。
 * 数据来自真实 API。
 */
import { useCallback, useEffect, useState } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import {
  Box,
  Paper,
  Grid,
  Typography,
  Button,
  Chip,
  Table,
  TableHead,
  TableRow,
  TableCell,
  TableBody,
  Alert,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  TextField,
  Stack,
  Snackbar,
  useTheme,
} from '@mui/material';
import { inspectionApi } from '@/api/qms/inspection';
import type { QualityCheck, InspectionResult } from '@/api/qms/types';
import { useAuth } from '@/hooks/useAuth';
import { StatusBadge } from '@/components/qms/StatusBadge';
import { FSMActionButtons } from '@/components/qms/FSMActionButtons';
import { DetailPageTemplate } from '@/components/templates';
import { QMS_PATHS } from '@/module-configs/qms/config';
import { formatNumber } from '@/utils/format';
import i18n from '@/i18n';

export default function QmsInspectionDetailPage() {
  const theme = useTheme();
  const { id } = useParams<{
    id: string;
  }>();
  const navigate = useNavigate();
  const [inspection, setInspection] = useState<QualityCheck | null>(null);
  const [checkResults, setCheckResults] = useState<InspectionResult[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [defectDialogOpen, setDefectDialogOpen] = useState(false);
  const [defectSubmitting, setDefectSubmitting] = useState(false);
  const [defectForm, setDefectForm] = useState({
    item_name: '',
    standard_value: '',
    measured_value: '',
    remark: '',
  });
  const [feedback, setFeedback] = useState<{
    severity: 'success' | 'error';
    message: string;
  } | null>(null);
  const { user } = useAuth();
  const operator = user?.username ?? '';
  type InspectionAction = 'assign' | 'submit' | 'approve' | 'reject' | 'rework';
  const [actionKind, setActionKind] = useState<InspectionAction | null>(null);
  const [actionSubmitting, setActionSubmitting] = useState(false);
  const [actionForm, setActionForm] = useState({
    assignee: '',
    inspector: '',
    qualified: '',
    unqualified: '',
    comment: '',
  });

  const reloadResults = useCallback(async (checkId: string) => {
    const res = await inspectionApi.getCheckResults(checkId);
    setCheckResults(res.data ?? []);
  }, []);

  const reloadInspection = useCallback(async (checkId: string) => {
    const [inspectionRes, resultsRes] = await Promise.all([
      inspectionApi.getCheck(checkId),
      inspectionApi.getCheckResults(checkId),
    ]);
    setInspection(inspectionRes.data ?? null);
    setCheckResults(resultsRes.data ?? []);
  }, []);

  useEffect(() => {
    if (!id) {
      setLoading(false);
      return;
    }

    let cancelled = false;
    setLoading(true);
    setError(null);

    // 并行加载检验单详情和检验结果
    Promise.all([inspectionApi.getCheck(id), inspectionApi.getCheckResults(id)])
      .then(([inspectionRes, resultsRes]) => {
        if (!cancelled) {
          setInspection(inspectionRes.data ?? null);
          setCheckResults(resultsRes.data ?? []);
          setLoading(false);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(err?.message ?? 'Failed to load inspection');
          setLoading(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [id]);

  const handleAction = (targetStatus: string, requiresApproval: boolean) => {
    let kind: InspectionAction | null = null;
    if (requiresApproval) {
      kind = targetStatus === 'completed' ? 'approve' : 'reject';
    } else if (targetStatus === 'in_progress') {
      kind = inspection?.status === 'rejected' ? 'rework' : 'assign';
    } else if (targetStatus === 'pending_audit') {
      kind = 'submit';
    }
    if (!kind) {
      return;
    }
    setActionForm({
      assignee: '',
      inspector: operator,
      qualified: '',
      unqualified: '',
      comment: '',
    });
    setActionKind(kind);
  };

  const handleSubmitAction = async () => {
    if (!id || !actionKind) {
      return;
    }
    if (actionKind === 'assign' && !actionForm.assignee.trim()) {
      setFeedback({
        severity: 'error',
        message: i18n.t('qms.qms_inspection_detail_page.k54'),
      });
      return;
    }
    if (actionKind === 'submit') {
      const qualified = Number(actionForm.qualified) || 0;
      const unqualified = Number(actionForm.unqualified) || 0;
      const total = Number(inspection?.quantity ?? 0);
      if (total > 0 && qualified + unqualified > total) {
        setFeedback({
          severity: 'error',
          message: i18n.t('qms.qms_inspection_detail_page.k53'),
        });
        return;
      }
    }
    setActionSubmitting(true);
    let response: { success?: boolean } | undefined;
    switch (actionKind) {
      case 'assign':
        response = await inspectionApi.assignCheck(id, {
          assignee: actionForm.assignee.trim(),
          operator,
        });
        break;
      case 'submit':
        response = await inspectionApi.submitCheckResult(id, {
          qualified_quantity: Number(actionForm.qualified) || 0,
          unqualified_quantity: Number(actionForm.unqualified) || 0,
          inspector: actionForm.inspector.trim() || operator,
        });
        break;
      case 'approve':
        response = await inspectionApi.approveInspection(id, {
          operator,
          comment: actionForm.comment.trim() || undefined,
        });
        break;
      case 'reject':
        response = await inspectionApi.rejectInspection(id, {
          operator,
          comment: actionForm.comment.trim() || undefined,
        });
        break;
      case 'rework':
        response = await inspectionApi.reworkCheck(id, {
          action: 'rework',
          operator,
          comment: actionForm.comment.trim() || undefined,
        });
        break;
    }
    setActionSubmitting(false);
    if (response?.success) {
      setActionKind(null);
      setFeedback({
        severity: 'success',
        message: i18n.t('qms.qms_inspection_detail_page.k55'),
      });
      await reloadInspection(id);
    } else {
      setFeedback({
        severity: 'error',
        message: i18n.t('qms.qms_inspection_detail_page.k56'),
      });
    }
  };
  const handleSubmitDefect = async () => {
    if (!id) {
      return;
    }
    if (!defectForm.item_name.trim()) {
      setFeedback({
        severity: 'error',
        message: i18n.t('qms.qms_inspection_detail_page.k43'),
      });
      return;
    }
    setDefectSubmitting(true);
    const response = await inspectionApi.reportDefect({
      inspection_id: id,
      item_name: defectForm.item_name.trim(),
      standard_value: defectForm.standard_value.trim() || undefined,
      measured_value: defectForm.measured_value.trim() || undefined,
      remark: defectForm.remark.trim() || undefined,
    });
    setDefectSubmitting(false);
    if (response.success) {
      setDefectDialogOpen(false);
      setFeedback({
        severity: 'success',
        message: i18n.t('qms.qms_inspection_detail_page.k41'),
      });
      await reloadResults(id);
    } else {
      setFeedback({
        severity: 'error',
        message: i18n.t('qms.qms_inspection_detail_page.k42'),
      });
    }
  };

  if (loading) {
    return (
      <Box sx={{ p: 3 }}>
        <Typography>{i18n.t('common.loading')}</Typography>
      </Box>
    );
  }

  if (error) {
    return (
      <Box sx={{ p: 3 }}>
        <Alert severity='error'>{error}</Alert>
      </Box>
    );
  }

  if (!inspection) {
    return (
      <Box sx={{ p: 3 }}>
        <Alert
          severity='info'
          action={
            <Button
              color='inherit'
              size='small'
              onClick={() => navigate(QMS_PATHS.inspection)}
            >
              {i18n.t('pages.qms_inspection_detail_page.k0')}
            </Button>
          }
        >
          {i18n.t('qms.qms_inspection_detail_page.k3')}
        </Alert>
      </Box>
    );
  }

  // 检验类型后端存 incoming/process/final，此前详情页直接把枚举原文渲染出来
  //（列表页早已用 qms.inspection_redesign.type_* 做本地化）。这里复用同一组文案。
  const inspectionTypeLabel = (type?: string): string => {
    if (!type) return '-';
    const key = `qms.inspection_redesign.type_${type}`;
    const translated = i18n.t(key);
    return translated === key ? type : translated;
  };

  const infoFields = [
    { label: i18n.t('qms.qms_inspection_detail_page.k5'), value: inspection.inspection_no },
    {
      label: i18n.t('qms.qms_inspection_detail_page.k6'),
      value: inspectionTypeLabel(inspection.inspection_type),
    },
    { label: i18n.t('qms.qms_inspection_detail_page.k7'), value: inspection.product_name ?? '-' },
    { label: i18n.t('qms.qms_inspection_detail_page.k8'), value: inspection.inspector ?? '-' },
    { label: i18n.t('qms.qms_inspection_detail_page.k9'), value: inspection.assignee ?? '-' },
    { label: i18n.t('qms.qms_inspection_detail_page.k10'), value: String(inspection.quantity) },
    {
      label: i18n.t('qms.qms_inspection_detail_page.k11'),
      value: String(inspection.qualified_quantity ?? 0),
    },
    {
      label: i18n.t('qms.qms_inspection_detail_page.k12'),
      value: String(inspection.unqualified_quantity ?? 0),
    },
    {
      label: i18n.t('qms.qms_inspection_detail_page.k13'),
      value: `${formatNumber(inspection.qualification_rate, 1)}%`,
    },
    { label: i18n.t('qms.qms_inspection_detail_page.k14'), value: inspection.result ?? '-' },
    {
      label: i18n.t('qms.qms_inspection_detail_page.k15'),
      value: inspection.inspected_at
        ? new Date(inspection.inspected_at).toLocaleString('zh-CN')
        : '-',
    },
    { label: i18n.t('qms.qms_inspection_detail_page.k16'), value: inspection.memo ?? '-' },
  ];

  const tabs = [
    {
      id: 'info',
      label: i18n.t('qms.qms_inspection_detail_page.k0'),
      content: (
        <Grid
          container
          spacing={2}
        >
          {infoFields.map((field) => (
            <Grid
              size={{ xs: 12, md: 6 }}
              key={field.label}
            >
              <Paper
                variant='outlined'
                sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block' }}
                >
                  {field.label}
                </Typography>
                <Typography
                  variant='body2'
                  sx={{ mt: 0.5, fontWeight: 500 }}
                >
                  {field.value}
                </Typography>
              </Paper>
            </Grid>
          ))}
        </Grid>
      ),
    },
    {
      id: 'results',
      label: i18n.t('qms.qms_inspection_detail_page.k1'),
      content: (
        <>
          <Paper
            variant='outlined'
            sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
          >
            <Stack
              sx={{
                mb: 2,
                flexDirection: 'row',
                alignItems: 'center',
                justifyContent: 'space-between',
              }}
            >
              <Typography
                variant='subtitle2'
                sx={{ fontWeight: 600 }}
              >
                {i18n.t('qms.qms_inspection_detail_page.k17')}
              </Typography>
              {inspection.status !== 'completed' && (
                <Button
                  size='small'
                  variant='outlined'
                  color='error'
                  onClick={() => {
                    setDefectForm({
                      item_name: '',
                      standard_value: '',
                      measured_value: '',
                      remark: '',
                    });
                    setDefectDialogOpen(true);
                  }}
                >
                  {i18n.t('qms.qms_inspection_detail_page.k34')}
                </Button>
              )}
            </Stack>
            {checkResults.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {i18n.t('qms.qms_inspection_detail_page.k31')}
              </Typography>
            ) : (
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{i18n.t('qms.qms_inspection_detail_page.k18')}</TableCell>
                    <TableCell>{i18n.t('qms.qms_inspection_detail_page.k19')}</TableCell>
                    <TableCell>{i18n.t('qms.qms_inspection_detail_page.k20')}</TableCell>
                    <TableCell>{i18n.t('qms.qms_inspection_detail_page.k21')}</TableCell>
                    <TableCell>{i18n.t('qms.qms_inspection_detail_page.k22')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {checkResults.map((result) => (
                    <TableRow key={result.id}>
                      <TableCell>{result.item_name}</TableCell>
                      <TableCell>{result.standard_value ?? '-'}</TableCell>
                      <TableCell>{result.measured_value ?? '-'}</TableCell>
                      <TableCell>
                        <Chip
                          size='small'
                          label={
                            result.is_qualified
                              ? i18n.t('qms.qms_inspection_detail_page.k28')
                              : i18n.t('qms.qms_inspection_detail_page.k27')
                          }
                          sx={{
                            bgcolor: result.is_qualified
                              ? theme.palette.success[100]
                              : theme.palette.error[100],
                            color: result.is_qualified
                              ? theme.palette.success[700]
                              : theme.palette.error[700],
                          }}
                        />
                      </TableCell>
                      <TableCell>{result.remark ?? '-'}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </Paper>
          <Dialog
            open={defectDialogOpen}
            onClose={() => setDefectDialogOpen(false)}
            maxWidth='sm'
            fullWidth
          >
            <DialogTitle>{i18n.t('qms.qms_inspection_detail_page.k35')}</DialogTitle>
            <DialogContent>
              <Stack
                spacing={2}
                sx={{ mt: 1 }}
              >
                <TextField
                  label={i18n.t('qms.qms_inspection_detail_page.k36')}
                  value={defectForm.item_name}
                  onChange={(e) => setDefectForm({ ...defectForm, item_name: e.target.value })}
                  required
                  fullWidth
                  size='small'
                />
                <TextField
                  label={i18n.t('qms.qms_inspection_detail_page.k37')}
                  value={defectForm.standard_value}
                  onChange={(e) => setDefectForm({ ...defectForm, standard_value: e.target.value })}
                  fullWidth
                  size='small'
                />
                <TextField
                  label={i18n.t('qms.qms_inspection_detail_page.k38')}
                  value={defectForm.measured_value}
                  onChange={(e) => setDefectForm({ ...defectForm, measured_value: e.target.value })}
                  fullWidth
                  size='small'
                />
                <TextField
                  label={i18n.t('qms.qms_inspection_detail_page.k39')}
                  value={defectForm.remark}
                  onChange={(e) => setDefectForm({ ...defectForm, remark: e.target.value })}
                  fullWidth
                  multiline
                  minRows={2}
                  size='small'
                />
              </Stack>
            </DialogContent>
            <DialogActions>
              <Button onClick={() => setDefectDialogOpen(false)}>{i18n.t('common.cancel')}</Button>
              <Button
                variant='contained'
                color='error'
                disabled={defectSubmitting}
                onClick={() => {
                  void handleSubmitDefect();
                }}
              >
                {i18n.t('qms.qms_inspection_detail_page.k40')}
              </Button>
            </DialogActions>
          </Dialog>
          <Dialog
            open={actionKind !== null}
            onClose={() => setActionKind(null)}
            maxWidth='sm'
            fullWidth
          >
            <DialogTitle>
              {actionKind === 'assign' && i18n.t('qms.qms_inspection_detail_page.k44')}
              {actionKind === 'submit' && i18n.t('qms.qms_inspection_detail_page.k46')}
              {actionKind === 'approve' && i18n.t('qms.qms_inspection_detail_page.k49')}
              {actionKind === 'reject' && i18n.t('qms.qms_inspection_detail_page.k50')}
              {actionKind === 'rework' && i18n.t('qms.qms_inspection_detail_page.k51')}
            </DialogTitle>
            <DialogContent>
              <Stack
                spacing={2}
                sx={{ mt: 1 }}
              >
                {actionKind === 'assign' && (
                  <TextField
                    label={i18n.t('qms.qms_inspection_detail_page.k45')}
                    value={actionForm.assignee}
                    onChange={(e) => setActionForm({ ...actionForm, assignee: e.target.value })}
                    required
                    fullWidth
                    size='small'
                  />
                )}
                {actionKind === 'submit' && (
                  <>
                    <TextField
                      label={i18n.t('qms.qms_inspection_detail_page.k47')}
                      value={actionForm.qualified}
                      onChange={(e) => setActionForm({ ...actionForm, qualified: e.target.value })}
                      type='number'
                      fullWidth
                      size='small'
                    />
                    <TextField
                      label={i18n.t('qms.qms_inspection_detail_page.k48')}
                      value={actionForm.unqualified}
                      onChange={(e) =>
                        setActionForm({ ...actionForm, unqualified: e.target.value })
                      }
                      type='number'
                      fullWidth
                      size='small'
                    />
                    <TextField
                      label={i18n.t('qms.qms_inspection_detail_page.k45')}
                      value={actionForm.inspector}
                      onChange={(e) => setActionForm({ ...actionForm, inspector: e.target.value })}
                      fullWidth
                      size='small'
                    />
                  </>
                )}
                {(actionKind === 'approve' ||
                  actionKind === 'reject' ||
                  actionKind === 'rework') && (
                  <TextField
                    label={i18n.t('qms.qms_inspection_detail_page.k52')}
                    value={actionForm.comment}
                    onChange={(e) => setActionForm({ ...actionForm, comment: e.target.value })}
                    fullWidth
                    multiline
                    minRows={2}
                    size='small'
                  />
                )}
              </Stack>
            </DialogContent>
            <DialogActions>
              <Button onClick={() => setActionKind(null)}>{i18n.t('common.cancel')}</Button>
              <Button
                variant='contained'
                disabled={actionSubmitting}
                onClick={() => {
                  void handleSubmitAction();
                }}
              >
                {i18n.t('qms.qms_inspection_detail_page.k40')}
              </Button>
            </DialogActions>
          </Dialog>
          <Snackbar
            open={!!feedback}
            autoHideDuration={3000}
            onClose={() => setFeedback(null)}
            anchorOrigin={{ vertical: 'bottom', horizontal: 'center' }}
          >
            <Alert
              severity={feedback?.severity ?? 'success'}
              onClose={() => setFeedback(null)}
              variant='filled'
            >
              {feedback?.message}
            </Alert>
          </Snackbar>
        </>
      ),
    },
    {
      id: 'audit',
      label: i18n.t('qms.qms_inspection_detail_page.k2'),
      content: (
        <Paper
          variant='outlined'
          sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
        >
          <Typography
            variant='subtitle2'
            sx={{ mb: 2, fontWeight: 600 }}
          >
            {i18n.t('qms.qms_inspection_detail_page.k30')}
          </Typography>
          <Box
            component='ul'
            sx={{ listStyle: 'none', p: 0, m: 0 }}
          >
            <Box
              component='li'
              sx={{ display: 'flex', gap: 1.5, mb: 1.5 }}
            >
              <Typography
                variant='body2'
                color='text.secondary'
              >
                [
                {inspection.created_at
                  ? new Date(inspection.created_at).toLocaleString('zh-CN')
                  : '-'}
                ]
              </Typography>
              <Typography variant='body2'>
                {i18n.t('qms.qms_inspection_detail_page.pending_31')}
              </Typography>
            </Box>
            {inspection.inspected_at && (
              <Box
                component='li'
                sx={{ display: 'flex', gap: 1.5, mb: 1.5 }}
              >
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  [{new Date(inspection.inspected_at).toLocaleString('zh-CN')}]
                </Typography>
                <Typography variant='body2'>
                  {i18n.t('qms.qms_inspection_detail_page.k32')}
                </Typography>
              </Box>
            )}
            {inspection.status === 'completed' && (
              <Box
                component='li'
                sx={{ display: 'flex', gap: 1.5 }}
              >
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {i18n.t('qms.inspectionDetail.k0')}
                </Typography>
                <Typography variant='body2'>
                  {i18n.t('qms.qms_inspection_detail_page.completed_33')}
                </Typography>
              </Box>
            )}
          </Box>
        </Paper>
      ),
    },
  ];

  return (
    <DetailPageTemplate
      emptyState={{ show: !loading && !inspection }}
      title={inspection.inspection_no}
      subtitle={inspection.product_name}
      detailItemName={inspection.inspection_no}
      onBack={() => navigate(QMS_PATHS.inspection)}
      headerContent={
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          <StatusBadge
            fsm='inspection'
            status={inspection.status}
          />
          <FSMActionButtons
            fsm='inspection'
            currentStatus={inspection.status}
            onAction={handleAction}
          />
        </Box>
      }
      tabs={tabs}
    />
  );
}
