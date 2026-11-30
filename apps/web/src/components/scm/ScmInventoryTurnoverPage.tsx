import React, { useCallback, useMemo, useState } from 'react';
import {
  Box,
  Button,
  Card,
  CardContent,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { AlertTriangle, Download, PieChart, TrendingUp } from 'lucide-react';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import { scmApi } from '@/api/scm';
import type { InventoryTurnoverStat, TurnoverAnalysisQueryParams } from '@/api/scm/types';
import { inventoryTurnoverSchema } from '@/schemas/scm';
import { useNotificationStore } from '@/store';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import InventoryTrendDialog from './InventoryTrendDialog';
import InventoryAbcDialog from './InventoryAbcDialog';
import InventoryAlertDialog from './InventoryAlertDialog';

const apiAdapter: CrudApiAdapter<InventoryTurnoverStat> = {
  list: async (params) => {
    const response = await scmApi.inventoryTurnover.list(
      params as TurnoverAnalysisQueryParams & { page?: number; page_size?: number; search?: string }
    );
    if (response.success && response.data) {
      return {
        data: response.data.items || [],
        total: response.data.total || 0,
      };
    }
    return { data: [], total: 0 };
  },
  create: async () => {
    throw new Error(i18n.t('scm.scm_inventory_turnover_page.k0'));
  },
  update: async () => {
    throw new Error(i18n.t('scm.scm_inventory_turnover_page.k1'));
  },
  delete: async () => {
    throw new Error(i18n.t('scm.scm_inventory_turnover_page.k2'));
  },
};

const toIsoDate = (d: Date) => d.toISOString().slice(0, 10);

/** 概览卡片：整体周转表现，来自 `/inventory-turnover/days` */
interface OverviewCardsProps {
  range: Required<Pick<TurnoverAnalysisQueryParams, 'start_date' | 'end_date'>> & {
    category?: string;
  };
}

const OverviewCards: React.FC<OverviewCardsProps> = ({ range }) => {
  const { t } = useTranslation('scm');
  const [stat, setStat] = React.useState<{
    rate: number;
    days: number;
    value: number;
    active: number;
    total: number;
  } | null>(null);

  React.useEffect(() => {
    let cancelled = false;
    const run = async () => {
      try {
        const res = await scmApi.inventoryTurnover.days(range);
        if (!cancelled && res.success && res.data) {
          setStat({
            rate: Number(res.data.overall_turnover_rate ?? 0),
            days: Number(res.data.overall_turnover_days ?? 0),
            value: Number(res.data.total_inventory_value ?? 0),
            active: Number(res.data.active_skus ?? 0),
            total: Number(res.data.sku_count ?? 0),
          });
        }
      } catch {
        // 概览失败不影响列表：静默降级为不展示数值
        if (!cancelled) setStat(null);
      }
    };
    void run();
    return () => {
      cancelled = true;
    };
  }, [range]);

  const cards = [
    {
      key: 'k81',
      label: t('scm.inventory_turnover_page.k81'),
      value: stat ? stat.rate.toFixed(2) : '—',
    },
    {
      key: 'k82',
      label: t('scm.inventory_turnover_page.k82'),
      value: stat ? stat.days.toFixed(1) : '—',
    },
    {
      key: 'k83',
      label: t('scm.inventory_turnover_page.k83'),
      value: stat
        ? stat.value.toLocaleString(undefined, { maximumFractionDigits: 2 })
        : '—',
    },
    {
      key: 'k84',
      label: t('scm.inventory_turnover_page.k84'),
      value: stat ? `${stat.active} / ${stat.total}` : '—',
    },
  ];

  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 2,
      }}
    >
      {cards.map((c) => (
        <Card
          key={c.key}
          variant='outlined'
        >
          <CardContent sx={{ py: 1.5, '&:last-child': { pb: 1.5 } }}>
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {c.label}
            </Typography>
            <Typography variant='h6'>{c.value}</Typography>
          </CardContent>
        </Card>
      ))}
    </Box>
  );
};

const ScmInventoryTurnoverPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const addNotification = useNotificationStore((state) => state.addNotification);

  // 默认近 90 天，与后端缺省口径一致，避免前端被算成「全历史」
  const [startDate, setStartDate] = useState(() =>
    toIsoDate(new Date(Date.now() - 90 * 24 * 3600 * 1000))
  );
  const [endDate, setEndDate] = useState(() => toIsoDate(new Date()));
  const [dialog, setDialog] = useState<null | 'trend' | 'abc' | 'alert'>(null);

  const queryParams = useMemo<TurnoverAnalysisQueryParams>(
    () => ({ start_date: startDate, end_date: endDate }),
    [startDate, endDate]
  );

  const exportCsv = useCallback(
    (rows: Record<string, unknown>[]) => {
      if (rows.length === 0) {
        addNotification({
          title: t('scm.scm_inventory_turnover_page.k3'),
          message: i18n.t('scm.inventory_turnover_page.k86'),
          type: 'info',
        });
        return;
      }
      const headers = [
        i18n.t('scm.inventory_turnover.k2'),
        i18n.t('scm.inventory_turnover.k3'),
        i18n.t('scm.inventory_turnover.k4'),
        i18n.t('scm.inventory_turnover.k30'),
        i18n.t('scm.inventory_turnover.k12'),
        i18n.t('scm.inventory_turnover.k31'),
        i18n.t('scm.inventory_turnover.k5'),
        i18n.t('scm.inventory_turnover.k6'),
      ];
      const fields = [
        'material_code',
        'material_name',
        'category',
        'warehouse_name',
        'ending_inventory',
        'inventory_value',
        'turnover_rate',
        'turnover_days',
      ];
      // 统一加 BOM，Excel 打开中文列头不乱码
      const escape = (v: unknown) => {
        const s = v == null ? '' : String(v);
        return `"${s.replace(/"/g, '""')}"`;
      };
      const lines = [
        headers.map(escape).join(','),
        ...rows.map((row) =>
          fields
            .map((f) => {
              const raw = row[f];
              if (f === 'turnover_days' && Number(raw) >= 999) {
                return escape(i18n.t('scm.inventory_turnover.k33'));
              }
              return escape(raw);
            })
            .join(',')
        ),
      ];
      const blob = new Blob([`\uFEFF${lines.join('\r\n')}`], {
        type: 'text/csv;charset=utf-8;',
      });
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = `inventory-turnover-${startDate}-${endDate}.csv`;
      document.body.appendChild(link);
      link.click();
      document.body.removeChild(link);
      URL.revokeObjectURL(url);
      addNotification({
        title: t('scm.scm_inventory_turnover_page.k3'),
        message: i18n.t('scm.inventory_turnover_page.k85'),
        type: 'success',
      });
    },
    [addNotification, endDate, startDate, t]
  );

  return (
    <Box>
      <Stack
        direction={{ xs: 'column', md: 'row' }}
        spacing={2}
        sx={{ mb: 2, alignItems: { xs: 'stretch', md: 'center' } }}
      >
        <TextField
          size='small'
          type='date'
          label={t('scm.inventory_turnover_page.k50')}
          value={startDate}
          onChange={(e) => setStartDate(e.target.value)}
          slotProps={{ inputLabel: { shrink: true } }}
          sx={{ width: { xs: '100%', md: 180 } }}
        />
        <TextField
          size='small'
          type='date'
          label={t('scm.inventory_turnover_page.k80')}
          value={endDate}
          onChange={(e) => setEndDate(e.target.value)}
          slotProps={{ inputLabel: { shrink: true } }}
          sx={{ width: { xs: '100%', md: 180 } }}
        />
        <Box sx={{ flex: 1 }} />
        <Stack
          direction='row'
          spacing={1}
          sx={{ flexWrap: 'wrap', gap: 1 }}
        >
          <Button
            variant='outlined'
            size='small'
            startIcon={<TrendingUp size={16} />}
            onClick={() => setDialog('trend')}
          >
            {t('scm.scm_inventory_turnover_page.e2')}
          </Button>
          <Button
            variant='outlined'
            size='small'
            startIcon={<PieChart size={16} />}
            onClick={() => setDialog('abc')}
          >
            {t('scm.inventory_turnover_page.k52')}
          </Button>
          <Button
            variant='outlined'
            size='small'
            color='warning'
            startIcon={<AlertTriangle size={16} />}
            onClick={() => setDialog('alert')}
          >
            {t('scm.inventory_turnover_page.k53')}
          </Button>
        </Stack>
      </Stack>

      <OverviewCards range={{ start_date: startDate, end_date: endDate }} />

      <CrudPage
        schema={inventoryTurnoverSchema}
        apiAdapter={apiAdapter}
        extraQueryParams={queryParams as unknown as Record<string, unknown>}
        breadcrumbs={[
          { label: t('scm.scm_inventory_turnover_page.k5'), href: '/dashboard' },
          { label: 'SCM' },
          { label: t('scm.scm_inventory_turnover_page.k6') },
        ]}
        headerContent={(rows) => (
          <Tooltip title={t('scm.inventory_turnover_page.k54')}>
            <Button
              variant='outlined'
              size='small'
              startIcon={<Download size={16} />}
              onClick={() => exportCsv(rows as Record<string, unknown>[])}
            >
              {t('scm.scm_inventory_turnover_page.e1')}
            </Button>
          </Tooltip>
        )}
      />

      <InventoryTrendDialog
        open={dialog === 'trend'}
        onClose={() => setDialog(null)}
        params={queryParams}
      />
      <InventoryAbcDialog
        open={dialog === 'abc'}
        onClose={() => setDialog(null)}
        params={queryParams}
      />
      <InventoryAlertDialog
        open={dialog === 'alert'}
        onClose={() => setDialog(null)}
        params={queryParams}
      />
    </Box>
  );
};

export default ScmInventoryTurnoverPage;
