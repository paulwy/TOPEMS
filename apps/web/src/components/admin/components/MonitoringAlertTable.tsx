/**
 * @done V79 Phase 2 split - Monitoring Alert Table Component
 */
import React, { useMemo } from 'react';
import { Box, Typography, Chip } from '@mui/material';
import type { ChipProps } from '@mui/material';
import { Clock, AlertCircle, AlertTriangle, Bell } from 'lucide-react';
import ListPageTemplate, {
  type ColumnDef,
  type RowAction,
} from '@/components/templates/ListPageTemplate';
import i18n from '@/i18n';
import type { Alert } from '@/api/admin/monitoring';
import { getChipStatusColor as getStatusColor } from '@/utils/status';

interface MonitoringAlertTableProps {
  alerts: Alert[];
  loading: boolean;
  total: number;
  currentPage: number;
  onAcknowledge: (alertId: string) => void;
  onResolve: (alertId: string) => void;
  onEscalate: (alertId: string) => void;
  onRefresh: () => void;
  onPageChange: (page: number) => void;
  pageSize?: number;
  onPageSizeChange?: (pageSize: number) => void;
  filterContent: React.ReactNode;
  headerContent: React.ReactNode;
}
const PER_PAGE = 20;
const InfoIcon: React.FC<{ className?: string }> = ({ className }) => (
  <div className={className}>
    <svg
      xmlns='http://www.w3.org/2000/svg'
      width='20'
      height='20'
      viewBox='0 0 24 24'
      fill='none'
      stroke='currentColor'
      strokeWidth='2'
      strokeLinecap='round'
      strokeLinejoin='round'
    >
      <circle
        cx='12'
        cy='12'
        r='10'
      ></circle>
      <line
        x1='12'
        y1='16'
        x2='12'
        y2='12'
      ></line>
      <line
        x1='12'
        y1='8'
        x2='12.01'
        y2='8'
      ></line>
    </svg>
  </div>
);
export const MonitoringAlertTable: React.FC<MonitoringAlertTableProps> = ({
  alerts,
  loading,
  total,
  currentPage,
  onAcknowledge,
  onResolve,
  onEscalate,
  onRefresh,
  onPageChange,
  pageSize = PER_PAGE,
  onPageSizeChange,
  filterContent,
  headerContent,
}) => {
  const getLevelIcon = (level: string) => {
    switch (level) {
      case 'critical':
        return <AlertCircle className='w-5 h-5 text-red-600' />;
      case 'warning':
        return <AlertTriangle className='w-5 h-5 text-yellow-600' />;
      case 'info':
        return <InfoIcon className='w-5 h-5 text-blue-600' />;
      default:
        return <Bell className='w-5 h-5 text-gray-600' />;
    }
  };
  const getLevelLabel = (level: string) => {
    const labels: Record<string, string> = {
      critical: i18n.t('admin.monitoring_alert.critical'),
      warning: i18n.t('admin.monitoring_alert.warning'),
      info: i18n.t('admin.monitoring_alert.info'),
      error: i18n.t('admin.monitoring_alert.error'),
    };
    return labels[level] || level;
  };
  const getLevelColor = (level: string) => {
    switch (level) {
      case 'critical':
      case 'error':
        return 'error';
      case 'warning':
        return 'warning';
      case 'info':
        return 'info';
      default:
        return 'default';
    }
  };
  const getStatusLabel = (status: string) => {
    const labels: Record<string, string> = {
      active: i18n.t('admin.monitoring_alert.pending'),
      pending: i18n.t('admin.monitoring_alert.pending'),
      suppressed: i18n.t('admin.monitoring_alert.dismissed'),
      acknowledged: i18n.t('admin.monitoring_alert.acknowledged'),
      resolved: i18n.t('admin.monitoring_alert.resolved'),
      escalated: i18n.t('admin.monitoring_alert.escalated'),
      dismissed: i18n.t('admin.monitoring_alert.dismissed'),
    };
    return labels[status] || status;
  };
  const alertColumns: ColumnDef<Alert>[] = useMemo(
    () => [
      {
        id: 'level',
        label: i18n.t('admin.monitoring_alert.level'),
        render: (row) => (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            {getLevelIcon(row.severity)}
            <Chip
              label={getLevelLabel(row.severity)}
              size='small'
              color={getLevelColor(row.severity) as ChipProps['color']}
            />
          </Box>
        ),
      },
      {
        id: 'title',
        label: i18n.t('admin.monitoring_alert.title'),
        render: (row) => <Typography sx={{ fontWeight: 'medium' }}>{row.title}</Typography>,
      },
      {
        id: 'message',
        label: i18n.t('admin.monitoring_alert.content'),
        render: (row) => (
          <Typography
            variant='body2'
            sx={{
              maxWidth: 300,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
            title={row.message}
          >
            {row.message}
          </Typography>
        ),
      },
      {
        id: 'service_name',
        label: i18n.t('admin.monitoring_alert.source'),
        render: (row) => (
          <Chip
            label={row.service_name}
            size='small'
          />
        ),
      },
      {
        id: 'timestamp',
        label: i18n.t('admin.monitoring_alert.time'),
        render: (row) => (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Clock className='w-4 h-4' />
            <Typography variant='body2'>
              {new Date(row.timestamp).toLocaleString('zh-CN')}
            </Typography>
          </Box>
        ),
      },
      {
        id: 'status',
        label: i18n.t('admin.monitoring_alert.status'),
        render: (row) => (
          <Chip
            label={getStatusLabel(row.status)}
            size='small'
            color={getStatusColor(row.status) as ChipProps['color']}
          />
        ),
      },
    ],
    []
  );
  const alertRowActions: RowAction<Alert>[] = useMemo(
    () => [
      {
        key: 'acknowledge',
        label: i18n.t('admin.monitoring_alert_page.confirm_btn'),
        onClick: (row) => onAcknowledge(row.id),
        show: (row) => row.status === 'active',
      },
      {
        key: 'resolve',
        label: i18n.t('admin.monitoring_alert_page.resolve'),
        onClick: (row) => onResolve(row.id),
        show: (row) => row.status === 'acknowledged',
      },
      {
        key: 'escalate',
        label: i18n.t('admin.monitoring_alert_page.upgrade'),
        color: 'error',
        onClick: (row) => onEscalate(row.id),
        show: (row) => row.status !== 'resolved' && row.status !== 'suppressed',
      },
    ],
    [onAcknowledge, onResolve, onEscalate]
  );
  return (
    <ListPageTemplate<Alert>
      title={undefined}
      columns={alertColumns}
      data={loading ? [] : alerts}
      loading={loading}
      getRowId={(row) => row.id}
      actions={[]}
      rowActions={alertRowActions}
      pagination={{
        page: currentPage,
        pageSize,
        total,
        pageBase: 1,
        onPageChange,
        onPageSizeChange,
      }}
      headerContent={headerContent}
      filterContent={filterContent}
      emptyMessage={i18n.t('admin.monitoring_alert_page.no_alert_record')}
      onRefresh={onRefresh}
      showRowNumber={false}
      exportable={false}
    />
  );
};
export default MonitoringAlertTable;
