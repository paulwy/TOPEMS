import { Box, Typography } from '@mui/material';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { workstationSchema } from '@/schemas/mes';
import { mesApi } from '@/api/mes';
import type { WorkStation, CreateWorkStationRequest } from '@/api/mes/types';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter<WorkStation>(
  {
    list: mesApi.workstations.list,
    create: (data) => mesApi.workstations.create(data as unknown as CreateWorkStationRequest),
    update: (id, data) => mesApi.workstations.update(id, data as unknown as Partial<WorkStation>),
    delete: mesApi.workstations.delete,
  },
  { itemsField: 'workstations' }
);
export default function WorkStationPage() {
  const renderStats = (rows: WorkStation[]) => {
    const total = rows.length;
    // 工位状态只有库上 CHECK 允许的三个值（available/active/inactive）；
    // 历史统计按 idle/maintenance 取值恒为 0，这里按真实值域重算。
    const active = rows.filter((w) => w.status === 'active').length;
    const available = rows.filter((w) => w.status === 'available').length;
    const inactive = rows.filter((w) => w.status === 'inactive').length;
    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        <Box sx={{ p: 2, bgcolor: 'var(--surface-2)', borderRadius: 'var(--radius-lg, 12px)' }}>
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.work_station_page.k0')}
          </Typography>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            {total}
          </Typography>
        </Box>
        <Box
          sx={{
            p: 2,
            bgcolor: 'var(--surface-2)',
            borderLeft: '3px solid',
            borderColor: 'success.main',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.work_station_page.k1')}
          </Typography>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            {active}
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
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.work_station_page.k2')}
          </Typography>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            {available}
          </Typography>
        </Box>
        <Box sx={{ p: 2, bgcolor: 'primary.100', borderRadius: 'var(--radius-lg, 12px)' }}>
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {i18n.t('pages.work_station_page.k3')}
          </Typography>
          <Typography
            variant='h5'
            sx={{ fontWeight: 700 }}
          >
            {inactive}
          </Typography>
        </Box>
      </Box>
    );
  };
  return (
    <CrudPage
      schema={workstationSchema}
      apiAdapter={apiAdapter}
      breadcrumbs={[{ label: 'MES' }, { label: i18n.t('mes.work_station_page.k0') }]}
      headerContent={(rows) => renderStats(rows as WorkStation[])}
    />
  );
}
