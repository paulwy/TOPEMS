import React, { useEffect, useState } from 'react';
import { CheckCircle, List as ListIcon, PackageCheck } from 'lucide-react';
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  List,
  ListItem,
  ListItemText,
  MenuItem,
  Select,
  Stack,
  Typography,
} from '@mui/material';
import { useQueryClient } from '@tanstack/react-query';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';

import { incomingNoticeSchema } from '@/schemas/scm';
import { loadWmsWarehouseOptions } from '@/schemas/dynamicLoaders';
import type { SelectOption } from '@/schemas/dynamicLoaders';
import { scmApi } from '@/api/scm';
import type {
  IncomingNotice,
  CreateIncomingNoticeRequest,
  UpdateIncomingNoticeRequest,
  NoticeClosure,
} from '@/api/scm';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

/**
 * 清洗表单空值：
 * - 下拉 / 文本留空时 FormBuilder 会给 ''，直接提交会让后端 serde 反序列化失败；
 * - total_quantity 留空表示"按所关联采购订单的明细数量合计"，必须不传而不是传 0。
 */
const normalizeNoticePayload = (data: Partial<IncomingNotice>): Record<string, unknown> => {
  const payload: Record<string, unknown> = { ...(data as Record<string, unknown>) };
  for (const key of ['purchase_order_id', 'supplier_id', 'warehouse_id']) {
    if (payload[key] === '' || payload[key] === null) delete payload[key];
  }
  for (const key of ['purchase_order_number', 'supplier_name', 'warehouse_name', 'remarks']) {
    if (payload[key] === '') delete payload[key];
  }
  if (payload.total_quantity === '' || payload.total_quantity === null) {
    delete payload.total_quantity;
  }
  return payload;
};

const apiAdapter: CrudApiAdapter<IncomingNotice> = {
  list: async (params) => {
    const response = await scmApi.incomingInspections.listNotices(params);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_notice_page.k0'));
    }
    // 后端 /incoming-notices 的分页体用的是 notices 键（不是通用 items），
    // 早先这里只读 items，导致"共 N 条但列表空白"
    const page = response.data as unknown as {
      notices?: IncomingNotice[];
      items?: IncomingNotice[];
      total?: number;
    };
    return {
      data: page.notices ?? page.items ?? [],
      total: page.total ?? 0,
    };
  },
  create: async (data) => {
    const response = await scmApi.incomingInspections.createNotice(
      normalizeNoticePayload(data) as unknown as CreateIncomingNoticeRequest
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_notice_page.k1'));
    }
    return response.data;
  },
  update: async (id, data) => {
    const response = await scmApi.incomingInspections.updateNotice(
      id,
      data as unknown as UpdateIncomingNoticeRequest
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_notice_page.k2'));
    }
    return response.data;
  },
  delete: async (id) => {
    const response = await scmApi.incomingInspections.deleteNotice(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_notice_page.k3'));
    }
  },
};

const statusLabel = (status: string) => {
  if (status === 'pending') return i18n.t('scm.scm_incoming_notice_page.k23');
  if (status === 'arrived') return i18n.t('scm.scm_incoming_notice_page.k24');
  return status;
};

const ScmIncomingNoticePage: React.FC = () => {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((s) => s.addNotification);

  const [warehouseTarget, setWarehouseTarget] = useState<IncomingNotice | null>(null);
  const [warehouseOptions, setWarehouseOptions] = useState<SelectOption[]>([]);
  const [pickedWarehouse, setPickedWarehouse] = useState('');
  const [warehouseSaving, setWarehouseSaving] = useState(false);

  const [closureTarget, setClosureTarget] = useState<IncomingNotice | null>(null);
  const [closure, setClosure] = useState<NoticeClosure | null>(null);
  const [closureLoading, setClosureLoading] = useState(false);

  useEffect(() => {
    if (!warehouseTarget) return;
    setPickedWarehouse(warehouseTarget.warehouse_id ?? '');
    void loadWmsWarehouseOptions()
      .then(setWarehouseOptions)
      .catch(() => setWarehouseOptions([]));
  }, [warehouseTarget]);

  useEffect(() => {
    if (!closureTarget) return;
    setClosure(null);
    setClosureLoading(true);
    void scmApi.incomingInspections
      .noticeClosure(closureTarget.id)
      .then((res) => setClosure(res.success ? res.data : null))
      .catch(() => setClosure(null))
      .finally(() => setClosureLoading(false));
  }, [closureTarget]);

  const invalidate = () => {
    void queryClient.invalidateQueries({
      queryKey: [incomingNoticeSchema.entity],
      refetchType: 'active',
    });
  };

  const customRowActions: RowAction[] = [
    {
      key: 'closure',
      label: t('scm.scm_incoming_notice_page.k5'),
      icon: <ListIcon size={16} />,
      show: () => true,
      onClick: (row) => setClosureTarget(row as unknown as IncomingNotice),
    },
    {
      key: 'confirmArrival',
      label: t('scm.scm_incoming_notice_page.k6'),
      icon: <CheckCircle size={16} />,
      color: 'success',
      show: (row) => (row as unknown as IncomingNotice).status === 'pending',
      onClick: async (row) => {
        const notice = row as unknown as IncomingNotice;
        const response = await scmApi.incomingInspections.confirmNoticeArrival(notice.id);
        if (response.success) {
          addNotification({ type: 'success', message: t('scm.scm_incoming_notice_page.k8') });
          invalidate();
        } else {
          addNotification({
            type: 'error',
            message: response.message || t('scm.scm_incoming_notice_page.k9'),
          });
        }
      },
    },
    {
      key: 'assignWarehouse',
      label: t('scm.scm_incoming_notice_page.k7'),
      icon: <PackageCheck size={16} />,
      color: 'primary',
      show: (row) => !(row as unknown as IncomingNotice).warehouse_id,
      onClick: (row) => setWarehouseTarget(row as unknown as IncomingNotice),
    },
  ];

  const handleAssignWarehouse = async () => {
    if (!warehouseTarget || !pickedWarehouse) return;
    setWarehouseSaving(true);
    try {
      const option = warehouseOptions.find((o) => o.value === pickedWarehouse);
      const response = await scmApi.incomingInspections.assignNoticeWarehouse(warehouseTarget.id, {
        warehouseId: pickedWarehouse,
        warehouseName: option?.label,
      });
      if (response.success) {
        addNotification({ type: 'success', message: t('scm.scm_incoming_notice_page.k14') });
        setWarehouseTarget(null);
        invalidate();
      } else {
        addNotification({
          type: 'error',
          message: response.message || t('scm.scm_incoming_notice_page.k15'),
        });
      }
    } finally {
      setWarehouseSaving(false);
    }
  };

  return (
    <>
      <CrudPage
        schema={incomingNoticeSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        // 已到货的通知是收货凭证，不允许再改/删；只有待收货（pending）可操作
        rowActionGuard={(action, row) =>
          action === 'edit' || action === 'delete'
            ? (row as unknown as IncomingNotice).status === 'pending'
            : true
        }
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_incoming_notice_page.k4') }]}
      />

      <Dialog
        open={Boolean(warehouseTarget)}
        onClose={() => setWarehouseTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{t('scm.scm_incoming_notice_page.k10')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {warehouseTarget?.notice_number}
            </Typography>
            <Select
              size='small'
              displayEmpty
              value={pickedWarehouse}
              onChange={(e) => setPickedWarehouse(String(e.target.value))}
            >
              <MenuItem
                value=''
                disabled
              >
                {t('scm.scm_incoming_notice_page.k11')}
              </MenuItem>
              {warehouseOptions.map((option) => (
                <MenuItem
                  key={option.value}
                  value={option.value}
                >
                  {option.label}
                </MenuItem>
              ))}
            </Select>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setWarehouseTarget(null)}>
            {t('scm.scm_incoming_notice_page.k12')}
          </Button>
          <Button
            variant='contained'
            disabled={!pickedWarehouse || warehouseSaving}
            onClick={() => void handleAssignWarehouse()}
          >
            {t('scm.scm_incoming_notice_page.k13')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(closureTarget)}
        onClose={() => setClosureTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {t('scm.scm_incoming_notice_page.k16')} · {closureTarget?.notice_number}
        </DialogTitle>
        <DialogContent>
          {closureLoading && <Typography variant='body2'>…</Typography>}
          {!closureLoading && !closure && (
            <Typography variant='body2'>{t('scm.scm_incoming_notice_page.k15')}</Typography>
          )}
          {closure && (
            <Stack
              spacing={1.5}
              sx={{ pt: 1 }}
            >
              <Box sx={{ display: 'flex', gap: 1, flexWrap: 'wrap' }}>
                <Chip
                  size='small'
                  label={statusLabel(closure.status)}
                />
                <Chip
                  size='small'
                  color={closure.warehouseId ? 'default' : 'warning'}
                  label={closure.warehouseName || t('scm.scm_incoming_notice_page.k22')}
                />
                <Chip
                  size='small'
                  variant='outlined'
                  label={t('scm.scm_incoming_notice_page.k21', {
                    total: closure.inspectionCount,
                    passed: closure.passedCount,
                    inbound: closure.inboundCount,
                  })}
                />
              </Box>
              {closure.inboundNumbers.length > 0 && (
                <Typography variant='body2'>
                  {t('scm.scm_incoming_notice_page.k18')}：{closure.inboundNumbers.join('、')}
                </Typography>
              )}
              <Typography variant='subtitle2'>{t('scm.scm_incoming_notice_page.k19')}</Typography>
              <List
                dense
                disablePadding
              >
                {closure.nextActions.map((action) => (
                  <ListItem
                    key={action}
                    disableGutters
                  >
                    <ListItemText primary={action} />
                  </ListItem>
                ))}
              </List>
            </Stack>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setClosureTarget(null)}>
            {t('scm.scm_incoming_notice_page.k20')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default ScmIncomingNoticePage;
