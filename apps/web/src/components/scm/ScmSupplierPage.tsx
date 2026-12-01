import { useMemo, useState } from 'react';
import { Button, Stack } from '@mui/material';
import { Ban, BarChart3, FileCheck, LogOut, Shield } from 'lucide-react';
import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { supplierSchema } from '@/schemas/scm';
import { masterDataApi } from '@/api/master-data';
import { useTranslation } from 'react-i18next';
import SupplierFreezeDialog from './SupplierFreezeDialog';
import SupplierCertificateDialog from './SupplierCertificateDialog';
import SupplierExitDialog from './SupplierExitDialog';
import SupplierBlacklistDialog from './SupplierBlacklistDialog';
import SupplierProfile360Dialog from './SupplierProfile360Dialog';

// 切 MDM 权威源（2026-11-07）：scm.suppliers 不再直连 /api/scm/suppliers，
// 改走 /api/master-data/suppliers。mdm 写入后由后台同步管道自动同步到 scm.suppliers / srm.suppliers。
// mdm list 信封为 { items, total, page, page_size }，默认 itemsField='items' 即可，无需覆盖。
const apiAdapter = createCrudPageAdapter(masterDataApi.suppliers);

export default function ScmSupplierPage() {
  const { t } = useTranslation('scm');
  const [freezeOpen, setFreezeOpen] = useState(false);
  const [certOpen, setCertOpen] = useState(false);
  const [exitOpen, setExitOpen] = useState(false);
  const [blacklistOpen, setBlacklistOpen] = useState(false);
  const [profileOpen, setProfileOpen] = useState(false);

  // T90：冻结管控入口。冻结期间新建采购订单会被后端拦下，台账里能先看清在途代价。
  const headerContent = useMemo(
    () => (
      <Stack direction='row' spacing={1}>
        <Button
          size='small'
          variant='contained'
          startIcon={<BarChart3 size={16} />}
          onClick={() => setProfileOpen(true)}
        >
          {t('scm.supplier_profile.k0')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          startIcon={<FileCheck size={16} />}
          onClick={() => setCertOpen(true)}
        >
          {t('scm.supplier_certificate.k0')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          startIcon={<Shield size={16} />}
          onClick={() => setFreezeOpen(true)}
        >
          {t('scm.supplier_freeze.k0')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          startIcon={<LogOut size={16} />}
          onClick={() => setExitOpen(true)}
        >
          {t('scm.supplier_exit.k0')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          color='error'
          startIcon={<Ban size={16} />}
          onClick={() => setBlacklistOpen(true)}
        >
          {t('scm.supplier_blacklist.k0')}
        </Button>
      </Stack>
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
      {certOpen ? (
        <SupplierCertificateDialog open={certOpen} onClose={() => setCertOpen(false)} />
      ) : null}
      {exitOpen ? <SupplierExitDialog open={exitOpen} onClose={() => setExitOpen(false)} /> : null}
      {blacklistOpen ? (
        <SupplierBlacklistDialog open={blacklistOpen} onClose={() => setBlacklistOpen(false)} />
      ) : null}
      {profileOpen ? (
        <SupplierProfile360Dialog open={profileOpen} onClose={() => setProfileOpen(false)} />
      ) : null}
    </>
  );
}
