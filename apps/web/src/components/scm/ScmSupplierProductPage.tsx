import { useState } from 'react';
import { Button, Stack } from '@mui/material';
import { Scale } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { supplierProductSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import QuotaAllocationDialog from './QuotaAllocationDialog';

const apiAdapter = createCrudPageAdapter(scmApi.supplierProducts);

/**
 * 供应商物料。
 *
 * 这页原本只是"供应商能供哪些料"的字典，`quota_percentage` 存着却不参与任何动作（T82）。
 * 顶部「按配额分单」把它变成可执行的动作：按配额比例拆需求数量，
 * 一次给每家供应商生成一张草稿采购订单。
 */
export default function ScmSupplierProductPage() {
  const { t } = useTranslation('scm');
  const [allocationOpen, setAllocationOpen] = useState(false);

  return (
    <>
      <CrudPage
        schema={supplierProductSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.supplier_product.k0') }]}
        headerContent={
          <Stack direction='row' sx={{ justifyContent: 'flex-end', width: '100%' }}>
            <Button
              size='small'
              variant='outlined'
              startIcon={<Scale size={14} />}
              onClick={() => setAllocationOpen(true)}
            >
              {t('scm.quota_allocation.k0')}
            </Button>
          </Stack>
        }
      />
      <QuotaAllocationDialog
        open={allocationOpen}
        onClose={() => setAllocationOpen(false)}
      />
    </>
  );
}
