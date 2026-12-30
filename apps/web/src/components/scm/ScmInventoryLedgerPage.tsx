import { designTokens } from '@topems/tokens';
import { useEffect, useMemo, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { formatNumber } from '@/utils/format';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  MenuItem,
  Paper,
  Stack,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tabs,
  TextField,
  Typography,
} from '@mui/material';
import { useQuery } from '@tanstack/react-query';
import { Scale } from 'lucide-react';
import StockReconcileDialog from '@/components/scm/StockReconcileDialog';
import { scmApi } from '@/api/scm';
import type { InventoryMovementLine, InventoryOverview, InventoryStockLine } from '@/api/scm';
import { QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';

const num = (v: number) => v.toLocaleString('zh-CN', { maximumFractionDigits: 2 });

const FLOW_TYPES = [
  'purchase_in',
  'inbound',
  'outbound',
  'return_in',
  'transfer_out',
  'stock_in',
  'stock_out',
];

const OverviewCards: React.FC<{ data: InventoryOverview | null }> = ({ data }) => {
  if (!data) return null;
  const cards = [
    {
      label: i18n.t('scm.inventory_ledger.k1'),
      value: String(data.sku_count),
      sub: `${i18n.t('scm.inventory_ledger.k5')} ${data.zero_stock_count}`,
      color: 'primary.main',
    },
    {
      label: i18n.t('scm.inventory_ledger.k2'),
      value: num(data.total_quantity),
      sub: `${i18n.t('scm.inventory_ledger.k6')} ${num(data.month_inbound_quantity)}`,
      color: 'text.primary',
    },
    {
      label: i18n.t('scm.inventory_ledger.k3'),
      value: formatNumber(data.total_value),
      sub: `${i18n.t('scm.inventory_ledger.k7')} ${num(data.month_outbound_quantity)}`,
      color: 'success.main',
    },
    {
      label: i18n.t('scm.inventory_ledger.k4'),
      value: String(data.variance_count),
      sub: `${i18n.t('scm.inventory_ledger.k8')} ${data.unlinked_count}`,
      color: data.variance_count > 0 ? 'warning.main' : 'text.secondary',
    },
  ];

  return (
    <Stack
      direction='row'
      spacing={2}
      sx={{ mb: 2 }}
    >
      {cards.map((c) => (
        <Paper
          key={c.label}
          elevation={0}
          sx={{
            p: 2,
            flex: 1,
            border: '1px solid',
            borderColor: 'divider',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box
            sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm, mb: 0.5 }}
          >
            {c.label}
          </Box>
          <Box
            sx={{
              fontSize: designTokens.typography.fontSize['2xl'],
              fontWeight: 600,
              color: c.color,
            }}
          >
            {c.value}
          </Box>
          <Box
            sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs, mt: 0.5 }}
          >
            {c.sub}
          </Box>
        </Paper>
      ))}
    </Stack>
  );
};

const StockTable: React.FC<{ rows: InventoryStockLine[] }> = ({ rows }) => (
  <Table size='small'>
    <TableHead>
      <TableRow>
        {[
          i18n.t('scm.inventory_ledger.k11'),
          i18n.t('scm.inventory_ledger.k12'),
          i18n.t('scm.inventory_ledger.k13'),
          i18n.t('scm.inventory_ledger.k14'),
          i18n.t('scm.inventory_ledger.k15'),
          i18n.t('scm.inventory_ledger.k16'),
          i18n.t('scm.inventory_ledger.k17'),
          i18n.t('scm.inventory_ledger.k18'),
          i18n.t('scm.inventory_ledger.k19'),
        ].map((h, i) => (
          <TableCell
            key={h}
            align={i >= 3 && i <= 7 ? 'right' : 'left'}
            sx={{ whiteSpace: 'nowrap' }}
          >
            {h}
          </TableCell>
        ))}
      </TableRow>
    </TableHead>
    <TableBody>
      {rows.map((r) => (
        <TableRow key={`${r.item_code ?? ''}-${r.warehouse_name ?? ''}`}>
          <TableCell sx={{ whiteSpace: 'nowrap', fontFamily: 'monospace' }}>
            {r.item_code || '-'}
          </TableCell>
          <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.item_name || '-'}</TableCell>
          <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.warehouse_name || '-'}</TableCell>
          <TableCell
            align='right'
            sx={{ whiteSpace: 'nowrap' }}
          >
            {num(r.quantity)} {r.unit || ''}
          </TableCell>
          <TableCell
            align='right'
            sx={{ whiteSpace: 'nowrap' }}
          >
            {num(r.available_quantity)}
          </TableCell>
          <TableCell
            align='right'
            sx={{ whiteSpace: 'nowrap' }}
          >
            {num(r.min_quantity)}
          </TableCell>
          <TableCell
            align='right'
            sx={{ whiteSpace: 'nowrap' }}
          >
            {formatNumber(r.total_value)}
          </TableCell>
          <TableCell
            align='right'
            sx={{ whiteSpace: 'nowrap' }}
          >
            {num(r.flow_net)}
          </TableCell>
          <TableCell
            align='right'
            sx={{ whiteSpace: 'nowrap' }}
          >
            <Chip
              size='small'
              label={r.below_min ? i18n.t('scm.inventory_ledger.k21') : num(r.variance)}
              color={r.below_min ? 'error' : r.variance !== 0 ? 'warning' : 'success'}
              variant={r.below_min ? 'filled' : 'outlined'}
            />
          </TableCell>
        </TableRow>
      ))}
    </TableBody>
  </Table>
);

const MovementTable: React.FC<{ rows: InventoryMovementLine[] }> = ({ rows }) => (
  <Table size='small'>
    <TableHead>
      <TableRow>
        {[
          i18n.t('scm.inventory_ledger.k31'),
          i18n.t('scm.inventory_ledger.k32'),
          i18n.t('scm.inventory_ledger.k12'),
          i18n.t('scm.inventory_ledger.k14'),
          i18n.t('scm.inventory_ledger.k33'),
          i18n.t('scm.inventory_ledger.k34'),
        ].map((h, i) => (
          <TableCell
            key={h}
            align={i === 3 || i === 4 ? 'right' : 'left'}
            sx={{ whiteSpace: 'nowrap' }}
          >
            {h}
          </TableCell>
        ))}
      </TableRow>
    </TableHead>
    <TableBody>
      {rows.map((m) => (
        <TableRow key={m.movement_no}>
          <TableCell sx={{ whiteSpace: 'nowrap', fontFamily: 'monospace' }}>
            {m.movement_no}
          </TableCell>
          <TableCell sx={{ whiteSpace: 'nowrap' }}>
            <Chip
              size='small'
              label={m.movement_type}
              color={/in/.test(m.movement_type) ? 'success' : 'default'}
              variant='outlined'
            />
          </TableCell>
          <TableCell sx={{ whiteSpace: 'nowrap' }}>
            {m.item_code || m.item_name || '-'}
            {m.item_code && m.item_name ? (
              <Typography
                variant='caption'
                component='div'
                sx={{ color: 'text.secondary' }}
              >
                {m.item_name}
              </Typography>
            ) : null}
          </TableCell>
          <TableCell
            align='right'
            sx={{ whiteSpace: 'nowrap' }}
          >
            {num(m.quantity)} {m.unit || ''}
          </TableCell>
          <TableCell
            align='right'
            sx={{ whiteSpace: 'nowrap' }}
          >
            {formatNumber(m.total_value)}
          </TableCell>
          <TableCell sx={{ whiteSpace: 'nowrap' }}>
            {m.movement_at || '-'}
            {m.reference_type ? (
              <Typography
                variant='caption'
                component='div'
                sx={{ color: 'text.secondary' }}
              >
                {m.reference_type}
              </Typography>
            ) : null}
          </TableCell>
        </TableRow>
      ))}
    </TableBody>
  </Table>
);

/**
 * 库存台账页（T59）。
 *
 * 库存快照与库存流水两张表一直有数据（收货、出库都在写），
 * 但 SCM 里没有任何入口，账实是否对得上也无从判断。
 */
export default function ScmInventoryLedgerPage() {
  const [tab, setTab] = useState(0);
  const [reconcileOpen, setReconcileOpen] = useState(false);

  // T144：从「采购异常总览」跳进来时带 ?check=stock，落地直接打开入库对账面板
  const [searchParams, setSearchParams] = useSearchParams();
  useEffect(() => {
    if (searchParams.get('check') !== 'stock') return;
    setReconcileOpen(true);
    const next = new URLSearchParams(searchParams);
    next.delete('check');
    setSearchParams(next, { replace: true });
  }, [searchParams, setSearchParams]);
  const [movementType, setMovementType] = useState('');
  const [keyword, setKeyword] = useState('');

  const overviewQuery = useQuery<InventoryOverview | null>({
    queryKey: [...QUERY_KEYS.SCM.PURCHASE_ORDERS, 'inventory-overview'],
    queryFn: async () => {
      const res = await scmApi.inventoryLedger.overview();
      return res.success && res.data ? res.data : null;
    },
  });

  const stockQuery = useQuery<InventoryStockLine[]>({
    queryKey: [...QUERY_KEYS.SCM.PURCHASE_ORDERS, 'inventory-stock'],
    queryFn: async () => {
      const res = await scmApi.inventoryLedger.stock();
      return res.success && res.data ? res.data.items : [];
    },
  });

  const movementsQuery = useQuery({
    queryKey: [...QUERY_KEYS.SCM.PURCHASE_ORDERS, 'inventory-movements', movementType, keyword],
    queryFn: async () => {
      const res = await scmApi.inventoryLedger.movements({
        page: 1,
        page_size: 50,
        movement_type: movementType || undefined,
        keyword: keyword || undefined,
      });
      return res.success && res.data ? res.data : null;
    },
  });

  const stock = useMemo(
    () => (Array.isArray(stockQuery.data) ? stockQuery.data : []),
    [stockQuery.data]
  );
  const movements = movementsQuery.data?.items ?? [];
  const loading = overviewQuery.isLoading || stockQuery.isLoading || movementsQuery.isLoading;

  return (
    <Box>
      <Typography
        variant='h5'
        sx={{ mb: 0.5 }}
      >
        {i18n.t('scm.inventory_ledger.k0')}
      </Typography>
      <Typography
        variant='body2'
        sx={{ color: 'text.secondary', mb: 2 }}
      >
        {i18n.t('scm.inventory_ledger.k9')}
      </Typography>

      <Stack
        direction='row'
        sx={{ justifyContent: 'flex-end', mb: 2 }}
      >
        <Button
          size='small'
          variant='outlined'
          startIcon={<Scale size={16} />}
          onClick={() => setReconcileOpen(true)}
        >
          {i18n.t('scm.stock_reconcile.k0')}
        </Button>
      </Stack>

      {overviewQuery.isError ? (
        <Alert
          severity='error'
          sx={{ mb: 2 }}
        >
          {i18n.t('scm.inventory_ledger.k10')}
        </Alert>
      ) : null}

      <OverviewCards data={overviewQuery.data ?? null} />

      <Paper
        elevation={0}
        sx={{ border: '1px solid', borderColor: 'divider', borderRadius: 'var(--radius-lg, 12px)' }}
      >
        <Tabs
          value={tab}
          onChange={(_, v) => setTab(v)}
          sx={{ borderBottom: '1px solid', borderColor: 'divider', px: 1 }}
        >
          <Tab label={i18n.t('scm.inventory_ledger.k20')} />
          <Tab label={i18n.t('scm.inventory_ledger.k30')} />
        </Tabs>

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={26} />
          </Box>
        ) : tab === 0 ? (
          stock.length === 0 ? (
            <Alert
              severity='info'
              sx={{ m: 2 }}
            >
              {i18n.t('scm.inventory_ledger.k22')}
            </Alert>
          ) : (
            <StockTable rows={stock} />
          )
        ) : (
          <Box sx={{ p: 2 }}>
            <Stack
              direction='row'
              spacing={2}
              sx={{ mb: 1.5 }}
            >
              <TextField
                select
                size='small'
                label={i18n.t('scm.inventory_ledger.k35')}
                value={movementType}
                onChange={(e) => setMovementType(e.target.value)}
                sx={{ width: 180 }}
              >
                <MenuItem value=''>{i18n.t('scm.inventory_ledger.k36')}</MenuItem>
                {FLOW_TYPES.map((t) => (
                  <MenuItem
                    key={t}
                    value={t}
                  >
                    {t}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                label={i18n.t('scm.inventory_ledger.k37')}
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                sx={{ width: 260 }}
              />
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary', alignSelf: 'center' }}
              >
                {i18n.t('scm.inventory_ledger.k38')} {movementsQuery.data?.total ?? 0}
              </Typography>
            </Stack>
            {movements.length === 0 ? (
              <Alert severity='info'>{i18n.t('scm.inventory_ledger.k39')}</Alert>
            ) : (
              <MovementTable rows={movements} />
            )}
          </Box>
        )}
      </Paper>
      <StockReconcileDialog
        open={reconcileOpen}
        onClose={() => setReconcileOpen(false)}
        onChanged={() => {
          void overviewQuery.refetch();
          void stockQuery.refetch();
          void movementsQuery.refetch();
        }}
      />
    </Box>
  );
}
