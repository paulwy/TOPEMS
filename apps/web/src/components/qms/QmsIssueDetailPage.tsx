/**
 * 质量问题详情页
 *
 * 包含：基本信息 + 纠正措施列表（含 8D 关联提示）
 * 使用 StatusBadge + FSMActionButtons 组件。
 * 数据来自真实 API。
 */
import { designTokens, LINE_HEIGHT } from '@topems/tokens';
import { useEffect, useMemo, useState } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import {
  Alert,
  Box,
  Button,
  Grid,
  InputLabel,
  Paper,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
  useTheme,
} from '@mui/material';
import { issueApi } from '@/api/qms/issue';
import { improvementApi } from '@/api/qms/improvement';
import { eightDApi } from '@/api/qms/eightD';
import type { QualityIssue, QualityImprovement, EightDReport } from '@/api/qms/types';
import { StatusBadge } from '@/components/qms/StatusBadge';
import { FSMActionButtons } from '@/components/qms/FSMActionButtons';
import { QMS_PATHS } from '@/module-configs/qms/config';
import { useNotificationStore } from '@/store';
import {
  DetailPageTemplate,
  type TabConfig,
  type DetailField,
} from '@/components/templates/DetailPageTemplate';
import i18n from '@/i18n';

function getSeverityLabels(): Record<string, string> {
  return {
    critical: i18n.t('qms.qms_issue_detail_page.k0'),
    major: i18n.t('qms.qms_issue_detail_page.k1'),
    minor: i18n.t('qms.qms_issue_detail_page.k2'),
    low: i18n.t('qms.qms_issue_detail_page.k3'),
  };
}

function formatDate(date?: string) {
  if (!date) return '-';
  return new Date(date).toLocaleDateString('zh-CN');
}

function formatDateTime(date?: string) {
  if (!date) return '-';
  return new Date(date).toLocaleString('zh-CN');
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

export default function QmsIssueDetailPage() {
  const theme = useTheme();
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const [issue, setIssue] = useState<QualityIssue | null>(null);
  const [improvements, setImprovements] = useState<QualityImprovement[]>([]);
  const [eightDReports, setEightDReports] = useState<EightDReport[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!id) {
      setLoading(false);
      return;
    }

    let cancelled = false;
    setLoading(true);
    setError(null);

    // 并行加载 issue 详情、improvements 和 eightDReports
    Promise.all([
      issueApi.getIssue(id),
      improvementApi.listImprovements(),
      eightDApi.listEightDReports(),
    ])
      .then(([issueRes, improvementsRes, eightDRes]) => {
        if (cancelled) return;
        setIssue(issueRes.data ?? null);
        // 通过 issue_id 过滤 improvements
        setImprovements((improvementsRes.data ?? []).filter((imp) => imp.issue_id === id));
        // 通过 relatedIssueId 过滤 eightDReports
        setEightDReports((eightDRes.data ?? []).filter((report) => report.relatedIssueId === id));
        setLoading(false);
      })
      .catch((err) => {
        if (!cancelled) {
          setError(err?.message ?? 'Failed to load quality issue');
          setLoading(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [id]);

  const { addNotification } = useNotificationStore();
  const [busy, setBusy] = useState(false);

  const handleAction = async (targetStatus: string, requiresApproval: boolean) => {
    if (!issue) return;
    if (requiresApproval) {
      // resolved → closed 需审批（后端 /issues/{id}/approval/approve），详情页不绕过审批
      addNotification({
        type: 'info',
        message: i18n.t('qms.qms_issue_detail_page.approval_required'),
      });
      return;
    }
    setBusy(true);
    try {
      // resolved 有专用端点（会写 resolved_at），其余状态走 PUT 的 status 字段
      const res =
        targetStatus === 'resolved'
          ? await issueApi.resolveIssue(issue.id)
          : await issueApi.updateIssue(issue.id, { ...issue, status: targetStatus });
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('qms.qms_issue_detail_page.status_update_failed'));
      }
      setIssue(res.data);
      addNotification({
        type: 'success',
        message: i18n.t('qms.qms_issue_detail_page.status_updated'),
      });
    } catch (err) {
      addNotification({
        type: 'error',
        message:
          err instanceof Error
            ? err.message
            : i18n.t('qms.qms_issue_detail_page.status_update_failed'),
      });
    } finally {
      setBusy(false);
    }
  };

  const handleBack = () => {
    navigate(QMS_PATHS.nonconformance);
  };

  const tabs = useMemo<TabConfig[]>(() => {
    if (!issue) return [];
    const basicInfoFields: DetailField[] = [
      { label: i18n.t('qms.qms_issue_detail_page.k8'), value: issue.issue_no },
      {
        label: i18n.t('qms.qms_issue_detail_page.k9'),
        value: getSeverityLabels()[issue.severity] ?? issue.severity,
      },
      { label: i18n.t('qms.qms_issue_detail_page.k10'), value: issue.category },
      { label: i18n.t('qms.qms_issue_detail_page.k11'), value: issue.assignee },
      { label: i18n.t('qms.qms_issue_detail_page.k12'), value: formatDate(issue.due_date) },
      { label: i18n.t('qms.qms_issue_detail_page.k13'), value: formatDateTime(issue.closed_at) },
    ];

    return [
      {
        id: 'info',
        label: i18n.t('qms.qms_issue_detail_page.k4'),
        content: (
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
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
            </Grid>
            <Paper
              variant='outlined'
              sx={{ p: 3 }}
            >
              <InputLabel
                sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
              >
                {i18n.t('qms.qms_issue_detail_page.k14')}
              </InputLabel>
              <Typography sx={{ mt: 1, lineHeight: LINE_HEIGHT.relaxed }}>
                {issue.description}
              </Typography>
            </Paper>
            {issue.resolution && (
              <Paper
                variant='outlined'
                sx={{
                  p: 3,
                  bgcolor: theme.palette.success[50],
                  borderColor: theme.palette.success[200],
                }}
              >
                <InputLabel
                  sx={{
                    fontSize: designTokens.typography.fontSize.xs,
                    color: theme.palette.success[700],
                  }}
                >
                  {i18n.t('qms.qms_issue_detail_page.k15')}
                </InputLabel>
                <Typography
                  sx={{ mt: 1, color: theme.palette.success[800], lineHeight: LINE_HEIGHT.relaxed }}
                >
                  {issue.resolution}
                </Typography>
              </Paper>
            )}
            {eightDReports.length > 0 && (
              <Paper
                variant='outlined'
                sx={{ p: 3 }}
              >
                <Typography
                  variant='subtitle2'
                  sx={{ fontWeight: 600, mb: 1 }}
                >
                  {i18n.t('qms.qms_issue_detail_page.8d_16')}
                </Typography>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {i18n.t('pages.qms_issue_detail_page.k0')} {eightDReports.length}{' '}
                  {i18n.t('pages.qms_issue_detail_page.k1')}
                </Typography>
              </Paper>
            )}
          </Box>
        ),
      },
      {
        id: 'actions',
        label: i18n.t('qms.qms_issue_detail_page.k5'),
        content: (
          <Box>
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600, mb: 2 }}
            >
              {i18n.t('qms.qms_issue_detail_page.k17')}
            </Typography>
            {improvements.length === 0 ? (
              <Typography color='text.secondary'>
                {i18n.t('qms.qms_issue_detail_page.k18')}
              </Typography>
            ) : (
              <TableContainer component={Paper}>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('qms.qms_issue_detail_page.k19')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_issue_detail_page.k20')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_issue_detail_page.k21')}</TableCell>
                      <TableCell>{i18n.t('qms.qms_issue_detail_page.k22')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {improvements.map((im) => (
                      <TableRow key={im.id}>
                        <TableCell sx={{ fontWeight: 'medium' }}>{im.improvement_no}</TableCell>
                        <TableCell>{im.title}</TableCell>
                        <TableCell>{im.assignee}</TableCell>
                        <TableCell>{im.status}</TableCell>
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
  }, [eightDReports.length, improvements, issue]);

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

  if (!issue) {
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
              {i18n.t('pages.qms_issue_detail_page.k0')}
            </Button>
          }
        >
          {i18n.t('qms.qms_issue_detail_page.k6')}
        </Alert>
      </Box>
    );
  }

  return (
    <DetailPageTemplate
      emptyState={{ show: !loading && !issue }}
      title={issue.issue_no}
      subtitle={issue.title}
      onBack={handleBack}
      tabs={tabs}
      headerContent={
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, flexWrap: 'wrap' }}>
          <StatusBadge
            fsm='issue'
            status={issue.status}
          />
          <FSMActionButtons
            fsm='issue'
            currentStatus={issue.status}
            onAction={handleAction}
            disabled={busy}
          />
        </Box>
      }
    />
  );
}
