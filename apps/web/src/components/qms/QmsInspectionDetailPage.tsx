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

  const reloadResults = useCallback(async (checkId: string) => {
    const res = await inspectionApi.getCheckResults(checkId);
    setCheckResults(res.data ?? []);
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
    // 实际项目应调用审批 API；此处仅占位
    void targetStatus;
    void requiresApproval;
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
                sx={{ p: 2, borderRadius: 2 }}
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
            sx={{ p: 2, borderRadius: 2 }}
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
          sx={{ p: 2, borderRadius: 2 }}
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
