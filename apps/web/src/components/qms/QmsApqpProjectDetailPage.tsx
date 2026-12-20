/**
 * APQP 项目详情页
 *
 * 包含：5 阶段进度 + 任务列表 + 风险登记 + 审批记录
 * 使用 StatusBadge + FSMActionButtons 组件。
 * 数据来自真实 API。
 */
import { useEffect, useMemo, useState } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import {
  Box,
  Paper,
  Grid,
  Typography,
  Button,
  Alert,
  Table,
  TableHead,
  TableBody,
  TableRow,
  TableCell,
  LinearProgress,
  useTheme,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogContentText,
  DialogActions,
  TextField,
  Snackbar,
} from '@mui/material';
import { ResponsiveContainer, RadarChart, PolarGrid, PolarAngleAxis, Radar } from 'recharts';
import { apqpApi } from '@/api/qms/apqp';
import { useAuth } from '@/hooks/useAuth';
import { extractErrorMessage } from '@/utils/errors';
import type { ApqpProject, ApqpPhase, ApqpTask, ApqpRisk, ApqpApproval } from '@/api/qms/types';
import { StatusBadge } from '@/components/qms/StatusBadge';
import { FSMActionButtons } from '@/components/qms/FSMActionButtons';
import { QMS_PATHS } from '@/module-configs/qms/config';
import { DetailPageTemplate } from '@/components/templates/DetailPageTemplate';
import { formatNumber } from '@/utils/format';
import i18n from '@/i18n';

function Field({ label, value }: { label: string; value: string }) {
  return (
    <Paper
      variant='outlined'
      sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
    >
      <Typography
        variant='caption'
        color='text.secondary'
        sx={{ display: 'block' }}
      >
        {label}
      </Typography>
      <Typography
        variant='body2'
        sx={{ mt: 0.5, fontWeight: 500 }}
      >
        {value}
      </Typography>
    </Paper>
  );
}

export default function QmsApqpProjectDetailPage() {
  const theme = useTheme();
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const [project, setProject] = useState<ApqpProject | null>(null);
  const [phases, setPhases] = useState<ApqpPhase[]>([]);
  const [tasks, setTasks] = useState<ApqpTask[]>([]);
  const [risks, setRisks] = useState<ApqpRisk[]>([]);
  const [approvals, setApprovals] = useState<ApqpApproval[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  // FSM 操作：选中的转换 + 审批意见 + 提交态
  const [pendingAction, setPendingAction] = useState<{
    targetStatus: string;
    requiresApproval: boolean;
  } | null>(null);
  const [actionComment, setActionComment] = useState('');
  const [actionSubmitting, setActionSubmitting] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const [feedback, setFeedback] = useState<{
    type: 'success' | 'error';
    message: string;
  } | null>(null);
  const { user } = useAuth();

  useEffect(() => {
    if (!id) {
      setLoading(false);
      return;
    }

    let cancelled = false;
    setLoading(true);
    setError(null);

    // 并行加载项目详情和关联数据
    Promise.all([
      apqpApi.getApqpProject(id),
      apqpApi.listApqpPhases(id),
      apqpApi.listApqpTasks({ project_id: id }),
      apqpApi.listApqpRisks({ project_id: id }),
      apqpApi.listApqpApprovals(id),
    ])
      .then(([projectRes, phasesRes, tasksRes, risksRes, approvalsRes]) => {
        if (!cancelled) {
          setProject(projectRes.data ?? null);
          setPhases(phasesRes.data ?? []);
          setTasks(tasksRes.data ?? []);
          setRisks(risksRes.data ?? []);
          setApprovals(approvalsRes.data ?? []);
          setLoading(false);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(err?.message ?? 'Failed to load APQP project');
          setLoading(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [id, reloadKey]);

  const radarData = useMemo(
    () =>
      phases.map((p) => ({
        phase: p.phase_name,
        progress: p.progress ?? 0,
      })),
    [phases]
  );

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

  if (!project) {
    return (
      <Box sx={{ p: 3 }}>
        <Alert
          severity='info'
          action={
            <Button
              color='inherit'
              size='small'
              onClick={() => navigate(QMS_PATHS.apqp)}
            >
              {i18n.t('pages.qms_apqp_project_detail_page.apqp_0')}
            </Button>
          }
        >
          {i18n.t('qms.qms_apqp_project_detail_page.apqp_4')}
        </Alert>
      </Box>
    );
  }

  /**
   * FSM 按钮点击：先收集审批意见，再按目标状态分派。
   * 后端四个写端点语义不同（transition 接受任意 target_status；approve 固定
   * in_pilot → in_production；complete 固定 in_production → completed；cancel 固定 → cancelled），
   * 所以不能一律走 transition。
   */
  const handleAction = (targetStatus: string, requiresApproval: boolean) => {
    setActionComment('');
    setPendingAction({ targetStatus, requiresApproval });
  };

  const handleSubmitAction = async () => {
    if (!pendingAction || !id) return;
    const operator = user?.username ?? '';
    if (!operator) {
      setFeedback({ type: 'error', message: i18n.t('qms.qms_apqp_project_detail_page.k40') });
      return;
    }
    setActionSubmitting(true);
    try {
      const payload = { operator, comment: actionComment.trim() || undefined };
      const { targetStatus } = pendingAction;
      if (targetStatus === 'cancelled') {
        await apqpApi.cancelApqpProject(id, payload);
      } else if (targetStatus === 'in_production') {
        await apqpApi.approveApqpProject(id, payload);
      } else if (targetStatus === 'completed') {
        await apqpApi.completeApqpProject(id, payload);
      } else {
        await apqpApi.transitionApqpStatus(id, { target_status: targetStatus, ...payload });
      }
      setPendingAction(null);
      setReloadKey((k) => k + 1);
      setFeedback({ type: 'success', message: i18n.t('qms.qms_apqp_project_detail_page.k36') });
    } catch (err) {
      setFeedback({
        type: 'error',
        message: extractErrorMessage(err) || i18n.t('qms.qms_apqp_project_detail_page.k41'),
      });
    } finally {
      setActionSubmitting(false);
    }
  };

  const infoFields = [
    { label: i18n.t('qms.qms_apqp_project_detail_page.k6'), value: project.project_no },
    { label: i18n.t('qms.qms_apqp_project_detail_page.k7'), value: project.product_name ?? '-' },
    { label: i18n.t('qms.qms_apqp_project_detail_page.k8'), value: project.customer ?? '-' },
    { label: i18n.t('qms.qms_apqp_project_detail_page.k9'), value: project.leader ?? '-' },
    { label: i18n.t('qms.qms_apqp_project_detail_page.k10'), value: project.current_phase ?? '-' },
    {
      label: i18n.t('qms.qms_apqp_project_detail_page.k11'),
      value: project.progress != null ? `${formatNumber(project.progress, 0)}%` : '-',
    },
    { label: i18n.t('qms.qms_apqp_project_detail_page.k12'), value: project.risklevel ?? '-' },
    {
      label: i18n.t('qms.qms_apqp_project_detail_page.k13'),
      value: project.target_date ? new Date(project.target_date).toLocaleDateString('zh-CN') : '-',
    },
  ];

  const tabs = [
    {
      id: 'phases',
      label: i18n.t('qms.qms_apqp_project_detail_page.k0'),
      content: (
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
          <Grid
            container
            spacing={2}
          >
            {infoFields.map((field) => (
              <Grid
                size={{ xs: 12, md: 6, lg: 3 }}
                key={field.label}
              >
                <Field
                  label={field.label}
                  value={field.value}
                />
              </Grid>
            ))}
          </Grid>

          <Grid
            container
            spacing={2}
          >
            <Grid size={{ xs: 12, md: 6 }}>
              <Paper
                variant='outlined'
                sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
              >
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 2, fontWeight: 600 }}
                >
                  {i18n.t('qms.qms_apqp_project_detail_page.k14')}
                </Typography>
                <ResponsiveContainer
                  width='100%'
                  height={280}
                >
                  <RadarChart data={radarData}>
                    <PolarGrid />
                    <PolarAngleAxis
                      dataKey='phase'
                      fontSize={10}
                    />
                    <Radar
                      dataKey='progress'
                      stroke={theme.palette.secondary.dark}
                      fill={theme.palette.secondary.dark}
                      fillOpacity={0.5}
                    />
                  </RadarChart>
                </ResponsiveContainer>
              </Paper>
            </Grid>
            <Grid size={{ xs: 12, md: 6 }}>
              <Paper
                variant='outlined'
                sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
              >
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 2, fontWeight: 600 }}
                >
                  {i18n.t('qms.qms_apqp_project_detail_page.k15')}
                </Typography>
                <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                  {phases.map((p) => (
                    <Paper
                      key={p.id}
                      variant='outlined'
                      sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
                    >
                      <Box
                        sx={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          mb: 1,
                        }}
                      >
                        <Typography variant='body2'>
                          {p.phase_code} {p.phase_name}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {p.status}
                        </Typography>
                      </Box>
                      <LinearProgress
                        variant='determinate'
                        value={p.progress ?? 0}
                        sx={{ height: 8, borderRadius: 'var(--radius-sm, 4px)' }}
                      />
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ display: 'block', mt: 0.5 }}
                      >
                        {i18n.t('pages.qms_apqp_project_detail_page.k0')}
                      </Typography>
                    </Paper>
                  ))}
                </Box>
              </Paper>
            </Grid>
          </Grid>
        </Box>
      ),
    },
    {
      id: 'tasks',
      label: i18n.t('qms.qms_apqp_project_detail_page.k1'),
      content: (
        <Paper
          variant='outlined'
          sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
        >
          <Typography
            variant='subtitle2'
            sx={{ mb: 2, fontWeight: 600 }}
          >
            {i18n.t('qms.qms_apqp_project_detail_page.k16')}
          </Typography>
          {tasks.length === 0 ? (
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t('qms.qms_apqp_project_detail_page.k17')}
            </Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k18')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k19')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k20')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k21')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k22')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {tasks.map((t) => (
                  <TableRow key={t.id}>
                    <TableCell sx={{ fontWeight: 500 }}>{t.task_name}</TableCell>
                    <TableCell>{t.deliverable ?? '-'}</TableCell>
                    <TableCell>{t.assignee ?? '-'}</TableCell>
                    <TableCell>
                      {t.due_date ? new Date(t.due_date).toLocaleDateString('zh-CN') : '-'}
                    </TableCell>
                    <TableCell>{t.status}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </Paper>
      ),
    },
    {
      id: 'risks',
      label: i18n.t('qms.qms_apqp_project_detail_page.k2'),
      content: (
        <Paper
          variant='outlined'
          sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
        >
          <Typography
            variant='subtitle2'
            sx={{ mb: 2, fontWeight: 600 }}
          >
            {i18n.t('qms.qms_apqp_project_detail_page.k23')}
          </Typography>
          {risks.length === 0 ? (
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t('qms.qms_apqp_project_detail_page.k24')}
            </Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k25')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k26')}</TableCell>
                  <TableCell>S</TableCell>
                  <TableCell>O</TableCell>
                  <TableCell>D</TableCell>
                  <TableCell>RPN</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k27')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {risks.map((r) => (
                  <TableRow key={r.id}>
                    <TableCell sx={{ fontWeight: 500 }}>{r.risk_name}</TableCell>
                    <TableCell>{r.risk_category ?? '-'}</TableCell>
                    <TableCell>{r.severity ?? '-'}</TableCell>
                    <TableCell>{r.occurrence ?? '-'}</TableCell>
                    <TableCell>{r.detection ?? '-'}</TableCell>
                    <TableCell sx={{ fontWeight: 700 }}>{r.rpn ?? '-'}</TableCell>
                    <TableCell>{r.status}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </Paper>
      ),
    },
    {
      id: 'approvals',
      label: i18n.t('qms.qms_apqp_project_detail_page.k3'),
      content: (
        <Paper
          variant='outlined'
          sx={{ p: 2, borderRadius: 'var(--radius-md, 8px)' }}
        >
          <Typography
            variant='subtitle2'
            sx={{ mb: 2, fontWeight: 600 }}
          >
            {i18n.t('qms.qms_apqp_project_detail_page.k28')}
          </Typography>
          {approvals.length === 0 ? (
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t('qms.qms_apqp_project_detail_page.k29')}
            </Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k30')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k31')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k32')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k33')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k34')}</TableCell>
                  <TableCell>{i18n.t('qms.qms_apqp_project_detail_page.k35')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {approvals.map((a) => (
                  <TableRow key={a.id}>
                    <TableCell sx={{ fontWeight: 500 }}>{a.approval_type}</TableCell>
                    <TableCell>{a.applicant ?? '-'}</TableCell>
                    <TableCell>{a.approver ?? '-'}</TableCell>
                    <TableCell>
                      {a.submitted_at ? new Date(a.submitted_at).toLocaleDateString('zh-CN') : '-'}
                    </TableCell>
                    <TableCell>
                      {a.approved_at ? new Date(a.approved_at).toLocaleDateString('zh-CN') : '-'}
                    </TableCell>
                    <TableCell>{a.status ?? '-'}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </Paper>
      ),
    },
  ];

  return (
    <>
      <DetailPageTemplate
        emptyState={{ show: !loading && !project }}
        title={project.project_no}
        subtitle={project.project_name}
        detailItemName={project.project_no}
        onBack={() => navigate(QMS_PATHS.apqp)}
        headerContent={
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <StatusBadge
              fsm='apqp'
              status={project.status ?? 'planning'}
            />
            <FSMActionButtons
              fsm='apqp'
              currentStatus={project.status ?? 'planning'}
              onAction={handleAction}
            />
          </Box>
        }
        tabs={tabs}
        defaultTab='phases'
      />

      <Dialog
        open={!!pendingAction}
        onClose={() => {
          if (!actionSubmitting) setPendingAction(null);
        }}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('qms.qms_apqp_project_detail_page.k37')}</DialogTitle>
        <DialogContent>
          <DialogContentText sx={{ mb: 2 }}>
            {i18n.t('qms.qms_apqp_project_detail_page.k38')}
            <strong>{pendingAction?.targetStatus ?? ''}</strong>
          </DialogContentText>
          <TextField
            fullWidth
            multiline
            minRows={2}
            label={i18n.t('qms.qms_apqp_project_detail_page.k39')}
            value={actionComment}
            onChange={(e) => setActionComment(e.target.value)}
            disabled={actionSubmitting}
          />
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => setPendingAction(null)}
            disabled={actionSubmitting}
          >
            {i18n.t('qms.qms_apqp_project_detail_page.k42')}
          </Button>
          <Button
            variant='contained'
            onClick={() => void handleSubmitAction()}
            disabled={actionSubmitting}
          >
            {i18n.t('qms.qms_apqp_project_detail_page.k43')}
          </Button>
        </DialogActions>
      </Dialog>

      <Snackbar
        open={!!feedback}
        autoHideDuration={6000}
        onClose={() => setFeedback(null)}
        anchorOrigin={{ vertical: 'bottom', horizontal: 'center' }}
      >
        <Alert
          severity={feedback?.type ?? 'info'}
          onClose={() => setFeedback(null)}
          variant='filled'
        >
          {feedback?.message ?? ''}
        </Alert>
      </Snackbar>
    </>
  );
}
