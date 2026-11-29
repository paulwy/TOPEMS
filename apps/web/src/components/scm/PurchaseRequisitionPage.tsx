import { useMemo, useState } from 'react';
import { List, ShoppingCart } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { purchaseRequisitionSchema } from '@/schemas/scm';
import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import { scmApi } from '@/api/scm';
import type { PurchaseRequisition } from '@/api/scm';
import PurchaseRequisitionConvertDialog from '@/components/scm/PurchaseRequisitionConvertDialog';
import PurchaseRequisitionItemsDialog from '@/components/scm/PurchaseRequisitionItemsDialog';
import { useTranslation } from 'react-i18next';
import { useQueryClient } from '@tanstack/react-query';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter(scmApi.purchaseRequisitions);

/**
 * SCM 采购申请页
 *
 * T35：补「转采购订单」行操作 —— 后端 convert-to-order 此前只把申请状态改成
 * converted、不落任何订单；现在会真实生成草稿采购订单，页面为已审批的申请提供入口。
 * T36：补「明细」行操作 —— 申请此前只有表头，写不出买什么、买多少；现在可维护明细，
 * 金额随明细自动重算，转单时整套明细复制到订单。
 */
export default function PurchaseRequisitionPage() {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const [convertTarget, setConvertTarget] = useState<PurchaseRequisition | null>(null);
  const [itemsTarget, setItemsTarget] = useState<PurchaseRequisition | null>(null);

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'convert-to-order',
        label: i18n.t('scm.purchase_requisition.k53'),
        icon: <ShoppingCart size={16} />,
        color: 'primary',
        show: (row) => (row as { status?: string }).status === 'approved',
        onClick: (row) => {
          setConvertTarget(row as unknown as PurchaseRequisition);
        },
      },
      {
        key: 'items',
        label: i18n.t('scm.purchase_requisition.k64'),
        icon: <List size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => {
          setItemsTarget(row as unknown as PurchaseRequisition);
        },
      },
    ],
    []
  );

  return (
    <>
      <CrudPage
        schema={purchaseRequisitionSchema as EntitySchema & SchemaExtensions}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.purchase_requisition_page.k0') }]}
      />

      <PurchaseRequisitionConvertDialog
        open={Boolean(convertTarget)}
        requisitionId={String(convertTarget?.id ?? '')}
        requisitionNo={String(convertTarget?.requisition_no ?? '')}
        title={String(convertTarget?.title ?? '')}
        supplierName={convertTarget?.supplier_name}
        totalAmount={convertTarget?.total_amount ?? null}
        onClose={() => setConvertTarget(null)}
        onConverted={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <PurchaseRequisitionItemsDialog
        open={Boolean(itemsTarget)}
        requisitionId={String(itemsTarget?.id ?? '')}
        requisitionNo={String(itemsTarget?.requisition_no ?? '')}
        requisitionStatus={itemsTarget?.status}
        onClose={() => setItemsTarget(null)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />
    </>
  );
}
