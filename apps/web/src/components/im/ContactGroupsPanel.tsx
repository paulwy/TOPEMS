import React, { useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  Avatar,
  Box,
  Button,
  Checkbox,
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
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Pencil, Plus, Search, Trash2, UserMinus, UserPlus } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { imApi, type ContactGroup, type Friend } from '@/api/im';
import { ConfirmDialog, personLine, type Notify } from './ContactsPage';

const FRIEND_PAGE_SIZE = 200;
// 个人好友量级远低于此；仅作异常 total 下的安全上限，避免无限翻页。
const MAX_FRIEND_PAGES = 50;
const GROUP_NAME_MAX = 50;
const SORT_MIN = -2147483648;
const SORT_MAX = 2147483647;

/** 排序值：空串按 0；仅接受整数且落在 i32 范围，非法返回 null。 */
function parseGroupSort(raw: string): number | null {
  const trimmed = raw.trim();
  if (trimmed === '') return 0;
  if (!/^-?\d+$/.test(trimmed)) return null;
  const value = Number(trimmed);
  return Number.isInteger(value) && value >= SORT_MIN && value <= SORT_MAX ? value : null;
}

/** 一次性聚合当前用户的全部好友，用于把分组里的 friend_user_id 解析为姓名/头像。 */
async function fetchAllFriends(): Promise<Friend[]> {
  const all: Friend[] = [];
  for (let page = 1; page <= MAX_FRIEND_PAGES; page += 1) {
    const res = await imApi.listFriends({ page, page_size: FRIEND_PAGE_SIZE });
    const items = res.data?.items ?? [];
    all.push(...items);
    const total = res.data?.total ?? 0;
    if (items.length === 0 || all.length >= total) break;
  }
  return all;
}

function extractErrorMessage(e: unknown, fallback: string): string {
  const message = (e as { response?: { data?: { message?: unknown } } })?.response?.data?.message;
  return typeof message === 'string' && message.trim() ? message : fallback;
}

// ==================== 新建 / 重命名分组 ====================

interface GroupNameDialogProps {
  open: boolean;
  group: ContactGroup | null;
  onClose: () => void;
  onSaved: () => void;
  notify: Notify;
}

const GroupNameDialog: React.FC<GroupNameDialogProps> = ({
  open,
  group,
  onClose,
  onSaved,
  notify,
}) => {
  const { t } = useTranslation('im');
  const [name, setName] = useState('');
  const [error, setError] = useState('');
  const [sortText, setSortText] = useState('0');
  const [sortError, setSortError] = useState('');

  useEffect(() => {
    if (open) {
      setName(group?.name ?? '');
      setError('');
      setSortText(String(group?.sort ?? 0));
      setSortError('');
    }
  }, [open, group]);

  const mutation = useMutation({
    mutationFn: async (sort: number) => {
      const trimmed = name.trim();
      if (group) {
        return imApi.updateContactGroup(group.id, { name: trimmed, sort });
      }
      return imApi.createContactGroup({ name: trimmed, sort });
    },
    onSuccess: () => {
      notify(
        group
          ? t('im.contacts_page.group_rename_success')
          : t('im.contacts_page.group_create_success'),
        'success'
      );
      onSaved();
      onClose();
    },
    onError: (e) =>
      notify(extractErrorMessage(e, t('im.contacts_page.group_action_failed')), 'error'),
  });

  const handleSubmit = () => {
    const trimmed = name.trim();
    if (!trimmed) {
      setError(t('im.contacts_page.group_name_required'));
      return;
    }
    if (trimmed.length > GROUP_NAME_MAX) {
      setError(t('im.contacts_page.group_name_too_long'));
      return;
    }
    const sort = parseGroupSort(sortText);
    if (sort === null) {
      setSortError(t('im.contacts_page.group_sort_invalid'));
      return;
    }
    setError('');
    setSortError('');
    mutation.mutate(sort);
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xs'
      fullWidth
    >
      <DialogTitle>
        {group
          ? t('im.contacts_page.group_rename_title')
          : t('im.contacts_page.group_create_title')}
      </DialogTitle>
      <DialogContent>
        <TextField
          autoFocus
          fullWidth
          label={t('im.contacts_page.group_name_label')}
          placeholder={t('im.contacts_page.group_name_placeholder')}
          value={name}
          onChange={(e) => {
            setName(e.target.value);
            if (error) setError('');
          }}
          error={Boolean(error)}
          helperText={error}
          slotProps={{ htmlInput: { maxLength: GROUP_NAME_MAX } }}
          sx={{ mt: 1 }}
        />
        <TextField
          fullWidth
          type='number'
          label={t('im.contacts_page.group_sort_label')}
          placeholder={t('im.contacts_page.group_sort_placeholder')}
          value={sortText}
          onChange={(e) => {
            setSortText(e.target.value);
            if (sortError) setSortError('');
          }}
          error={Boolean(sortError)}
          helperText={sortError || t('im.contacts_page.group_sort_hint')}
          slotProps={{ htmlInput: { step: 1 } }}
          sx={{ mt: 1.5 }}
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
          onClick={handleSubmit}
          disabled={mutation.isPending}
        >
          {mutation.isPending ? <CircularProgress size={16} /> : t('im.contacts_page.save')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

// ==================== 批量添加成员 ====================

interface AddMembersDialogProps {
  open: boolean;
  group: ContactGroup | null;
  friends: Friend[];
  onClose: () => void;
  onSaved: () => void;
  notify: Notify;
}

const AddMembersDialog: React.FC<AddMembersDialogProps> = ({
  open,
  group,
  friends,
  onClose,
  onSaved,
  notify,
}) => {
  const { t } = useTranslation('im');
  const [keyword, setKeyword] = useState('');
  const [debounced, setDebounced] = useState('');
  const [checked, setChecked] = useState<Set<string>>(new Set());

  useEffect(() => {
    if (open) {
      setKeyword('');
      setDebounced('');
      setChecked(new Set());
    }
  }, [open, group?.id]);

  useEffect(() => {
    const timer = setTimeout(() => setDebounced(keyword.trim().toLowerCase()), 300);
    return () => clearTimeout(timer);
  }, [keyword]);

  const inGroup = useMemo(() => new Set(group?.member_user_ids ?? []), [group]);

  const candidates = useMemo(() => {
    return friends.filter((f) => {
      if (inGroup.has(f.friend_user_id)) return false;
      if (!debounced) return true;
      return [f.name, f.department, f.position, f.remark].some((v) =>
        v?.toLowerCase().includes(debounced)
      );
    });
  }, [friends, inGroup, debounced]);

  const mutation = useMutation({
    mutationFn: (ids: string[]) => imApi.addGroupMembers(group!.id, ids),
    onSuccess: (res) => {
      const count = res.data?.added_count ?? 0;
      notify(t('im.contacts_page.group_add_success', { count }), 'success');
      setChecked(new Set());
      onSaved();
    },
    onError: (e) =>
      notify(extractErrorMessage(e, t('im.contacts_page.group_action_failed')), 'error'),
  });

  const toggle = (id: string) => {
    setChecked((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle>
        {t('im.contacts_page.group_add_title', { name: group?.name ?? '' })}
      </DialogTitle>
      <DialogContent>
        <TextField
          fullWidth
          size='small'
          value={keyword}
          onChange={(e) => setKeyword(e.target.value)}
          placeholder={t('im.contacts_page.group_search_placeholder')}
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
        {candidates.length === 0 ? (
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ py: 3, textAlign: 'center' }}
          >
            {t('im.contacts_page.group_no_candidates')}
          </Typography>
        ) : (
          <List
            disablePadding
            sx={{
              maxHeight: 360,
              overflow: 'auto',
              border: 1,
              borderColor: 'divider',
              borderRadius: 'var(--radius-sm, 4px)',
            }}
          >
            {candidates.map((f) => {
              const label = f.name || f.friend_user_id;
              return (
                <ListItem
                  key={f.friend_user_id}
                  disablePadding
                >
                  <Checkbox
                    checked={checked.has(f.friend_user_id)}
                    onChange={() => toggle(f.friend_user_id)}
                    slotProps={{ input: { 'aria-label': label } }}
                  />
                  <ListItemAvatar>
                    <Avatar src={f.avatar_url ?? undefined}>{label.slice(0, 1)}</Avatar>
                  </ListItemAvatar>
                  <ListItemText
                    primary={label}
                    secondary={personLine(f.department, f.position) || f.remark || ''}
                  />
                </ListItem>
              );
            })}
          </List>
        )}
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
          disabled={checked.size === 0 || mutation.isPending}
          onClick={() => mutation.mutate(Array.from(checked))}
        >
          {mutation.isPending ? (
            <CircularProgress size={16} />
          ) : (
            t('im.contacts_page.group_add_selected', { count: checked.size })
          )}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

// ==================== 分组管理面板（侧栏 + 成员） ====================

export const ContactGroupsPanel: React.FC<{ notify: Notify }> = ({ notify }) => {
  const { t } = useTranslation('im');
  const queryClient = useQueryClient();

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [nameOpen, setNameOpen] = useState(false);
  const [editingGroup, setEditingGroup] = useState<ContactGroup | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<ContactGroup | null>(null);
  const [removeTarget, setRemoveTarget] = useState<Friend | null>(null);

  const groupsQuery = useQuery({
    queryKey: ['im-contacts', 'groups'],
    queryFn: async () => (await imApi.listContactGroups()).data,
  });

  const friendsQuery = useQuery({
    queryKey: ['im-contacts', 'friends-all'],
    queryFn: fetchAllFriends,
  });

  const groups = groupsQuery.data?.items ?? [];
  const friends = friendsQuery.data ?? [];

  const friendMap = useMemo(() => {
    const map = new Map<string, Friend>();
    friends.forEach((f) => map.set(f.friend_user_id, f));
    return map;
  }, [friends]);

  const selectedGroup = useMemo(
    () => groups.find((g) => g.id === selectedId) ?? null,
    [groups, selectedId]
  );

  // 选中分组被删除后回退到未选择态。
  useEffect(() => {
    if (selectedId && !selectedGroup) setSelectedId(null);
  }, [selectedId, selectedGroup]);

  const invalidate = () => {
    void queryClient.invalidateQueries({ queryKey: ['im-contacts'] });
  };

  const deleteMutation = useMutation({
    mutationFn: (groupId: string) => imApi.deleteContactGroup(groupId),
    onSuccess: () => {
      notify(t('im.contacts_page.group_delete_success'), 'success');
      setDeleteTarget(null);
      setSelectedId(null);
      invalidate();
    },
    onError: (e) =>
      notify(extractErrorMessage(e, t('im.contacts_page.group_action_failed')), 'error'),
  });

  const removeMemberMutation = useMutation({
    mutationFn: (vars: { groupId: string; friendUserId: string }) =>
      imApi.removeGroupMember(vars.groupId, vars.friendUserId),
    onSuccess: () => {
      notify(t('im.contacts_page.group_remove_success'), 'success');
      setRemoveTarget(null);
      invalidate();
    },
    onError: (e) =>
      notify(extractErrorMessage(e, t('im.contacts_page.group_action_failed')), 'error'),
  });

  const members = useMemo(
    () =>
      (selectedGroup?.member_user_ids ?? []).map(
        (id) => friendMap.get(id) ?? ({ id, friend_user_id: id, name: id } as Friend)
      ),
    [selectedGroup, friendMap]
  );

  const openCreate = () => {
    setEditingGroup(null);
    setNameOpen(true);
  };

  const openEdit = (group: ContactGroup) => {
    setEditingGroup(group);
    setNameOpen(true);
  };

  return (
    <Box
      sx={{
        display: 'flex',
        gap: 2,
        flexDirection: { xs: 'column', sm: 'row' },
        alignItems: 'flex-start',
      }}
    >
      {/* 左：分组侧栏 */}
      <Box sx={{ width: { xs: '100%', sm: 240 }, flexShrink: 0 }}>
        <Button
          fullWidth
          variant='outlined'
          startIcon={<Plus size={16} />}
          onClick={openCreate}
          sx={{ mb: 1 }}
        >
          {t('im.contacts_page.group_new')}
        </Button>
        {groupsQuery.isLoading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={22} />
          </Box>
        ) : groupsQuery.isError ? (
          <Alert severity='error'>{t('im.contacts_page.load_failed')}</Alert>
        ) : groups.length === 0 ? (
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ py: 3, textAlign: 'center' }}
          >
            {t('im.contacts_page.group_empty')}
          </Typography>
        ) : (
          <List
            disablePadding
            sx={{
              border: 1,
              borderColor: 'divider',
              borderRadius: 'var(--radius-sm, 4px)',
              maxHeight: 480,
              overflow: 'auto',
            }}
          >
            {groups.map((g) => (
              <ListItem
                key={g.id}
                sx={g.id === selectedId ? { bgcolor: 'action.selected' } : undefined}
                secondaryAction={
                  <Box sx={{ display: 'flex', gap: 0.25 }}>
                    <Tooltip title={t('im.contacts_page.group_rename')}>
                      <IconButton
                        size='small'
                        aria-label={t('im.contacts_page.group_rename')}
                        onClick={() => openEdit(g)}
                      >
                        <Pencil size={15} />
                      </IconButton>
                    </Tooltip>
                    <Tooltip title={t('im.contacts_page.group_delete')}>
                      <IconButton
                        size='small'
                        color='error'
                        aria-label={t('im.contacts_page.group_delete')}
                        onClick={() => setDeleteTarget(g)}
                      >
                        <Trash2 size={15} />
                      </IconButton>
                    </Tooltip>
                  </Box>
                }
              >
                <ListItemText
                  primary={
                    <Button
                      color='inherit'
                      onClick={() => setSelectedId(g.id)}
                      sx={{
                        justifyContent: 'flex-start',
                        textTransform: 'none',
                        px: 0,
                        minWidth: 0,
                        fontWeight: g.id === selectedId ? 600 : 400,
                      }}
                    >
                      {g.name}
                    </Button>
                  }
                  secondary={t('im.contacts_page.group_members_count', {
                    count: g.member_count,
                  })}
                />
              </ListItem>
            ))}
          </List>
        )}
      </Box>

      {/* 右：成员管理 */}
      <Box sx={{ flex: 1, minWidth: 0, width: '100%' }}>
        {!selectedGroup ? (
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ py: 6, textAlign: 'center' }}
          >
            {t('im.contacts_page.group_select_hint')}
          </Typography>
        ) : (
          <>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 1,
                mb: 1.5,
                flexWrap: 'wrap',
              }}
            >
              <Box sx={{ minWidth: 0 }}>
                <Typography
                  variant='subtitle1'
                  sx={{ fontWeight: 600 }}
                  noWrap
                >
                  {selectedGroup.name}
                </Typography>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('im.contacts_page.group_members_count', {
                    count: selectedGroup.member_count,
                  })}
                </Typography>
              </Box>
              <Button
                variant='contained'
                size='small'
                startIcon={<UserPlus size={15} />}
                onClick={() => setAddOpen(true)}
              >
                {t('im.contacts_page.group_add_members')}
              </Button>
            </Box>
            {members.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ py: 4, textAlign: 'center' }}
              >
                {t('im.contacts_page.group_member_empty')}
              </Typography>
            ) : (
              <List
                disablePadding
                sx={{ border: 1, borderColor: 'divider', borderRadius: 'var(--radius-sm, 4px)' }}
              >
                {members.map((f) => (
                  <ListItem
                    key={f.friend_user_id}
                    secondaryAction={
                      <Tooltip title={t('im.contacts_page.group_remove_member')}>
                        <IconButton
                          size='small'
                          color='error'
                          aria-label={t('im.contacts_page.group_remove_member')}
                          onClick={() => setRemoveTarget(f)}
                        >
                          <UserMinus size={16} />
                        </IconButton>
                      </Tooltip>
                    }
                  >
                    <ListItemAvatar>
                      <Avatar src={f.avatar_url ?? undefined}>
                        {(f.name || f.friend_user_id).slice(0, 1)}
                      </Avatar>
                    </ListItemAvatar>
                    <ListItemText
                      primary={f.name || f.friend_user_id}
                      secondary={personLine(f.department, f.position) || f.remark || ''}
                    />
                  </ListItem>
                ))}
              </List>
            )}
          </>
        )}
      </Box>

      <GroupNameDialog
        open={nameOpen}
        group={editingGroup}
        onClose={() => setNameOpen(false)}
        onSaved={invalidate}
        notify={notify}
      />
      <AddMembersDialog
        open={addOpen}
        group={selectedGroup}
        friends={friends}
        onClose={() => setAddOpen(false)}
        onSaved={invalidate}
        notify={notify}
      />

      <ConfirmDialog
        open={Boolean(deleteTarget)}
        title={t('im.contacts_page.group_delete')}
        content={t('im.contacts_page.group_delete_confirm', {
          name: deleteTarget?.name ?? '',
          count: deleteTarget?.member_count ?? 0,
        })}
        confirmText={t('im.contacts_page.confirm')}
        cancelText={t('im.contacts_page.cancel')}
        loading={deleteMutation.isPending}
        onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
        onClose={() => setDeleteTarget(null)}
      />
      <ConfirmDialog
        open={Boolean(removeTarget)}
        title={t('im.contacts_page.group_remove_member')}
        content={t('im.contacts_page.group_remove_confirm', {
          name: removeTarget?.remark || removeTarget?.name || removeTarget?.friend_user_id || '',
        })}
        confirmText={t('im.contacts_page.confirm')}
        cancelText={t('im.contacts_page.cancel')}
        loading={removeMemberMutation.isPending}
        onConfirm={() => {
          if (selectedGroup && removeTarget) {
            removeMemberMutation.mutate({
              groupId: selectedGroup.id,
              friendUserId: removeTarget.friend_user_id,
            });
          }
        }}
        onClose={() => setRemoveTarget(null)}
      />
    </Box>
  );
};

export default ContactGroupsPanel;
