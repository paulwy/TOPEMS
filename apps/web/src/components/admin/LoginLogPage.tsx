import React, { useMemo, useState } from 'react';
import {
  Box,
  Button,
  Checkbox,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  MenuItem,
  Paper,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TablePagination,
  TableRow,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { useMutation, useQuery } from '@tanstack/react-query';
import { Eye, Search, ScrollText, Trash2 } from 'lucide-react';
import { PageContainer } from '@/components/common';
import { loginLogApi, type LoginLog, type LoginLogQuery } from '@/api/admin/loginLogs';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

type StatusFilter = '' | 'success' | 'failed';

interface FilterDraft {
  username: string;
  ipAddress: string;
  status: StatusFilter;
  startTime: string;
  endTime: string;
}

const EMPTY_DRAFT: FilterDraft = {
  username: '',
  ipAddress: '',
  status: '',
  startTime: '',
  endTime: '',
};

/** datetime-local 的本地时间 → 后端要求的 RFC3339（UTC） */
const toRfc3339 = (localValue: string): string | undefined => {
  if (!localValue) return undefined;
  const parsed = new Date(localValue);
  if (Number.isNaN(parsed.getTime())) return undefined;
  return parsed.toISOString();
};

const formatDateTime = (value: string | null | undefined): string => {
  if (!value) return '-';
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return value;
  return parsed.toLocaleString();
};

const buildQuery = (draft: FilterDraft): LoginLogQuery => {
  const query: LoginLogQuery = {};
  if (draft.username.trim()) query.username = draft.username.trim();
  if (draft.ipAddress.trim()) query.ip_address = draft.ipAddress.trim();
  if (draft.status) query.status = draft.status;
  const start = toRfc3339(draft.startTime);
  if (start) query.start_time = start;
  const end = toRfc3339(draft.endTime);
  if (end) query.end_time = end;
  return query;
};

const LoginLogPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [draft, setDraft] = useState<FilterDraft>(EMPTY_DRAFT);
  const [appliedQuery, setAppliedQuery] = useState<LoginLogQuery>({});
  const [page, setPage] = useState(0);
  const [pageSize, setPageSize] = useState(10);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [detail, setDetail] = useState<LoginLog | null>(null);
  const [pendingDelete, setPendingDelete] = useState<LoginLog | null>(null);
  const [batchConfirmOpen, setBatchConfirmOpen] = useState(false);

  const params = useMemo<LoginLogQuery>(
    () => ({ ...appliedQuery, page: page + 1, page_size: pageSize }),
    [appliedQuery, page, pageSize]
  );

  const { data, isLoading, isError, refetch } = useQuery({
    queryKey: ['admin', 'login-logs', params],
    queryFn: () => loginLogApi.list(params),
  });

  const rows = data?.items ?? [];
  const total = data?.total ?? 0;

  const refreshList = () => {
    setSelectedIds([]);
    void refetch();
  };

  const removeMutation = useMutation({
    mutationFn: (id: string) => loginLogApi.remove(id),
    onSuccess: () => {
      addNotification({
        message: i18n.t('admin.login_log_page.deleted'),
        type: 'success',
      });
      setPendingDelete(null);
      refreshList();
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const batchRemoveMutation = useMutation({
    mutationFn: (ids: string[]) => loginLogApi.batchRemove(ids),
    onSuccess: () => {
      addNotification({
        message: i18n.t('admin.login_log_page.batch_deleted'),
        type: 'success',
      });
      setBatchConfirmOpen(false);
      refreshList();
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const allSelected = rows.length > 0 && selectedIds.length === rows.length;

  const toggleAll = () => {
    setSelectedIds(allSelected ? [] : rows.map((row) => row.id));
  };

  const toggleOne = (id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]
    );
  };

  const handleSearch = () => {
    setAppliedQuery(buildQuery(draft));
    setPage(0);
    setSelectedIds([]);
  };

  const handleReset = () => {
    setDraft(EMPTY_DRAFT);
    setAppliedQuery({});
    setPage(0);
    setSelectedIds([]);
  };

  return (
    <PageContainer
      title={i18n.t('admin.login_log_page.title')}
      subtitle={i18n.t('admin.login_log_page.subtitle')}
      headerProps={{ pageIcon: <ScrollText size={20} /> }}
    >
      <Paper sx={{ p: 2, mb: 2 }}>
        <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 2, alignItems: 'flex-end' }}>
          <TextField
            size='small'
            label={i18n.t('admin.login_log_page.filter_username')}
            value={draft.username}
            onChange={(event) => setDraft((prev) => ({ ...prev, username: event.target.value }))}
            sx={{ minWidth: 180 }}
          />
          <TextField
            size='small'
            label={i18n.t('admin.login_log_page.filter_ip')}
            value={draft.ipAddress}
            onChange={(event) => setDraft((prev) => ({ ...prev, ipAddress: event.target.value }))}
            sx={{ minWidth: 180 }}
          />
          <TextField
            size='small'
            select
            label={i18n.t('admin.login_log_page.filter_status')}
            value={draft.status}
            onChange={(event) =>
              setDraft((prev) => ({ ...prev, status: event.target.value as StatusFilter }))
            }
            sx={{ minWidth: 150 }}
          >
            <MenuItem value=''>{i18n.t('admin.login_log_page.status_any')}</MenuItem>
            <MenuItem value='success'>{i18n.t('admin.login_log_page.status_success')}</MenuItem>
            <MenuItem value='failed'>{i18n.t('admin.login_log_page.status_failed')}</MenuItem>
          </TextField>
          <TextField
            size='small'
            type='datetime-local'
            label={i18n.t('admin.login_log_page.filter_start')}
            value={draft.startTime}
            onChange={(event) => setDraft((prev) => ({ ...prev, startTime: event.target.value }))}
            slotProps={{ inputLabel: { shrink: true } }}
            sx={{ minWidth: 210 }}
          />
          <TextField
            size='small'
            type='datetime-local'
            label={i18n.t('admin.login_log_page.filter_end')}
            value={draft.endTime}
            onChange={(event) => setDraft((prev) => ({ ...prev, endTime: event.target.value }))}
            slotProps={{ inputLabel: { shrink: true } }}
            sx={{ minWidth: 210 }}
          />
          <Button
            variant='contained'
            startIcon={<Search size={16} />}
            onClick={handleSearch}
          >
            {i18n.t('admin.login_log_page.search')}
          </Button>
          <Button onClick={handleReset}>{i18n.t('admin.login_log_page.reset')}</Button>
          <Box sx={{ flexGrow: 1 }} />
          <Button
            variant='outlined'
            color='error'
            startIcon={<Trash2 size={16} />}
            disabled={selectedIds.length === 0}
            onClick={() => setBatchConfirmOpen(true)}
          >
            {i18n.t('admin.login_log_page.batch_delete')}
          </Button>
        </Box>
      </Paper>

      {isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
          <CircularProgress size={28} />
        </Box>
      ) : isError ? (
        <Box sx={{ py: 6, textAlign: 'center' }}>
          <Typography color='error'>{i18n.t('admin.login_log_page.load_failed')}</Typography>
          <Button
            sx={{ mt: 2 }}
            onClick={() => void refetch()}
          >
            {i18n.t('admin.login_log_page.retry')}
          </Button>
        </Box>
      ) : (
        <TableContainer component={Paper}>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell padding='checkbox'>
                  <Checkbox
                    checked={allSelected}
                    onChange={toggleAll}
                  />
                </TableCell>
                <TableCell>{i18n.t('admin.login_log_page.col_user')}</TableCell>
                <TableCell>{i18n.t('admin.login_log_page.col_status')}</TableCell>
                <TableCell>{i18n.t('admin.login_log_page.col_ip')}</TableCell>
                <TableCell>{i18n.t('admin.login_log_page.col_user_agent')}</TableCell>
                <TableCell>{i18n.t('admin.login_log_page.col_time')}</TableCell>
                <TableCell align='right'>{i18n.t('admin.login_log_page.col_actions')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.length === 0 ? (
                <TableRow>
                  <TableCell
                    colSpan={7}
                    align='center'
                    sx={{ py: 6 }}
                  >
                    <Typography color='text.secondary'>
                      {i18n.t('admin.login_log_page.empty')}
                    </Typography>
                  </TableCell>
                </TableRow>
              ) : (
                rows.map((row) => (
                  <TableRow
                    key={row.id}
                    hover
                  >
                    <TableCell padding='checkbox'>
                      <Checkbox
                        checked={selectedIds.includes(row.id)}
                        onChange={() => toggleOne(row.id)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>{row.username}</Typography>
                      {row.user_id ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {row.user_id}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        label={
                          row.status === 'success'
                            ? i18n.t('admin.login_log_page.status_success')
                            : i18n.t('admin.login_log_page.status_failed')
                        }
                        color={row.status === 'success' ? 'success' : 'error'}
                        variant='outlined'
                      />
                    </TableCell>
                    <TableCell>{row.ip_address || '-'}</TableCell>
                    <TableCell>
                      <Tooltip title={row.user_agent ?? ''}>
                        <Typography
                          variant='body2'
                          sx={{
                            maxWidth: 220,
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {row.user_agent || '-'}
                        </Typography>
                      </Tooltip>
                    </TableCell>
                    <TableCell>{formatDateTime(row.login_time || row.created_at)}</TableCell>
                    <TableCell align='right'>
                      <Tooltip title={i18n.t('admin.login_log_page.detail')}>
                        <Button
                          size='small'
                          aria-label={i18n.t('admin.login_log_page.detail')}
                          onClick={() => setDetail(row)}
                        >
                          <Eye size={16} />
                        </Button>
                      </Tooltip>
                      <Tooltip title={i18n.t('admin.login_log_page.delete')}>
                        <Button
                          size='small'
                          color='error'
                          aria-label={i18n.t('admin.login_log_page.delete')}
                          onClick={() => setPendingDelete(row)}
                        >
                          <Trash2 size={16} />
                        </Button>
                      </Tooltip>
                    </TableCell>
                  </TableRow>
                ))
              )}
            </TableBody>
          </Table>
          <TablePagination
            component='div'
            count={total}
            page={page}
            rowsPerPage={pageSize}
            rowsPerPageOptions={[10, 20, 50]}
            onPageChange={(_event, nextPage) => setPage(nextPage)}
            onRowsPerPageChange={(event) => {
              setPageSize(Number(event.target.value));
              setPage(0);
            }}
            labelRowsPerPage={i18n.t('admin.login_log_page.rows_per_page')}
          />
        </TableContainer>
      )}

      <Dialog
        open={detail !== null}
        onClose={() => setDetail(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('admin.login_log_page.detail_title')}</DialogTitle>
        <DialogContent dividers>
          {detail ? (
            <Box sx={{ display: 'grid', gap: 1.5 }}>
              <DetailRow
                label={i18n.t('admin.login_log_page.col_user')}
                value={detail.username}
              />
              <DetailRow
                label={i18n.t('admin.login_log_page.col_user_id')}
                value={detail.user_id || '-'}
              />
              <DetailRow
                label={i18n.t('admin.login_log_page.col_tenant_id')}
                value={detail.tenant_id || '-'}
              />
              <DetailRow
                label={i18n.t('admin.login_log_page.col_status')}
                value={detail.status}
              />
              <DetailRow
                label={i18n.t('admin.login_log_page.col_ip')}
                value={detail.ip_address}
              />
              <DetailRow
                label={i18n.t('admin.login_log_page.col_user_agent')}
                value={detail.user_agent || '-'}
              />
              <DetailRow
                label={i18n.t('admin.login_log_page.col_time')}
                value={formatDateTime(detail.login_time)}
              />
              {detail.error_message ? (
                <DetailRow
                  label={i18n.t('admin.login_log_page.error_message')}
                  value={detail.error_message}
                />
              ) : null}
              <Divider />
              <DetailRow
                label='ID'
                value={detail.id}
              />
            </Box>
          ) : null}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDetail(null)}>{i18n.t('admin.login_log_page.close')}</Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={pendingDelete !== null}
        onClose={() => setPendingDelete(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('admin.login_log_page.delete_title')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {i18n.t('admin.login_log_page.delete_confirm')}
            {pendingDelete?.username ?? ''}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPendingDelete(null)}>
            {i18n.t('admin.login_log_page.cancel')}
          </Button>
          <Button
            color='error'
            variant='contained'
            disabled={removeMutation.isPending}
            onClick={() => {
              if (pendingDelete) removeMutation.mutate(pendingDelete.id);
            }}
          >
            {i18n.t('admin.login_log_page.delete')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={batchConfirmOpen}
        onClose={() => setBatchConfirmOpen(false)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('admin.login_log_page.batch_delete_title')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {i18n.t('admin.login_log_page.batch_delete_confirm')}
            {String(selectedIds.length)}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setBatchConfirmOpen(false)}>
            {i18n.t('admin.login_log_page.cancel')}
          </Button>
          <Button
            color='error'
            variant='contained'
            disabled={batchRemoveMutation.isPending}
            onClick={() => batchRemoveMutation.mutate(selectedIds)}
          >
            {i18n.t('admin.login_log_page.delete')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

interface DetailRowProps {
  label: string;
  value: string;
}

const DetailRow: React.FC<DetailRowProps> = ({ label, value }) => (
  <Box sx={{ display: 'flex', gap: 2 }}>
    <Typography
      variant='body2'
      color='text.secondary'
      sx={{ minWidth: 120 }}
    >
      {label}
    </Typography>
    <Typography
      variant='body2'
      sx={{ wordBreak: 'break-all' }}
    >
      {value}
    </Typography>
  </Box>
);

export default LoginLogPage;
