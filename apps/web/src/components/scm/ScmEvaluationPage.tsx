import { useState } from 'react';
import { Button, Stack } from '@mui/material';
import { Truck } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { evaluationSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import { useTranslation } from 'react-i18next';
import SupplierDeliveryDialog from '@/components/scm/SupplierDeliveryDialog';

const apiAdapter = createCrudPageAdapter(scmApi.evaluations);

export default function ScmEvaluationPage() {
  const { t } = useTranslation('scm');
  const [deliveryOpen, setDeliveryOpen] = useState(false);
  return (
    <>
      <CrudPage
        schema={evaluationSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_evaluation_page.k0') }]}
        headerContent={
          <Stack direction='row' sx={{ justifyContent: 'flex-end', mb: 1 }}>
            <Button
              size='small'
              variant='outlined'
              startIcon={<Truck size={16} />}
              onClick={() => setDeliveryOpen(true)}
            >
              {t('scm.supplier_delivery.k39')}
            </Button>
          </Stack>
        }
      />
      {deliveryOpen ? (
        <SupplierDeliveryDialog open={deliveryOpen} onClose={() => setDeliveryOpen(false)} />
      ) : null}
    </>
  );
}
