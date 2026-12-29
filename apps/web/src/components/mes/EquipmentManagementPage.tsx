import { designTokens } from '@topems/tokens';
import { useState, useMemo } from 'react';
import styles from './EquipmentManagementPage.module.css';
import {
  Box,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Button,
  InputLabel,
  TextField,
  FormControl,
  Select,
  MenuItem,
  Typography,
  useTheme,
} from '@mui/material';
import i18n from '@/i18n';
import { PageContainer } from '@/components/common';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { equipmentSchema } from '@/schemas/mes';
import { mesApi } from '@/api/mes';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { Wrench, Power, Monitor, AlertTriangle } from 'lucide-react';
import { useNotificationStore } from '@/store';
import { apiLogger } from '@/utils/logger';
import type { Equipment, MaintenanceEquipmentRequest } from '@/api/mes';
import { QUERY_KEYS } from '@/lib/reactQuery';
// 后端列表响应为 { equipments, total }（非默认 items/materials/data），需显式声明 itemsField，
// 否则 reactQuery 解析后 items 恒为空（S7）。
const apiAdapter = createCrudPageAdapter(mesApi.equipment, { itemsField: 'equipments' });
export default function EquipmentManagementPage() {
  const theme = useTheme();
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [showMaintenanceDialog, setShowMaintenanceDialog] = useState(false);
  const [selectedEquipment, setSelectedEquipment] = useState<Equipment | null>(null);
  const [maintenanceData, setMaintenanceData] = useState<MaintenanceEquipmentRequest>({
    maintenance_type: 'routine',
    description: '',
    maintainer: '',
    start_time: '',
  });
  const statisticsQuery = useQuery({
    queryKey: QUERY_KEYS.AD_HOC.MES_EQUIPMENT_STATISTICS_BASE,
    queryFn: async () => {
      const response = await mesApi.equipment.getStatistics();
      if (!response.success || !response.data) {
        throw new Error(response.message || i18n.t('mes.equipment_management_page.fail'));
      }
      return response.data;
    },
    staleTime: 5 * 60 * 1000,
    retry: 2,
  });
  const statistics = statisticsQuery.data ?? null;
  const maintenanceMutation = useMutation({
    mutationFn: async ({ id, data }: { id: string; data: MaintenanceEquipmentRequest }) => {
      const response = await mesApi.equipment.maintenance(id, data);
      if (!response.success) {
        throw new Error(response.message || i18n.t('mes.equipment_management_page.create_4'));
      }
      return response.data;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.MES_EQUIPMENT_BASE,
        exact: false,
        refetchType: 'active',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.MES_EQUIPMENT_STATISTICS_BASE,
        exact: false,
        refetchType: 'active',
      });
      addNotification({
        type: 'success',
        title: i18n.t('mes.equipment_management_page.success'),
        message: i18n.t('mes.equipment_management_page.create_5'),
      });
    },
    onError: (error: unknown) => {
      apiLogger.error(i18n.t('mes.equipment_management_page.create_6'), error);
      addNotification({
        type: 'error',
        title: i18n.t('mes.equipment_management_page.operation_failed'),
        message: i18n.t('mes.equipment_management_page.create_4'),
      });
    },
  });
  const handleMaintenanceSubmit = async () => {
    if (!selectedEquipment) return;
    try {
      await maintenanceMutation.mutateAsync({
        id: selectedEquipment.id,
        data: maintenanceData,
      });
      setShowMaintenanceDialog(false);
      resetMaintenanceForm();
    } catch (e) {
      console.error('[MES] Failed to submit equipment maintenance update', e);
    }
  };
  const resetMaintenanceForm = () => {
    setMaintenanceData({
      maintenance_type: 'routine',
      description: '',
      maintainer: '',
      start_time: '',
    });
  };
  const handleOpenMaintenance = (row: Equipment) => {
    setSelectedEquipment(row);
    setMaintenanceData({
      maintenance_type: 'routine',
      description: '',
      maintainer: '',
      start_time: new Date().toISOString().slice(0, 16),
    });
    setShowMaintenanceDialog(true);
  };
  const statsContent = useMemo(() => {
    return (rows: Equipment[]) => (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        <Box
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: 'success.main',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
            <Power
              size={18}
              sx={{ color: 'var(--success-text)' }}
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {i18n.t('pages.equipment_management_page.k0')}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700, color: 'var(--success-text)' }}
          >
            {statistics?.in_use || rows.filter((e) => e.status === 'running').length}
          </Typography>
        </Box>
        <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-lg, 12px)' }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
            <Monitor
              size={18}
              sx={{ color: 'text.secondary' }}
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {i18n.t('pages.equipment_management_page.k1')}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            {statistics?.idle || rows.filter((e) => e.status === 'idle').length}
          </Typography>
        </Box>
        <Box
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: 'warning.main',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
            <Wrench
              size={18}
              sx={{ color: 'var(--warning-text)' }}
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {i18n.t('pages.equipment_management_page.k2')}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700, color: 'var(--warning-text)' }}
          >
            {statistics?.maintenance || rows.filter((e) => e.status === 'maintenance').length}
          </Typography>
        </Box>
        <Box
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: 'error.main',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
            <AlertTriangle
              size={18}
              sx={{ color: 'error.700' }}
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {i18n.t('pages.equipment_management_page.k3')}
            </Typography>
          </Box>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700, color: 'error.700' }}
          >
            {rows.filter((e) => e.status === 'fault').length}
          </Typography>
        </Box>
      </Box>
    );
  }, [statistics]);
  const customRowActions = useMemo(
    () => [
      {
        label: i18n.t('mes.equipment_management_page.equipment_1'),
        icon: <Wrench size={16} />,
        onClick: (row: Equipment) => handleOpenMaintenance(row),
      },
    ],
    []
  );
  return (
    <PageContainer
      title={i18n.t('mes.equipment_management_page.breadcrumb_current')}
      subtitle={i18n.t('mes.equipment_management_page.name')}
      headerProps={{
        pageIcon: <Wrench className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.warning.main} 0%, ${theme.palette.warning.dark} 100%)`,
      }}
    >
      <CrudPage
        schema={equipmentSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[{ label: 'MES' }, { label: i18n.t('mes.equipment_management_page.k0') }]}
        headerContent={statsContent}
        customRowActions={customRowActions as unknown as RowAction<Record<string, unknown>>[]}
        // 后端 create/update/delete 设备统一校验 mes:write；mes:equipment:* 在库中存在但后端不读，
        // 授予它只影响按钮显隐，不影响后端判定。
        createPermission='mes:write'
        editPermission='mes:write'
        deletePermission='mes:write'
      />
      <Dialog
        open={showMaintenanceDialog}
        onClose={() => setShowMaintenanceDialog(false)}
        maxWidth='sm'
      >
        <DialogTitle>{i18n.t('mes.equipment_management_page.k1')}</DialogTitle>
        <DialogContent>
          <Box
            component='span'
            sx={{
              display: 'block',
              color: 'text.secondary',
              mb: 2,
              fontSize: designTokens.typography.fontSize.sm,
            }}
          >
            {i18n.t('mes:equipment_management_page.k4', { v0: selectedEquipment?.name })}
          </Box>
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, py: 2 }}>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <InputLabel htmlFor='maintenance_type'>
                {i18n.t('mes:equipment_management_page.k3')}
              </InputLabel>
              <FormControl
                fullWidth
                size='small'
              >
                <Select
                  id='maintenance_type'
                  value={maintenanceData.maintenance_type}
                  onChange={(e) =>
                    setMaintenanceData({
                      ...maintenanceData,
                      maintenance_type: e.target.value,
                    })
                  }
                >
                  <MenuItem value='routine'>{i18n.t('mes.equipment_management_page.k2')}</MenuItem>
                  <MenuItem value='repair'>{i18n.t('mes.equipment_management_page.k3')}</MenuItem>
                  <MenuItem value='preventive'>
                    {i18n.t('mes.equipment_management_page.k4')}
                  </MenuItem>
                  <MenuItem value='inspection'>
                    {i18n.t('mes.equipment_management_page.k5')}
                  </MenuItem>
                </Select>
              </FormControl>
            </Box>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <InputLabel htmlFor='maintainer'>
                {i18n.t('mes:equipment_management_page.k2')}
              </InputLabel>
              <TextField
                id='maintainer'
                required
                size='small'
                value={maintenanceData.maintainer}
                onChange={(e) =>
                  setMaintenanceData({ ...maintenanceData, maintainer: e.target.value })
                }
              />
            </Box>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <InputLabel htmlFor='start_time'>
                {i18n.t('mes:equipment_management_page.k1')}
              </InputLabel>
              <TextField
                id='start_time'
                type='datetime-local'
                required
                size='small'
                value={maintenanceData.start_time}
                onChange={(e) =>
                  setMaintenanceData({ ...maintenanceData, start_time: e.target.value })
                }
              />
            </Box>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <InputLabel htmlFor='end_time'>
                {i18n.t('mes.equipment_management_page.k6')}
              </InputLabel>
              <TextField
                id='end_time'
                type='datetime-local'
                size='small'
                value={maintenanceData.end_time || ''}
                onChange={(e) =>
                  setMaintenanceData({ ...maintenanceData, end_time: e.target.value })
                }
              />
            </Box>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <InputLabel htmlFor='cost'>{i18n.t('mes.equipment_management_page.k7')}</InputLabel>
              <TextField
                id='cost'
                type='number'
                size='small'
                value={maintenanceData.cost || ''}
                onChange={(e) =>
                  setMaintenanceData({
                    ...maintenanceData,
                    cost: parseFloat(e.target.value),
                  })
                }
              />
            </Box>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <InputLabel htmlFor='description'>
                {i18n.t('mes:equipment_management_page.k0')}
              </InputLabel>
              <TextField
                id='description'
                required
                size='small'
                multiline
                rows={3}
                value={maintenanceData.description}
                onChange={(e) =>
                  setMaintenanceData({ ...maintenanceData, description: e.target.value })
                }
              />
            </Box>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <InputLabel htmlFor='result'>{i18n.t('mes.equipment_management_page.k8')}</InputLabel>
              <TextField
                id='result'
                size='small'
                value={maintenanceData.result || ''}
                onChange={(e) => setMaintenanceData({ ...maintenanceData, result: e.target.value })}
              />
            </Box>
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              <InputLabel htmlFor='remarks'>
                {i18n.t('mes.equipment_management_page.k9')}
              </InputLabel>
              <TextField
                id='remarks'
                size='small'
                multiline
                rows={2}
                value={maintenanceData.remarks || ''}
                onChange={(e) =>
                  setMaintenanceData({ ...maintenanceData, remarks: e.target.value })
                }
              />
            </Box>
          </Box>
          <DialogActions>
            <Button
              type='button'
              variant='outlined'
              onClick={() => setShowMaintenanceDialog(false)}
            >
              {i18n.t('pages.equipment_management_page.k4')}
            </Button>
            <Button
              type='submit'
              variant='contained'
              disabled={maintenanceMutation.isPending}
              onClick={handleMaintenanceSubmit}
            >
              {i18n.t('pages.equipment_management_page.k5')}
            </Button>
          </DialogActions>
        </DialogContent>
      </Dialog>
    </PageContainer>
  );
}
