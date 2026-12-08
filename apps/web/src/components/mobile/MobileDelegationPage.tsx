/**
 * Mobile · 审批委托管理（/mobile/delegations）
 *
 * 后端 `GET/POST/PUT/DELETE /approvals/delegations[/{id}]` 早已齐全，前端却只有一份无人引用的
 * `api/mobile/approvalEnhanced.ts`（写了 URL 没有调用点），`DELETE` 连函数都没有 —— 池据此把
 * 委托删除判成未绑。这里补齐列表 / 新建 / 撤回 / 删除四个动作。
 *
 * 后端约束（照抄自 handler，前端不越权伪造）：
 * - `DELETE` 是软删（status → revoked + deleted_at），且只允许**委托发起人本人**；
 * - `PUT` 的 status 只接受 `revoked`，所以「撤回」走 PUT，「删除」走 DELETE，二者不合并；
 * - `GET` 返回数组，`direction` 由后端按当前用户是否发起人算出，前端只读。
 *
 * 权限：后端注解是 `mobile:approvals:write`，前端权限枚举里只有 `mobile:approval:write`
 * （两者命名不一致，属既有问题，这里用前端枚举控制显隐，后端仍是最终边界）。
 */
import React, { useMemo, useState } from 'react';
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
  Divider,
  List,
  ListItem,
  ListItemText,
  MenuItem,
  TextField,
  Typography,
} from '@mui/material';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { UserCog } from 'lucide-react';
import { MobilePageTemplate } from '@/components/templates';
import { useNotificationStore } from '@/store';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { extractErrorMessage } from '@/utils/errors';
import delegationApi, {
  type Delegation,
  type DelegationScope,
  type DelegationStatus,
} from '@/api/mobile/delegations';
import i18n from '@/i18n';

const STATUS_COLORS: Record<DelegationStatus, 'success' | 'default' | 'warning'> = {
  active: 'success',
  expired: 'default',
  revoked: 'warning',
};

const MobileDelegationPage: React.FC = () => {
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const checkPermission = useOptionalPermission();
  const canWrite = checkPermission('mobile:approval:write');

  const [statusFilter, setStatusFilter] = useState<DelegationStatus | ''>('');
  const [createOpen, setCreateOpen] = useState(false);
  const [form, setForm] = useState({
    delegate_id: '',
    reason: '',
    scope: 'all' as DelegationScope,
    approval_types: '',
    start_date: '',
    end_date: '',
  });
  const [formError, setFormError] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<Delegation | null>(null);

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['mobile', 'delegations', statusFilter],
    queryFn: () => delegationApi.list(statusFilter ? { status: statusFilter } : undefined),
  });

  const items = useMemo(() => data?.data ?? [], [data]);

  const invalidate = () => queryClient.invalidateQueries({ queryKey: ['mobile', 'delegations'] });

  const createMutation = useMutation({
    mutationFn: async () => {
      const delegateId = form.delegate_id.trim();
      if (!delegateId) throw new Error(i18n.t('mobile.delegation_page.k10'));
      const types = form.approval_types
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean);
      if (form.scope === 'specific_types' && types.length === 0) {
        throw new Error(i18n.t('mobile.delegation_page.k11'));
      }
      return delegationApi.create({
        delegate_id: delegateId,
        reason: form.reason.trim() || undefined,
        scope: form.scope,
        approval_types: form.scope === 'specific_types' ? types : undefined,
        start_date: form.start_date || undefined,
        end_date: form.end_date || undefined,
      });
    },
    onSuccess: (res) => {
      if (!res?.success) {
        setFormError(res?.message || i18n.t('mobile.delegation_page.k12'));
        return;
      }
      setCreateOpen(false);
      setForm({
        delegate_id: '',
        reason: '',
        scope: 'all',
        approval_types: '',
        start_date: '',
        end_date: '',
      });
      addNotification({ type: 'success', message: i18n.t('mobile.delegation_page.k13') });
      void invalidate();
    },
    onError: (error) => setFormError(extractErrorMessage(error)),
  });

  const revokeMutation = useMutation({
    mutationFn: (id: string) => delegationApi.update(id, { status: 'revoked' }),
    onSuccess: (res) => {
      if (!res?.success) {
        addNotification({
          type: 'error',
          message: res?.message || i18n.t('mobile.delegation_page.k14'),
        });
        return;
      }
      addNotification({ type: 'success', message: i18n.t('mobile.delegation_page.k15') });
      void invalidate();
    },
    onError: (error) => addNotification({ type: 'error', message: extractErrorMessage(error) }),
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => delegationApi.remove(id),
    onSuccess: (res) => {
      setPendingDelete(null);
      if (!res?.success) {
        addNotification({
          type: 'error',
          message: res?.message || i18n.t('mobile.delegation_page.k16'),
        });
        return;
      }
      addNotification({ type: 'success', message: i18n.t('mobile.delegation_page.k17') });
      void invalidate();
    },
    onError: (error) => addNotification({ type: 'error', message: extractErrorMessage(error) }),
  });

  const fmtRange = (item: Delegation) => {
    const start = item.start_date?.slice(0, 10) ?? '—';
    const end = item.end_date ? item.end_date.slice(0, 10) : i18n.t('mobile.delegation_page.k18');
    return `${start} ~ ${end}`;
  };

  return (
    <MobilePageTemplate
      title={i18n.t('mobile.delegation_page.k0')}
      onRefresh={async () => {
        await refetch();
      }}
    >
      <Box sx={{ px: 2, pb: 2 }}>
        {!canWrite && (
          <Alert
            severity='info'
            sx={{ mb: 2 }}
          >
            {i18n.t('mobile.delegation_page.k2')}
          </Alert>
        )}
        {isError && <Alert severity='error'>{i18n.t('mobile.delegation_page.k3')}</Alert>}

        {canWrite && (
          <Box sx={{ display: 'flex', justifyContent: 'flex-end', pt: 1 }}>
            <Button
              size='small'
              variant='contained'
              startIcon={<UserCog size={14} />}
              onClick={() => {
                setFormError(null);
                setCreateOpen(true);
              }}
            >
              {i18n.t('mobile.delegation_page.k1')}
            </Button>
          </Box>
        )}

        <TextField
          select
          fullWidth
          size='small'
          label={i18n.t('mobile.delegation_page.k4')}
          value={statusFilter}
          onChange={(e) => setStatusFilter(e.target.value as DelegationStatus | '')}
          sx={{ my: 2 }}
        >
          <MenuItem value=''>{i18n.t('mobile.delegation_page.k5')}</MenuItem>
          <MenuItem value='active'>{i18n.t('mobile.delegation_page.k6')}</MenuItem>
          <MenuItem value='expired'>{i18n.t('mobile.delegation_page.k7')}</MenuItem>
          <MenuItem value='revoked'>{i18n.t('mobile.delegation_page.k8')}</MenuItem>
        </TextField>

        {isLoading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress />
          </Box>
        ) : items.length === 0 ? (
          <Typography
            color='text.secondary'
            align='center'
            sx={{ py: 6 }}
          >
            {i18n.t('mobile.delegation_page.k9')}
          </Typography>
        ) : (
          <List disablePadding>
            {items.map((item, index) => {
              const isGiven = item.direction === 'given';
              const canModify = canWrite && isGiven && item.status === 'active';
              return (
                <React.Fragment key={item.id}>
                  {index > 0 && <Divider />}
                  <ListItem
                    alignItems='flex-start'
                    sx={{ px: 0 }}
                  >
                    <ListItemText
                      primary={
                        <Box
                          sx={{ display: 'flex', gap: 1, alignItems: 'center', flexWrap: 'wrap' }}
                        >
                          <Typography variant='subtitle2'>
                            {item.delegate_name || item.delegate_id}
                          </Typography>
                          <Chip
                            size='small'
                            label={i18n.t(`mobile.delegation_page.status_${item.status}`)}
                            color={STATUS_COLORS[item.status]}
                          />
                          <Chip
                            size='small'
                            variant='outlined'
                            label={
                              isGiven
                                ? i18n.t('mobile.delegation_page.k19')
                                : i18n.t('mobile.delegation_page.k20')
                            }
                          />
                        </Box>
                      }
                      secondary={
                        <Box
                          component='span'
                          sx={{ display: 'block' }}
                        >
                          <Typography
                            variant='caption'
                            color='text.secondary'
                            sx={{ display: 'block' }}
                          >
                            {fmtRange(item)}
                            {' · '}
                            {item.scope === 'all'
                              ? i18n.t('mobile.delegation_page.k21')
                              : (item.approval_types ?? []).join(', ') ||
                                i18n.t('mobile.delegation_page.k22')}
                          </Typography>
                          {item.reason && (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              sx={{ display: 'block' }}
                            >
                              {item.reason}
                            </Typography>
                          )}
                          {canModify && (
                            <Box sx={{ display: 'flex', gap: 1, mt: 1 }}>
                              <Button
                                size='small'
                                disabled={revokeMutation.isPending}
                                onClick={() => {
                                  Promise.resolve(revokeMutation.mutate(item.id)).catch(
                                    () => undefined
                                  );
                                }}
                              >
                                {i18n.t('mobile.delegation_page.k23')}
                              </Button>
                              <Button
                                size='small'
                                color='error'
                                disabled={deleteMutation.isPending}
                                onClick={() => setPendingDelete(item)}
                              >
                                {i18n.t('mobile.delegation_page.k24')}
                              </Button>
                            </Box>
                          )}
                        </Box>
                      }
                    />
                  </ListItem>
                </React.Fragment>
              );
            })}
          </List>
        )}
      </Box>

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('mobile.delegation_page.k1')}</DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            size='small'
            label={i18n.t('mobile.delegation_page.k25')}
            value={form.delegate_id}
            onChange={(e) => setForm((f) => ({ ...f, delegate_id: e.target.value }))}
            sx={{ mt: 1 }}
          />
          <TextField
            select
            fullWidth
            size='small'
            label={i18n.t('mobile.delegation_page.k26')}
            value={form.scope}
            onChange={(e) => setForm((f) => ({ ...f, scope: e.target.value as DelegationScope }))}
            sx={{ mt: 2 }}
          >
            <MenuItem value='all'>{i18n.t('mobile.delegation_page.k21')}</MenuItem>
            <MenuItem value='specific_types'>{i18n.t('mobile.delegation_page.k27')}</MenuItem>
          </TextField>
          {form.scope === 'specific_types' && (
            <TextField
              fullWidth
              size='small'
              label={i18n.t('mobile.delegation_page.k28')}
              value={form.approval_types}
              onChange={(e) => setForm((f) => ({ ...f, approval_types: e.target.value }))}
              sx={{ mt: 2 }}
            />
          )}
          <TextField
            fullWidth
            size='small'
            label={i18n.t('mobile.delegation_page.k29')}
            value={form.reason}
            onChange={(e) => setForm((f) => ({ ...f, reason: e.target.value }))}
            sx={{ mt: 2 }}
          />
          <TextField
            fullWidth
            size='small'
            type='date'
            label={i18n.t('mobile.delegation_page.k30')}
            value={form.start_date}
            onChange={(e) => setForm((f) => ({ ...f, start_date: e.target.value }))}
            slotProps={{ inputLabel: { shrink: true } }}
            sx={{ mt: 2 }}
          />
          <TextField
            fullWidth
            size='small'
            type='date'
            label={i18n.t('mobile.delegation_page.k31')}
            value={form.end_date}
            onChange={(e) => setForm((f) => ({ ...f, end_date: e.target.value }))}
            slotProps={{ inputLabel: { shrink: true } }}
            sx={{ mt: 2 }}
          />
          {formError && (
            <Alert
              severity='error'
              sx={{ mt: 2 }}
            >
              {formError}
            </Alert>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>
            {i18n.t('mobile.delegation_page.k32')}
          </Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending}
            onClick={() => {
              setFormError(null);
              Promise.resolve(createMutation.mutate(undefined)).catch(() => undefined);
            }}
          >
            {i18n.t('mobile.delegation_page.k33')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={!!pendingDelete}
        onClose={() => setPendingDelete(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('mobile.delegation_page.k34')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>{i18n.t('mobile.delegation_page.k35')}</Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPendingDelete(null)}>
            {i18n.t('mobile.delegation_page.k32')}
          </Button>
          <Button
            color='error'
            variant='contained'
            disabled={deleteMutation.isPending}
            onClick={() => {
              if (pendingDelete) {
                Promise.resolve(deleteMutation.mutate(pendingDelete.id)).catch(() => undefined);
              }
            }}
          >
            {i18n.t('mobile.delegation_page.k36')}
          </Button>
        </DialogActions>
      </Dialog>
    </MobilePageTemplate>
  );
};

export default MobileDelegationPage;
