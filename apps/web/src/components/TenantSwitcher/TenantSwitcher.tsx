import React, { useEffect, useState } from 'react';
import { Select, MenuItem, FormControl, InputLabel, Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useOptionalAuth } from '@/hooks/useAuth';
import { tenantApi } from '@/api/unified-core/tenant';

interface TenantOption {
  id: string;
  name: string;
}

/**
 * 租户切换器（AppHeader 常驻）。
 *
 * 两种数据源：
 * - 超管（`is_superuser`）：`GET /tenant/list` 全量租户，保持跨租户巡检的既有用法；
 * - 普通账号：`GET /tenant/my` 只返回自己 active 成员关系所在的租户（后端已按 user_id 过滤）。
 *
 * 只有一个可切换租户时不渲染：绝大多数单租户用户看不到这个控件，也就不会多占头部空间。
 * 切换成功后 `POST /tenant/switch` 会重发 access_token 并把目标租户写成该用户的
 * `core_tenant_users.is_default`，所以刷新/重登都落在刚切的租户上。
 */
export const TenantSwitcher: React.FC = () => {
  const { t } = useTranslation();
  // 可选 auth：AppHeader 会被单测 / a11y 扫描裸渲染（不套 AuthProvider），
  // 这里用 useAuth() 会直接抛错把整棵树打崩，见 AppHeader.test.tsx。
  const auth = useOptionalAuth();
  const [tenants, setTenants] = useState<TenantOption[]>([]);
  const [currentTenantId, setCurrentTenantId] = useState<string>('');
  const [loading, setLoading] = useState(false);

  const isSuperuser = auth?.user?.is_superuser === true;

  useEffect(() => {
    if (!auth) return;
    let cancelled = false;

    const load = async () => {
      try {
        if (isSuperuser) {
          const res = await tenantApi.list();
          if (!cancelled && res.success && res.data) {
            setTenants(res.data.map((item) => ({ id: item.id, name: item.name })));
          }
          const ctx = await tenantApi.getContext();
          if (!cancelled && ctx.success && ctx.data) {
            setCurrentTenantId(ctx.data.id);
          }
          return;
        }

        const rows = await auth.getMyTenants();
        if (cancelled) return;
        const options = rows
          .map((row) => ({ id: String(row.id ?? ''), name: String(row.name ?? '') }))
          .filter((item) => item.id !== '');
        setTenants(options);
        // 当前租户锚点：显式切换写入的 current_tenant_id 优先（与 useWebSocket 同口径），
        // 没有时退回 localStorage 'user' 里登录时落下的 tenant_id。
        let anchor = localStorage.getItem('current_tenant_id') || '';
        if (!anchor) {
          try {
            const stored = JSON.parse(localStorage.getItem('user') || '{}') as {
              tenant_id?: string;
            };
            anchor = stored.tenant_id || '';
          } catch {
            anchor = '';
          }
        }
        setCurrentTenantId(anchor);
      } catch {
        // 拉不到列表就当作「没有可切换租户」：不渲染控件即可，不在头部抛错。
        if (!cancelled) setTenants([]);
      }
    };

    void load();
    return () => {
      cancelled = true;
    };
  }, [auth, isSuperuser]);

  const handleSwitch = async (tenantId: string) => {
    if (!auth || !tenantId) return;
    setLoading(true);
    try {
      const ok = await auth.switchTenant(tenantId);
      if (ok) {
        localStorage.setItem('current_tenant_id', tenantId);
        setCurrentTenantId(tenantId);
        // 切换会改变 JWT claims（tenant_id）与租户级列表数据，整页刷新是最省心的收敛方式。
        window.location.reload();
      }
    } finally {
      setLoading(false);
    }
  };

  // 没有第二个可切换租户时不占位（单租户用户 / 接口不可用时都走这条）。
  if (!auth || tenants.length < 2) return null;

  return (
    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mr: 2 }}>
      <Typography
        variant='body2'
        color='text.secondary'
      >
        {t('common.tenant_switcher.label')}:
      </Typography>
      <FormControl
        size='small'
        sx={{ minWidth: 180 }}
      >
        <InputLabel>{t('common.tenant_switcher.label')}</InputLabel>
        <Select
          value={currentTenantId}
          label={t('common.tenant_switcher.label')}
          disabled={loading}
          onChange={(e) => void handleSwitch(e.target.value)}
        >
          {tenants.map((item) => (
            <MenuItem
              key={item.id}
              value={item.id}
            >
              {item.name}
            </MenuItem>
          ))}
        </Select>
      </FormControl>
    </Box>
  );
};

export default TenantSwitcher;
