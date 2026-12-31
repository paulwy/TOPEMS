/**
 * 审核计划详情页
 *
 * 包含：基本信息 + 审核任务列表 + 发现项列表
 * 使用 StatusBadge + FSMActionButtons 组件。
 * 数据来自真实 API。
 */
import { designTokens, LINE_HEIGHT } from '@topems/tokens';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import {
  Alert,
  Box,
  Button,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Grid,
  InputLabel,
  MenuItem,
  Paper,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { auditApi } from '@/api/qms/audit';
import type { AuditPlan, AuditTask, AuditFinding } from '@/api/qms/types';
import { StatusBadge } from '@/components/qms/StatusBadge';
import { FSMActionButtons } from '@/components/qms/FSMActionButtons';
import { QMS_PATHS } from '@/module-configs/qms/config';
import {
  DetailPageTemplate,
  type TabConfig,
  type DetailField,
} from '@/components/templates/DetailPageTemplate';
import i18n from '@/i18n';
import { useNotificationStore } from '@/store';

function formatDate(date?: string) {
  if (!date) return '-';
  return new Date(date).toLocaleDateString('zh-CN');
}

function DetailFieldItem({ label, value }: DetailField) {
  return (
    <Paper
      variant='outlined'
      sx={{ p: 2, height: '100%' }}
    >
      <InputLabel sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}>
        {label}
      </InputLabel>
      <Typography sx={{ fontWeight: 'medium', mt: 0.5 }}>{value}</Typography>
    </Paper>
  );
}

export default function QmsAuditPlanDetailPage() {
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const [plan, setPlan] = useState<AuditPlan | null>(null);
  const [tasks, setTasks] = useState<AuditTask[]>([]);
  const [findings, setFindings] = useState<AuditFinding[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const addNotification = useNotificationStore((state) => state.addNotification);

  // 新增审核任务：后端 POST /audit-plans/{plan_id}/tasks，入参只有 title/description/auditor
  const [taskDialogOpen, setTaskDialogOpen] = useState(false);
  const [taskForm, setTaskForm] = useState({ title: '', description: '', auditor: '' });
  // 新增发现项：必须是某个任务的子项，故先选任务
  const [findingDialogOpen, setFindingDialogOpen] = useState(false);
  const [findingForm, setFindingForm] = useState({
    task_id: '',
    title: '',
    description: '',
    severity: 'minor',
    category: '',
    recommendation: '',
    responsible: '',
    target_date: '',
  });
  const [submitError, setSubmitError] = useState<string | null>(null);

  const submitTask = async () => {
    if (!taskForm.title.trim()) {
      setSubmitError(i18n.t('qms.qms_audit_plan_detail_page.k35'));
      return;
    }
    setSubmitError(null);
    try {
      await auditApi.createAuditTask(id ?? '', {
        title: taskForm.title.trim(),
        description: taskForm.description.trim() || undefined,
        auditor: taskForm.auditor.trim() || undefined,
      });
      setTaskDialogOpen(false);
      setTaskForm({ title: '', description: '', auditor: '' });
      addNotification({
        type: 'success',
        title: i18n.t('qms.qms_audit_plan_detail_page.k29'),
        message: taskForm.title.trim(),
      });
      await loadAll();
    } catch (err) {
      setSubmitError(
        err instanceof Error ? err.message : i18n.t('qms.qms_audit_plan_detail_page.k31')
      );
    }
  };

  const submitFinding = async () => {
    if (!findingForm.task_id) {
      setSubmitError(i18n.t('qms.qms_audit_plan_detail_page.k36'));
      return;
    }
    if (!findingForm.title.trim()) {
      setSubmitError(i18n.t('qms.qms_audit_plan_detail_page.k35'));
      return;
    }
    setSubmitError(null);
    try {
      await auditApi.createAuditFinding(findingForm.task_id, {
        title: findingForm.title.trim(),
        description: findingForm.description.trim() || undefined,
        severity: findingForm.severity || undefined,
        category: findingForm.category.trim() || undefined,
        recommendation: findingForm.recommendation.trim() || undefined,
        responsible: findingForm.responsible.trim() || undefined,
        target_date: findingForm.target_date || undefined,
      });
      setFindingDialogOpen(false);
      setFindingForm((f) => ({
        ...f,
        title: '',
        description: '',
        category: '',
        recommendation: '',
        responsible: '',
        target_date: '',
      }));
      addNotification({
        type: 'success',
        title: i18n.t('qms.qms_audit_plan_detail_page.k34'),
        message: findingForm.title.trim(),
      });
      await loadAll();
    } catch (err) {
      setSubmitError(
        err instanceof Error ? err.message : i18n.t('qms.qms_audit_plan_detail_page.k31')
      );
    }
  };

  const loadAll = useCallback(async () => {
    if (!id) {
      setLoading(false);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      // 先并行获取 plan 和 tasks
      const [planRes, tasksRes] = await Promise.all([
        auditApi.getAuditPlan(id),
        auditApi.listAuditTasks(id),
      ]);
      const taskList = tasksRes.data ?? [];
      setPlan(planRes.data ?? null);
      setTasks(taskList);

      // 根据 tasks 的 id 获取所有 findings
      if (taskList.length > 0) {
        const results = await Promise.all(
          taskList.map((task) => auditApi.listAuditFindings(task.id))
        );
        setFindings(results.flatMap((res) => res.data ?? []));
      } else {
        setFindings([]);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load audit plan');
    } finally {
      setLoading(false);
    }
  }, [id]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const handleAction = async (targetStatus: string, _requiresApproval: boolean) => {
    if (!plan) return;
    try {
      if (targetStatus === 'scheduled') {
        await auditApi.scheduleAuditPlan(plan.id);
      } else if (targetStatus === 'in_progress') {
        await auditApi.startAuditPlan(plan.id);
      } else if (targetStatus === 'completed') {
        // 后端 complete_audit_plan 是直接置 completed，不带审批校验
        await auditApi.completeAuditPlan(plan.id);
      } else if (targetStatus === 'cancelled') {
        // 审核计划不做删除（审计留痕），误建/中止走 cancel，由后端 FSM 校验前置状态
        await auditApi.cancelAuditPlan(plan.id);
      } else {
        return;
      }
      addNotification({
        type: 'success',
        title: i18n.t('qms.qms_audit_plan_detail_page.k30'),
        message: plan.plan_no,
      });
      await loadAll();
    } catch (err) {
      addNotification({
        type: 'error',
        title: i18n.t('qms.qms_audit_plan_detail_page.k31'),
        message: err instanceof Error ? err.message : '',
      });
    }
  };

  const handleBack = () => {
    navigate(QMS_PATHS.auditManagement);
  };

  const tabs = useMemo<TabConfig[]>(() => {
    if (!plan) return [];
    // 字段严格取自后端 qms::models::AuditPlan（qa_audit_plans 真实列）。
    // 历史版本展示的 主审核员/涉及部门/审核组成员 在该表里没有列，永远是空值。
    const basicInfoFields: DetailField[] = [
      { label: i18n.t('qms.qms_audit_plan_detail_page.k5'), value: plan.plan_no },
      { label: i18n.t('qms.qms_audit_plan_detail_page.k6'), value: plan.audit_type },
      { label: i18n.t('qms.qms_audit_plan_detail_page.k8'), value: plan.scope ?? '-' },
      { label: i18n.t('qms.qms_audit_plan_detail_page.k47'), value: plan.standard_id ?? '-' },
      {
        label: i18n.t('qms.qms_audit_plan_detail_page.k11'),
        value: formatDate(plan.scheduled_start ?? ''),
      },
      {
        label: i18n.t('qms.qms_audit_plan_detail_page.k12'),
        value: formatDate(plan.scheduled_end ?? ''),
      },
      {
        label: i18n.t('qms.qms_audit_plan_detail_page.k48'),
        value: formatDate(plan.actual_start ?? ''),
      },
      {
        label: i18n.t('qms.qms_audit_plan_detail_page.k49'),
        value: formatDate(plan.actual_end ?? ''),
      },
      { label: i18n.t('qms.qms_audit_plan_detail_page.k50'), value: plan.created_by ?? '-' },
    ];

    return [
      {
        id: 'info',
        label: i18n.t('qms.qms_audit_plan_detail_page.k0'),
        content: (
          <Grid
            container
            spacing={2}
          >
            {basicInfoFields.map((field) => (
              <Grid
                size={{ xs: 12, md: 6 }}
                key={field.label}
              >
                <DetailFieldItem
                  label={field.label}
                  value={field.value}
                />
              </Grid>
            ))}
            <Grid size={{ xs: 12 }}>
              <Paper
                variant='outlined'
                sx={{ p: 3 }}
              >
                <InputLabel
                  sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
                >
                  {i18n.t('qms.qms_audit_plan_detail_page.k13')}
                </InputLabel>
                <Typography sx={{ mt: 1, lineHeight: LINE_HEIGHT.relaxed }}>
                  {plan.description ?? '-'}
                </Typography>
              </Paper>
            </Grid>
          </Grid>
        ),
      },
      {
        id: 'tasks',
        label: i18n.t('qms.qms_audit_plan_detail_page.k1'),
        badge: tasks.length,
        content: (
          <Box>
            <Box
              sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 2 }}
            >
              <Typography
                variant='subtitle1'
                sx={{ fontWeight: 600 }}
              >
                {i18n.t('qms.qms_audit_plan_detail_page.k14')}
              </Typography>
              <Button
                size='small'
                variant='outlined'
                onClick={() => {
                  setSubmitError(null);
                  setTaskDialogOpen(true);
                }}
              >
                {i18n.t('qms.qms_audit_plan_detail_page.k38')}
              </Button>
            </Box>
            {tasks.length === 0 ? (
              <Typography color='text.secondary'>
                {i18n.t('qms.qms_audit_plan_detail_page.k15')}
              </Typography>
            ) : (
              <TableContainer component={Paper}>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k16')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k37')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k18')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k20')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k21')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {tasks.map((t) => (
                      <TableRow key={t.id}>
                        <TableCell sx={{ fontWeight: 'medium' }}>{t.task_no}</TableCell>
                        <TableCell>{t.title}</TableCell>
                        <TableCell>{t.auditor ?? '-'}</TableCell>
                        <TableCell>{t.finding_count ?? 0}</TableCell>
                        <TableCell>{t.status}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </Box>
        ),
      },
      {
        id: 'findings',
        label: i18n.t('qms.qms_audit_plan_detail_page.k2'),
        badge: findings.length,
        content: (
          <Box>
            <Box
              sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 2 }}
            >
              <Typography
                variant='subtitle1'
                sx={{ fontWeight: 600 }}
              >
                {i18n.t('qms.qms_audit_plan_detail_page.k22')}
              </Typography>
              <Button
                size='small'
                variant='outlined'
                onClick={() => {
                  setSubmitError(null);
                  setFindingForm((f) => ({ ...f, task_id: tasks[0]?.id ?? '' }));
                  setFindingDialogOpen(true);
                }}
              >
                {i18n.t('qms.qms_audit_plan_detail_page.k39')}
              </Button>
            </Box>
            {findings.length === 0 ? (
              <Typography color='text.secondary'>
                {i18n.t('qms.qms_audit_plan_detail_page.k23')}
              </Typography>
            ) : (
              <TableContainer component={Paper}>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k24')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k25')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k26')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k27')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_audit_plan_detail_page.k28')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {findings.map((f) => (
                      <TableRow key={f.id}>
                        <TableCell sx={{ fontWeight: 'medium' }}>{f.finding_no}</TableCell>
                        <TableCell>{f.title}</TableCell>
                        <TableCell>{f.severity ?? '-'}</TableCell>
                        <TableCell>{f.category ?? '-'}</TableCell>
                        <TableCell>{f.status}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </Box>
        ),
      },
    ];
  }, [findings, plan, tasks]);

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

  if (!plan) {
    return (
      <Box sx={{ p: 3 }}>
        <Alert
          severity='warning'
          action={
            <Button
              color='inherit'
              size='small'
              onClick={handleBack}
            >
              {i18n.t('pages.qms_audit_plan_detail_page.k0')}
            </Button>
          }
        >
          {i18n.t('qms.qms_audit_plan_detail_page.k3')}
        </Alert>
      </Box>
    );
  }

  return (
    <DetailPageTemplate
      emptyState={{ show: !loading && !plan }}
      title={plan.plan_no}
      subtitle={plan.title}
      onBack={handleBack}
      tabs={tabs}
      headerContent={
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, flexWrap: 'wrap' }}>
          <StatusBadge
            fsm='audit_plan'
            status={plan.status}
          />
          <FSMActionButtons
            fsm='audit_plan'
            currentStatus={plan.status}
            onAction={handleAction}
          />
          <Dialog
            open={taskDialogOpen}
            onClose={() => setTaskDialogOpen(false)}
            fullWidth
            maxWidth='sm'
          >
            <DialogTitle>{i18n.t('qms.qms_audit_plan_detail_page.k38')}</DialogTitle>
            <DialogContent dividers>
              <Box sx={{ display: 'grid', gap: 2, pt: 1 }}>
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k37')}
                  value={taskForm.title}
                  onChange={(e) => setTaskForm((f) => ({ ...f, title: e.target.value }))}
                  required
                  size='small'
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k18')}
                  value={taskForm.auditor}
                  onChange={(e) => setTaskForm((f) => ({ ...f, auditor: e.target.value }))}
                  size='small'
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k41')}
                  value={taskForm.description}
                  onChange={(e) => setTaskForm((f) => ({ ...f, description: e.target.value }))}
                  size='small'
                  multiline
                  minRows={2}
                  slotProps={{ inputLabel: { shrink: true } }}
                />
              </Box>
              {submitError && (
                <Typography
                  sx={{ mt: 2, color: 'error.main' }}
                  variant='body2'
                >
                  {submitError}
                </Typography>
              )}
            </DialogContent>
            <DialogActions>
              <Button onClick={() => setTaskDialogOpen(false)}>
                {i18n.t('qms.qms_audit_plan_detail_page.k46')}
              </Button>
              <Button
                variant='contained'
                onClick={() => void submitTask()}
              >
                {i18n.t('qms.qms_audit_plan_detail_page.k45')}
              </Button>
            </DialogActions>
          </Dialog>
          <Dialog
            open={findingDialogOpen}
            onClose={() => setFindingDialogOpen(false)}
            fullWidth
            maxWidth='sm'
          >
            <DialogTitle>{i18n.t('qms.qms_audit_plan_detail_page.k39')}</DialogTitle>
            <DialogContent dividers>
              <Box sx={{ display: 'grid', gap: 2, pt: 1 }}>
                <TextField
                  select
                  label={i18n.t('qms.qms_audit_plan_detail_page.k40')}
                  value={findingForm.task_id}
                  onChange={(e) => setFindingForm((f) => ({ ...f, task_id: e.target.value }))}
                  required
                  size='small'
                  slotProps={{ inputLabel: { shrink: true } }}
                >
                  {tasks.map((t) => (
                    <MenuItem
                      key={t.id}
                      value={t.id}
                    >
                      {t.task_no} · {t.title}
                    </MenuItem>
                  ))}
                </TextField>
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k37')}
                  value={findingForm.title}
                  onChange={(e) => setFindingForm((f) => ({ ...f, title: e.target.value }))}
                  required
                  size='small'
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  select
                  label={i18n.t('qms.qms_audit_plan_detail_page.k26')}
                  value={findingForm.severity}
                  onChange={(e) => setFindingForm((f) => ({ ...f, severity: e.target.value }))}
                  size='small'
                  slotProps={{ inputLabel: { shrink: true } }}
                >
                  <MenuItem value='minor'>minor</MenuItem>
                  <MenuItem value='major'>major</MenuItem>
                  <MenuItem value='critical'>critical</MenuItem>
                </TextField>
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k27')}
                  value={findingForm.category}
                  onChange={(e) => setFindingForm((f) => ({ ...f, category: e.target.value }))}
                  size='small'
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k41')}
                  value={findingForm.description}
                  onChange={(e) => setFindingForm((f) => ({ ...f, description: e.target.value }))}
                  size='small'
                  multiline
                  minRows={2}
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k42')}
                  value={findingForm.recommendation}
                  onChange={(e) =>
                    setFindingForm((f) => ({ ...f, recommendation: e.target.value }))
                  }
                  size='small'
                  multiline
                  minRows={2}
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k43')}
                  value={findingForm.responsible}
                  onChange={(e) => setFindingForm((f) => ({ ...f, responsible: e.target.value }))}
                  size='small'
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  label={i18n.t('qms.qms_audit_plan_detail_page.k44')}
                  type='date'
                  value={findingForm.target_date}
                  onChange={(e) => setFindingForm((f) => ({ ...f, target_date: e.target.value }))}
                  size='small'
                  slotProps={{ inputLabel: { shrink: true } }}
                />
              </Box>
              {submitError && (
                <Typography
                  sx={{ mt: 2, color: 'error.main' }}
                  variant='body2'
                >
                  {submitError}
                </Typography>
              )}
            </DialogContent>
            <DialogActions>
              <Button onClick={() => setFindingDialogOpen(false)}>
                {i18n.t('qms.qms_audit_plan_detail_page.k46')}
              </Button>
              <Button
                variant='contained'
                onClick={() => void submitFinding()}
              >
                {i18n.t('qms.qms_audit_plan_detail_page.k45')}
              </Button>
            </DialogActions>
          </Dialog>
        </Box>
      }
    />
  );
}
