import { useMemo, useState } from 'react';
import { Button } from '@mui/material';
import { Shield } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { supplierSchema } from '@/schemas/scm';
import { masterDataApi } from '@/api/master-data';
import { useTranslation } from 'react-i18next';
import SupplierFreezeDialog from './SupplierFreezeDialog';

// 切 MDM 权威源（2026-11-07）：scm.suppliers 不再直连 /api/scm/suppliers，
// 改走 /api/master-data/suppliers。mdm 写入后由后台同步管道自动同步到 scm.suppliers / srm.suppliers。
// mdm list 信封为 { items, total, page, page_size }，默认 itemsField='items' 即可，无需覆盖。
const apiAdapter = createCrudPageAdapter(masterDataApi.suppliers);

export default function ScmSupplierPage() {
  const { t } = useTranslation('scm');
  const [freezeOpen, setFreezeOpen] = useState(false);

  // T90：冻结管控入口。冻结期间新建采购订单会被后端拦下，台账里能先看清在途代价。
  const headerContent = useMemo(
    () => (
      <Button
        size='small'
        variant='outlined'
        startIcon={<Shield size={16} />}
        onClick={() => setFreezeOpen(true)}
      >
        {t('scm.supplier_freeze.k0')}
      </Button>
    ),
    [t]
  );

  return (
    <>
      <CrudPage
        schema={supplierSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_supplier_page.k0') }]}
        headerContent={headerContent}
      />
      {freezeOpen ? (
        <SupplierFreezeDialog open={freezeOpen} onClose={() => setFreezeOpen(false)} />
      ) : null}
    </>
  );
}
