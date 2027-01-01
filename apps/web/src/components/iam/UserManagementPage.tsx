import React, { useEffect, useMemo, useState } from 'react';
import styles from './UserManagementPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { formatDateTime } from '@/utils/format';
import {
  Briefcase,
  Building2,
  Edit2,
  KeyRound,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  Ban,
  UserCheck,
  Users,
} from 'lucide-react';

import {
  Avatar,
  Badge,
  Button,
  Card,
  Drawer,
  FilterChip,
  Input,
  ListPageTemplate,
  Modal,
  Pagination,
  Select,
  ToastContainer,
} from '@/components/ui';
import type { DataTableColumn, Toast } from '@/components/ui';
import { authApi, userApi } from '@/api/iam';
import type { User } from '@/api/iam';
import { getUserDisplayName } from '@topems/shared-types';
import { IAM_PATHS } from '@/module-configs/iam/config';
import i18n from '@/i18n';
import CompanyScopeDialog from './CompanyScopeDialog';
import PositionDialog from './PositionDialog';
import BatchPositionDialog from './BatchPositionDialog';
import { useOptionalAuth } from '@/hooks/useAuth';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['iam', 'users'];

const UserManagementPage: React.FC = () => {
  const queryClient = useQueryClient();
  // 岗位分配走平台专属端点（GET/POST /iam/positions → iam:read），
  // 租户管理员（只有 tenant:iam:*）调用会 403，入口按原始权限码隐藏，避免点了才报错。
  // 用可选 auth：本页会被单测直接渲染（不套 AuthProvider），取不到上下文时
  // 按旧行为放行，只有明确拿到权限集且缺 iam:read 时才隐藏。
  const auth = useOptionalAuth();
  const canManagePositions = auth ? auth.permissions.includes('iam:read') : true;

  const [search, setSearch] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [statusFilter, setStatusFilter] = useState<'all' | 'active' | 'inactive'>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [editingUser, setEditingUser] = useState<User | null>(null);

  const [deleteTarget, setDeleteTarget] = useState<User | null>(null);
  // 重置密码：目标用户 + 两次输入
  const [resetTarget, setResetTarget] = useState<User | null>(null);
  const [resetPassword, setResetPassword] = useState('');
  const [resetPasswordConfirm, setResetPasswordConfirm] = useState('');
  const [scopeTarget, setScopeTarget] = useState<User | null>(null);
  const [positionTarget, setPositionTarget] = useState<User | null>(null);
  const [batchPositionOpen, setBatchPositionOpen] = useState(false);
  const [toggleTarget, setToggleTarget] = useState<User | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(search.trim()), 300);
    return () => clearTimeout(timer);
  }, [search]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, debouncedSearch, statusFilter],
    queryFn: async () => {
      const response = await authApi.listUsers({
        page: 1,
        page_size: 50,
        search: debouncedSearch || undefined,
      });
      if (!response.success) {
        throw new Error(response.message || i18n.t('iam.user_management_page.k0'));
      }
      const allUsers = response.data?.users || [];
      const filtered =
        statusFilter === 'all'
          ? allUsers
          : allUsers.filter((u) => (statusFilter === 'active' ? u.isactive : !u.isactive));
      return {
        users: filtered,
        total: response.data?.total || 0,
      };
    },
  });

  const createMutation = useMutation({
    mutationFn: authApi.createUser,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDrawerOpen(false);
      pushToast('success', i18n.t('iam.user_management_page.k1'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, data }: { id: string; data: Parameters<typeof authApi.updateUser>[1] }) =>
      authApi.updateUser(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDrawerOpen(false);
      setEditingUser(null);
      pushToast('success', i18n.t('iam.user_management_page.k2'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  const deleteMutation = useMutation({
    mutationFn: authApi.deleteUser,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', i18n.t('iam.user_management_page.k3'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  const pushToast = (variant: Toast['variant'], message: string) => {
    const id = `${Date.now()}-${Math.random()}`;
    setToasts((prev) => [...prev, { id, variant, message }]);
  };

  const resetPasswordMutation = useMutation({
    mutationFn: (payload: { userId: string; newPassword: string }) =>
      userApi.resetUserPassword(payload.userId, payload.newPassword),
    onSuccess: (res) => {
      setResetTarget(null);
      setResetPassword('');
      setResetPasswordConfirm('');
      pushToast('success', res?.message || i18n.t('iam.user_management.reset_password_success'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  const dismissToast = (id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  };

  const handleEdit = (user: User) => {
    setEditingUser(user);
    setDrawerOpen(true);
  };

  const handleCreate = () => {
    setEditingUser(null);
    setDrawerOpen(true);
  };

  // 重置密码前先做本地校验：长度与两次一致，避免打到后端才报错。
  const handleResetPassword = () => {
    if (!resetTarget) return;
    if (resetPassword.length < 8) {
      pushToast('error', i18n.t('iam.user_management.reset_password_too_short'));
      return;
    }
    if (resetPassword !== resetPasswordConfirm) {
      pushToast('error', i18n.t('iam.user_management.reset_password_mismatch'));
      return;
    }
    resetPasswordMutation.mutate({ userId: resetTarget.id, newPassword: resetPassword });
  };

  const handleSubmit = (formData: UserFormData) => {
    if (editingUser) {
      updateMutation.mutate({
        id: editingUser.id,
        data: {
          full_name: formData.full_name,
          email: formData.email,
          isactive: formData.isactive,
        },
      });
    } else {
      createMutation.mutate({
        username: formData.username,
        email: formData.email,
        password: formData.password,
        full_name: formData.full_name,
      });
    }
  };

  const toggleMutation = useMutation({
    mutationFn: async (user: User) => {
      if (user.isactive) {
        await userApi.disableUser(user.id);
      } else {
        await userApi.enableUser(user.id);
      }
    },
    onSuccess: () => {
      setToggleTarget(null);
      void queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      pushToast('success', i18n.t('iam.user_management.toggle_success'));
    },
    onError: () => {
      pushToast('error', i18n.t('iam.user_management.toggle_failed'));
    },
  });

  const columns: DataTableColumn<User>[] = useMemo(
    () => [
      {
        key: 'username',
        header: i18n.t('iam.user_management_page.k7'),
        render: (row) => (
          <div className={styles.il1}>
            <Avatar
              name={getUserDisplayName(row)}
              size='sm'
              status={row.isactive ? 'online' : 'offline'}
            />
            <div className={styles.il2}>
              <span className={styles.il3}>{row.username}</span>
              {row.full_name && <span className={styles.il4}>{row.full_name}</span>}
            </div>
          </div>
        ),
      },
      {
        key: 'email',
        header: i18n.t('iam.user_management_page.k8'),
      },
      {
        key: 'isactive',
        header: i18n.t('iam.user_management_page.k9'),
        align: 'center',
        render: (row) => (
          <Badge variant={row.isactive ? 'success' : 'default'}>
            {row.isactive
              ? i18n.t('iam.user_management.status_active')
              : i18n.t('iam.user_management.status_inactive')}
          </Badge>
        ),
      },
      {
        key: 'created_at',
        header: i18n.t('iam.user_management_page.k10'),
        render: (row) => <span className={styles.il5}>{formatDateTime(row.created_at)}</span>,
      },
      {
        key: 'actions',
        header: i18n.t('iam.user_management_page.k11'),
        align: 'right',
        render: (row) => (
          <div className={styles.il6}>
            <Button
              variant='ghost'
              size='sm'
              onClick={() => setScopeTarget(row)}
              aria-label={i18n.t('iam.company_scope_dialog.open')}
            >
              <Building2 size={14} />
            </Button>
            {canManagePositions && (
              <Button
                variant='ghost'
                size='sm'
                onClick={() => setPositionTarget(row)}
                aria-label={i18n.t('iam.user_management.position_button')}
              >
                <Briefcase size={14} />
              </Button>
            )}
            <Button
              variant='ghost'
              size='sm'
              onClick={() => setToggleTarget(row)}
              aria-label={
                row.isactive
                  ? i18n.t('iam.user_management.disable_button')
                  : i18n.t('iam.user_management.enable_button')
              }
            >
              {row.isactive ? <Ban size={14} /> : <UserCheck size={14} />}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              onClick={() => handleEdit(row)}
              aria-label={i18n.t('iam.user_management_page.k33')}
            >
              <Edit2 size={14} />
            </Button>
            <Button
              variant='ghost'
              size='sm'
              onClick={() => {
                setResetTarget(row);
                setResetPassword('');
                setResetPasswordConfirm('');
              }}
              aria-label={i18n.t('iam.user_management.reset_password_button')}
            >
              <KeyRound size={14} />
            </Button>
            <Button
              variant='ghost'
              size='sm'
              onClick={() => setDeleteTarget(row)}
              aria-label={i18n.t('iam.user_management_page.k34')}
            >
              <Trash2 size={14} />
            </Button>
          </div>
        ),
      },
    ],
    []
  );

  // 分页数据计算
  const allUsers = data?.users || [];
  const totalPages = Math.max(1, Math.ceil(allUsers.length / pageSize));
  const pagedUsers = allUsers.slice((currentPage - 1) * pageSize, currentPage * pageSize);

  // 搜索或筛选变化时重置页码
  useEffect(() => {
    setCurrentPage(1);
  }, [debouncedSearch, statusFilter]);

  const toolbar = (
    <>
      <div className={styles.il7}>
        <div className={styles.il8}>
          <Input
            placeholder={i18n.t('iam.user_management_page.k12')}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            leftIcon={
              <Search
                size={16}
                className={styles.il9}
              />
            }
          />
        </div>
        <div className={styles.il10}>
          <FilterChip
            label={i18n.t('iam.user_management.filter_all')}
            active={statusFilter === 'all'}
            onRemove={statusFilter === 'all' ? undefined : () => setStatusFilter('all')}
            onClick={() => setStatusFilter('all')}
          />
          <FilterChip
            label={i18n.t('iam.user_management.status_active')}
            active={statusFilter === 'active'}
            onRemove={statusFilter === 'active' ? undefined : () => setStatusFilter('all')}
            onClick={() => setStatusFilter('active')}
          />
          <FilterChip
            label={i18n.t('iam.user_management.status_inactive')}
            active={statusFilter === 'inactive'}
            onRemove={statusFilter === 'inactive' ? undefined : () => setStatusFilter('all')}
            onClick={() => setStatusFilter('inactive')}
          />
        </div>
      </div>
      <div className={styles.il11}>
        <Button
          variant='secondary'
          leftIcon={<RefreshCw size={16} />}
          onClick={() => refetch()}
        >
          {i18n.t('iam.user_management_page.k13')}
        </Button>
        {canManagePositions && (
          <Button
            variant='secondary'
            leftIcon={<Users size={16} />}
            onClick={() => setBatchPositionOpen(true)}
          >
            {i18n.t('iam.user_management.batch_position')}
          </Button>
        )}
        <Button
          variant='primary'
          leftIcon={<Plus size={16} />}
          onClick={handleCreate}
        >
          {i18n.t('iam.user_management_page.k14')}
        </Button>
      </div>
    </>
  );

  return (
    <>
      <ListPageTemplate<User>
        header={{
          title: i18n.t('iam.user_management_page.k6'),
          subtitle: i18n.t('iam.user_management_page.k15'),
          breadcrumbs: [
            { label: i18n.t('iam.user_management_page.k4'), href: '/dashboard' },
            { label: i18n.t('iam.user_management_page.k5'), href: IAM_PATHS.root },
            { label: i18n.t('iam.user_management_page.k6') },
          ],
        }}
        toolbar={toolbar}
        columns={columns}
        data={pagedUsers}
        rowKey='id'
        loading={isLoading}
        error={error instanceof Error ? error.message : null}
        emptyTitle={i18n.t('iam.user_management_page.k16')}
        emptyDescription={i18n.t('iam.user_management_page.k17')}
        emptyAction={{ label: i18n.t('iam.user_management_page.k14'), onClick: handleCreate }}
      />

      {
        <div className={styles.il12}>
          <Pagination
            current={currentPage}
            total={totalPages}
            pageSize={pageSize}
            totalItems={allUsers.length}
            onChange={setCurrentPage}
            showSizeChanger
            pageSizeOptions={[10, 20, 50]}
            onPageSizeChange={(size) => {
              setPageSize(size);
              setCurrentPage(1);
            }}
          />
        </div>
      }

      <UserDrawer
        open={drawerOpen}
        onClose={() => setDrawerOpen(false)}
        user={editingUser}
        onSubmit={handleSubmit}
        loading={createMutation.isPending || updateMutation.isPending}
      />

      <CompanyScopeDialog
        open={scopeTarget !== null}
        user={scopeTarget ? { id: scopeTarget.id, username: scopeTarget.username } : null}
        onClose={() => setScopeTarget(null)}
        onSaved={() => void refetch()}
      />

      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={i18n.t('iam.user_management_page.k18')}
        description={
          deleteTarget
            ? i18n.t('iam.user_management.confirm_delete', { name: deleteTarget.username })
            : ''
        }
        size='sm'
        footer={
          <>
            <Button
              variant='secondary'
              onClick={() => setDeleteTarget(null)}
            >
              {i18n.t('iam.user_management_page.k20')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {i18n.t('iam.user_management_page.k21')}
            </Button>
          </>
        }
      >
        <></>
      </Modal>

      <Modal
        open={!!toggleTarget}
        onClose={() => setToggleTarget(null)}
        title={
          toggleTarget?.isactive
            ? i18n.t('iam.user_management.disable_title')
            : i18n.t('iam.user_management.enable_title')
        }
        description={
          toggleTarget
            ? (toggleTarget.isactive
                ? i18n.t('iam.user_management.disable_confirm')
                : i18n.t('iam.user_management.enable_confirm')
              ).replace('{name}', toggleTarget.username)
            : ''
        }
        size='sm'
        footer={
          <>
            <Button
              variant='secondary'
              onClick={() => setToggleTarget(null)}
            >
              {i18n.t('iam.user_management.cancel')}
            </Button>
            <Button
              variant='danger'
              loading={toggleMutation.isPending}
              onClick={() => toggleTarget && toggleMutation.mutate(toggleTarget)}
            >
              {toggleTarget?.isactive
                ? i18n.t('iam.user_management.disable_button')
                : i18n.t('iam.user_management.enable_button')}
            </Button>
          </>
        }
      >
        <></>
      </Modal>

      <Modal
        open={!!resetTarget}
        onClose={() => setResetTarget(null)}
        title={i18n.t('iam.user_management.reset_password_title')}
        description={i18n
          .t('iam.user_management.reset_password_desc')
          .replace('{name}', resetTarget?.username ?? '')}
        size='sm'
        footer={
          <>
            <Button
              variant='secondary'
              onClick={() => setResetTarget(null)}
            >
              {i18n.t('iam.user_management.cancel')}
            </Button>
            <Button
              variant='primary'
              loading={resetPasswordMutation.isPending}
              onClick={handleResetPassword}
            >
              {i18n.t('iam.user_management.reset_password_submit')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'grid', gap: 'var(--space-3)' }}>
          <Input
            label={i18n.t('iam.user_management.reset_password_new')}
            type='password'
            value={resetPassword}
            onChange={(e) => setResetPassword(e.target.value)}
          />
          <Input
            label={i18n.t('iam.user_management.reset_password_confirm')}
            type='password'
            value={resetPasswordConfirm}
            onChange={(e) => setResetPasswordConfirm(e.target.value)}
          />
        </div>
      </Modal>

      {canManagePositions && (
        <>
          <PositionDialog
            open={!!positionTarget}
            user={positionTarget}
            onClose={() => setPositionTarget(null)}
            onSaved={() => queryClient.invalidateQueries({ queryKey: QUERY_KEY })}
          />

          <BatchPositionDialog
            open={batchPositionOpen}
            onClose={() => setBatchPositionOpen(false)}
            onSaved={() => queryClient.invalidateQueries({ queryKey: QUERY_KEY })}
          />
        </>
      )}

      <ToastContainer
        toasts={toasts}
        onDismiss={dismissToast}
        position='top-right'
      />
    </>
  );
};

interface UserFormData {
  username: string;
  email: string;
  password: string;
  full_name: string;
  isactive: boolean;
}

const UserDrawer: React.FC<{
  open: boolean;
  onClose: () => void;
  user: User | null;
  onSubmit: (data: UserFormData) => void;
  loading: boolean;
}> = ({ open, onClose, user, onSubmit, loading }) => {
  const [formData, setFormData] = useState<UserFormData>({
    username: '',
    email: '',
    password: '',
    full_name: '',
    isactive: true,
  });

  useEffect(() => {
    if (user) {
      setFormData({
        username: user.username,
        email: user.email,
        password: '',
        full_name: user.full_name || '',
        isactive: user.isactive,
      });
    } else {
      setFormData({ username: '', email: '', password: '', full_name: '', isactive: true });
    }
  }, [user, open]);

  const isEdit = !!user;

  return (
    <Drawer
      open={open}
      onClose={onClose}
      title={
        isEdit ? i18n.t('iam.user_management_page.k22') : i18n.t('iam.user_management_page.k23')
      }
      description={
        isEdit ? i18n.t('iam.user_management_page.k24') : i18n.t('iam.user_management_page.k25')
      }
      size='md'
      footer={
        <>
          <Button
            variant='secondary'
            onClick={onClose}
          >
            {i18n.t('iam.user_management_page.k20')}
          </Button>
          <Button
            variant='primary'
            loading={loading}
            onClick={() => onSubmit(formData)}
          >
            {isEdit
              ? i18n.t('iam.user_management_page.k26')
              : i18n.t('iam.user_management_page.k27')}
          </Button>
        </>
      }
    >
      <div className={styles.il13}>
        <Card>
          <div className={styles.il14}>
            <Input
              label={i18n.t('iam.user_management_page.k28')}
              value={formData.username}
              disabled={isEdit}
              onChange={(e) => setFormData((d) => ({ ...d, username: e.target.value }))}
            />
            <Input
              label={i18n.t('iam.user_management_page.k29')}
              value={formData.email}
              onChange={(e) => setFormData((d) => ({ ...d, email: e.target.value }))}
            />
            <Input
              label={i18n.t('iam.user_management_page.k30')}
              value={formData.full_name}
              onChange={(e) => setFormData((d) => ({ ...d, full_name: e.target.value }))}
            />
            {!isEdit && (
              <Input
                label={i18n.t('iam.user_management_page.k31')}
                type='password'
                value={formData.password}
                onChange={(e) => setFormData((d) => ({ ...d, password: e.target.value }))}
              />
            )}
            <Select
              label={i18n.t('iam.user_management_page.k32')}
              value={formData.isactive ? 'active' : 'inactive'}
              options={[
                { value: 'active', label: i18n.t('iam.user_management.status_active') },
                { value: 'inactive', label: i18n.t('iam.user_management.status_inactive') },
              ]}
              onChange={(e) =>
                setFormData((d) => ({ ...d, isactive: e.target.value === 'active' }))
              }
            />
          </div>
        </Card>
      </div>
    </Drawer>
  );
};

export default UserManagementPage;
