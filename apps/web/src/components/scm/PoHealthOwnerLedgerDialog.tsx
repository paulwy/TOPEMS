import { useCallback, useEffect, useState } from 'react';
import {
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  IconButton,
  Paper,
  Stack,
  Switch,
  Typography,
} from '@mui/material';
import { Megaphone, RefreshCw, Users } from 'lucide-react';
import { poHealthOwnerLedgerApi } from '@/api/scm/poHealthOwnerLedger';
import PoHealthOwnerPingDialog from '@/components/scm/PoHealthOwnerPingDialog';
import type { OwnerLedger, OwnerRow } from '@/api/scm/poHealthOwnerLedger';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthOwnerLedgerDialogProps {
  open: boolean;
  onClose: () => void;
}

const sevColor = (sev: string): 'error' | 'warning' | 'success' =>
  sev === 'alert' ? 'error' : sev === 'watch' ? 'warning' : 'success';

/**
 * 整改责任人对账（T186）
 *
 * 周报看总量，这一页按人过账：谁压着单、谁过了承诺日、平均几天闭环。
 */
export default function PoHealthOwnerLedgerDialog({
  open,
  onClose,
}: PoHealthOwnerLedgerDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<OwnerLedger | null>(null);
  const [loading, setLoading] = useState(false);
  const [onlyOverdue, setOnlyOverdue] = useState(false);
  const [pingOpen, setPingOpen] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthOwnerLedgerApi.get();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_owner.k3', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (open) void fetchData();
  }, [open, fetchData]);

  const rows = (data?.rows ?? []).filter((r) => (onlyOverdue ? r.overdue > 0 : true));

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Users size={20} />
        {t('scm.po_health_owner.k1')}
        <Box sx={{ flex: 1 }} />
        <FormControlLabel
          control={
            <Switch
              size='small'
              checked={onlyOverdue}
              onChange={(e) => setOnlyOverdue(e.target.checked)}
            />
          }
          label={<Typography variant='caption'>{t('scm.po_health_owner.k6')}</Typography>}
        />
        <IconButton
          size='small'
          onClick={() => void fetchData()}
          disabled={loading}
          aria-label={t('scm.po_health_common.refresh')}
        >
          <RefreshCw size={16} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <>
            {data && (
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ display: 'block', mb: 1 }}
              >
                {data.hint}
              </Typography>
            )}
            <Paper variant='outlined'>
              {rows.map((r: OwnerRow, idx: number) => (
                <Box
                  key={r.ownerKey}
                  sx={{
                    px: 2,
                    py: 1.25,
                    borderTop: idx === 0 ? 'none' : '1px solid',
                    borderColor: 'divider',
                  }}
                >
                  <Stack
                    direction='row'
                    spacing={1.5}
                    sx={{ alignItems: 'center', flexWrap: 'wrap' }}
                  >
                    <Typography
                      variant='body2'
                      sx={{ minWidth: 64 }}
                    >
                      {ownerLabel(r.owner, t('scm.po_health_owner.unassigned_label'))}
                    </Typography>
                    <Chip
                      size='small'
                      color={sevColor(r.severity)}
                      variant='outlined'
                      label={t('scm.po_health_owner.k7', {
                        open: r.open,
                        overdue: r.overdue,
                      })}
                    />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.po_health_owner.k8', {
                        closed: r.closed,
                        days:
                          r.avgCloseDays === null
                            ? t('scm.po_health_owner.k9')
                            : t('scm.po_health_owner.k10', {
                                days: formatNumber(r.avgCloseDays, 1),
                              }),
                      })}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.po_health_owner.k11', { reminded: r.reminded })}
                    </Typography>
                    <Box sx={{ flex: 1 }} />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {r.nextDue
                        ? t('scm.po_health_owner.k12', { date: r.nextDue })
                        : t('scm.po_health_owner.k13')}
                    </Typography>
                  </Stack>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                    sx={{ pl: 8 }}
                  >
                    {r.hint}
                  </Typography>
                </Box>
              ))}
            </Paper>
          </>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_owner.k14')}
        </Typography>
        <Button
          size='small'
          startIcon={<Megaphone size={15} />}
          onClick={() => setPingOpen(true)}
        >
          {t('scm.po_health_ping.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_owner.k5')}</Button>
      </DialogActions>
      <PoHealthOwnerPingDialog
        open={pingOpen}
        onClose={() => setPingOpen(false)}
      />
    </Dialog>
  );
}
