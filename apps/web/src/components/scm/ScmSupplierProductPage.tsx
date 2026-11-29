import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { supplierProductSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import { useTranslation } from 'react-i18next';

const apiAdapter = createCrudPageAdapter(scmApi.supplierProducts);

export default function ScmSupplierProductPage() {
  const { t } = useTranslation('scm');
  return (
    <CrudPage
      schema={supplierProductSchema}
      apiAdapter={apiAdapter}
      breadcrumbs={[{ label: 'SCM' }, { label: t('scm.supplier_product.k0') }]}
    />
  );
}
