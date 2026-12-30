import { designTokens } from '@topems/tokens';
import React from 'react';
import { Box, Stack, Paper } from '@mui/material';
import { Check, XCircle, CalendarCheck, PackageCheck, Ban, Link } from 'lucide-react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { scmApi } from '@/api/scm';
import { formatNumber } from '@/utils/format';
import type { SupplierDeliveryAppointment, DeliveryOverview, DeliveryBoard } from '@/api/scm';
import { deliveryAppointmentSchema } from '@/schemas/scm';
import { useNotificationStore } from '@/store';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { apiLogger } from '@/utils/logger';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import DeliveryReceiveDialog from './DeliveryReceiveDialog';
import DeliveryLinkOrderDialog from './DeliveryLinkOrderDialog';

const apiAdapter = createCrudPageAdapter(scmApi.deliveryAppointments);

const ENTITY_QUERY_KEY = ['deliveryAppointment'];

const StatsCards: React.FC = () => {
  const { t, i18n: i18nInst } = useTranslation('scm');
  // T55：改读 /delivery-appointments/overview —— 与列表同口径（都排除软删）。
  // 原来读 /stats，其 total/by_status 漏了 deleted_at IS NULL，出现
  // 「概览总数 4」但「列表共 2 条」的矛盾。
  const { data: overview } = useQuery<DeliveryOverview | null>({
    queryKey: [...QUERY_KEYS.SCM.DELIVERY_APPOINTMENTS, 'overview'],
    queryFn: async () => {
      const response = await scmApi.deliveryAppointments.overview();
      if (response.success && response.data) {
        return response.data;
      }
      return null;
    },
    staleTime: 60 * 1000,
  });

  // T60：到货看板 —— 今日实际到货、逾期未报到、本月准点率这些
  // overview 里没有（它按「距预约日」分桶，不分「已到货/未到货」）。
  const { data: board } = useQuery<DeliveryBoard | null>({
    queryKey: [...QUERY_KEYS.SCM.DELIVERY_APPOINTMENTS, 'board'],
    queryFn: async () => {
      const response = await scmApi.deliveryReceipt.board();
      return response.success && response.data ? response.data : null;
    },
    staleTime: 60 * 1000,
  });

  if (!overview && !board) return null;

  const cards = [
    {
      label: t('scm.delivery_receipt.k40'),
      value: board?.today_arrivals ?? 0,
      sub: `${i18nInst.t('scm.scm_delivery_appointment_page.pending_approval')} ${
        board?.pending_approval ?? overview?.pending_approval ?? 0
      } · ${i18nInst.t('scm.delivery_receipt.k45')} ${board?.awaiting_arrival ?? 0}`,
      color: 'primary.main',
    },
    {
      label: t('scm.delivery_receipt.k43'),
      value: overview ? overview.schedule.next_7_days + overview.schedule.today : 0,
      sub: `${i18nInst.t('scm.scm_delivery_appointment_page.today')} ${
        overview?.schedule.today ?? 0
      } · ${i18nInst.t('scm.scm_delivery_appointment_page.later')} ${
        overview?.schedule.later ?? 0
      }`,
      color: 'success.700',
    },
    {
      label: t('scm.delivery_receipt.k41'),
      value: board?.overdue ?? overview?.schedule.overdue ?? 0,
      sub: `${i18nInst.t('scm.delivery_receipt.k45')} ${
        board?.awaiting_arrival ?? 0
      } · ${i18nInst.t('scm.scm_delivery_appointment_page.k0')} ${board?.total ?? 0}`,
      color: 'error.main',
    },
    {
      label: t('scm.delivery_receipt.k42'),
      value: `${formatNumber(board?.on_time_rate ?? overview?.on_time_rate, 0)}%`,
      sub: `${i18nInst.t('scm.scm_delivery_appointment_page.completed')} ${
        board?.completed_this_month ?? 0
      } · ${i18nInst.t('scm.scm_delivery_appointment_page.rate_label')} ${
        overview?.completion_rate ?? 0
      }%`,
      color: 'info.main',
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
          <Box sx={{ fontSize: 28, fontWeight: 600, color: c.color }}>{c.value}</Box>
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

const ScmDeliveryAppointmentPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [receiveTarget, setReceiveTarget] = React.useState<string | null>(null);
  const [linkTarget, setLinkTarget] = React.useState<SupplierDeliveryAppointment | null>(null);

  const refreshAll = React.useCallback(() => {
    queryClient.invalidateQueries({
      queryKey: ENTITY_QUERY_KEY,
      exact: false,
      refetchType: 'active',
    });
    queryClient.invalidateQueries({
      queryKey: [...QUERY_KEYS.SCM.DELIVERY_APPOINTMENTS, 'overview'],
      exact: false,
      refetchType: 'active',
    });
    queryClient.invalidateQueries({
      queryKey: [...QUERY_KEYS.SCM.DELIVERY_APPOINTMENTS, 'board'],
      exact: false,
      refetchType: 'active',
    });
  }, [queryClient]);

  const runStatusAction = React.useCallback(
    async (
      action: string,
      appointment: SupplierDeliveryAppointment,
      fn: (id: string) => Promise<unknown>,
      successMessage: string
    ) => {
      try {
        await fn(appointment.id);
        refreshAll();
        addNotification({
          type: 'success',
          title: t('scm.scm_delivery_appointment_page.k3'),
          message: successMessage,
        });
      } catch (err) {
        apiLogger.error(t('scm.scm_delivery_appointment_page.e1'), err);
        addNotification({
          type: 'error',
          title: t('scm.scm_delivery_appointment_page.e2'),
          message:
            err instanceof Error ? err.message : i18n.t('scm.scm_delivery_appointment_page.e2'),
        });
      }
    },
    [refreshAll, addNotification, t]
  );

  const customRowActions = React.useMemo<RowAction[]>(
    () => [
      {
        label: t('scm.scm_delivery_appointment_page.k4'),
        icon: <Check size={14} />,
        color: 'success',
        show: (row) => row.status === 'pending',
        onClick: (row) => {
          const apt = row as unknown as SupplierDeliveryAppointment;
          if (
            window.confirm(
              i18n.t('scm.scm_delivery_appointment_page.e4', { v1: apt.appointment_no })
            )
          ) {
            void runStatusAction(
              t('scm.scm_delivery_appointment_page.k5'),
              apt,
              (id) =>
                scmApi.deliveryAppointments.approve(id, {
                  remarks: t('scm.scm_delivery_appointment_page.k6'),
                }),
              t('scm.scm_delivery_appointment_page.k7')
            );
          }
        },
      },
      {
        label: t('scm.scm_delivery_appointment_page.k8'),
        icon: <XCircle size={14} />,
        color: 'error',
        show: (row) => row.status === 'pending',
        onClick: (row) => {
          const apt = row as unknown as SupplierDeliveryAppointment;
          if (
            window.confirm(
              i18n.t('scm.scm_delivery_appointment_page.e5', { v1: apt.appointment_no })
            )
          ) {
            void runStatusAction(
              t('scm.scm_delivery_appointment_page.k9'),
              apt,
              (id) =>
                scmApi.deliveryAppointments.reject(id, {
                  remarks: t('scm.scm_delivery_appointment_page.k10'),
                }),
              t('scm.scm_delivery_appointment_page.k11')
            );
          }
        },
      },
      {
        // T60：预约还没挂采购订单时，先把它绑到一张已确认的订单上。
        label: t('scm.delivery_receipt.k30'),
        icon: <Link size={14} />,
        color: 'info',
        show: (row) =>
          (row.status === 'pending' || row.status === 'approved') &&
          !(row as unknown as SupplierDeliveryAppointment).purchase_order_no,
        onClick: (row) => {
          setLinkTarget(row as unknown as SupplierDeliveryAppointment);
        },
      },
      {
        label: t('scm.scm_delivery_appointment_page.k12'),
        icon: <CalendarCheck size={14} />,
        color: 'primary',
        show: (row) => row.status === 'approved',
        onClick: (row) => {
          const apt = row as unknown as SupplierDeliveryAppointment;
          if (
            window.confirm(
              i18n.t('scm.scm_delivery_appointment_page.e6', { v1: apt.appointment_no })
            )
          ) {
            void runStatusAction(
              t('scm.scm_delivery_appointment_page.k13'),
              apt,
              (id) =>
                scmApi.deliveryAppointments.confirmArrival(id, {
                  remarks: t('scm.scm_delivery_appointment_page.k14'),
                }),
              t('scm.scm_delivery_appointment_page.k15')
            );
          }
        },
      },
      {
        // T60：到货入库。原来的「完成」只改状态、不生成入库单也不动库存，
        // 走完之后货等于没到，已由这个动作替代。
        label: t('scm.delivery_receipt.k46'),
        icon: <PackageCheck size={14} />,
        color: 'success',
        show: (row) => row.status === 'approved' || row.status === 'arrived',
        onClick: (row) => {
          setReceiveTarget((row as unknown as SupplierDeliveryAppointment).id);
        },
      },
      {
        label: t('scm.scm_delivery_appointment_page.k20'),
        icon: <Ban size={14} />,
        color: 'warning',
        show: (row) => row.status === 'pending' || row.status === 'approved',
        onClick: (row) => {
          const apt = row as unknown as SupplierDeliveryAppointment;
          if (
            window.confirm(
              i18n.t('scm.scm_delivery_appointment_page.e8', { v1: apt.appointment_no })
            )
          ) {
            void runStatusAction(
              t('scm.scm_delivery_appointment_page.k21'),
              apt,
              (id) =>
                scmApi.deliveryAppointments.cancel(id, {
                  reason: t('scm.scm_delivery_appointment_page.k22'),
                }),
              t('scm.scm_delivery_appointment_page.k23')
            );
          }
        },
      },
    ],
    [runStatusAction, t]
  );

  return (
    <>
      <CrudPage
        schema={deliveryAppointmentSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={<StatsCards />}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_delivery_appointment_page.k24') }]}
      />
      <DeliveryReceiveDialog
        open={!!receiveTarget}
        appointmentId={receiveTarget}
        onClose={() => setReceiveTarget(null)}
        onChanged={refreshAll}
      />
      <DeliveryLinkOrderDialog
        open={!!linkTarget}
        appointment={
          linkTarget
            ? {
                id: linkTarget.id,
                appointment_no: linkTarget.appointment_no,
                status: linkTarget.status,
              }
            : null
        }
        onClose={() => setLinkTarget(null)}
        onChanged={refreshAll}
      />
    </>
  );
};

export default ScmDeliveryAppointmentPage;
