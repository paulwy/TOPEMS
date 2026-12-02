import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Boxes, RefreshCw } from 'lucide-react';
import { supplierMaterialSeedApi } from '@/api/scm/supplierMaterialSeed';
import type { SeedBoard, SeedItem } from '@/api/scm/supplierMaterialSeed';
import { useTranslation } from 'react-i18next';

interface SupplierMaterialSeedDialogProps {
  open: boolean;
  /** 供应商 uuid 或 supplier_no 都能认 */
  supplierNo?: string | null;
  supplierName?: string | null;
  onClose: () => void;
}

interface DraftRow {
  checked: boolean;
  price: string;
  lead: string;
}

/**
 * 新供应商挂料（T128）
 *
 * 准入审批走过、档案建好，采购还是选不到这家：supplier_products 一行都没有。
 * 这份面板把在采的物料摆出来，勾几颗、填个价，挂完就能在物料对照里选到它下单。
 */
export default function SupplierMaterialSeedDialog({
  open,
  supplierNo,
  supplierName,
  onClose,
}: SupplierMaterialSeedDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<SeedBoard | null>(null);
  const [drafts, setDrafts] = useState<Record<string, DraftRow>>({});
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [okText, setOkText] = useState<string | null>(null);
  // 从列表行进来就带着编号；从 header 进来（比如刚从准入建档、MDM 还没同步）就手输
  const [manualKey, setManualKey] = useState(supplierNo || '');

  const key = manualKey.trim();

  const load = useCallback(async () => {
    if (!key) return;
    setLoading(true);
    setErrorText(null);
    try {
      const res = await supplierMaterialSeedApi.board(key);
      const data = res.data ?? null;
      setBoard(data);
      if (data) {
        const seeded: Record<string, DraftRow> = {};
        data.candidates.forEach((c) => {
          seeded[c.materialCode] = {
            checked: false,
            price: c.lastPrice != null ? String(c.lastPrice) : '',
            lead: '',
          };
        });
        setDrafts(seeded);
      }
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [key]);

  useEffect(() => {
    if (open) {
      setBoard(null);
      setOkText(null);
      setErrorText(null);
      setManualKey(supplierNo || '');
    }
  }, [open, supplierNo]);

  const checkedCodes = useMemo(
    () =>
      Object.entries(drafts)
        .filter(([, d]) => d.checked)
        .map(([code]) => code),
    [drafts]
  );

  const toggle = (code: string) => {
    setDrafts((prev) => ({
      ...prev,
      [code]: { ...prev[code], checked: !prev[code].checked },
    }));
  };

  const pickSuggested = () => {
    if (!board) return;
    const next = { ...drafts };
    let left = board.suggestedQuota;
    board.candidates.forEach((c) => {
      if (c.linked) return;
      const take = left > 0;
      next[c.materialCode] = { ...next[c.materialCode], checked: take };
      if (take) left -= 1;
    });
    setDrafts(next);
  };

  const submit = async () => {
    if (!key || checkedCodes.length === 0) return;
    setSaving(true);
    setErrorText(null);
    try {
      const items: SeedItem[] = checkedCodes.map((code) => {
        const c = board?.candidates.find((x) => x.materialCode === code);
        const d = drafts[code];
        const price = Number(d.price);
        const lead = Number(d.lead);
        return {
          materialCode: code,
          materialName: c?.materialName ?? null,
          unit: c?.unit ?? null,
          unitPrice: Number.isFinite(price) && d.price !== '' ? price : null,
          leadTimeDays: Number.isFinite(lead) && d.lead !== '' ? lead : null,
        };
      });
      const res = await supplierMaterialSeedApi.apply(key, items);
      setOkText(res.data?.hint ?? t('scm.material_seed.k7'));
      await load();
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Boxes size={18} />
          <Typography
            variant='h6'
            sx={{ fontWeight: 600 }}
          >
            {t('scm.material_seed.k0')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.material_seed.k1')}
          </Button>
        </Stack>
        <Typography
          variant='caption'
          color='text.secondary'
        >
          {supplierName || board?.supplier.name || ''}
          {board?.supplier.code ? ` · ${board.supplier.code}` : ''}
        </Typography>
      </DialogTitle>

      <DialogContent dividers>
        {!supplierNo ? (
          <Stack
            direction='row'
            spacing={1}
            sx={{ mb: 2, alignItems: 'center' }}
          >
            <TextField
              size='small'
              fullWidth
              value={manualKey}
              onChange={(e) => setManualKey(e.target.value)}
              placeholder={t('scm.material_seed.k21')}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void load();
              }}
            />
            <Button
              size='small'
              variant='outlined'
              onClick={() => void load()}
              disabled={!key}
            >
              {t('scm.material_seed.k22')}
            </Button>
          </Stack>
        ) : null}
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
            {okText ? <Alert severity='success'>{okText}</Alert> : null}
            {board ? (
              <>
                <Alert severity={board.pendingCount === 0 ? 'success' : 'info'}>{board.hint}</Alert>
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ alignItems: 'center' }}
                >
                  <Chip
                    size='small'
                    label={t('scm.material_seed.k2', { n: board.linkedCount })}
                  />
                  <Chip
                    size='small'
                    color='warning'
                    variant='outlined'
                    label={t('scm.material_seed.k3', { n: board.pendingCount })}
                  />
                  <Box sx={{ flex: 1 }} />
                  <Button
                    size='small'
                    onClick={pickSuggested}
                    disabled={board.pendingCount === 0}
                  >
                    {t('scm.material_seed.k4', { n: board.suggestedQuota })}
                  </Button>
                </Stack>

                <TableContainer
                  component={Paper}
                  variant='outlined'
                >
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell padding='checkbox' />
                        <TableCell>{t('scm.material_seed.k8')}</TableCell>
                        <TableCell>{t('scm.material_seed.k9')}</TableCell>
                        <TableCell align='right'>{t('scm.material_seed.k10')}</TableCell>
                        <TableCell width={120}>{t('scm.material_seed.k11')}</TableCell>
                        <TableCell width={110}>{t('scm.material_seed.k12')}</TableCell>
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {board.candidates.length === 0 ? (
                        <TableRow>
                          <TableCell colSpan={6}>
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
                              {t('scm.material_seed.k13')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : (
                        board.candidates.map((c) => {
                          const d = drafts[c.materialCode];
                          return (
                            <TableRow
                              key={c.materialCode}
                              hover
                            >
                              <TableCell padding='checkbox'>
                                <Checkbox
                                  size='small'
                                  checked={!!d?.checked}
                                  onChange={() => toggle(c.materialCode)}
                                />
                              </TableCell>
                              <TableCell>
                                <Typography variant='body2'>{c.materialCode}</Typography>
                                <Typography
                                  variant='caption'
                                  color='text.secondary'
                                >
                                  {c.materialName}
                                </Typography>
                              </TableCell>
                              <TableCell>
                                {c.linked ? (
                                  <Chip
                                    size='small'
                                    color='success'
                                    label={t('scm.material_seed.k5')}
                                    sx={{ width: 'fit-content' }}
                                  />
                                ) : (
                                  <Chip
                                    size='small'
                                    variant='outlined'
                                    label={t('scm.material_seed.k6')}
                                    sx={{ width: 'fit-content' }}
                                  />
                                )}
                              </TableCell>
                              <TableCell align='right'>
                                {c.linked
                                  ? c.linkedPrice != null
                                    ? `¥${c.linkedPrice}`
                                    : '-'
                                  : c.lastPrice != null
                                    ? `¥${c.lastPrice}`
                                    : '-'}
                              </TableCell>
                              <TableCell>
                                <TextField
                                  size='small'
                                  value={d?.price ?? ''}
                                  onChange={(e) =>
                                    setDrafts((prev) => ({
                                      ...prev,
                                      [c.materialCode]: {
                                        ...prev[c.materialCode],
                                        price: e.target.value,
                                      },
                                    }))
                                  }
                                  placeholder={t('scm.material_seed.k14')}
                                  disabled={c.linked}
                                />
                              </TableCell>
                              <TableCell>
                                <TextField
                                  size='small'
                                  value={d?.lead ?? ''}
                                  onChange={(e) =>
                                    setDrafts((prev) => ({
                                      ...prev,
                                      [c.materialCode]: {
                                        ...prev[c.materialCode],
                                        lead: e.target.value,
                                      },
                                    }))
                                  }
                                  placeholder={t('scm.material_seed.k15')}
                                />
                              </TableCell>
                            </TableRow>
                          );
                        })
                      )}
                    </TableBody>
                  </Table>
                </TableContainer>
              </>
            ) : null}
          </Stack>
        )}
      </DialogContent>

      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ mr: 'auto', ml: 1 }}
        >
          {t('scm.material_seed.k16', { n: checkedCodes.length })}
        </Typography>
        <Button
          onClick={onClose}
          disabled={saving}
        >
          {t('scm.material_seed.k17')}
        </Button>
        <Button
          variant='contained'
          onClick={() => void submit()}
          disabled={saving || checkedCodes.length === 0}
        >
          {saving ? t('scm.material_seed.k18') : t('scm.material_seed.k19')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
