import { useMemo, useState } from 'react';
import { designTokens } from '@topems/tokens';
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
  MenuItem,
  TextField,
  Typography,
} from '@mui/material';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { History, ArrowRightLeft } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { ColumnDef, RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { serialNumberSchema } from '@/schemas/wms';
import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import { wmsApi } from '@/api/wms';
import type { Location, SerialNumber } from '@/api/wms';
import { useNotificationStore } from '@/store';
import { apiLogger } from '@/utils/logger';
import i18n from '@/i18n';

const NS = 'pages.serial_number_page';
/** 后端 transfer-location 只接受 in_stock / reserved 两种状态 */
const TRANSFERABLE_STATUS = ['in_stock', 'reserved'];

const apiAdapter = createCrudPageAdapter(wmsApi.serialNumbers);

const qualityStatusConfig: Record<
  string,
  { label: string; color: 'default' | 'primary' | 'success' | 'warning' | 'error' }
> = {
  qualified: { label: i18n.t(`${NS}.quality_qualified`), color: 'success' },
  unqualified: { label: i18n.t(`${NS}.quality_unqualified`), color: 'error' },
  pending: { label: i18n.t(`${NS}.quality_pending`), color: 'warning' },
  inspecting: { label: i18n.t(`${NS}.quality_inspecting`), color: 'primary' },
};

function isWarrantyExpiringSoon(row: Record<string, unknown>): boolean {
  const endDate = row.warranty_end_date as string | undefined;
  if (!endDate) return false;
  const end = new Date(endDate);
  const now = new Date();
  const diffDays = Math.ceil((end.getTime() - now.getTime()) / (1000 * 60 * 60 * 24));
  return diffDays <= 90 && diffDays > 0;
}

function formatDate(value: unknown): string {
  if (!value) return '-';
  const date = new Date(value as string);
  if (Number.isNaN(date.getTime())) return '-';
  return date.toLocaleDateString(i18n.language || 'zh-CN');
}

const customColumns: ColumnDef[] = [
  {
    id: 'serial_no',
    label: i18n.t(`${NS}.col_serial_no`),
    width: 160,
    render: (row: Record<string, unknown>) => (
      <Box sx={{ fontWeight: 500, fontFamily: 'monospace' }}>
        {row.serial_no as string}
        {isWarrantyExpiringSoon(row) && (
          <Chip
            size='small'
            label={i18n.t(`${NS}.chip_expiring_soon`)}
            color='warning'
            sx={{ ml: 1, fontSize: designTokens.typography.fontSize.scale['0.625rem'], height: 16 }}
          />
        )}
      </Box>
    ),
  },
  {
    id: 'material_info',
    label: i18n.t(`${NS}.col_material`),
    width: 160,
    render: (row: Record<string, unknown>) => (
      <Box>
        <Box sx={{ fontWeight: 500 }}>{row.material_name as string}</Box>
        <Box
          sx={{
            fontSize: designTokens.typography.fontSize.scale['0.75rem'],
            color: 'text.secondary',
          }}
        >
          SKU: {row.sku as string}
        </Box>
      </Box>
    ),
  },
  {
    id: 'quality_status',
    label: i18n.t(`${NS}.col_quality_status`),
    width: 100,
    render: (row: Record<string, unknown>) => {
      const config =
        qualityStatusConfig[row.quality_status as string] || qualityStatusConfig.pending;
      return (
        <Chip
          size='small'
          label={config.label}
          color={config.color}
          variant='outlined'
        />
      );
    },
  },
  {
    id: 'warranty',
    label: i18n.t(`${NS}.col_warranty`),
    width: 140,
    render: (row: Record<string, unknown>) => (
      <Box sx={{ fontSize: designTokens.typography.fontSize.scale['0.8rem'] }}>
        {row.warranty_start_date && row.warranty_end_date ? (
          <>
            <Box>{formatDate(row.warranty_start_date)} ~</Box>
            <Box>{formatDate(row.warranty_end_date)}</Box>
          </>
        ) : (
          '-'
        )}
      </Box>
    ),
  },
];

export default function SerialNumberPage() {
  const { addNotification } = useNotificationStore();
  const queryClient = useQueryClient();
  const [transferRow, setTransferRow] = useState<SerialNumber | null>(null);
  const [targetLocationId, setTargetLocationId] = useState('');
  const [submitting, setSubmitting] = useState(false);

  const warehouseId = transferRow?.warehouse_id ?? '';
  const currentLocationId = transferRow?.location_id ?? '';

  // 目标库位：同仓库、启用、未冻结，且排除当前库位
  const { data: locationOptions, isLoading: locationsLoading } = useQuery<Location[]>({
    queryKey: ['wms', 'serial-number', 'transfer-locations', warehouseId],
    enabled: Boolean(warehouseId),
    staleTime: 60_000,
    queryFn: async () => {
      const res = await wmsApi.locations.list({
        page: 1,
        page_size: 200,
        warehouse_id: warehouseId,
      });
      if (!res.success) throw new Error(res.message);
      const rows = res.data?.items ?? [];
      // 后端列表只回 code/name/status（无 is_active/is_blocked），可用性按 status 判定：
      // inactive / archived / pending 不入可选；status 为空视为未标注，放行交由后端兜底。
      return rows.filter((loc) => {
        if (loc.id === currentLocationId) return false;
        const status = (loc.status || '').toLowerCase();
        return status === '' || status === 'active' || status === 'approved';
      });
    },
  });

  const closeTransfer = () => {
    setTransferRow(null);
    setTargetLocationId('');
  };

  const handleTransfer = async () => {
    if (!transferRow || !targetLocationId) return;
    setSubmitting(true);
    try {
      const res = await wmsApi.serialNumbers.transferLocation(transferRow.id, {
        to_location_id: targetLocationId,
      });
      if (!res.success) {
        addNotification({
          type: 'error',
          title: i18n.t(`${NS}.transfer_failed`),
          message: res.message,
        });
        return;
      }
      addNotification({
        type: 'success',
        title: i18n.t(`${NS}.transfer_success`),
        message: i18n.t(`${NS}.transfer_success_detail`, { serialNo: transferRow.serial_no }),
      });
      closeTransfer();
      void queryClient.invalidateQueries({ queryKey: ['wms', 'serial-numbers'] });
    } catch (error: unknown) {
      apiLogger.error(i18n.t(`${NS}.transfer_failed`), error);
      addNotification({
        type: 'error',
        title: i18n.t(`${NS}.transfer_failed`),
        message: i18n.t(`${NS}.transfer_failed_detail`),
      });
    } finally {
      setSubmitting(false);
    }
  };

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'trace',
        label: i18n.t(`${NS}.action_trace`),
        icon: <History size={14} />,
        onClick: async (row: Record<string, unknown>) => {
          try {
            const response = await wmsApi.serialNumbers.getTrace(row.id as string);
            if (response.success) {
              addNotification({
                type: 'info',
                title: i18n.t(`${NS}.trace_title`),
                message: i18n.t(`${NS}.trace_result`, {
                  serialNo: row.serial_no as string,
                  count: response.data?.length ?? 0,
                }),
              });
            }
          } catch (error: unknown) {
            apiLogger.error(i18n.t(`${NS}.trace_failed`), error);
            addNotification({
              type: 'error',
              title: i18n.t(`${NS}.trace_failed`),
              message: i18n.t(`${NS}.trace_failed_detail`),
            });
          }
        },
      },
      {
        key: 'transfer',
        label: i18n.t(`${NS}.action_transfer`),
        icon: <ArrowRightLeft size={14} />,
        // 后端只允许在库/预留状态移库，其他状态不给出按钮，避免点了必失败
        show: (row: Record<string, unknown>) => TRANSFERABLE_STATUS.includes(row.status as string),
        onClick: (row: Record<string, unknown>) => {
          setTransferRow(row as unknown as SerialNumber);
          setTargetLocationId('');
        },
      },
    ],
    [addNotification]
  );

  return (
    <>
      <CrudPage
        schema={serialNumberSchema as EntitySchema & SchemaExtensions}
        apiAdapter={apiAdapter}
        customColumns={customColumns}
        customRowActions={customRowActions}
        breadcrumbs={[{ label: 'WMS' }, { label: i18n.t(`${NS}.title`) }]}
      />

      <Dialog
        open={Boolean(transferRow)}
        onClose={submitting ? undefined : closeTransfer}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t(`${NS}.transfer_dialog_title`)}</DialogTitle>
        <DialogContent>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
            <Typography variant='body2'>
              {i18n.t(`${NS}.transfer_summary`, {
                serialNo: transferRow?.serial_no ?? '',
                material: transferRow?.material_name ?? '',
              })}
            </Typography>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t(`${NS}.transfer_current_location`, {
                location: transferRow?.location_code || '-',
              })}
            </Typography>
            <TextField
              select
              fullWidth
              size='small'
              label={i18n.t(`${NS}.transfer_target_location`)}
              value={targetLocationId}
              onChange={(e) => setTargetLocationId(e.target.value)}
              disabled={submitting || locationsLoading}
              helperText={
                locationsLoading
                  ? i18n.t(`${NS}.transfer_locations_loading`)
                  : i18n.t(`${NS}.transfer_same_warehouse_hint`)
              }
            >
              {(locationOptions ?? []).map((loc) => (
                <MenuItem
                  key={loc.id}
                  value={loc.id}
                >
                  {loc.code || loc.name || loc.id}
                </MenuItem>
              ))}
            </TextField>
            {!locationsLoading && (locationOptions ?? []).length === 0 && (
              <Alert severity='warning'>{i18n.t(`${NS}.transfer_no_locations`)}</Alert>
            )}
          </Box>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={closeTransfer}
            disabled={submitting}
          >
            {i18n.t(`${NS}.cancel`)}
          </Button>
          <Button
            variant='contained'
            onClick={() => void handleTransfer()}
            disabled={submitting || !targetLocationId}
            startIcon={submitting ? <CircularProgress size={14} /> : undefined}
          >
            {i18n.t(`${NS}.transfer_submit`)}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
