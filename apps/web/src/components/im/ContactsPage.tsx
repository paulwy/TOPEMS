import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  Avatar,
  Badge,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  InputAdornment,
  List,
  ListItem,
  ListItemAvatar,
  ListItemText,
  Snackbar,
  Tab,
  Tabs,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Search, UserPlus, Pencil, UserMinus, Check, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useSearchParams } from 'react-router-dom';
import { PageContainer } from '@/components/common';
import { Pagination as SharedPagination } from '@/components/ui/data';
import { ContactGroupsPanel } from './ContactGroupsPanel';
import {
  imApi,
  type DirectoryContact,
  type Friend,
  type FriendRequest,
  type FriendRequestStatus,
  type PagedData,
  type SendFriendRequestResult,
} from '@/api/im';

const DEFAULT_PAGE_SIZE = 20;

/** 统一从信封 data 中取分页 items/total（后端字段稳定，仍做防御性兜底）。 */
export function pickPaged<T>(data: unknown): { items: T[]; total: number } {
  const payload = (data ?? {}) as Partial<PagedData<T>>;
  return {
    items: Array.isArray(payload.items) ? payload.items : [],
    total: typeof payload.total === 'number' ? payload.total : 0,
  };
}

function readCurrentUserId(): string {
  try {
    const raw = localStorage.getItem('user');
    if (!raw) return '';
    const parsed = JSON.parse(raw) as { id?: string };
    return parsed.id ?? '';
  } catch {
    return '';
  }
}

function formatTime(iso?: string): string {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleString(undefined, {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function personLine(
  name?: string | null,
  department?: string | null,
  position?: string | null
): string {
  return [department, position].filter(Boolean).join(' · ');
}

export type Notify = (message: string, severity?: 'success' | 'error' | 'info') => void;

// ==================== 通用确认对话框 ====================

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  content: string;
  confirmText: string;
  cancelText: string;
  loading?: boolean;
  onConfirm: () => void;
  onClose: () => void;
}

export const ConfirmDialog: React.FC<ConfirmDialogProps> = ({
  open,
  title,
  content,
  confirmText,
  cancelText,
  loading,
  onConfirm,
  onClose,
}) => (
  <Dialog
    open={open}
    onClose={onClose}
    maxWidth='xs'
    fullWidth
  >
    <DialogTitle>{title}</DialogTitle>
    <DialogContent>
      <Typography
        variant='body2'
        color='text.secondary'
      >
        {content}
      </Typography>
    </DialogContent>
    <DialogActions>
      <Button
        onClick={onClose}
        disabled={loading}
      >
        {cancelText}
      </Button>
      <Button
        variant='contained'
        color='error'
        onClick={onConfirm}
        disabled={loading}
      >
        {loading ? <CircularProgress size={16} /> : confirmText}
      </Button>
    </DialogActions>
  </Dialog>
);

// ==================== 加好友对话框 ====================

interface AddFriendDialogProps {
  target: DirectoryContact | null;
  onClose: () => void;
  onSent: (result: SendFriendRequestResult) => void;
  notify: Notify;
}

const AddFriendDialog: React.FC<AddFriendDialogProps> = ({ target, onClose, onSent, notify }) => {
  const { t } = useTranslation('im');
  const queryClient = useQueryClient();
  const [message, setMessage] = useState('');

  const mutation = useMutation({
    mutationFn: () => imApi.sendFriendRequest(target!.id, message.trim() || undefined),
    onSuccess: (res) => {
      const status = res.data?.status;
      if (status === 'accepted') {
        notify(t('im.contacts_page.send_success_accepted'), 'success');
      } else if (status === 'already_friends') {
        notify(t('im.contacts_page.send_success_already'), 'info');
      } else {
        notify(t('im.contacts_page.send_success_pending'), 'success');
      }
      void queryClient.invalidateQueries({ queryKey: ['im-contacts'] });
      onSent(res.data);
      onClose();
    },
    onError: () => notify(t('im.contacts_page.send_failed'), 'error'),
  });

  return (
    <Dialog
      open={Boolean(target)}
      onClose={onClose}
      maxWidth='xs'
      fullWidth
    >
      <DialogTitle>{t('im.contacts_page.add_friend')}</DialogTitle>
      <DialogContent>
        {target && (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5, mb: 2 }}>
            <Avatar src={target.avatar_url ?? undefined}>{target.name?.slice(0, 1)}</Avatar>
            <Box>
              <Typography variant='subtitle2'>{target.name}</Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {personLine(target.department, target.position)}
              </Typography>
            </Box>
          </Box>
        )}
        <TextField
          autoFocus
          fullWidth
          multiline
          minRows={2}
          label={t('im.contacts_page.add_message_label')}
          placeholder={t('im.contacts_page.add_message_placeholder')}
          value={message}
          onChange={(e) => setMessage(e.target.value)}
        />
      </DialogContent>
      <DialogActions>
        <Button
          onClick={onClose}
          disabled={mutation.isPending}
        >
          {t('im.contacts_page.cancel')}
        </Button>
        <Button
          variant='contained'
          onClick={() => mutation.mutate()}
          disabled={mutation.isPending}
        >
          {mutation.isPending ? t('im.contacts_page.sending') : t('im.contacts_page.send')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

// ==================== 备注对话框 ====================

interface RemarkDialogProps {
  friend: Friend | null;
  onClose: () => void;
  notify: Notify;
}

const RemarkDialog: React.FC<RemarkDialogProps> = ({ friend, onClose, notify }) => {
  const { t } = useTranslation('im');
  const queryClient = useQueryClient();
  const [remark, setRemark] = useState('');

  useEffect(() => {
    setRemark(friend?.remark ?? '');
  }, [friend]);

  const mutation = useMutation({
    mutationFn: () => imApi.updateFriendRemark(friend!.friend_user_id, remark.trim()),
    onSuccess: () => {
      notify(t('im.contacts_page.remark_saved'), 'success');
      void queryClient.invalidateQueries({ queryKey: ['im-contacts'] });
      onClose();
    },
    onError: () => notify(t('im.contacts_page.load_failed'), 'error'),
  });

  return (
    <Dialog
      open={Boolean(friend)}
      onClose={onClose}
      maxWidth='xs'
      fullWidth
    >
      <DialogTitle>{t('im.contacts_page.edit_remark')}</DialogTitle>
      <DialogContent>
        <TextField
          autoFocus
          fullWidth
          label={t('im.contacts_page.remark_label')}
          placeholder={t('im.contacts_page.remark_placeholder')}
          value={remark}
          onChange={(e) => setRemark(e.target.value)}
          sx={{ mt: 1 }}
        />
      </DialogContent>
      <DialogActions>
        <Button
          onClick={onClose}
          disabled={mutation.isPending}
        >
          {t('im.contacts_page.cancel')}
        </Button>
        <Button
          variant='contained'
          onClick={() => mutation.mutate()}
          disabled={mutation.isPending}
        >
          {t('im.contacts_page.save')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

// ==================== 企业目录面板 ====================

const DirectoryPanel: React.FC<{ notify: Notify }> = ({ notify }) => {
  const { t } = useTranslation('im');
  const currentUserId = useMemo(readCurrentUserId, []);
  const [keyword, setKeyword] = useState('');
  const [debounced, setDebounced] = useState('');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(DEFAULT_PAGE_SIZE);
  const [target, setTarget] = useState<DirectoryContact | null>(null);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebounced(keyword.trim());
      setPage(1);
    }, 300);
    return () => clearTimeout(timer);
  }, [keyword]);

  const query = useQuery({
    queryKey: ['im-contacts', 'directory', debounced, page, pageSize],
    queryFn: async () =>
      pickPaged<DirectoryContact>(
        (await imApi.listContacts({ keyword: debounced || undefined, page, page_size: pageSize }))
          .data
      ),
  });

  const totalPages = Math.max(1, Math.ceil((query.data?.total ?? 0) / pageSize));

  const handlePageSizeChange = (size: number) => {
    setPageSize(size);
    setPage(1);
  };

  return (
    <Box>
      <TextField
        fullWidth
        size='small'
        value={keyword}
        onChange={(e) => setKeyword(e.target.value)}
        placeholder={t('im.contacts_page.search_placeholder')}
        slotProps={{
          input: {
            startAdornment: (
              <InputAdornment position='start'>
                <Search size={16} />
              </InputAdornment>
            ),
          },
        }}
        sx={{ mb: 1.5 }}
      />
      {query.isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
          <CircularProgress size={22} />
        </Box>
      ) : query.isError ? (
        <Alert severity='error'>{t('im.contacts_page.load_failed')}</Alert>
      ) : (query.data?.items.length ?? 0) === 0 ? (
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ py: 3, textAlign: 'center' }}
        >
          {t('im.contacts_page.empty_directory')}
        </Typography>
      ) : (
        <List disablePadding>
          {query.data?.items.map((c) => {
            const isSelf = currentUserId && c.id === currentUserId;
            return (
              <ListItem
                key={c.id}
                secondaryAction={
                  isSelf ? null : (
                    <Button
                      size='small'
                      variant='outlined'
                      startIcon={<UserPlus size={15} />}
                      onClick={() => setTarget(c)}
                    >
                      {t('im.contacts_page.add_friend')}
                    </Button>
                  )
                }
              >
                <ListItemAvatar>
                  <Avatar src={c.avatar_url ?? undefined}>{c.name?.slice(0, 1)}</Avatar>
                </ListItemAvatar>
                <ListItemText
                  primary={c.name || c.id}
                  secondary={personLine(c.department, c.position)}
                />
              </ListItem>
            );
          })}
        </List>
      )}
      {(query.data?.total ?? 0) > 0 && (
        <Box sx={{ mt: 1.5 }}>
          <SharedPagination
            current={page}
            total={totalPages}
            totalItems={query.data?.total ?? 0}
            pageSize={pageSize}
            onChange={setPage}
            showSizeChanger
            onPageSizeChange={handlePageSizeChange}
          />
        </Box>
      )}
      <AddFriendDialog
        target={target}
        notify={notify}
        onClose={() => setTarget(null)}
        onSent={() => undefined}
      />
    </Box>
  );
};

// ==================== 好友面板 ====================

const FriendsPanel: React.FC<{ notify: Notify }> = ({ notify }) => {
  const { t } = useTranslation('im');
  const queryClient = useQueryClient();
  const [keyword, setKeyword] = useState('');
  const [debounced, setDebounced] = useState('');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(DEFAULT_PAGE_SIZE);
  const [remarkFriend, setRemarkFriend] = useState<Friend | null>(null);
  const [removeFriend, setRemoveFriend] = useState<Friend | null>(null);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebounced(keyword.trim());
      setPage(1);
    }, 300);
    return () => clearTimeout(timer);
  }, [keyword]);

  const query = useQuery({
    queryKey: ['im-contacts', 'friends', debounced, page, pageSize],
    queryFn: async () =>
      pickPaged<Friend>(
        (await imApi.listFriends({ keyword: debounced || undefined, page, page_size: pageSize }))
          .data
      ),
  });

  const removeMutation = useMutation({
    mutationFn: (friendUserId: string) => imApi.removeFriend(friendUserId),
    onSuccess: () => {
      notify(t('im.contacts_page.remove_success'), 'success');
      void queryClient.invalidateQueries({ queryKey: ['im-contacts'] });
      setRemoveFriend(null);
    },
    onError: () => notify(t('im.contacts_page.load_failed'), 'error'),
  });

  const totalPages = Math.max(1, Math.ceil((query.data?.total ?? 0) / pageSize));

  const handlePageSizeChange = (size: number) => {
    setPageSize(size);
    setPage(1);
  };

  return (
    <Box>
      <TextField
        fullWidth
        size='small'
        value={keyword}
        onChange={(e) => setKeyword(e.target.value)}
        placeholder={t('im.contacts_page.search_placeholder')}
        slotProps={{
          input: {
            startAdornment: (
              <InputAdornment position='start'>
                <Search size={16} />
              </InputAdornment>
            ),
          },
        }}
        sx={{ mb: 1.5 }}
      />
      {query.isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
          <CircularProgress size={22} />
        </Box>
      ) : query.isError ? (
        <Alert severity='error'>{t('im.contacts_page.load_failed')}</Alert>
      ) : (query.data?.items.length ?? 0) === 0 ? (
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ py: 3, textAlign: 'center' }}
        >
          {t('im.contacts_page.empty_friends')}
        </Typography>
      ) : (
        <List disablePadding>
          {query.data?.items.map((f) => (
            <ListItem
              key={f.id}
              secondaryAction={
                <Box sx={{ display: 'flex', gap: 0.5 }}>
                  <Tooltip title={t('im.contacts_page.edit_remark')}>
                    <IconButton
                      size='small'
                      aria-label={t('im.contacts_page.edit_remark')}
                      onClick={() => setRemarkFriend(f)}
                    >
                      <Pencil size={16} />
                    </IconButton>
                  </Tooltip>
                  <Tooltip title={t('im.contacts_page.remove_friend')}>
                    <IconButton
                      size='small'
                      color='error'
                      aria-label={t('im.contacts_page.remove_friend')}
                      onClick={() => setRemoveFriend(f)}
                    >
                      <UserMinus size={16} />
                    </IconButton>
                  </Tooltip>
                </Box>
              }
            >
              <ListItemAvatar>
                <Avatar src={f.avatar_url ?? undefined}>
                  {(f.name || f.friend_user_id).slice(0, 1)}
                </Avatar>
              </ListItemAvatar>
              <ListItemText
                primary={
                  <Box
                    component='span'
                    sx={{ display: 'inline-flex', alignItems: 'center', gap: 1 }}
                  >
                    {f.name || f.friend_user_id}
                    {f.remark ? (
                      <Chip
                        size='small'
                        variant='outlined'
                        label={f.remark}
                      />
                    ) : null}
                  </Box>
                }
                secondary={personLine(f.department, f.position)}
              />
            </ListItem>
          ))}
        </List>
      )}
      {(query.data?.total ?? 0) > 0 && (
        <Box sx={{ mt: 1.5 }}>
          <SharedPagination
            current={page}
            total={totalPages}
            totalItems={query.data?.total ?? 0}
            pageSize={pageSize}
            onChange={setPage}
            showSizeChanger
            onPageSizeChange={handlePageSizeChange}
          />
        </Box>
      )}
      <RemarkDialog
        friend={remarkFriend}
        notify={notify}
        onClose={() => setRemarkFriend(null)}
      />
      <ConfirmDialog
        open={Boolean(removeFriend)}
        title={t('im.contacts_page.remove_friend')}
        content={t('im.contacts_page.remove_confirm', {
          name: removeFriend?.remark || removeFriend?.name || removeFriend?.friend_user_id || '',
        })}
        confirmText={t('im.contacts_page.confirm')}
        cancelText={t('im.contacts_page.cancel')}
        loading={removeMutation.isPending}
        onConfirm={() => removeFriend && removeMutation.mutate(removeFriend.friend_user_id)}
        onClose={() => setRemoveFriend(null)}
      />
    </Box>
  );
};

// ==================== 好友申请面板 ====================

const STATUS_COLOR: Record<FriendRequestStatus, 'default' | 'success' | 'error' | 'warning'> = {
  pending: 'warning',
  accepted: 'success',
  rejected: 'error',
  cancelled: 'default',
};

const RequestsPanel: React.FC<{ notify: Notify }> = ({ notify }) => {
  const { t } = useTranslation('im');
  const queryClient = useQueryClient();
  const [direction, setDirection] = useState<'incoming' | 'outgoing'>('incoming');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(DEFAULT_PAGE_SIZE);

  const query = useQuery({
    queryKey: ['im-contacts', 'requests', direction, page, pageSize],
    queryFn: async () =>
      pickPaged<FriendRequest>(
        (
          await imApi.listFriendRequests({
            direction,
            page,
            page_size: pageSize,
          })
        ).data
      ),
  });

  const acceptMutation = useMutation({
    mutationFn: (id: string) => imApi.acceptFriendRequest(id),
    onSuccess: () => {
      notify(t('im.contacts_page.accept'), 'success');
      void queryClient.invalidateQueries({ queryKey: ['im-contacts'] });
    },
    onError: () => notify(t('im.contacts_page.accept_failed'), 'error'),
  });

  const rejectMutation = useMutation({
    mutationFn: (id: string) => imApi.rejectFriendRequest(id),
    onSuccess: () => {
      notify(t('im.contacts_page.reject'), 'success');
      void queryClient.invalidateQueries({ queryKey: ['im-contacts'] });
    },
    onError: () => notify(t('im.contacts_page.reject_failed'), 'error'),
  });

  const totalPages = Math.max(1, Math.ceil((query.data?.total ?? 0) / pageSize));

  const handlePageSizeChange = (size: number) => {
    setPageSize(size);
    setPage(1);
  };

  return (
    <Box>
      <Tabs
        value={direction}
        onChange={(_, value) => {
          setDirection(value);
          setPage(1);
        }}
        sx={{ mb: 1 }}
      >
        <Tab
          value='incoming'
          label={t('im.contacts_page.incoming')}
        />
        <Tab
          value='outgoing'
          label={t('im.contacts_page.outgoing')}
        />
      </Tabs>
      {query.isLoading ? (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
          <CircularProgress size={22} />
        </Box>
      ) : query.isError ? (
        <Alert severity='error'>{t('im.contacts_page.load_failed')}</Alert>
      ) : (query.data?.items.length ?? 0) === 0 ? (
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ py: 3, textAlign: 'center' }}
        >
          {t('im.contacts_page.empty_requests')}
        </Typography>
      ) : (
        <List disablePadding>
          {query.data?.items.map((r) => {
            const counterpart = r.counterpart;
            const displayName =
              counterpart?.name || (direction === 'incoming' ? r.from_user_id : r.to_user_id);
            const isPending = r.status === 'pending';
            return (
              <ListItem
                key={r.id}
                secondaryAction={
                  direction === 'incoming' && isPending ? (
                    <Box sx={{ display: 'flex', gap: 0.5 }}>
                      <Tooltip title={t('im.contacts_page.accept')}>
                        <IconButton
                          size='small'
                          color='success'
                          aria-label={t('im.contacts_page.accept')}
                          disabled={acceptMutation.isPending}
                          onClick={() => acceptMutation.mutate(r.id)}
                        >
                          <Check size={17} />
                        </IconButton>
                      </Tooltip>
                      <Tooltip title={t('im.contacts_page.reject')}>
                        <IconButton
                          size='small'
                          color='error'
                          aria-label={t('im.contacts_page.reject')}
                          disabled={rejectMutation.isPending}
                          onClick={() => rejectMutation.mutate(r.id)}
                        >
                          <X size={17} />
                        </IconButton>
                      </Tooltip>
                    </Box>
                  ) : (
                    <Chip
                      size='small'
                      color={STATUS_COLOR[r.status] ?? 'default'}
                      label={t(`im.contacts_page.status_${r.status}`)}
                    />
                  )
                }
              >
                <ListItemAvatar>
                  <Avatar src={counterpart?.avatar_url ?? undefined}>
                    {displayName.slice(0, 1)}
                  </Avatar>
                </ListItemAvatar>
                <ListItemText
                  primary={
                    <Box
                      component='span'
                      sx={{ display: 'inline-flex', alignItems: 'center', gap: 1 }}
                    >
                      {displayName}
                      {direction === 'outgoing' && isPending ? (
                        <Chip
                          size='small'
                          variant='outlined'
                          label={t('im.contacts_page.pending')}
                        />
                      ) : null}
                    </Box>
                  }
                  secondary={
                    <Box component='span'>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                        component='span'
                        sx={{ display: 'block' }}
                      >
                        {r.message?.trim() ? r.message : t('im.contacts_page.no_message')}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.disabled'
                      >
                        {formatTime(r.created_at)}
                        {r.responded_at ? ` · ${formatTime(r.responded_at)}` : ''}
                      </Typography>
                    </Box>
                  }
                />
              </ListItem>
            );
          })}
        </List>
      )}
      {(query.data?.total ?? 0) > 0 && (
        <Box sx={{ mt: 1.5 }}>
          <SharedPagination
            current={page}
            total={totalPages}
            totalItems={query.data?.total ?? 0}
            pageSize={pageSize}
            onChange={setPage}
            showSizeChanger
            onPageSizeChange={handlePageSizeChange}
          />
        </Box>
      )}
    </Box>
  );
};

// ==================== 页面容器 ====================

/** Tab 与 URL ?tab= 的映射；通知 data.link 用 requests/friends 直达。 */
const TAB_NAMES = ['directory', 'friends', 'requests', 'groups'] as const;

function tabIndexFromSearch(search: URLSearchParams): number {
  const raw = search.get('tab');
  const idx = TAB_NAMES.findIndex((name) => name === raw);
  return idx >= 0 ? idx : 0;
}

const ContactsPage: React.FC = () => {
  const { t } = useTranslation('im');
  const [searchParams, setSearchParams] = useSearchParams();
  // URL 作为 Tab 的唯一状态源：支持通知深链、刷新保持与浏览器前进/后退。
  const tab = tabIndexFromSearch(searchParams);

  // 收到的待处理申请数（申请 Tab 角标）；接受/拒绝后 RequestsPanel 失效
  // im-contacts 前缀查询，本计数会随之自动刷新。
  const pendingCountQuery = useQuery({
    queryKey: ['im-contacts', 'pending-count'],
    queryFn: async () => (await imApi.getPendingRequestCount()).data?.count ?? 0,
    staleTime: 30_000,
  });
  const pendingCount = typeof pendingCountQuery.data === 'number' ? pendingCountQuery.data : 0;

  const [snack, setSnack] = useState<{
    open: boolean;
    message: string;
    severity: 'success' | 'error' | 'info';
  }>({
    open: false,
    message: '',
    severity: 'success',
  });

  const notify = useCallback<Notify>((message, severity = 'success') => {
    setSnack({ open: true, message, severity });
  }, []);

  const handleTabChange = (_event: unknown, value: number) => {
    const next = new URLSearchParams(searchParams);
    if (value === 0) {
      next.delete('tab');
    } else {
      next.set('tab', TAB_NAMES[value] ?? 'directory');
    }
    setSearchParams(next, { replace: true });
    // 进入申请 Tab 时显式刷新角标；接受/拒绝后的即时刷新由 RequestsPanel
    // 失效 im-contacts 前缀查询（含本计数）负责。
    if (value === 2) {
      void pendingCountQuery.refetch();
    }
  };

  return (
    <PageContainer
      title={t('im.contacts_page.title')}
      subtitle={t('im.contacts_page.subtitle')}
    >
      <Box sx={{ maxWidth: 760, mx: 'auto' }}>
        <Tabs
          value={tab}
          onChange={handleTabChange}
          sx={{ mb: 2, borderBottom: 1, borderColor: 'divider' }}
        >
          <Tab label={t('im.contacts_page.tab_directory')} />
          <Tab label={t('im.contacts_page.tab_friends')} />
          <Tab
            label={
              <Badge
                badgeContent={pendingCount}
                color='error'
                max={99}
                sx={{ pr: 1 }}
              >
                {t('im.contacts_page.tab_requests')}
              </Badge>
            }
          />
          <Tab label={t('im.contacts_page.tab_groups')} />
        </Tabs>
        {tab === 0 && <DirectoryPanel notify={notify} />}
        {tab === 1 && <FriendsPanel notify={notify} />}
        {tab === 2 && <RequestsPanel notify={notify} />}
        {tab === 3 && <ContactGroupsPanel notify={notify} />}
      </Box>
      <Snackbar
        open={snack.open}
        autoHideDuration={3000}
        onClose={() => setSnack((s) => ({ ...s, open: false }))}
        anchorOrigin={{ vertical: 'bottom', horizontal: 'center' }}
      >
        <Alert
          severity={snack.severity}
          variant='filled'
          onClose={() => setSnack((s) => ({ ...s, open: false }))}
        >
          {snack.message}
        </Alert>
      </Snackbar>
    </PageContainer>
  );
};

export default ContactsPage;
