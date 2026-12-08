import React, { useEffect, useMemo, useState } from 'react';
import styles from './TenantManagementPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Building2,
  CheckCircle,
  Clock,
  XCircle,
  Edit2,
  Layers,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  UserPlus,
} from 'lucide-react';

import {
  Avatar,
  Badge,
  Button,
  Drawer,
  Input,
  ListPageTemplate,
  Modal,
  Select,
  StatTile,
  ToastContainer,
} from '@/components/ui';
import type { DataTableColumn, Toast } from '@/components/ui';
import { tenantApi } from '@/api/tenant';
import type {
  Tenant,
  TenantStatus,
  TenantPlan,
  TenantModule,
  OnboardTenantRequest,
} from '@/api/tenant/types';
import { useTranslation } from 'react-i18next';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['admin', 'tenants'];

// 表单 label（字号迁 token，px 精确等价；其余值不变）
const formLabel: React.CSSProperties = {
  display: 'block',
  marginBottom: 'var(--space-1)',
  fontSize: 'var(--text-base)',
  fontWeight: 500,
};

const formatDateTime = (value?: string) => {
  if (!value) return '-';
  try {
    const d = new Date(value);
    const pad = (n: number) => n.toString().padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  } catch {
    return value;
  }
};

const statusConfig: Record<
  TenantStatus,
  { labelKey: string; variant: 'success' | 'warning' | 'error' | 'info' }
> = {
  active: { labelKey: 'admin.tenant_management_page.status_active', variant: 'success' },
  trial: { labelKey: 'admin.tenant_management_page.status_trial', variant: 'info' },
  suspended: { labelKey: 'admin.tenant_management_page.status_suspended', variant: 'warning' },
  expired: { labelKey: 'admin.tenant_management_page.status_expired', variant: 'error' },
};

const planConfig: Record<TenantPlan, { labelKey: string; variant: 'default' | 'info' | 'cyan' }> = {
  basic: { labelKey: 'admin.tenant_management_page.plan_basic', variant: 'default' },
  professional: { labelKey: 'admin.tenant_management_page.plan_professional', variant: 'info' },
  enterprise: { labelKey: 'admin.tenant_management_page.plan_enterprise', variant: 'cyan' },
};

const TenantManagementPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const [search, setSearch] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [statusFilter, setStatusFilter] = useState<'all' | TenantStatus>('all');

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [editingTenant, setEditingTenant] = useState<Tenant | null>(null);

  const [deleteTarget, setDeleteTarget] = useState<Tenant | null>(null);
  const [onboardOpen, setOnboardOpen] = useState(false);
  const [moduleTarget, setModuleTarget] = useState<Tenant | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(search.trim()), 300);
    return () => clearTimeout(timer);
  }, [search]);

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4000);
  };

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, debouncedSearch, statusFilter],
    queryFn: async () => {
      const response = await tenantApi.listTenants({
        page: 1,
        pageSize: 100,
        search: debouncedSearch || undefined,
        status: statusFilter !== 'all' ? statusFilter : undefined,
      });
      if (!response.success) {
        throw new Error(response.message || t('admin.tenant_management_page.load_failed'));
      }
      return {
        tenants: response.data?.items || [],
        total: response.data?.total || 0,
      };
    },
  });

  const createMutation = useMutation({
    mutationFn: tenantApi.createTenant,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDrawerOpen(false);
      pushToast('success', t('admin.tenant_management_page.created'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, data }: { id: string; data: Partial<Tenant> }) =>
      tenantApi.updateTenant(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDrawerOpen(false);
      setEditingTenant(null);
      pushToast('success', t('admin.tenant_management_page.updated'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  /**
   * 原子开通租户（POST /tenant/onboard）：建租户 + 管理员 + 默认部门一次完成。
   * 与既有 createTenant(/tenant/create) 并存：前者只建租户行，这里连管理员一起初始化。
   */
  const onboardMutation = useMutation({
    mutationFn: (payload: OnboardTenantRequest) => tenantApi.onboardTenant(payload),
    onSuccess: (res) => {
      if (!res.success) {
        pushToast('error', res.message || t('admin.tenant_management_page.onboard_failed'));
        return;
      }
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setOnboardOpen(false);
      pushToast('success', t('admin.tenant_management_page.onboard_success'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  const modulesQuery = useQuery({
    queryKey: ['admin', 'tenant-modules', moduleTarget?.id],
    enabled: Boolean(moduleTarget?.id),
    queryFn: async () => {
      if (!moduleTarget) return [];
      const res = await tenantApi.listTenantModules(moduleTarget.id);
      return res.data || [];
    },
  });

  const moduleMutation = useMutation({
    mutationFn: ({
      tenantId,
      code,
      activate,
    }: {
      tenantId: string;
      code: string;
      activate: boolean;
    }) =>
      activate
        ? tenantApi.activateTenantModule(tenantId, code)
        : tenantApi.deactivateTenantModule(tenantId, code),
    onSuccess: (res) => {
      if (!res.success) {
        pushToast('error', res.message || t('admin.tenant_management_page.module_toggle_failed'));
        return;
      }
      queryClient.invalidateQueries({ queryKey: ['admin', 'tenant-modules', moduleTarget?.id] });
      pushToast('success', t('admin.tenant_management_page.module_toggle_success'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => tenantApi.deleteTenant(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('admin.tenant_management_page.deleted'));
    },
    onError: (err: Error) => pushToast('error', err.message),
  });

  const stats = useMemo(() => {
    const tenants = data?.tenants || [];
    return {
      total: tenants.length,
      active: tenants.filter((t) => t.status === 'active').length,
      trial: tenants.filter((t) => t.status === 'trial').length,
      expired: tenants.filter((t) => t.status === 'expired').length,
    };
  }, [data]);

  const columns: DataTableColumn<Tenant>[] = [
    {
      key: 'name',
      header: t('admin.tenant_management_page.col_name'),
      sortable: true,
      render: (row) => (
        <div className={styles.il1}>
          <Avatar
            name={row.name}
            size='sm'
            variant='rounded'
          />
          <div>
            <div className={styles.il2}>{row.name}</div>
            <div className={styles.il3}>{row.code}</div>
          </div>
        </div>
      ),
    },
    {
      key: 'plan',
      header: t('admin.tenant_management_page.col_plan'),
      sortable: true,
      render: (row) => {
        const config = planConfig[row.plan] || planConfig.basic;
        return <Badge variant={config.variant}>{t(config.labelKey)}</Badge>;
      },
    },
    {
      key: 'status',
      header: t('admin.tenant_management_page.col_status'),
      sortable: true,
      render: (row) => {
        const config = statusConfig[row.status] || statusConfig.active;
        return <Badge variant={config.variant}>{t(config.labelKey)}</Badge>;
      },
    },
    {
      key: 'quota_users',
      header: t('admin.tenant_management_page.col_quota'),
      align: 'right',
      render: (row) => <span>{row.quota_users || '-'}</span>,
    },
    {
      key: 'created_at',
      header: t('admin.tenant_management_page.col_created'),
      sortable: true,
      render: (row) => <span className={styles.il4}>{formatDateTime(row.created_at)}</span>,
    },
    {
      key: 'actions',
      header: t('admin.tenant_management_page.col_actions'),
      align: 'right',
      width: 200,
      render: (row) => (
        <div className={styles.il5}>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Layers size={14} />}
            onClick={() => setModuleTarget(row)}
          >
            {t('admin.tenant_management_page.modules_btn')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Edit2 size={14} />}
            onClick={() => {
              setEditingTenant(row);
              setDrawerOpen(true);
            }}
          >
            {t('admin.tenant_management_page.btn_edit')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Trash2 size={14} />}
            onClick={() => setDeleteTarget(row)}
            className={styles.il6}
          >
            {t('admin.tenant_management_page.btn_delete')}
          </Button>
        </div>
      ),
    },
  ];

  const handleCreate = () => {
    setEditingTenant(null);
    setDrawerOpen(true);
  };

  const handleSubmit = (formData: Partial<Tenant>) => {
    if (editingTenant) {
      updateMutation.mutate({ id: editingTenant.id, data: formData });
    } else {
      createMutation.mutate(formData as unknown as Parameters<typeof createMutation.mutate>[0]);
    }
  };

  return (
    <>
      <ListPageTemplate<Tenant>
        header={{
          title: t('admin.tenant_management_page.title'),
          subtitle: t('admin.tenant_management_page.subtitle'),
        }}
        toolbar={
          <>
            <div className={styles.il7}>
              <Input
                placeholder={t('admin.tenant_management_page.search_placeholder')}
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il8}
              />
              <Select
                value={statusFilter}
                onChange={(e) => setStatusFilter(e.target.value as 'all' | TenantStatus)}
                options={[
                  { value: 'all', label: t('admin.tenant_management_page.filter_status_all') },
                  { value: 'active', label: t('admin.tenant_management_page.status_active') },
                  { value: 'trial', label: t('admin.tenant_management_page.status_trial') },
                  { value: 'suspended', label: t('admin.tenant_management_page.status_suspended') },
                  { value: 'expired', label: t('admin.tenant_management_page.status_expired') },
                ]}
                className={styles.il9}
              />
            </div>
            <div className={styles.il10}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('admin.tenant_management_page.btn_refresh')}
              </Button>
              <Button
                variant='ghost'
                leftIcon={<UserPlus size={16} />}
                onClick={() => setOnboardOpen(true)}
              >
                {t('admin.tenant_management_page.onboard_btn')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={handleCreate}
              >
                {t('admin.tenant_management_page.btn_new')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={data?.tenants || []}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('admin.tenant_management_page.empty_title')}
        emptyDescription={t('admin.tenant_management_page.empty_description')}
        footer={
          <div className={styles.il11}>
            <StatTile
              loading={isLoading}
              label={t('admin.tenant_management_page.stat_total')}
              value={stats.total}
              icon={Building2}
              accent='amber'
            />
            <StatTile
              loading={isLoading}
              label={t('admin.tenant_management_page.stat_active')}
              value={stats.active}
              icon={CheckCircle}
              accent='success'
            />
            <StatTile
              loading={isLoading}
              label={t('admin.tenant_management_page.stat_trial')}
              value={stats.trial}
              icon={Clock}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('admin.tenant_management_page.stat_expired')}
              value={stats.expired}
              icon={XCircle}
              accent='error'
            />
          </div>
        }
      />

      {/* 编辑/新建抽屉 */}
      <Drawer
        open={drawerOpen}
        onClose={() => {
          setDrawerOpen(false);
          setEditingTenant(null);
        }}
        title={
          editingTenant
            ? t('admin.tenant_management_page.drawer_edit_title')
            : t('admin.tenant_management_page.drawer_new_title')
        }
        size='md'
      >
        <TenantForm
          initialData={editingTenant}
          onSubmit={handleSubmit}
          onCancel={() => {
            setDrawerOpen(false);
            setEditingTenant(null);
          }}
          submitting={createMutation.isPending || updateMutation.isPending}
        />
      </Drawer>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('admin.tenant_management_page.modal_delete_title')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('admin.tenant_management_page.btn_cancel')}
            </Button>
            <Button
              variant='danger'
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
              loading={deleteMutation.isPending}
            >
              {t('admin.tenant_management_page.btn_confirm_delete')}
            </Button>
          </>
        }
      >
        <p className={styles.il12}>
          {t('admin.tenant_management_page.delete_confirm', { name: deleteTarget?.name })}
        </p>
      </Modal>

      {/* 开通租户（含管理员）：走原子接口 /tenant/onboard */}
      <Modal
        open={onboardOpen}
        onClose={() => setOnboardOpen(false)}
        title={t('admin.tenant_management_page.onboard_title')}
        size='md'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setOnboardOpen(false)}
            >
              {t('admin.tenant_management_page.btn_cancel')}
            </Button>
            <Button
              variant='primary'
              loading={onboardMutation.isPending}
              onClick={() => {
                const form = document.getElementById('onboard-tenant-form');
                if (form instanceof HTMLFormElement) form.requestSubmit();
              }}
            >
              {t('admin.tenant_management_page.onboard_submit')}
            </Button>
          </>
        }
      >
        <OnboardTenantForm
          submitting={onboardMutation.isPending}
          onSubmit={(payload) => onboardMutation.mutate(payload)}
        />
      </Modal>

      {/* 租户模块启停 */}
      <Modal
        open={!!moduleTarget}
        onClose={() => setModuleTarget(null)}
        title={`${t('admin.tenant_management_page.modules_title')}${moduleTarget ? ` · ${moduleTarget.name}` : ''}`}
        size='md'
        footer={
          <Button
            variant='ghost'
            onClick={() => setModuleTarget(null)}
          >
            {t('admin.tenant_management_page.btn_cancel')}
          </Button>
        }
      >
        <p className={styles.il12}>{t('admin.tenant_management_page.modules_desc')}</p>
        {modulesQuery.isLoading ? (
          <p className={styles.il12}>{t('admin.tenant_management_page.modules_loading')}</p>
        ) : (modulesQuery.data || []).length === 0 ? (
          <p className={styles.il12}>{t('admin.tenant_management_page.modules_empty')}</p>
        ) : (
          <div className={styles.il13}>
            {(modulesQuery.data || []).map((mod: TenantModule) => (
              <div
                key={mod.id}
                className={styles.il10}
                style={{ justifyContent: 'space-between', width: '100%' }}
              >
                <div>
                  <div className={styles.il2}>{mod.module_name || mod.module_code}</div>
                  <div className={styles.il3}>
                    {mod.module_code} · {mod.tier}
                  </div>
                </div>
                <div className={styles.il5}>
                  <Badge variant={mod.is_active ? 'success' : 'default'}>
                    {mod.is_active
                      ? t('admin.tenant_management_page.module_active')
                      : t('admin.tenant_management_page.module_inactive')}
                  </Badge>
                  <Button
                    size='sm'
                    variant='ghost'
                    loading={moduleMutation.isPending}
                    onClick={() => {
                      if (!moduleTarget) return;
                      moduleMutation.mutate({
                        tenantId: moduleTarget.id,
                        code: mod.module_code,
                        activate: !mod.is_active,
                      });
                    }}
                  >
                    {mod.is_active
                      ? t('admin.tenant_management_page.module_deactivate')
                      : t('admin.tenant_management_page.module_activate')}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

// 租户表单组件
interface TenantFormProps {
  initialData: Tenant | null;
  onSubmit: (data: Partial<Tenant>) => void;
  onCancel: () => void;
  submitting: boolean;
}

interface OnboardTenantFormProps {
  onSubmit: (payload: OnboardTenantRequest) => void;
  submitting: boolean;
}

/**
 * 开通租户表单：字段与后端 OnboardTenantRequest 一一对应。
 * 管理员账号/邮箱/密码都是必填——后端没有「先建租户、后补管理员」的半成品入口。
 */
const OnboardTenantForm: React.FC<OnboardTenantFormProps> = ({ onSubmit, submitting }) => {
  const { t } = useTranslation();
  const [form, setForm] = useState({
    name: '',
    code: '',
    tenant_type: 'standard',
    plan: 'basic' as TenantPlan,
    license_type: 'standard',
    admin_username: '',
    admin_email: '',
    admin_password: '',
    default_department_name: '总部',
  });

  const set = (field: keyof typeof form, value: string) =>
    setForm((prev) => ({ ...prev, [field]: value }));

  return (
    <form
      id='onboard-tenant-form'
      className={styles.il13}
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit({
          name: form.name.trim(),
          code: form.code.trim(),
          tenant_type: form.tenant_type,
          plan: form.plan,
          license_type: form.license_type,
          admin_username: form.admin_username.trim(),
          admin_email: form.admin_email.trim(),
          admin_password: form.admin_password,
          default_department_name: form.default_department_name.trim() || undefined,
        });
      }}
    >
      <p className={styles.il12}>{t('admin.tenant_management_page.onboard_desc')}</p>
      <div className={styles.il14}>
        <div>
          <label
            htmlFor='onboard-name'
            style={formLabel}
          >
            {t('admin.tenant_management_page.ob_name')} *
          </label>
          <Input
            id='onboard-name'
            value={form.name}
            onChange={(e) => set('name', e.target.value)}
            required
          />
        </div>
        <div>
          <label
            htmlFor='onboard-code'
            style={formLabel}
          >
            {t('admin.tenant_management_page.ob_code')} *
          </label>
          <Input
            id='onboard-code'
            value={form.code}
            onChange={(e) => set('code', e.target.value)}
            required
          />
        </div>
      </div>
      <div className={styles.il14}>
        <div>
          <label
            htmlFor='onboard-type'
            style={formLabel}
          >
            {t('admin.tenant_management_page.ob_type')}
          </label>
          <Select
            id='onboard-type'
            value={form.tenant_type}
            onChange={(e) => set('tenant_type', e.target.value)}
            options={[
              { value: 'standard', label: 'standard' },
              { value: 'group', label: 'group' },
              { value: 'independent', label: 'independent' },
            ]}
          />
        </div>
        <div>
          <label
            htmlFor='onboard-plan'
            style={formLabel}
          >
            {t('admin.tenant_management_page.ob_plan')}
          </label>
          <Select
            id='onboard-plan'
            value={form.plan}
            onChange={(e) => set('plan', e.target.value)}
            options={[
              { value: 'basic', label: t('admin.tenant_management_page.plan_basic') },
              { value: 'professional', label: t('admin.tenant_management_page.plan_professional') },
              { value: 'enterprise', label: t('admin.tenant_management_page.plan_enterprise') },
            ]}
          />
        </div>
      </div>
      <div>
        <label
          htmlFor='onboard-admin-user'
          style={formLabel}
        >
          {t('admin.tenant_management_page.ob_admin_user')} *
        </label>
        <Input
          id='onboard-admin-user'
          value={form.admin_username}
          onChange={(e) => set('admin_username', e.target.value)}
          required
        />
      </div>
      <div>
        <label
          htmlFor='onboard-admin-email'
          style={formLabel}
        >
          {t('admin.tenant_management_page.ob_admin_email')} *
        </label>
        <Input
          id='onboard-admin-email'
          type='email'
          value={form.admin_email}
          onChange={(e) => set('admin_email', e.target.value)}
          required
        />
      </div>
      <div>
        <label
          htmlFor='onboard-admin-pwd'
          style={formLabel}
        >
          {t('admin.tenant_management_page.ob_admin_pwd')} *
        </label>
        <Input
          id='onboard-admin-pwd'
          type='password'
          value={form.admin_password}
          onChange={(e) => set('admin_password', e.target.value)}
          required
        />
      </div>
      <div>
        <label
          htmlFor='onboard-dept'
          style={formLabel}
        >
          {t('admin.tenant_management_page.ob_dept')}
        </label>
        <Input
          id='onboard-dept'
          value={form.default_department_name}
          onChange={(e) => set('default_department_name', e.target.value)}
        />
      </div>
      {submitting && (
        <p className={styles.il12}>{t('admin.tenant_management_page.ob_submitting')}</p>
      )}
    </form>
  );
};

const TenantForm: React.FC<TenantFormProps> = ({ initialData, onSubmit, onCancel, submitting }) => {
  const { t } = useTranslation();
  const [formData, setFormData] = useState<Partial<Tenant>>({
    name: initialData?.name || '',
    code: initialData?.code || '',
    plan: initialData?.plan || 'basic',
    status: initialData?.status || 'active',
    quota_users: initialData?.quota_users || 10,
  });

  const handleChange = (field: keyof Tenant, value: string | number) => {
    setFormData((prev) => ({ ...prev, [field]: value }));
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    onSubmit(formData);
  };

  return (
    <form
      onSubmit={handleSubmit}
      className={styles.il13}
    >
      <div>
        <label
          htmlFor='tenant-name'
          style={formLabel}
        >
          {t('admin.tenant_management_page.form_name')} *
        </label>
        <Input
          id='tenant-name'
          value={formData.name || ''}
          onChange={(e) => handleChange('name', e.target.value)}
          placeholder={t('admin.tenant_management_page.ph_name')}
          required
        />
      </div>

      <div>
        <label
          htmlFor='tenant-code'
          style={formLabel}
        >
          {t('admin.tenant_management_page.form_code')} *
        </label>
        <Input
          id='tenant-code'
          value={formData.code || ''}
          onChange={(e) => handleChange('code', e.target.value)}
          placeholder={t('admin.tenant_management_page.ph_code')}
          required
          disabled={!!initialData}
        />
      </div>

      <div className={styles.il14}>
        <div>
          <label
            htmlFor='tenant-plan'
            style={formLabel}
          >
            {t('admin.tenant_management_page.form_plan')}
          </label>
          <Select
            id='tenant-plan'
            value={formData.plan || 'basic'}
            onChange={(e) => handleChange('plan', e.target.value)}
            options={[
              { value: 'basic', label: t('admin.tenant_management_page.plan_basic') },
              { value: 'professional', label: t('admin.tenant_management_page.plan_professional') },
              { value: 'enterprise', label: t('admin.tenant_management_page.plan_enterprise') },
            ]}
          />
        </div>
        <div>
          <label
            htmlFor='tenant-status'
            style={formLabel}
          >
            {t('admin.tenant_management_page.form_status')}
          </label>
          <Select
            id='tenant-status'
            value={formData.status || 'active'}
            onChange={(e) => handleChange('status', e.target.value)}
            options={[
              { value: 'active', label: t('admin.tenant_management_page.status_active') },
              { value: 'trial', label: t('admin.tenant_management_page.status_trial') },
              { value: 'suspended', label: t('admin.tenant_management_page.status_suspended') },
              { value: 'expired', label: t('admin.tenant_management_page.status_expired') },
            ]}
          />
        </div>
      </div>

      <div>
        <label
          htmlFor='tenant-quota'
          style={formLabel}
        >
          {t('admin.tenant_management_page.form_quota')}
        </label>
        <Input
          id='tenant-quota'
          type='number'
          value={formData.quota_users?.toString() || '10'}
          onChange={(e) => handleChange('quota_users', parseInt(e.target.value) || 0)}
          min={1}
        />
      </div>

      <div className={styles.il15}>
        <Button
          type='button'
          variant='ghost'
          onClick={onCancel}
        >
          {t('admin.tenant_management_page.btn_cancel')}
        </Button>
        <Button
          type='submit'
          variant='primary'
          loading={submitting}
        >
          {initialData
            ? t('admin.tenant_management_page.btn_save_edit')
            : t('admin.tenant_management_page.create_tenant')}
        </Button>
      </div>
    </form>
  );
};

export default TenantManagementPage;
