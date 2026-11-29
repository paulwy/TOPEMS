import React, { useCallback, useEffect, useMemo, useState } from 'react';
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
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { Trash2 } from 'lucide-react';
import { scmApi } from '@/api/scm';
import type { InquirySupplier, Supplier } from '@/api/scm/types';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

interface InquirySuppliersDialogProps {
  open: boolean;
  inquiryId: string;
  inquiryNo: string;
  /** draft 才允许增删，其它状态只读展示 */
  editable: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

interface SupplierOption {
  id: string;
  label: string;
}

const STATUS_COLOR: Record<string, 'default' | 'success' | 'warning'> = {
  invited: 'default',
  quoted: 'success',
  declined: 'warning',
};

/**
 * 询价单受邀供应商维护弹窗。
 *
 * 后端：svc/scm/src/modules/inquiry_supplier.rs
 *   GET/POST /inquiries/{id}/suppliers、DELETE /inquiries/{id}/suppliers/{linkId}
 * 只有草稿询价可改名单；已发布后弹窗退化为只读清单（含「是否已报价」）。
 */
const InquirySuppliersDialog: React.FC<InquirySuppliersDialogProps> = ({
  open,
  inquiryId,
  inquiryNo,
  editable,
  onClose,
  onChanged,
}) => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [invited, setInvited] = useState<InquirySupplier[]>([]);
  const [suppliers, setSuppliers] = useState<SupplierOption[]>([]);
  const [selected, setSelected] = useState<SupplierOption[]>([]);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const invitedIds = useMemo(() => new Set(invited.map((row) => row.supplierId)), [invited]);

  const candidates = useMemo(
    () => suppliers.filter((option) => !invitedIds.has(option.id)),
    [suppliers, invitedIds]
  );

  const load = useCallback(async () => {
    if (!inquiryId) return;
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.purchaseInquiries.listSuppliers(inquiryId);
      if (res.success && res.data) {
        setInvited(res.data.items ?? []);
      } else {
        setError(res.message || i18n.t('scm.purchase_inquiry.s6'));
      }
    } catch (err) {
      setError((err as { message?: string })?.message || i18n.t('scm.purchase_inquiry.s6'));
    } finally {
      setLoading(false);
    }
  }, [inquiryId]);

  const loadSuppliers = useCallback(async () => {
    try {
      const res = await scmApi.suppliers.list({ page: 1, page_size: 500 });
      const rows = (res.data?.items ?? []) as Supplier[];
      setSuppliers(
        rows.map((s) => ({
          id: String(s.id),
          label: s.short_name ? `${s.name}（${s.short_name}）` : String(s.name),
        }))
      );
    } catch {
      // 供应商候选加载失败不阻断「查看已邀请名单」
      setSuppliers([]);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setSelected([]);
    void load();
    void loadSuppliers();
  }, [open, load, loadSuppliers]);

  const handleInvite = async () => {
    if (selected.length === 0) return;
    setSaving(true);
    try {
      const res = await scmApi.purchaseInquiries.inviteSuppliers(inquiryId, {
        supplierIds: selected.map((s) => s.id),
      });
      if (res.success) {
        addNotification({
          title: i18n.t('scm.purchase_inquiry.s1'),
          message: i18n.t('scm.purchase_inquiry.s1'),
          type: 'success',
        });
        setSelected([]);
        await load();
        onChanged?.();
      } else {
        addNotification({
          title: i18n.t('scm.purchase_inquiry.s2'),
          message: res.message || i18n.t('scm.purchase_inquiry.s2'),
          type: 'error',
        });
      }
    } catch (err) {
      addNotification({
        title: i18n.t('scm.purchase_inquiry.s2'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_inquiry.s2'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const handleRemove = async (row: InquirySupplier) => {
    setSaving(true);
    try {
      const res = await scmApi.purchaseInquiries.removeSupplier(inquiryId, row.id);
      if (res.success) {
        addNotification({
          title: i18n.t('scm.purchase_inquiry.s3'),
          message: i18n.t('scm.purchase_inquiry.s3'),
          type: 'success',
        });
        await load();
        onChanged?.();
      } else {
        addNotification({
          title: i18n.t('scm.purchase_inquiry.s4'),
          message: res.message || i18n.t('scm.purchase_inquiry.s4'),
          type: 'error',
        });
      }
    } catch (err) {
      addNotification({
        title: i18n.t('scm.purchase_inquiry.s4'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_inquiry.s4'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle>
        {i18n.t('scm.purchase_inquiry.s0')} · {inquiryNo}
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          spacing={2}
          sx={{ pt: 1 }}
        >
          {error && <Alert severity='error'>{error}</Alert>}
          {!editable && <Alert severity='info'>{i18n.t('scm.purchase_inquiry.s7')}</Alert>}

          {editable && (
            <Box
              sx={{
                display: 'flex',
                flexDirection: { xs: 'column', sm: 'row' },
                alignItems: { xs: 'stretch', sm: 'flex-start' },
                gap: 1,
              }}
            >
              <Autocomplete
                multiple
                size='small'
                options={candidates}
                value={selected}
                onChange={(_, value) => setSelected(value)}
                getOptionLabel={(option) => option.label}
                isOptionEqualToValue={(a, b) => a.id === b.id}
                sx={{ flex: 1, minWidth: 0 }}
                renderInput={(params) => (
                  <TextField
                    {...params}
                    label={i18n.t('scm.purchase_inquiry.s8')}
                  />
                )}
              />
              <Button
                variant='contained'
                onClick={() => void handleInvite()}
                disabled={selected.length === 0 || saving}
              >
                {i18n.t('scm.purchase_inquiry.s9')}
              </Button>
            </Box>
          )}

          {loading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 3 }}>
              <CircularProgress size={24} />
            </Box>
          ) : invited.length === 0 ? (
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t('scm.purchase_inquiry.s5')}
            </Typography>
          ) : (
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              {invited.map((row) => (
                <Box
                  key={row.id}
                  sx={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 1,
                  }}
                >
                  <Box sx={{ minWidth: 0 }}>
                    <Typography
                      variant='body2'
                      noWrap
                    >
                      {row.supplierCode
                        ? `${row.supplierName}（${row.supplierCode}）`
                        : row.supplierName}
                    </Typography>
                  </Box>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                    <Chip
                      size='small'
                      color={STATUS_COLOR[row.status] ?? 'default'}
                      label={i18n.t(`scm.purchase_inquiry.st_${row.status}`, {
                        defaultValue: row.status,
                      })}
                    />
                    {editable && (
                      <Button
                        size='small'
                        color='error'
                        startIcon={<Trash2 size={14} />}
                        disabled={saving}
                        onClick={() => void handleRemove(row)}
                      >
                        {i18n.t('scm.purchase_inquiry.s10')}
                      </Button>
                    )}
                  </Box>
                </Box>
              ))}
            </Box>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t('common.close')}</Button>
      </DialogActions>
    </Dialog>
  );
};

export default InquirySuppliersDialog;
