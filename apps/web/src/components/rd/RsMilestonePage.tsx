import React from 'react';
import { Alert } from '@mui/material';
import { CrudPage, type CrudApiAdapter } from '@/components/templates/CrudPage';
import { getMilestoneSchema } from '@/schemas/rd';
import { RD_PATHS } from '@/module-configs/rd/config';
import i18n from '@/i18n';

interface Milestone {
  id: string;
  name: string;
  start_date: string;
  end_date: string;
  progress: number;
  related_project: string;
  status: string;
}

const unavailableError = () => new Error(i18n.t('rd.rs_milestone_page.construction_notice'));

const milestoneApiAdapter: CrudApiAdapter<Milestone> = {
  // 全局里程碑列表尚未接入；不能把构建记录映射成里程碑。
  list: async () => ({ data: [], total: 0 }),
  create: async () => {
    throw unavailableError();
  },
  update: async () => {
    throw unavailableError();
  },
  delete: async () => {
    throw unavailableError();
  },
};

const RsMilestonePage: React.FC = () => {
  return (
    <CrudPage
      schema={getMilestoneSchema()}
      apiAdapter={milestoneApiAdapter}
      readOnly
      headerContent={
        <Alert
          severity='info'
          data-testid='rd-milestone-construction-notice'
        >
          {i18n.t('rd.rs_milestone_page.construction_notice')}
        </Alert>
      }
      breadcrumbs={[
        { label: i18n.t('rd.rs_milestone_page.k5'), href: RD_PATHS.root },
        { label: i18n.t('rd.rs_milestone_page.k4') },
      ]}
    />
  );
};

export default RsMilestonePage;
