import React, { useState } from 'react';
import { Box, Tab, Tabs } from '@mui/material';
import i18n from '@/i18n';

import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { dictCenterApi } from '@/api/ehs/dictCenter';
import type { EhsDictItem, EhsDictKind } from '@/api/ehs/dictCenter';
import {
  monitorTypeDictSchema,
  planCategoryDictSchema,
  regulationCategoryDictSchema,
} from '@/schemas/ehs/dictItems';
import { PageContainer } from '@/components/common';

/**
 * EHS 数据字典维护页。
 *
 * 监测类型 / 法规分类 / 预案分类三张字典各自一页签，统一走
 * `/api/ehs/dicts/{kind}`；在这里新增一条，业务页面的下拉立即可选，
 * 不需要改前端代码发版。
 */
function buildAdapter(kind: EhsDictKind) {
  return createCrudPageAdapter<EhsDictItem>({
    list: () => dictCenterApi.list(kind),
    create: (data) => dictCenterApi.create(kind, data),
    update: (id, data) => dictCenterApi.update(kind, id, data),
    delete: (id) => dictCenterApi.remove(kind, id),
  });
}

const monitorAdapter = buildAdapter('monitor-types');
const regulationAdapter = buildAdapter('regulation-categories');
const planAdapter = buildAdapter('plan-categories');

type DictTab = 'monitor' | 'regulation' | 'plan';

const TABS: { key: DictTab; label: string; schema: typeof monitorTypeDictSchema }[] = [
  {
    key: 'monitor',
    label: i18n.t('ehs.dict_page.k2'),
    schema: monitorTypeDictSchema,
  },
  {
    key: 'regulation',
    label: i18n.t('ehs.dict_page.k3'),
    schema: regulationCategoryDictSchema,
  },
  {
    key: 'plan',
    label: i18n.t('ehs.dict_page.k4'),
    schema: planCategoryDictSchema,
  },
];

const ADAPTERS = {
  monitor: monitorAdapter,
  regulation: regulationAdapter,
  plan: planAdapter,
} as const;

export default function EhsDictPage() {
  const [tab, setTab] = useState<DictTab>('monitor');
  const active = TABS.find((t) => t.key === tab) || TABS[0];

  return (
    <PageContainer
      title={i18n.t('ehs.dict_page.k0')}
      description={i18n.t('ehs.dict_page.k1')}
    >
      <Box sx={{ mb: 2 }}>
        <Tabs
          value={tab}
          onChange={(_e, v: DictTab) => setTab(v)}
          variant='scrollable'
        >
          {TABS.map((t) => (
            <Tab
              key={t.key}
              value={t.key}
              label={t.label}
            />
          ))}
        </Tabs>
      </Box>
      <CrudPage
        key={active.key}
        schema={active.schema}
        apiAdapter={ADAPTERS[active.key]}
        breadcrumbs={[
          { label: 'EHS' },
          { label: i18n.t('ehs.dict_page.k0') },
          { label: active.label },
        ]}
      />
    </PageContainer>
  );
}
