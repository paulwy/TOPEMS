import { useEffect, useMemo, useState } from 'react';
import { List } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { purchaseOrderSchema } from '@/schemas/scm';
import { registerPurchaseOrderItemsHandler } from '@/schemas/scm/purchaseOrder';
import { scmApi } from '@/api/scm';
import type { PurchaseOrder } from '@/api/scm';
import PurchaseOrderItemsDialog from '@/components/scm/PurchaseOrderItemsDialog';
import { useTranslation } from 'react-i18next';
import { useQueryClient } from '@tanstack/react-query';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter(scmApi.purchaseOrders);

/**
 * SCM 采购订单页
 *
 * 此前复用 erp/PurchaseOrderPage（接 /api/erp/purchase-orders 空端点，
 * SCM 65 条真采购单不可见）；改为 schema 驱动，接 scm purchaseOrderApi。
 * T33：补「明细」行操作 —— 订单此前只有表头，明细与来源询价都看不到。
 */
export default function ScmPurchaseOrderPage() {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const [itemsDialog, setItemsDialog] = useState<PurchaseOrder | null>(null);

  // 列表"明细行数"列点击 → 打开同一明细弹窗（与行操作「明细」同一入口）
  useEffect(() => {
    registerPurchaseOrderItemsHandler((row) =>
      setItemsDialog(row as unknown as PurchaseOrder)
    );
    return () => registerPurchaseOrderItemsHandler(null);
  }, []);

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'items',
        label: i18n.t('scm.purchase_order.k56'),
        icon: <List size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => {
          setItemsDialog(row as unknown as PurchaseOrder);
        },
      },
    ],
    []
  );

  return (
    <>
      <CrudPage
        schema={purchaseOrderSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.purchase_order.k7') }]}
      />

      <PurchaseOrderItemsDialog
        open={Boolean(itemsDialog)}
        orderId={String(itemsDialog?.id ?? '')}
        orderNo={String(itemsDialog?.order_number ?? '')}
        orderStatus={itemsDialog?.status}
        onClose={() => setItemsDialog(null)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />
    </>
  );
}
