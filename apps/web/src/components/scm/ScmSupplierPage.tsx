import { useMemo, useState } from 'react';
import { Button, Stack } from '@mui/material';
import {
  Ban,
  BarChart3,
  Boxes,
  FileCheck,
  LogOut,
  Shield,
  ShieldAlert,
  ShieldCheck,
  ClipboardCheck,
  Layers,
} from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { supplierSchema } from '@/schemas/scm';
import { masterDataApi } from '@/api/master-data';
import { SCM_PATHS } from '@/module-configs/scm/config';
import type { ProfileAction } from '@/api/scm/supplierProfile';
import { useTranslation } from 'react-i18next';
import SupplierFreezeDialog from './SupplierFreezeDialog';
import SupplierCertificateDialog from './SupplierCertificateDialog';
import SupplierCertEscalationDialog from './SupplierCertEscalationDialog';
import SupplierExitDialog from './SupplierExitDialog';
import SupplierBlacklistDialog from './SupplierBlacklistDialog';
import SupplierProfile360Dialog from './SupplierProfile360Dialog';
import SupplierConsistencyDialog from './SupplierConsistencyDialog';
import SupplierMaterialSeedDialog from './SupplierMaterialSeedDialog';
import SupplierReadinessDialog from './SupplierReadinessDialog';
import SupplierMdmPushDialog from './SupplierMdmPushDialog';

// 切 MDM 权威源（2026-11-07）：scm.suppliers 不再直连 /api/scm/suppliers，
// 改走 /api/master-data/suppliers。mdm 写入后由后台同步管道自动同步到 scm.suppliers / srm.suppliers。
// mdm list 信封为 { items, total, page, page_size }，默认 itemsField='items' 即可，无需覆盖。
const apiAdapter = createCrudPageAdapter(masterDataApi.suppliers);

export default function ScmSupplierPage() {
  const { t } = useTranslation('scm');
  const navigate = useNavigate();
  const [freezeOpen, setFreezeOpen] = useState(false);
  // T111：画像里点「被拦的下单要有着落」，冻结台账打开后直接落到拦截明细
  const [blockAuditWanted, setBlockAuditWanted] = useState(false);
  // T105：从催办升级过来只台账、按这家筛
  const [freezeBoardOnly, setFreezeBoardOnly] = useState(false);
  const [certOpen, setCertOpen] = useState(false);
  const [certEscalateOpen, setCertEscalateOpen] = useState(false);
  const [exitOpen, setExitOpen] = useState(false);
  const [blacklistOpen, setBlacklistOpen] = useState(false);
  const [profileOpen, setProfileOpen] = useState(false);
  // T125：主档 / 冻结台账 / 资质 / 订单四张表摆在一起对，找互相矛盾的供应商
  const [consistencyOpen, setConsistencyOpen] = useState(false);
  // T129：一家现在到底能不能下单、卡在哪，摆成一张表
  const [readinessOpen, setReadinessOpen] = useState(false);
  // T130：列表读 MDM、建档只写 SCM，缺的那一头得补推过去
  const [mdmPushOpen, setMdmPushOpen] = useState(false);
  // T128：准入建档之后还得挂料，不然对照里选不到这家、照样下不了单
  const [seedTarget, setSeedTarget] = useState<{
    no?: string | null;
    name?: string | null;
  } | null>(null);
  // T99：画像动作直达——带着"这家是谁"进下一个面板，而不是让人自己再搜一遍
  const [profileTarget, setProfileTarget] = useState<{
    no?: string | null;
    name?: string | null;
  } | null>(null);
  const [focusName, setFocusName] = useState<string | null>(null);
  // T101：从 360 明细点某张证照进来，资质台账要直接摊开那张证的续证表单
  const [focusCert, setFocusCert] = useState<{
    no?: string | null;
    name?: string | null;
  } | null>(null);

  const openProfile = (row?: Record<string, unknown>) => {
    if (row) {
      const no = row.supplier_no ?? row.code ?? null;
      setProfileTarget({
        no: no ? String(no) : null,
        name: row.name ? String(row.name) : null,
      });
    } else {
      setProfileTarget(null);
    }
    setProfileOpen(true);
  };

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'profile-360',
        label: t('scm.supplier_profile.k51'),
        icon: <BarChart3 size={16} />,
        onClick: (row) => openProfile(row),
      },
      {
        key: 'material-seed',
        label: t('scm.material_seed.k20'),
        icon: <Boxes size={16} />,
        onClick: (row) => {
          const no = row.supplier_no ?? row.code ?? null;
          setSeedTarget({
            no: no ? String(no) : null,
            name: row.name ? String(row.name) : null,
          });
        },
      },
    ],
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [t]
  );

  // 画像里的建议直接落到对应台账：能就地打开的就带供应商名过去，页面级的才跳路由
  const handleProfileAction = (
    action: ProfileAction,
    supplier: { no?: string | null; name?: string | null } | null
  ) => {
    const name = supplier?.name ?? profileTarget?.name ?? null;
    setProfileOpen(false);
    const withSupplier = (path: string) =>
      name ? `${path}?supplier=${encodeURIComponent(name)}` : path;
    switch (action.target) {
      case 'certificate':
        setFocusName(name);
        setFocusCert(null);
        setCertOpen(true);
        return;
      case 'freeze':
        setFocusName(name);
        setBlockAuditWanted(false);
        setFreezeOpen(true);
        return;
      case 'block_audit':
        setFocusName(name);
        setBlockAuditWanted(true);
        setFreezeOpen(true);
        return;
      case 'blacklist':
        setFocusName(name);
        setBlacklistOpen(true);
        return;
      case 'returns':
        navigate(withSupplier(SCM_PATHS.incomingReturns));
        return;
      case 'evaluation':
        navigate(withSupplier(SCM_PATHS.supplierEvaluation));
        return;
      case 'products':
        navigate(withSupplier(SCM_PATHS.supplierProducts));
        return;
      case 'orders':
        navigate(withSupplier(SCM_PATHS.purchaseOrders));
        return;
      default:
        return;
    }
  };

  // 明细行点击：单号级别的落到那一笔（列表首屏即筛），证照就地开续证
  const handleOpenDoc = (
    kind: 'order' | 'return' | 'cert' | 'cert_request',
    doc: { no?: string | null; name?: string | null },
    supplier?: { no?: string | null; name?: string | null } | null
  ) => {
    if (kind === 'order' && doc.no) {
      setProfileOpen(false);
      navigate(`${SCM_PATHS.purchaseOrders}?keyword=${encodeURIComponent(doc.no)}`);
      return;
    }
    if (kind === 'return') {
      setProfileOpen(false);
      navigate(
        doc.no
          ? `${SCM_PATHS.incomingReturns}?keyword=${encodeURIComponent(doc.no)}`
          : SCM_PATHS.incomingReturns
      );
      return;
    }
    setProfileOpen(false);
    // 360 里选的是哪家，就按哪家去定位这张证，别落到同名证照的别家身上
    setFocusName(supplier?.name ?? profileTarget?.name ?? null);
    if (kind === 'cert_request') {
      // 催办行不等于某张证：落到资质台账按这家的名单看，别错开到续证表单
      setFocusCert(null);
      setCertOpen(true);
      return;
    }
    setFocusCert(doc);
    setCertOpen(true);
  };

  // T90：冻结管控入口。冻结期间新建采购订单会被后端拦下，台账里能先看清在途代价。
  const headerContent = useMemo(
    () => (
      <Stack direction='row' spacing={1}>
        <Button
          size='small'
          variant='outlined'
          startIcon={<ClipboardCheck size={16} />}
          onClick={() => setReadinessOpen(true)}
        >
          {t('scm.readiness.k0')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          startIcon={<Layers size={16} />}
          onClick={() => setMdmPushOpen(true)}
        >
          {t('scm.mdm_push.k19')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          startIcon={<Boxes size={16} />}
          onClick={() => setSeedTarget({ no: null, name: null })}
        >
          {t('scm.material_seed.k20')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          startIcon={<ShieldCheck size={16} />}
          onClick={() => setConsistencyOpen(true)}
        >
          {t('scm.supplier_consistency.k0')}
        </Button>
        <Button
          size='small'
          variant='contained'
          startIcon={<BarChart3 size={16} />}
          onClick={() => openProfile()}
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
          startIcon={<ShieldAlert size={16} />}
          onClick={() => setCertEscalateOpen(true)}
        >
          {t('scm.cert_escalation.k49')}
        </Button>
        <Button
          size='small'
          variant='outlined'
          startIcon={<Shield size={16} />}
          onClick={() => {
            setFreezeBoardOnly(false);
            setFreezeOpen(true);
          }}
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
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [t]
  );

  return (
    <>
      <CrudPage
        schema={supplierSchema}
        apiAdapter={apiAdapter}
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_supplier_page.k0') }]}
        headerContent={headerContent}
        customRowActions={customRowActions}
      />
      {freezeOpen ? (
        <SupplierFreezeDialog
          open={freezeOpen}
          onClose={() => {
            setFreezeOpen(false);
            setFreezeBoardOnly(false);
            setBlockAuditWanted(false);
          }}
          focusName={focusName}
          boardOnly={freezeBoardOnly}
          autoBlockAudit={blockAuditWanted}
        />
      ) : null}
      {consistencyOpen ? (
        <SupplierConsistencyDialog
          open={consistencyOpen}
          onClose={() => setConsistencyOpen(false)}
        />
      ) : null}
      {mdmPushOpen ? (
        <SupplierMdmPushDialog open onClose={() => setMdmPushOpen(false)} />
      ) : null}
      {readinessOpen ? (
        <SupplierReadinessDialog
          open
          onClose={() => setReadinessOpen(false)}
          onSeed={(no, name) => setSeedTarget({ no, name })}
        />
      ) : null}
      {seedTarget ? (
        <SupplierMaterialSeedDialog
          open
          supplierNo={seedTarget.no}
          supplierName={seedTarget.name}
          onClose={() => setSeedTarget(null)}
        />
      ) : null}
      {certOpen ? (
        <SupplierCertificateDialog
          open={certOpen}
          onClose={() => {
            setCertOpen(false);
            setFocusCert(null);
          }}
          focusName={focusName}
          focusCert={focusCert}
        />
      ) : null}
      {certEscalateOpen ? (
        <SupplierCertEscalationDialog
          open={certEscalateOpen}
          onClose={() => setCertEscalateOpen(false)}
          onFroze={(name) => {
            // 升级冻结后在途单还得处置：直接切到冻结台账并筛到这家
            setCertEscalateOpen(false);
            setFocusName(name);
            setFreezeBoardOnly(true);
            setFreezeOpen(true);
          }}
        />
      ) : null}
      {exitOpen ? <SupplierExitDialog open={exitOpen} onClose={() => setExitOpen(false)} /> : null}
      {blacklistOpen ? (
        <SupplierBlacklistDialog
          open={blacklistOpen}
          onClose={() => setBlacklistOpen(false)}
          focusName={focusName}
        />
      ) : null}
      {profileOpen ? (
        <SupplierProfile360Dialog
          open={profileOpen}
          onClose={() => setProfileOpen(false)}
          initialSupplier={profileTarget}
          onAction={handleProfileAction}
          onOpenDoc={handleOpenDoc}
        />
      ) : null}
    </>
  );
}
