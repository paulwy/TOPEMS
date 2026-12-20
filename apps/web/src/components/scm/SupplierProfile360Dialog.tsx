import { useEffect, useState } from 'react';
import { formatMoney } from '@/utils/format';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { BarChart3 } from 'lucide-react';
import { supplierProfileApi } from '@/api/scm/supplierProfile';
import type { Profile360, ProfileAction } from '@/api/scm/supplierProfile';
import { supplierWorkspaceApi } from '@/api/scm/supplierWorkspace';
import type { SupplierWorkspace } from '@/api/scm/supplierWorkspace';
import { masterDataSuppliersApi } from '@/api/master-data/suppliers';
import type { MasterDataSupplier } from '@/api/master-data/suppliers';
import { useTranslation } from 'react-i18next';

interface SupplierProfile360DialogProps {
  open: boolean;
  onClose: () => void;
  /** 从列表行进入时预置供应商，省掉再搜一次 */
  initialSupplier?: { no?: string | null; name?: string | null } | null;
  /** 建议项的「去处理」；不传则只显示入口文案。带上当前选中的供应商，下一个面板才能直接筛到它 */
  onAction?: (
    action: ProfileAction,
    supplier: { no?: string | null; name?: string | null } | null
  ) => void;
  /** 明细行点击：订单/退货跳到那一笔，证照就地打开续证 */
  onOpenDoc?: (
    kind: 'order' | 'return' | 'cert' | 'cert_request',
    doc: { no?: string | null; name?: string | null },
    supplier: { no?: string | null; name?: string | null } | null
  ) => void;
}

const gradeColor = (grade: string) => {
  if (grade === 'healthy') return 'success';
  if (grade === 'watch') return 'warning';
  if (grade === 'unknown') return 'default';
  return 'error';
};

const severityColor = (severity: string) => {
  if (severity === 'high') return 'error.main';
  if (severity === 'medium') return 'warning.main';
  return 'info.main';
};

/**
 * 供应商 360 画像（T98）
 *
 * T90–T97 攒了七八块台账，但没人拼起来看。这里一次看全，并给"先做哪件"。
 */
export default function SupplierProfile360Dialog({
  open,
  onClose,
  initialSupplier,
  onAction,
  onOpenDoc,
}: SupplierProfile360DialogProps) {
  const { t } = useTranslation('scm');
  const [options, setOptions] = useState<MasterDataSupplier[]>([]);
  const [supplier, setSupplier] = useState<MasterDataSupplier | null>(null);
  const [profile, setProfile] = useState<Profile360 | null>(null);
  const [workspace, setWorkspace] = useState<SupplierWorkspace | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);

  const loadOptions = async (keyword?: string) => {
    try {
      const res = await masterDataSuppliersApi.list({
        page: 1,
        page_size: 50,
        keyword: keyword?.trim() || undefined,
      });
      if (res.success && res.data) {
        setOptions(res.data.items ?? []);
      }
    } catch {
      /* 拉不到列表也不影响手动输入编号 */
    }
  };

  const loadWorkspace = async (id: string) => {
    try {
      const res = await supplierWorkspaceApi.get(id);
      if (res.success && res.data) setWorkspace(res.data);
    } catch {
      // 明细拉不到不影响画像本身，界面上会显示"没有待处理"
    }
  };

  const load = async (id: string) => {
    setLoading(true);
    setErrorText(null);
    setWorkspace(null);
    void loadWorkspace(id);
    try {
      const res = await supplierProfileApi.profile360(id);
      if (res.success && res.data) {
        setProfile(res.data);
      } else {
        setErrorText(res.message || t('scm.supplier_profile.k5'));
      }
    } catch (err) {
      const msg = (err as { response?: { data?: { message?: string } } })?.response?.data?.message;
      setErrorText(msg || t('scm.supplier_profile.k5'));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setSupplier(null);
      setProfile(null);
      setErrorText(null);
      void loadOptions();
      const no = initialSupplier?.no?.trim();
      if (no) {
        // 列表行只有 MDM 侧字段，构造一个最小选中项，画像仍按 supplier_no 查
        const seeded = {
          id: no,
          supplier_no: no,
          name: initialSupplier?.name ?? no,
        } as MasterDataSupplier;
        setSupplier(seeded);
        void load(no);
      }
    }
  }, [open]);

  const cell = (label: string, value: string) => (
    <Box key={label}>
      <Typography
        variant='caption'
        color='text.secondary'
      >
        {label}
      </Typography>
      <Typography variant='body2'>{value}</Typography>
    </Box>
  );

  const card = (title: string, cells: { label: string; value: string }[]) => (
    <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 'var(--radius-sm, 4px)', p: 1.5 }}>
      <Typography
        variant='subtitle2'
        sx={{ mb: 1 }}
      >
        {title}
      </Typography>
      <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 1 }}>
        {cells.map((c) => cell(c.label, c.value))}
      </Box>
    </Box>
  );

  const actionRow = (a: ProfileAction) => (
    <Box
      key={a.key}
      sx={{
        display: 'flex',
        gap: 1.5,
        alignItems: 'flex-start',
        borderLeft: 3,
        borderColor: severityColor(a.severity),
        pl: 1.5,
        py: 0.75,
      }}
    >
      <Box sx={{ flex: 1 }}>
        <Typography
          variant='body2'
          sx={{ fontWeight: 600 }}
        >
          {a.title}
        </Typography>
        <Typography
          variant='caption'
          color='text.secondary'
        >
          {a.why}
        </Typography>
      </Box>
      <Stack
        spacing={0.5}
        sx={{ alignItems: 'flex-end' }}
      >
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ whiteSpace: 'nowrap' }}
        >
          {a.entry}
        </Typography>
        {onAction ? (
          <Button
            size='small'
            variant='outlined'
            onClick={() =>
              onAction(
                a,
                supplier ? { no: supplier.supplier_no ?? null, name: supplier.name ?? null } : null
              )
            }
          >
            {t('scm.supplier_profile.k50')}
          </Button>
        ) : null}
      </Stack>
    </Box>
  );

  // 状态原文是后端枚举，中文界面里直接显示 draft 很突兀
  const orderStatusText = (v?: string | null) => {
    if (!v) return '-';
    if (v === 'draft') return t('scm.supplier_profile.k71');
    if (v === 'pending') return t('scm.supplier_profile.k72');
    if (v === 'approved') return t('scm.supplier_profile.k73');
    if (v === 'confirmed') return t('scm.supplier_profile.k74');
    return v;
  };

  const certStatusText = (v?: string | null) => {
    if (!v) return '-';
    if (v === 'valid') return t('scm.supplier_profile.k69');
    if (v === 'expired') return t('scm.supplier_profile.k70');
    return v;
  };

  const detailCard = (
    title: string,
    count: number,
    head: string[],
    rows: (string | number)[][],
    onRowClick?: (idx: number) => void
  ) => (
    <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 'var(--radius-sm, 4px)', p: 1.5 }}>
      <Stack
        direction='row'
        spacing={1}
        sx={{ alignItems: 'center', mb: 0.5 }}
      >
        <Typography variant='subtitle2'>{title}</Typography>
        <Chip
          size='small'
          variant='outlined'
          label={count}
        />
      </Stack>
      {count === 0 ? (
        <Typography
          variant='caption'
          color='text.secondary'
        >
          {t('scm.supplier_profile.k65')}
        </Typography>
      ) : (
        <>
          <Table size='small'>
            <TableHead>
              <TableRow>
                {head.map((h) => (
                  <TableCell
                    key={h}
                    sx={{ py: 0.25, px: 0.5 }}
                  >
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {h}
                    </Typography>
                  </TableCell>
                ))}
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.map((cells, idx) => (
                <TableRow
                  key={`${title}-${idx}`}
                  hover={Boolean(onRowClick)}
                  onClick={onRowClick ? () => onRowClick(idx) : undefined}
                  sx={onRowClick ? { cursor: 'pointer' } : undefined}
                >
                  {cells.map((c, i) => (
                    <TableCell
                      key={`${title}-${idx}-${i}`}
                      sx={{ py: 0.25, px: 0.5 }}
                    >
                      <Typography variant='caption'>{c}</Typography>
                    </TableCell>
                  ))}
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {count > 6 ? (
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_profile.k64', { n: count - 6 })}
            </Typography>
          ) : null}
        </>
      )}
    </Box>
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 1100, maxWidth: 'calc(100vw - 80px)' } }}
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <BarChart3 size={18} />
          <Typography
            variant='h6'
            component='span'
          >
            {t('scm.supplier_profile.k1')}
          </Typography>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.supplier_profile.k2')}
          </Typography>
        </Stack>
      </DialogTitle>
      <DialogContent
        dividers
        sx={{ maxHeight: 'calc(100vh - 200px)' }}
      >
        <Stack spacing={2}>
          <Autocomplete
            options={options}
            value={supplier}
            getOptionLabel={(o) => `${o.name}${o.supplier_no ? ` · ${o.supplier_no}` : ''}`}
            isOptionEqualToValue={(a, b) => a.id === b.id}
            onInputChange={(_e, value, why) => {
              if (why === 'input') void loadOptions(value);
            }}
            onChange={(_e, v) => {
              setSupplier(v);
              setProfile(null);
              if (v) void load(v.supplier_no || v.id);
            }}
            renderInput={(params) => (
              <TextField
                {...params}
                size='small'
                label={t('scm.supplier_profile.k3')}
              />
            )}
            sx={{ maxWidth: 460 }}
          />

          {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
          {loading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
              <CircularProgress size={26} />
            </Box>
          ) : null}

          {profile && !loading ? (
            <>
              <Box sx={{ display: 'flex', gap: 2, alignItems: 'center', flexWrap: 'wrap' }}>
                <Box sx={{ textAlign: 'center', minWidth: 92 }}>
                  <Typography
                    variant='h4'
                    sx={{ lineHeight: 1.1 }}
                  >
                    {profile.score}
                  </Typography>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.supplier_profile.k4')}
                  </Typography>
                </Box>
                <Chip
                  color={gradeColor(profile.grade)}
                  label={t(
                    `scm.supplier_profile.${
                      profile.grade === 'healthy'
                        ? 'k45'
                        : profile.grade === 'watch'
                          ? 'k46'
                          : profile.grade === 'unknown'
                            ? 'k49'
                            : 'k47'
                    }`
                  )}
                />
                <Box sx={{ flex: 1, minWidth: 320 }}>
                  <Typography variant='subtitle1'>
                    {profile.supplierName}
                    <Typography
                      component='span'
                      variant='caption'
                      color='text.secondary'
                      sx={{ ml: 1 }}
                    >
                      {profile.supplierNo}
                    </Typography>
                  </Typography>
                  <Typography
                    variant='body2'
                    color='text.secondary'
                  >
                    {profile.verdict}
                  </Typography>
                </Box>
                <Stack
                  direction='row'
                  spacing={0.75}
                  sx={{ flexWrap: 'wrap' }}
                >
                  <Chip
                    size='small'
                    variant='outlined'
                    label={profile.status ?? '-'}
                  />
                  {profile.joinedAt ? (
                    <Chip
                      size='small'
                      variant='outlined'
                      label={`${t('scm.supplier_profile.k41')} ${profile.joinedAt}`}
                    />
                  ) : null}
                  {profile.riskLevel ? (
                    <Chip
                      size='small'
                      variant='outlined'
                      label={`${t('scm.supplier_profile.k43')} ${profile.riskLevel}`}
                    />
                  ) : null}
                </Stack>
              </Box>

              <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 1.5 }}>
                {card(t('scm.supplier_profile.k6'), [
                  {
                    label: t('scm.supplier_profile.k7'),
                    value: `${profile.scale.materialCount} ${t('scm.supplier_profile.k10')}`,
                  },
                  {
                    label: t('scm.supplier_profile.k8'),
                    value: `${profile.scale.totalQuota.toFixed(2)}${t('scm.supplier_profile.k11')}`,
                  },
                  {
                    label: t('scm.supplier_profile.k9'),
                    value: formatMoney(profile.scale.avgPrice),
                  },
                ])}
                {card(t('scm.supplier_profile.k12'), [
                  {
                    label: t('scm.supplier_profile.k13'),
                    value: `${profile.delivery.orders180d} · ${formatMoney(profile.delivery.amount180d)}`,
                  },
                  {
                    label: t('scm.supplier_profile.k15'),
                    value: `${profile.delivery.deliveredOrders}`,
                  },
                  {
                    label: t('scm.supplier_profile.k16'),
                    value:
                      profile.delivery.onTimeRate === null ||
                      profile.delivery.onTimeRate === undefined
                        ? t('scm.supplier_profile.k28')
                        : `${profile.delivery.onTimeRate.toFixed(1)}${t('scm.supplier_profile.k11')}`,
                  },
                  {
                    label: t('scm.supplier_profile.k17'),
                    value:
                      profile.delivery.avgDelayDays === null ||
                      profile.delivery.avgDelayDays === undefined
                        ? t('scm.supplier_profile.k28')
                        : `${profile.delivery.avgDelayDays.toFixed(1)}${t('scm.supplier_profile.k19')}`,
                  },
                  {
                    label: t('scm.supplier_profile.k18'),
                    value: `${profile.delivery.inflightCount} · ${formatMoney(
                      profile.delivery.inflightAmount
                    )}`,
                  },
                ])}
                {card(t('scm.supplier_profile.k21'), [
                  {
                    label: t('scm.supplier_profile.k22'),
                    value: `${profile.quality.inspections180d}`,
                  },
                  {
                    label: t('scm.supplier_profile.k23'),
                    value: `${profile.quality.failedBatches}`,
                  },
                  {
                    label: t('scm.supplier_profile.k24'),
                    value:
                      profile.quality.defectRate === null ||
                      profile.quality.defectRate === undefined
                        ? t('scm.supplier_profile.k28')
                        : `${profile.quality.defectRate.toFixed(1)}${t('scm.supplier_profile.k11')}`,
                  },
                  {
                    label: t('scm.supplier_profile.k25'),
                    value: `${profile.quality.returns180d}`,
                  },
                  {
                    label: t('scm.supplier_profile.k26'),
                    value: `${profile.quality.openReturns}`,
                  },
                  {
                    label: t('scm.supplier_profile.k27'),
                    value: formatMoney(profile.quality.pendingClaim),
                  },
                ])}
                {card(t('scm.supplier_profile.k29'), [
                  {
                    label: t('scm.supplier_profile.k30'),
                    value: profile.risk.blacklisted
                      ? t('scm.supplier_profile.k37')
                      : t('scm.supplier_profile.k38'),
                  },
                  {
                    label: t('scm.supplier_profile.k31'),
                    value: profile.risk.frozen
                      ? t('scm.supplier_profile.k37')
                      : t('scm.supplier_profile.k38'),
                  },
                  {
                    label: t('scm.supplier_profile.k32'),
                    value: `${profile.risk.certsValid} / ${profile.risk.certsTotal}`,
                  },
                  {
                    label: t('scm.supplier_profile.k33'),
                    value: `${profile.risk.certsExpiring}`,
                  },
                  {
                    label: t('scm.supplier_profile.k34'),
                    value: `${profile.risk.certsExpired}`,
                  },
                  {
                    label: t('scm.supplier_profile.k35'),
                    value: `${profile.risk.shortlistedSwitch}`,
                  },
                  {
                    label: t('scm.supplier_profile.k76'),
                    value: `${profile.risk.openRequests}`,
                  },
                  {
                    label: t('scm.supplier_profile.k82'),
                    value: `${profile.risk.blockedLast30 ?? 0}`,
                  },
                  {
                    label: t('scm.supplier_profile.k77'),
                    value: profile.risk.overdueRequests
                      ? t('scm.supplier_profile.k66', { n: profile.risk.maxOverdueDays })
                      : t('scm.supplier_profile.k78'),
                  },
                ])}
              </Box>

              <Divider />
              <Typography variant='subtitle2'>{t('scm.supplier_profile.k39')}</Typography>
              {profile.actions.length === 0 ? (
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('scm.supplier_profile.k40')}
                </Typography>
              ) : (
                <Stack spacing={0.5}>{profile.actions.map(actionRow)}</Stack>
              )}

              <Divider />
              <Typography variant='subtitle2'>{t('scm.supplier_profile.k52')}</Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.supplier_profile.k75')}
              </Typography>
              {workspace ? (
                <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 1.5 }}>
                  {detailCard(
                    t('scm.supplier_profile.k53'),
                    workspace.inflightOrders.length,
                    [
                      t('scm.supplier_profile.k57'),
                      t('scm.supplier_profile.k58'),
                      t('scm.supplier_profile.k59'),
                      t('scm.supplier_profile.k60'),
                    ],
                    workspace.inflightOrders
                      .slice(0, 6)
                      .map((o) => [
                        o.poNo ?? '-',
                        o.expectedDate
                          ? `${o.expectedDate}${
                              o.daysLeft === null || o.daysLeft === undefined
                                ? ''
                                : o.daysLeft < 0
                                  ? ` ${t('scm.supplier_profile.k66', { n: -o.daysLeft })}`
                                  : ` ${t('scm.supplier_profile.k67', { n: o.daysLeft })}`
                            }`
                          : '-',
                        formatMoney(o.totalAmount),
                        orderStatusText(o.status),
                      ]),
                    onOpenDoc
                      ? (idx) => {
                          const o = workspace.inflightOrders[idx];
                          if (o)
                            onOpenDoc(
                              'order',
                              { no: o.poNo ?? null },
                              {
                                no: supplier?.supplier_no ?? null,
                                name: supplier?.name ?? null,
                              }
                            );
                        }
                      : undefined
                  )}
                  {detailCard(
                    t('scm.supplier_profile.k54'),
                    workspace.openReturns.length,
                    [
                      t('scm.supplier_profile.k57'),
                      t('scm.supplier_profile.k61'),
                      t('scm.supplier_profile.k62'),
                    ],
                    workspace.openReturns
                      .slice(0, 6)
                      .map((r) => [
                        r.returnNumber ?? '-',
                        r.materialCode ?? '-',
                        String(r.returnQuantity),
                      ]),
                    onOpenDoc
                      ? (idx) => {
                          const r = workspace.openReturns[idx];
                          if (r)
                            onOpenDoc(
                              'return',
                              { no: r.returnNumber ?? null },
                              {
                                no: supplier?.supplier_no ?? null,
                                name: supplier?.name ?? null,
                              }
                            );
                        }
                      : undefined
                  )}
                  {detailCard(
                    t('scm.supplier_profile.k55'),
                    workspace.certificates.length,
                    [
                      t('scm.supplier_profile.k68'),
                      t('scm.supplier_profile.k63'),
                      t('scm.supplier_profile.k60'),
                    ],
                    workspace.certificates
                      .slice(0, 6)
                      .map((c) => [
                        c.certName ?? '-',
                        `${c.validTo ?? '-'}${
                          c.daysLeft === null || c.daysLeft === undefined
                            ? ''
                            : c.daysLeft < 0
                              ? ` ${t('scm.supplier_profile.k66', { n: -c.daysLeft })}`
                              : ` ${t('scm.supplier_profile.k67', { n: c.daysLeft })}`
                        }`,
                        certStatusText(c.status),
                      ]),
                    onOpenDoc
                      ? (idx) => {
                          const c = workspace.certificates[idx];
                          if (c)
                            onOpenDoc(
                              'cert',
                              { no: c.certNo ?? null, name: c.certName ?? null },
                              {
                                no: supplier?.supplier_no ?? null,
                                name: supplier?.name ?? null,
                              }
                            );
                        }
                      : undefined
                  )}
                  {detailCard(
                    t('scm.supplier_profile.k56'),
                    workspace.claims.length,
                    [
                      t('scm.supplier_profile.k57'),
                      t('scm.supplier_profile.k59'),
                      t('scm.supplier_profile.k60'),
                    ],
                    workspace.claims
                      .slice(0, 6)
                      .map((c) => [
                        c.followupNumber ?? c.returnNumber ?? '-',
                        formatMoney(c.amount),
                        c.status ?? '-',
                      ]),
                    onOpenDoc
                      ? (idx) => {
                          const c = workspace.claims[idx];
                          if (c)
                            onOpenDoc(
                              'return',
                              { no: c.returnNumber ?? null },
                              {
                                no: supplier?.supplier_no ?? null,
                                name: supplier?.name ?? null,
                              }
                            );
                        }
                      : undefined
                  )}
                  {detailCard(
                    t('scm.supplier_profile.k79'),
                    workspace.certRequests.length,
                    [
                      t('scm.supplier_profile.k68'),
                      t('scm.supplier_profile.k80'),
                      t('scm.supplier_profile.k81'),
                    ],
                    workspace.certRequests
                      .slice(0, 6)
                      .map((r) => [
                        r.certName ?? '-',
                        `${r.dueDate ?? '-'}${
                          r.overdueDays > 0
                            ? ` ${t('scm.supplier_profile.k66', { n: r.overdueDays })}`
                            : r.daysLeft === null || r.daysLeft === undefined
                              ? ''
                              : ` ${t('scm.supplier_profile.k67', { n: r.daysLeft })}`
                        }`,
                        r.owner ?? '-',
                      ]),
                    onOpenDoc
                      ? () => {
                          onOpenDoc(
                            'cert_request',
                            { name: null },
                            {
                              no: supplier?.supplier_no ?? null,
                              name: supplier?.name ?? null,
                            }
                          );
                        }
                      : undefined
                  )}
                </Box>
              ) : null}
            </>
          ) : null}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.supplier_profile.k48')}</Button>
      </DialogActions>
    </Dialog>
  );
}
