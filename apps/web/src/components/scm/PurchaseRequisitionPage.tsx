import { useMemo, useState } from 'react';
import { ShoppingCart } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { purchaseRequisitionSchema } from '@/schemas/scm';
import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import { scmApi } from '@/api/scm';
import type { PurchaseRequisition } from '@/api/scm';
import PurchaseRequisitionConvertDialog from '@/components/scm/PurchaseRequisitionConvertDialog';
import { useTranslation } from 'react-i18next';
import { useQueryClient } from '@tanstack/react-query';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter(scmApi.purchaseRequisitions);

/**
 * SCM 采购申请页
 *
 * T35：补「转采购订单」行操作 —— 后端 convert-to-order 此前只把申请状态改成
 * converted、不落任何订单；现在会真实生成草稿采购订单，页面为已审批的申请提供入口。
 */
export default function PurchaseRequisitionPage() {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const [convertTarget, setConvertTarget] = useState<PurchaseRequisition | null>(null);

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
    </>
  );
}
