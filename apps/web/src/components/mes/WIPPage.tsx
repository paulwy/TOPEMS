import { useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Button,
  CircularProgress,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import i18n from '@/i18n';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ArrowRightLeft, Package, Scale } from 'lucide-react';
import { PageContainer } from '@/components/common';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { wipSchema } from '@/schemas/mes';
import { wipApi, productionProcessApi, workStationApi } from '@/api/mes';
import type { ProductionProcess, Wip, WipStatistics, WorkStation } from '@/api/mes';
import { QUERY_KEYS, CACHE_DURATIONS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store';
import { apiLogger } from '@/utils/logger';
import { designTokens } from '@/theme/tokens';

const NS = 'pages.wip_page';
const ct = designTokens.colors;
const apiAdapter = createCrudPageAdapter(wipApi, { itemsField: 'wips' });
const WIPPage: React.FC = () => {
  const { addNotification } = useNotificationStore();
  const queryClient = useQueryClient();
  const [showTransferDialog, setShowTransferDialog] = useState(false);
  const [selectedWip, setSelectedWip] = useState<Wip | null>(null);
  const [toProcessId, setToProcessId] = useState('');
  const [toWorkStationId, setToWorkStationId] = useState('');
  const [transferNotes, setTransferNotes] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const { data: stats } = useQuery<WipStatistics>({
    queryKey: [QUERY_KEYS.MES.WIP, 'statistics'],
    queryFn: async () => {
      const result = await wipApi.getStatistics();
      if (!result.success) throw new Error(result.message);
      return result.data;
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  // 转移目标下拉：工序与工位各自按需加载（打开弹窗才请求）
  const { data: processOptions = [], isLoading: processesLoading } = useQuery<ProductionProcess[]>({
    queryKey: ['mes', 'processes', 'forWipTransfer'],
    enabled: showTransferDialog,
    staleTime: CACHE_DURATIONS.LONG,
    queryFn: async () => {
      const res = await productionProcessApi.list({ page: 1, page_size: 100 });
      if (!res.success) throw new Error(res.message);
      return res.data?.processes ?? [];
    },
  });
  const { data: stationOptions = [], isLoading: stationsLoading } = useQuery<WorkStation[]>({
    queryKey: ['mes', 'work-stations', 'forWipTransfer'],
    enabled: showTransferDialog,
    staleTime: CACHE_DURATIONS.LONG,
    queryFn: async () => {
      const res = await workStationApi.list({ page: 1, page_size: 100 });
      if (!res.success) throw new Error(res.message);
      return res.data?.workstations ?? [];
    },
  });

  const headerContent = useMemo(() => {
    return (
      <Stack
        direction='row'
        spacing={2}
        sx={{ mb: 3 }}
      >
        <Box
          sx={{
            flex: 1,
            p: 2,
            borderRadius: 'var(--radius-md, 8px)',
            bgcolor: 'background.paper',
            border: `1px solid ${ct.border.light}`,
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
            <Package size={18} />
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t(`${NS}.stat_total_wip`)}
            </Typography>
          </Box>
          <Typography
            variant='h4'
            sx={{ fontWeight: 700 }}
          >
            {stats?.total_wip || 0}
          </Typography>
        </Box>
        <Box
          sx={{
            flex: 1,
            p: 2,
            borderRadius: 'var(--radius-md, 8px)',
            bgcolor: 'background.paper',
            border: `1px solid ${ct.border.light}`,
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
            <Scale size={18} />
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t(`${NS}.stat_total_quantity`)}
            </Typography>
          </Box>
          <Typography
            variant='h4'
            sx={{ fontWeight: 700 }}
          >
            {stats?.total_quantity || 0}
          </Typography>
        </Box>
      </Stack>
    );
  }, [stats]);

  const closeTransfer = () => {
    setShowTransferDialog(false);
    setSelectedWip(null);
    setToProcessId('');
    setToWorkStationId('');
    setTransferNotes('');
  };

  // 后端要求「目标工序或目标工位至少一个」，且目标不能与当前位置完全相同（否则只落流水、原地不动）
  const targetUnchanged =
    Boolean(selectedWip) &&
    (toProcessId || null) === (selectedWip?.current_process_id || null) &&
    (toWorkStationId || null) === (selectedWip?.current_work_station_id || null);
  const canSubmit =
    Boolean(selectedWip) && (Boolean(toProcessId) || Boolean(toWorkStationId)) && !targetUnchanged;

  const handleTransfer = async () => {
    if (!selectedWip || !canSubmit) return;
    setSubmitting(true);
    try {
      const res = await wipApi.transfer({
        wip_id: selectedWip.id,
        // 带上来源做乐观并发校验：期间被别人转走则后端 409，避免覆盖
        from_process_id: selectedWip.current_process_id,
        from_work_station_id: selectedWip.current_work_station_id,
        to_process_id: toProcessId || undefined,
        to_work_station_id: toWorkStationId || undefined,
        quantity: selectedWip.quantity,
        notes: transferNotes.trim() || undefined,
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
        message: i18n.t(`${NS}.transfer_success_detail`, {
          wipNo: selectedWip.wip_no,
          transferNo: res.data?.transfer_no ?? '-',
        }),
      });
      closeTransfer();
      void queryClient.invalidateQueries({ queryKey: [QUERY_KEYS.MES.WIP] });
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

  const customRowActions = useMemo(
    () => [
      {
        label: i18n.t(`${NS}.action_transfer`),
        icon: <ArrowRightLeft size={16} />,
        onClick: (row: Wip) => {
          setSelectedWip(row);
          setToProcessId('');
          setToWorkStationId('');
          setTransferNotes('');
          setShowTransferDialog(true);
        },
      },
    ],
    []
  );
  return (
    <PageContainer>
      <CrudPage
        schema={wipSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[{ label: 'MES' }, { label: i18n.t(`${NS}.title`) }]}
        headerContent={headerContent}
        customRowActions={customRowActions as unknown as RowAction<Record<string, unknown>>[]}
      />
      <Dialog
        open={showTransferDialog}
        onClose={submitting ? undefined : closeTransfer}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t(`${NS}.transfer_dialog_title`)}</DialogTitle>
        <DialogContent>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, mt: 1 }}>
            {selectedWip && (
              <Typography variant='body2'>
                {i18n.t(`${NS}.transfer_summary`, {
                  wipNo: selectedWip.wip_no,
                  product: selectedWip.product_name || '-',
                  quantity: selectedWip.quantity,
                })}
              </Typography>
            )}
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t(`${NS}.transfer_current_position`, {
                process: selectedWip?.current_process_name || '-',
                station: selectedWip?.current_work_station_name || '-',
              })}
            </Typography>
            <TextField
              select
              fullWidth
              size='small'
              label={i18n.t(`${NS}.transfer_to_process`)}
              value={toProcessId}
              onChange={(e) => setToProcessId(e.target.value)}
              disabled={submitting || processesLoading}
            >
              <MenuItem value=''>{i18n.t(`${NS}.transfer_keep_current`)}</MenuItem>
              {processOptions.map((p) => (
                <MenuItem
                  key={p.id}
                  value={p.id}
                >
                  {p.name}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              select
              fullWidth
              size='small'
              label={i18n.t(`${NS}.transfer_to_station`)}
              value={toWorkStationId}
              onChange={(e) => setToWorkStationId(e.target.value)}
              disabled={submitting || stationsLoading}
            >
              <MenuItem value=''>{i18n.t(`${NS}.transfer_keep_current`)}</MenuItem>
              {stationOptions.map((s) => (
                <MenuItem
                  key={s.id}
                  value={s.id}
                >
                  {s.name}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              fullWidth
              size='small'
              multiline
              minRows={2}
              label={i18n.t(`${NS}.transfer_notes`)}
              value={transferNotes}
              onChange={(e) => setTransferNotes(e.target.value)}
              disabled={submitting}
            />
            <Alert severity='info'>{i18n.t(`${NS}.transfer_full_batch_hint`)}</Alert>
            {targetUnchanged && (
              <Alert severity='warning'>{i18n.t(`${NS}.transfer_target_unchanged`)}</Alert>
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
            disabled={submitting || !canSubmit}
            startIcon={submitting ? <CircularProgress size={14} /> : undefined}
          >
            {i18n.t(`${NS}.transfer_submit`)}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};
export default WIPPage;
