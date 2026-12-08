import React, { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import {
  Button,
  Card,
  CardContent,
  CardHeader,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  LinearProgress,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { StatusBadge } from '@/components/common';
import { useNotification } from '@/hooks/useNotification';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { riskApi } from '@/api/pm';
import type { ProjectRisk } from '@/api/pm';

/** 状态机来自 svc/pm `project_risk_status.rs`：identified → mitigated / closed；mitigated → identified / closed；closed 终态。 */
const RISK_STATUSES = ['identified', 'mitigated', 'closed'] as const;
type RiskStatus = (typeof RISK_STATUSES)[number];

const NEXT_STATUS: Record<RiskStatus, RiskStatus[]> = {
  identified: ['mitigated', 'closed'],
  mitigated: ['identified', 'closed'],
  closed: [],
};

const LIKELIHOOD_OPTIONS = [1, 2, 3, 4, 5] as const;

interface PmRiskPanelProps {
  projectId: string;
}

interface RiskCreateForm {
  risk_name: string;
  risk_category: string;
  likelihood: string;
  impact: string;
  owner: string;
  response_due_date: string;
  mitigation_strategy: string;
  contingency_plan: string;
}

interface RiskEventForm {
  event_type: string;
  event_description: string;
  reported_by: string;
}

const EMPTY_CREATE: RiskCreateForm = {
  risk_name: '',
  risk_category: '',
  likelihood: '3',
  impact: '3',
  owner: '',
  response_due_date: '',
  mitigation_strategy: '',
  contingency_plan: '',
};

const EMPTY_EVENT: RiskEventForm = { event_type: '', event_description: '', reported_by: '' };

const riskScoreOf = (form: RiskCreateForm): number => {
  const likelihood = Number(form.likelihood) || 0;
  const impact = Number(form.impact) || 0;
  return likelihood * impact;
};

/** 与 svc/pm `risk_level_from_score` 的分档一致（1–25 分四档）。 */
const levelOf = (score: number): 'low' | 'medium' | 'high' | 'extreme' => {
  if (score >= 17) return 'extreme';
  if (score >= 11) return 'high';
  if (score >= 5) return 'medium';
  return 'low';
};

const PmRiskPanel: React.FC<PmRiskPanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState<RiskCreateForm>(EMPTY_CREATE);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [eventTarget, setEventTarget] = useState<ProjectRisk | null>(null);
  const [eventForm, setEventForm] = useState<RiskEventForm>(EMPTY_EVENT);

  const risksQuery = useQuery({
    queryKey: [...baseKey, 'risks'],
    queryFn: () => riskApi.list(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const risks = useMemo<ProjectRisk[]>(
    () => (risksQuery.data?.success && risksQuery.data.data ? risksQuery.data.data : []),
    [risksQuery.data]
  );

  const invalidate = () => queryClient.invalidateQueries({ queryKey: [...baseKey, 'risks'] });

  const eventsQuery = useQuery({
    queryKey: [...baseKey, 'risks', expandedId, 'events'],
    queryFn: () => riskApi.events(expandedId || ''),
    enabled: !!expandedId,
    staleTime: 60 * 1000,
  });

  const events = useMemo(
    () => (eventsQuery.data?.success && eventsQuery.data.data ? eventsQuery.data.data : []),
    [eventsQuery.data]
  );

  const createMutation = useMutation({
    mutationFn: (form: RiskCreateForm) =>
      riskApi.create(projectId, {
        risk_name: form.risk_name.trim(),
        risk_category: form.risk_category.trim() || undefined,
        likelihood: form.likelihood,
        impact: form.impact,
        risk_score: riskScoreOf(form),
        owner: form.owner.trim() || undefined,
        response_due_date: form.response_due_date || undefined,
        mitigation_strategy: form.mitigation_strategy.trim() || undefined,
        contingency_plan: form.contingency_plan.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.risk_page.k16'));
        setCreateOpen(false);
        setCreateForm(EMPTY_CREATE);
        void invalidate();
      } else {
        error(res.message || t('pm.risk_page.k15'));
      }
    },
    onError: () => error(t('pm.risk_page.k15')),
  });

  const statusMutation = useMutation({
    mutationFn: (input: { id: string; status: RiskStatus }) =>
      riskApi.update(input.id, { status: input.status }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.risk_page.k17'));
        void invalidate();
      } else {
        error(res.message || t('pm.risk_page.k15'));
      }
    },
    onError: () => error(t('pm.risk_page.k15')),
  });

  const eventMutation = useMutation({
    mutationFn: (input: { id: string; form: RiskEventForm }) =>
      riskApi.createEvent(input.id, {
        event_type: input.form.event_type.trim(),
        event_description: input.form.event_description.trim() || undefined,
        reported_by: input.form.reported_by.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.risk_page.k28'));
        setEventTarget(null);
        setEventForm(EMPTY_EVENT);
        void queryClient.invalidateQueries({
          queryKey: [...baseKey, 'risks', eventTarget?.id, 'events'],
        });
        void invalidate();
      } else {
        error(res.message || t('pm.risk_page.k15'));
      }
    },
    onError: () => error(t('pm.risk_page.k15')),
  });

  const statusLabel = (status: string) =>
    ({
      identified: t('pm.risk_page.k11'),
      mitigated: t('pm.risk_page.k12'),
      closed: t('pm.risk_page.k13'),
    })[status] || status;

  const levelLabel = (score: number) =>
    ({
      low: t('pm.risk_page.k31'),
      medium: t('pm.risk_page.k32'),
      high: t('pm.risk_page.k33'),
      extreme: t('pm.risk_page.k34'),
    })[levelOf(score)];

  const handleCreate = () => {
    if (!createForm.risk_name.trim()) {
      error(t('pm.risk_page.k29'));
      return;
    }
    createMutation.mutate(createForm);
  };

  const handleCreateEvent = () => {
    if (!eventTarget) return;
    if (!eventForm.event_type.trim()) {
      error(t('pm.risk_page.k29'));
      return;
    }
    eventMutation.mutate({ id: eventTarget.id, form: eventForm });
  };

  const canEdit = !!projectId;

  return (
    <Stack spacing={2}>
      <Card>
        <CardHeader
          title={t('pm.risk_page.k0')}
          subheader={`${t('pm.risk_page.k38')}: ${risks.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              disabled={!canEdit}
              onClick={() => setCreateOpen(true)}
            >
              {t('pm.risk_page.k1')}
            </Button>
          }
        />
        <CardContent>
          {risksQuery.isLoading ? (
            <LinearProgress />
          ) : risks.length === 0 ? (
            <Typography color='text.secondary'>{t('pm.risk_page.k14')}</Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell />
                  <TableCell>{t('pm.risk_page.k2')}</TableCell>
                  <TableCell>{t('pm.risk_page.k3')}</TableCell>
                  <TableCell align='right'>{t('pm.risk_page.k6')}</TableCell>
                  <TableCell>{t('pm.risk_page.k30')}</TableCell>
                  <TableCell>{t('pm.risk_page.k31')}</TableCell>
                  <TableCell>{t('pm.risk_page.k7')}</TableCell>
                  <TableCell>{t('pm.risk_page.k8')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {risks.map((risk) => {
                  const status = (RISK_STATUSES as readonly string[]).includes(risk.status || '')
                    ? (risk.status as RiskStatus)
                    : 'identified';
                  const transitions = NEXT_STATUS[status];
                  return (
                    <React.Fragment key={risk.id}>
                      <TableRow hover>
                        <TableCell>
                          <Button
                            size='small'
                            onClick={() => setExpandedId(expandedId === risk.id ? null : risk.id)}
                          >
                            {expandedId === risk.id ? '−' : '+'}
                          </Button>
                        </TableCell>
                        <TableCell>{risk.risk_name}</TableCell>
                        <TableCell>{risk.risk_category || '-'}</TableCell>
                        <TableCell align='right'>{risk.risk_score}</TableCell>
                        <TableCell>{levelLabel(risk.risk_score)}</TableCell>
                        <TableCell>
                          <StatusBadge
                            status={risk.status || 'identified'}
                            label={statusLabel(risk.status || '')}
                          />
                        </TableCell>
                        <TableCell>{risk.owner || '-'}</TableCell>
                        <TableCell>
                          {risk.response_due_date ? risk.response_due_date.slice(0, 10) : '-'}
                        </TableCell>
                      </TableRow>
                      {expandedId === risk.id && (
                        <TableRow>
                          <TableCell colSpan={8}>
                            <Stack
                              spacing={1.5}
                              sx={{ py: 1 }}
                            >
                              <Typography variant='body2'>
                                {t('pm.risk_page.k18')}: {risk.mitigation_strategy || '-'}
                              </Typography>
                              <Typography variant='body2'>
                                {t('pm.risk_page.k19')}: {risk.contingency_plan || '-'}
                              </Typography>
                              <Typography variant='body2'>
                                {t('pm.risk_page.k20')}: {risk.trigger_condition || '-'}
                              </Typography>
                              <Stack
                                direction='row'
                                spacing={1}
                                sx={{ flexWrap: 'wrap' }}
                              >
                                {transitions.map((next) => (
                                  <Button
                                    key={next}
                                    size='small'
                                    variant='outlined'
                                    disabled={statusMutation.isPending}
                                    onClick={() =>
                                      statusMutation.mutate({ id: risk.id, status: next })
                                    }
                                  >
                                    {t('pm.risk_page.k36')} → {statusLabel(next)}
                                  </Button>
                                ))}
                                <Button
                                  size='small'
                                  variant='outlined'
                                  onClick={() => {
                                    setEventTarget(risk);
                                    setEventForm(EMPTY_EVENT);
                                  }}
                                >
                                  {t('pm.risk_page.k22')}
                                </Button>
                              </Stack>
                              <Typography variant='subtitle2'>{t('pm.risk_page.k21')}</Typography>
                              {eventsQuery.isLoading ? (
                                <LinearProgress />
                              ) : events.length === 0 ? (
                                <Typography
                                  variant='body2'
                                  color='text.secondary'
                                >
                                  {t('pm.risk_page.k27')}
                                </Typography>
                              ) : (
                                <Table size='small'>
                                  <TableHead>
                                    <TableRow>
                                      <TableCell>{t('pm.risk_page.k23')}</TableCell>
                                      <TableCell>{t('pm.risk_page.k24')}</TableCell>
                                      <TableCell>{t('pm.risk_page.k25')}</TableCell>
                                      <TableCell>{t('pm.risk_page.k26')}</TableCell>
                                    </TableRow>
                                  </TableHead>
                                  <TableBody>
                                    {events.map((event) => (
                                      <TableRow key={event.id}>
                                        <TableCell>{event.event_type}</TableCell>
                                        <TableCell>{event.event_description || '-'}</TableCell>
                                        <TableCell>{event.reported_by || '-'}</TableCell>
                                        <TableCell>
                                          {event.occurred_at
                                            ? event.occurred_at.slice(0, 19).replace('T', ' ')
                                            : '-'}
                                        </TableCell>
                                      </TableRow>
                                    ))}
                                  </TableBody>
                                </Table>
                              )}
                            </Stack>
                          </TableCell>
                        </TableRow>
                      )}
                    </React.Fragment>
                  );
                })}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{t('pm.risk_page.k1')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <TextField
              required
              label={t('pm.risk_page.k2')}
              value={createForm.risk_name}
              onChange={(e) => setCreateForm({ ...createForm, risk_name: e.target.value })}
            />
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                label={t('pm.risk_page.k3')}
                value={createForm.risk_category}
                onChange={(e) => setCreateForm({ ...createForm, risk_category: e.target.value })}
              />
              <TextField
                fullWidth
                select
                label={t('pm.risk_page.k4')}
                value={createForm.likelihood}
                onChange={(e) => setCreateForm({ ...createForm, likelihood: e.target.value })}
              >
                {LIKELIHOOD_OPTIONS.map((n) => (
                  <MenuItem
                    key={n}
                    value={String(n)}
                  >
                    {n}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                fullWidth
                select
                label={t('pm.risk_page.k5')}
                value={createForm.impact}
                onChange={(e) => setCreateForm({ ...createForm, impact: e.target.value })}
              >
                {LIKELIHOOD_OPTIONS.map((n) => (
                  <MenuItem
                    key={n}
                    value={String(n)}
                  >
                    {n}
                  </MenuItem>
                ))}
              </TextField>
            </Stack>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {t('pm.risk_page.k30')}: {riskScoreOf(createForm)} ·{' '}
              {levelLabel(riskScoreOf(createForm))}
            </Typography>
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                label={t('pm.risk_page.k7')}
                value={createForm.owner}
                onChange={(e) => setCreateForm({ ...createForm, owner: e.target.value })}
              />
              <TextField
                fullWidth
                type='date'
                label={t('pm.risk_page.k8')}
                value={createForm.response_due_date}
                onChange={(e) =>
                  setCreateForm({ ...createForm, response_due_date: e.target.value })
                }
                slotProps={{ inputLabel: { shrink: true } }}
              />
            </Stack>
            <TextField
              multiline
              minRows={2}
              label={t('pm.risk_page.k18')}
              value={createForm.mitigation_strategy}
              onChange={(e) =>
                setCreateForm({ ...createForm, mitigation_strategy: e.target.value })
              }
            />
            <TextField
              multiline
              minRows={2}
              label={t('pm.risk_page.k19')}
              value={createForm.contingency_plan}
              onChange={(e) => setCreateForm({ ...createForm, contingency_plan: e.target.value })}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>{t('pm.risk_page.k10')}</Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending}
            onClick={handleCreate}
          >
            {t('pm.risk_page.k9')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!eventTarget}
        onClose={() => setEventTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {t('pm.risk_page.k22')} · {eventTarget?.risk_name || ''}
        </DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <TextField
              required
              label={t('pm.risk_page.k23')}
              value={eventForm.event_type}
              onChange={(e) => setEventForm({ ...eventForm, event_type: e.target.value })}
            />
            <TextField
              multiline
              minRows={2}
              label={t('pm.risk_page.k24')}
              value={eventForm.event_description}
              onChange={(e) => setEventForm({ ...eventForm, event_description: e.target.value })}
            />
            <TextField
              label={t('pm.risk_page.k25')}
              value={eventForm.reported_by}
              onChange={(e) => setEventForm({ ...eventForm, reported_by: e.target.value })}
            />
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('pm.risk_page.k37')}
            </Typography>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setEventTarget(null)}>{t('pm.risk_page.k10')}</Button>
          <Button
            variant='contained'
            disabled={eventMutation.isPending}
            onClick={handleCreateEvent}
          >
            {t('pm.risk_page.k9')}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
};

export default PmRiskPanel;
