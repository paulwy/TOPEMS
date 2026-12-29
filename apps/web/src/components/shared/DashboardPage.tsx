import React, { useState, useMemo } from 'react';
import styles from './DashboardPage.module.css';
import { useQuery } from '@tanstack/react-query';
import {
  type LucideIcon,
  Activity,
  AlertTriangle,
  Box,
  CheckCircle2,
  Clock,
  Cpu,
  Factory,
  FileQuestion,
  Inbox,
  Package,
  RefreshCw,
  Search,
  TrendingUp,
  FlaskConical,
  ShieldCheck,
  Boxes,
  FlaskRound,
  Handshake,
  Bot,
  Truck,
  Zap,
} from 'lucide-react';

import {
  Alert,
  Badge,
  Button,
  Card,
  EmptyState,
  Input,
  PageHeader,
  Select,
  StatTile,
  StatusLight,
  Tabs,
  Tag,
} from '@/components/ui';
import type { DateRange, StatusLightState } from '@/components/ui';
import { getDashboard } from '@/api/bff';
import { mesAnalyticsApi } from '@/api/mes/analytics';
import apiClient from '@/api/client';
import { EDGE_TOLERANT_TIMEOUT_MS } from '@/config/edgeTimeout';
import i18n from '@/i18n';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

import { PageContainer } from '@/components/common';

const QUERY_KEY = ['dashboard', 'overview'];

/** 仅保留有限数值；非有限/缺失返回 undefined，交由 StatTile 空态占位，不兜底成 0 冒充度量。 */
const finiteOrUndefined = (v: unknown): number | undefined =>
  typeof v === 'number' && Number.isFinite(v) ? v : undefined;

interface ModuleItem {
  id: string;
  name: string;
  desc: string;
  icon: LucideIcon;
  status: StatusLightState;
  stat: string;
}

interface AlertItem {
  id: string;
  level: 'error' | 'warning' | 'info';
  message: string;
  time: string;
}

interface TaskItem {
  id: string;
  title: string;
  priority: 'high' | 'medium' | 'low';
  due: string;
}

// 默认模块状态（API 无数据时的兜底）

const tabs = [
  { id: 'overview', labelKey: 'pages.dashboard.overview' },
  { id: 'modules', labelKey: 'pages.dashboard.modules', badge: 6 },
  { id: 'alerts', labelKey: 'pages.dashboard.alerts', badge: 3 },
];

const DashboardPage: React.FC = () => {
  const [activeTab, setActiveTab] = useState('overview');
  const [searchQuery, setSearchQuery] = useState('');
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, 'dashboard'],
    queryFn: async () => {
      // 失败直接抛出，由 error 分支提示并允许重试；原先 return null 后页面靠默认数据装正常
      return getDashboard();
    },
  });

  // 设备综合效率：mes 真实 OEE 仪表盘（avg_oee）
  const oeeQuery = useQuery({
    queryKey: [...QUERY_KEY, 'oee'],
    queryFn: () => mesAnalyticsApi.getOeeDashboard({ days: 7 }),
    staleTime: 5 * 60 * 1000,
  });

  // 交付准时率 / 质量合格率：mes analytics 真实业务口径
  const deliveryQuery = useQuery({
    queryKey: [...QUERY_KEY, 'delivery'],
    queryFn: () => mesAnalyticsApi.getDeliveryAnalytics({ days: 30 }),
    staleTime: 5 * 60 * 1000,
  });

  const qualityQuery = useQuery({
    queryKey: [...QUERY_KEY, 'quality'],
    queryFn: () => mesAnalyticsApi.getQualityPareto({ days: 30 }),
    staleTime: 5 * 60 * 1000,
  });

  // 基础架构健康四格（API 网关 / 消息队列 / 数据库 / 缓存）
  const healthQuery = useQuery({
    queryKey: [...QUERY_KEY, 'infra-health'],
    queryFn: async () => {
      // 走统一 axios 拦截器：token / x-tenant-id / 401 / trace 统一处理
      // 该端点走 CF 隧道聚合链路，实测 p50≈1s、尾部可达 6s+，用宽松超时避免误报为故障
      const res = await apiClient.monitor.get<
        Array<{
          component: string;
          status: string;
          value: string;
          detail: string;
        }>
      >('/infrastructure', { timeout: EDGE_TOLERANT_TIMEOUT_MS });
      return res.data ?? [];
    },
    staleTime: 60 * 1000,
  });

  const infra = healthQuery.data ?? [];
  const healthOf = (c: string) =>
    infra.find((i) => i.component === c) ?? { status: 'absent', value: '--', detail: '' };
  const healthStatus = (st: string): 'healthy' | 'warning' | 'error' =>
    st === 'healthy' ? 'healthy' : st === 'error' ? 'error' : 'warning';

  // 生产订单：mes 真实订单量（portal stats 分页口径暂未生效，前端直查）
  const ordersQuery = useQuery({
    queryKey: [...QUERY_KEY, 'orders'],
    queryFn: async () => {
      // 走统一 axios 拦截器：token / x-tenant-id / 401 / snake_case 分页参数统一处理
      const res = await apiClient.mes.get<{
        total?: number;
        orders?: Array<Record<string, unknown>>;
      }>('/orders', {
        params: { page: 1, page_size: 1000 },
      });
      return { total: Number(res.data?.total ?? 0), orders: res.data?.orders ?? [] };
    },
    staleTime: 5 * 60 * 1000,
  });

  // 从 BFF 真实返回（stats/todos/services）派生页面数据，无数据时回退默认
  const modules = useMemo<ModuleItem[]>(() => {
    // 无 services 时返回空数组，让区域显示「暂无数据」；原先这里造 6 个「运行中」模块。
    if (!data?.services || data.services.length === 0) return [];
    const knownMeta: Record<string, { name: string; desc: string; icon: LucideIcon }> = {
      mes: {
        name: i18n.t('pages.dashboard.mes_name'),
        desc: i18n.t('pages.dashboard.mes_desc'),
        icon: Factory,
      },
      erp: {
        name: i18n.t('pages.dashboard.erp_name'),
        desc: i18n.t('pages.dashboard.erp_desc'),
        icon: Box,
      },
      scm: {
        name: i18n.t('pages.dashboard.scm_name'),
        desc: i18n.t('pages.dashboard.scm_desc'),
        icon: Truck,
      },
      qms: {
        name: i18n.t('pages.dashboard.qms_name'),
        desc: i18n.t('pages.dashboard.qms_desc'),
        icon: CheckCircle2,
      },
      wms: {
        name: i18n.t('pages.dashboard.wms_name'),
        desc: i18n.t('pages.dashboard.wms_desc'),
        icon: Package,
      },
      bi: {
        name: i18n.t('pages.dashboard.bi_name'),
        desc: i18n.t('pages.dashboard.bi_desc'),
        icon: TrendingUp,
      },
      crm: {
        name: i18n.t('pages.dashboard.crm_name'),
        desc: i18n.t('pages.dashboard.crm_desc'),
        icon: Activity,
      },
      hrm: {
        name: i18n.t('pages.dashboard.hrm_name'),
        desc: i18n.t('pages.dashboard.hrm_desc'),
        icon: Cpu,
      },
      finance: {
        name: i18n.t('pages.dashboard.finance_name'),
        desc: i18n.t('pages.dashboard.finance_desc'),
        icon: TrendingUp,
      },
    };
    return data.services.slice(0, 6).map((s) => {
      const meta = knownMeta[s.service] || {
        name: s.service.toUpperCase(),
        desc: i18n.t('pages.dashboard.business_module'),
        icon: Box,
      };
      return {
        id: s.service,
        name: meta.name,
        desc: meta.desc,
        icon: meta.icon,
        status: (s.healthy ? 'running' : 'error') as 'running' | 'error',
        stat: s.healthy ? i18n.t('pages.dashboard.running') : i18n.t('pages.dashboard.error'),
      };
    });
  }, [data]);

  const alerts = useMemo<AlertItem[]>(() => {
    if (!data) return [];
    const list: AlertItem[] = [];
    const services = data.services ?? [];
    const isHealthy = (service: string) =>
      services.find((s) => s.service === service)?.healthy ?? true;

    // 口径（与模块卡同源）：健康检查是"服务是否可用"的唯一判据，实例心跳只作为容量补充信息。
    // 1) 健康检查失败 → 错误级；这是页面唯一会出现红色告警的来源。
    services.forEach((svc) => {
      if (svc.healthy) return;
      list.push({
        id: `down-${svc.service}`,
        level: 'error',
        message: i18n.t('pages.dashboard.service_down', { svc: svc.service.toUpperCase() }),
        time: i18n.t('pages.dashboard.realtime'),
      });
    });

    // 2) 实例数不足：健康时最多是告警级；健康但心跳为 0 说明监控数据没上报，
    //    降为提示级，避免单实例部署长期顶着一条红色误报（ERP 0/2、CRM 0/8 就是这么来的）。
    Object.entries(data.stats ?? {}).forEach(([svc, raw]) => {
      const st = raw as { total?: number; active?: number } | undefined;
      const total = Number(st?.total ?? 0);
      const active = Number(st?.active ?? 0);
      if (total <= 0 || active >= total) return;
      if (!isHealthy(svc)) return; // 已在错误级里覆盖，不重复
      list.push({
        id: `degraded-${svc}`,
        level: active === 0 ? 'info' : 'warning',
        message:
          active === 0
            ? i18n.t('pages.dashboard.service_heartbeat_missing', {
                svc: svc.toUpperCase(),
                total,
              })
            : i18n.t('pages.dashboard.service_online', {
                svc: svc.toUpperCase(),
                active,
                total,
              }),
        time: i18n.t('pages.dashboard.realtime'),
      });
    });

    return list;
  }, [data]);

  const tasks = useMemo<TaskItem[]>(() => {
    if (!data?.todos || data.todos.length === 0) return [];
    return data.todos.slice(0, 5).map((t) => ({
      id: t.id,
      title: t.title,
      priority: (t.priority === 1 ? 'high' : t.priority === 2 ? 'medium' : 'low') as
        'high' | 'medium' | 'low',
      due: t.createdAt || t.created_at || i18n.t('pages.dashboard.pending'),
    }));
  }, [data]);

  const kpis = useMemo(() => {
    const avgOee = finiteOrUndefined(oeeQuery.data?.avg_oee);
    const mesTotal = finiteOrUndefined(
      data?.stats?.mes ? (data.stats.mes as { total?: number }).total : undefined
    );
    const onTime = finiteOrUndefined(deliveryQuery.data?.on_time_rate);
    const passRate = finiteOrUndefined(qualityQuery.data?.pass_rate);
    return {
      oee: avgOee === undefined ? undefined : Math.round(avgOee * 10) / 10,
      production: finiteOrUndefined(ordersQuery.data?.total) ?? mesTotal,
      deliveryRate: onTime === undefined ? undefined : Math.round(onTime * 10) / 10,
      qualityRate: passRate === undefined ? undefined : Math.round(passRate * 10) / 10,
    };
  }, [data, oeeQuery.data, ordersQuery.data, deliveryQuery.data, qualityQuery.data]);

  const filteredModules = modules.filter((m) =>
    m.name.toLowerCase().includes(searchQuery.toLowerCase())
  );

  const renderOverview = () => (
    <>
      {/* KPI 统计卡片 */}
      <section
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
          gap: 'var(--space-4)',
          marginBottom: 'var(--space-6)',
        }}
      >
        <StatTile
          label={i18n.t('pages.dashboard.kpi_oee')}
          loading={oeeQuery.isLoading}
          value={kpis.oee === undefined ? undefined : kpis.oee.toString()}
          unit='%'
          icon={Activity}
          accent='amber'
        />
        <StatTile
          label={i18n.t('pages.dashboard.kpi_production')}
          loading={ordersQuery.isLoading}
          value={kpis.production === undefined ? undefined : kpis.production.toLocaleString()}
          unit={i18n.t('pages.dashboard.unit_pcs')}
          icon={Factory}
          accent='cyan'
        />
        <StatTile
          label={i18n.t('pages.dashboard.kpi_delivery')}
          loading={deliveryQuery.isLoading}
          value={kpis.deliveryRate === undefined ? undefined : kpis.deliveryRate.toString()}
          unit='%'
          icon={Truck}
          accent='success'
        />
        <StatTile
          label={i18n.t('pages.dashboard.kpi_quality')}
          loading={qualityQuery.isLoading}
          value={kpis.qualityRate === undefined ? undefined : kpis.qualityRate.toString()}
          unit='%'
          icon={CheckCircle2}
          accent='warning'
        />
      </section>

      {/* 模块状态 + 告警 */}
      <section
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(12, 1fr)',
          gap: 'var(--space-4)',
          marginBottom: 'var(--space-6)',
        }}
      >
        {/* 模块状态 */}
        <div style={{ gridColumn: 'span 8 / span 8' }}>
          <Card
            title={i18n.t('pages.dashboard.modules_title')}
            subtitle={i18n.t('pages.dashboard.modules_subtitle')}
          >
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fill, minmax(200px, 1fr))',
                gap: 'var(--space-3)',
              }}
            >
              {modules.map((module) => {
                const Icon = module.icon || Box;
                return (
                  <div
                    key={module.id}
                    className={styles.il1}
                  >
                    <div className={styles.il2}>
                      <Icon size={20} />
                    </div>
                    <div className={styles.il3}>
                      <div className={styles.il4}>{module.name}</div>
                      <div className={styles.il5}>{module.desc}</div>
                    </div>
                    <div className={styles.il6}>
                      <StatusLight state={module.status} />
                      <div className={styles.il7}>{module.stat}</div>
                    </div>
                  </div>
                );
              })}
            </div>
          </Card>
        </div>

        {/* 告警列表 */}
        <div style={{ gridColumn: 'span 4 / span 4' }}>
          <Card
            title={i18n.t('pages.dashboard.alerts_title')}
            subtitle={i18n.t('pages.dashboard.alerts_subtitle')}
            action={
              <Badge variant='error'>
                {alerts.length} {i18n.t('pages.dashboard.count_unit')}
              </Badge>
            }
          >
            <div className={styles.il8}>
              {alerts.map((alert) => (
                <div
                  key={alert.id}
                  style={{
                    padding: 'var(--space-3)',
                    backgroundColor:
                      alert.level === 'error'
                        ? 'color-mix(in srgb, var(--error-500) 8%, transparent)'
                        : alert.level === 'warning'
                          ? 'color-mix(in srgb, var(--warning-500) 8%, transparent)'
                          : 'color-mix(in srgb, var(--info-500) 8%, transparent)',
                    borderRadius: 'var(--radius-sm)',
                    borderLeft: `3px solid ${
                      alert.level === 'error'
                        ? 'var(--error-500)'
                        : alert.level === 'warning'
                          ? 'var(--warning-500)'
                          : 'var(--info-500)'
                    }`,
                  }}
                >
                  <div className={styles.il9}>{alert.message}</div>
                  <div className={styles.il10}>{alert.time}</div>
                </div>
              ))}
            </div>
          </Card>
        </div>
      </section>

      {/* 待办任务 + 系统健康 */}
      <section
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(12, 1fr)',
          gap: 'var(--space-4)',
        }}
      >
        {/* 待办任务 */}
        <div style={{ gridColumn: 'span 7 / span 7' }}>
          <Card
            title={i18n.t('pages.dashboard.todos_title')}
            subtitle={i18n.t('pages.dashboard.todos_subtitle')}
            action={
              <Badge variant='default'>
                {tasks.length} {i18n.t('pages.dashboard.item_unit')}
              </Badge>
            }
          >
            <div className={styles.il11}>
              {tasks.map((task) => (
                <div
                  key={task.id}
                  className={styles.il12}
                >
                  <div
                    style={{
                      width: 8,
                      height: 8,
                      borderRadius: '50%',
                      backgroundColor:
                        task.priority === 'high'
                          ? 'var(--error-500)'
                          : task.priority === 'medium'
                            ? 'var(--warning-500)'
                            : 'var(--text-secondary)',
                      flexShrink: 0,
                    }}
                  />
                  <div className={styles.il13}>{task.title}</div>
                  <Tag
                    variant={
                      task.priority === 'high'
                        ? 'error'
                        : task.priority === 'medium'
                          ? 'warning'
                          : 'default'
                    }
                  >
                    {task.priority === 'high'
                      ? i18n.t('pages.dashboard.priority_high')
                      : task.priority === 'medium'
                        ? i18n.t('pages.dashboard.priority_medium')
                        : i18n.t('pages.dashboard.priority_low')}
                  </Tag>
                  <div className={styles.il14}>
                    <Clock size={12} />
                    {task.due}
                  </div>
                </div>
              ))}
            </div>
          </Card>
        </div>

        {/* 系统健康 */}
        <div style={{ gridColumn: 'span 5 / span 5' }}>
          <Card
            title={i18n.t('pages.dashboard.health_title')}
            subtitle={i18n.t('pages.dashboard.health_subtitle')}
          >
            <div className={styles.il15}>
              <HealthItem
                icon={Cpu}
                label={i18n.t('pages.dashboard.health_api_gateway')}
                status={healthStatus(healthOf('api_gateway').status)}
                value={healthOf('api_gateway').value}
              />
              <HealthItem
                icon={Zap}
                label={i18n.t('pages.dashboard.health_message_queue')}
                status={healthStatus(healthOf('message_queue').status)}
                value={healthOf('message_queue').value}
              />
              <HealthItem
                icon={Inbox}
                label={i18n.t('pages.dashboard.health_database')}
                status={healthStatus(healthOf('database').status)}
                value={healthOf('database').value}
              />
              <HealthItem
                icon={FileQuestion}
                label={i18n.t('pages.dashboard.health_cache')}
                status={healthStatus(healthOf('cache').status)}
                value={healthOf('cache').value}
              />
            </div>
          </Card>
        </div>
      </section>
    </>
  );

  const renderModules = () => (
    <Card
      title={i18n.t('pages.dashboard.all_modules')}
      subtitle={i18n.t('pages.dashboard.all_modules_subtitle')}
    >
      <div className={styles.il16}>
        <Input
          placeholder={i18n.t('pages.dashboard.search_placeholder')}
          value={searchQuery}
          onChange={(e) => setSearchQuery(e.target.value)}
          leftIcon={<Search size={16} />}
          className={styles.il17}
        />
      </div>
      {filteredModules.length === 0 ? (
        <EmptyState
          title={i18n.t('pages.dashboard.no_modules')}
          description={i18n.t('pages.dashboard.no_modules_desc')}
        />
      ) : (
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))',
            gap: 'var(--space-3)',
          }}
        >
          {filteredModules.map((module) => {
            const Icon = module.icon || Box;
            return (
              <div
                key={module.id}
                style={{
                  padding: 'var(--space-4)',
                  backgroundColor: 'var(--surface-2)',
                  borderRadius: 'var(--radius-sm)',
                  border: '1px solid var(--border-default)',
                  cursor: 'pointer',
                  transition: 'border-color var(--duration-normal)',
                }}
              >
                <div className={styles.il18}>
                  <div className={styles.il19}>
                    <Icon size={20} />
                  </div>
                  <div>
                    <div className={styles.il20}>{module.name}</div>
                    <StatusLight state={module.status} />
                  </div>
                </div>
                <div className={styles.il21}>{module.desc}</div>
                <div className={styles.il22}>{module.stat}</div>
              </div>
            );
          })}
        </div>
      )}
    </Card>
  );

  const renderAlerts = () => (
    <Card
      title={i18n.t('pages.dashboard.all_alerts')}
      subtitle={i18n.t('pages.dashboard.alerts_subtitle_hist')}
    >
      {alerts.length === 0 ? (
        <EmptyState
          title={i18n.t('pages.dashboard.no_alerts')}
          description={i18n.t('pages.dashboard.no_alerts_desc')}
          icon={CheckCircle2}
        />
      ) : (
        <div className={styles.il23}>
          {alerts.map((alert) => (
            <div
              key={alert.id}
              style={{
                padding: 'var(--space-4)',
                backgroundColor:
                  alert.level === 'error'
                    ? 'color-mix(in srgb, var(--error-500) 8%, transparent)'
                    : alert.level === 'warning'
                      ? 'color-mix(in srgb, var(--warning-500) 8%, transparent)'
                      : 'color-mix(in srgb, var(--info-500) 8%, transparent)',
                borderRadius: 'var(--radius-sm)',
                borderLeft: `4px solid ${
                  alert.level === 'error'
                    ? 'var(--error-500)'
                    : alert.level === 'warning'
                      ? 'var(--warning-500)'
                      : 'var(--info-500)'
                }`,
                display: 'flex',
                alignItems: 'flex-start',
                gap: 'var(--space-3)',
              }}
            >
              <AlertTriangle
                size={20}
                style={{
                  color:
                    alert.level === 'error'
                      ? 'var(--error-500)'
                      : alert.level === 'warning'
                        ? 'var(--warning-500)'
                        : 'var(--info-500)',
                  flexShrink: 0,
                  marginTop: 2,
                }}
              />
              <div className={styles.il24}>
                <div className={styles.il25}>{alert.message}</div>
                <div className={styles.il26}>{alert.time}</div>
              </div>
              <Tag
                variant={
                  alert.level === 'error'
                    ? 'error'
                    : alert.level === 'warning'
                      ? 'warning'
                      : 'default'
                }
              >
                {alert.level === 'error'
                  ? i18n.t('pages.dashboard.level_error')
                  : alert.level === 'warning'
                    ? i18n.t('pages.dashboard.level_warning')
                    : i18n.t('pages.dashboard.level_info')}
              </Tag>
            </div>
          ))}
        </div>
      )}
    </Card>
  );

  return (
    <PageContainer autoTitle>
      <div className={styles.il27}>
        <PageHeader
          title={i18n.t('pages.dashboard.workspace')}
          subtitle={i18n.t('pages.dashboard.workspace_subtitle')}
          secondaryActions={[
            {
              label: i18n.t('pages.dashboard.refresh'),
              onClick: () => refetch(),
              icon: <RefreshCw size={16} />,
            },
          ]}
        />

        <div className={styles.il28}>
          {error && (
            <Alert
              variant='warning'
              title={i18n.t('pages.dashboard.load_error')}
            >
              {i18n.t('pages.dashboard.load_error_desc')}
              <Button
                size='sm'
                variant='ghost'
                onClick={() => refetch()}
              >
                {i18n.t('pages.dashboard.retry')}
              </Button>
            </Alert>
          )}

          <Tabs
            tabs={tabs.map((t) => ({
              ...t,
              label: i18n.t(t.labelKey),
              badge:
                t.id === 'modules' ? modules.length : t.id === 'alerts' ? alerts.length : t.badge,
            }))}
            activeTab={activeTab}
            onChange={setActiveTab}
          />

          <div className={styles.il31}>
            {isLoading ? (
              <div className={styles.il32}>{i18n.t('pages.dashboard.loading')}</div>
            ) : activeTab === 'overview' ? (
              renderOverview()
            ) : activeTab === 'modules' ? (
              renderModules()
            ) : (
              renderAlerts()
            )}
          </div>
        </div>
      </div>
    </PageContainer>
  );
};

// 系统健康项组件
const HealthItem: React.FC<{
  icon: React.ComponentType<{ size?: number }>;
  label: string;
  status: 'healthy' | 'warning' | 'error';
  value: string;
}> = ({ icon: Icon, label, status, value }) => (
  <div className={styles.il33}>
    <div
      style={{
        width: 36,
        height: 36,
        borderRadius: 'var(--radius-sm)',
        backgroundColor:
          status === 'healthy'
            ? 'color-mix(in srgb, var(--success-500) 15%, transparent)'
            : status === 'warning'
              ? 'color-mix(in srgb, var(--warning-500) 15%, transparent)'
              : 'color-mix(in srgb, var(--error-500) 15%, transparent)',
        color:
          status === 'healthy'
            ? 'var(--success-500)'
            : status === 'warning'
              ? 'var(--warning-500)'
              : 'var(--error-500)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
      }}
    >
      <Icon size={18} />
    </div>
    <div className={styles.il34}>
      <div className={styles.il35}>{label}</div>
      <div className={styles.il36}>{value}</div>
    </div>
    <StatusLight
      state={
        (status === 'healthy' ? 'running' : status === 'warning' ? 'warning' : 'error') as
          'running' | 'warning' | 'error'
      }
    />
  </div>
);

export default DashboardPage;
