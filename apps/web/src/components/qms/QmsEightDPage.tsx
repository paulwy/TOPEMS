/**
 * 8D 问题解决页面 — Schema 驱动版 PoC
 *
 * 使用 CrudPage + WizardBuilder + SubTableBuilder + TreeBuilder 实现：
 * - 列表页：CrudPage 自动生成（支持搜索、筛选、分页）
 * - 创建/编辑：8 步向导（D1→D8）
 *   - D1 团队成员：SubTableBuilder 子表
 *   - D4 根因分析：TreeBuilder 自定义渲染（RootCauseStepContent）
 *   - D3/D5：SubTableBuilder 子表
 * - 详情：FormBuilder view 模式
 *
 * 参考：apps/web/src/pages/finance/FinanceVoucherPage/index.tsx
 */

import React from 'react';
import { useQuery } from '@tanstack/react-query';
import { Box, Typography, Card, CardContent, Button, Paper } from '@mui/material';
import { FileText, CheckCircle, AlertCircle, Clock, Plus, Trash2 } from 'lucide-react';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import { TreeBuilder, type TreeNode } from '@/components/templates/TreeBuilder';
import { eightDSchema, injectRootCauseRenderer } from '@/schemas/qms/eightD';
import { eightDApi } from '@/api/qms';
import type { EntitySchema } from '@/schema-dsl';
import type {
  SchemaExtensions,
  WizardStepRenderProps,
  TreeConfig,
} from '@/schema-dsl/schemaExtensions';
import type { CreateEightDReportRequest } from '@/api/qms/types';
import { buildEightDSection } from '@/lib/eightDSections';
import i18n from '@/i18n';
import type { SchemaField } from '@/schema-dsl/types';

import { QUERY_KEYS } from '@/lib/reactQuery';

// ============ 统计卡片 ============

interface EightDStatsData {
  total: number;
  open: number;
  inProgress: number;
  completed: number;
  closed: number;
}

function EightDStats() {
  const { data: stats, isPending } = useQuery<EightDStatsData>({
    queryKey: QUERY_KEYS.AD_HOC.QMS_EIGHTD_STATS_BASE,
    queryFn: async () => {
      const response = await eightDApi.listEightDReports();
      if (!response.success) throw new Error(i18n.t('pages.qms_eight_d_page.8d_0'));
      const reports = response.data || [];
      return {
        total: reports.length,
        open: reports.filter(
          (r) => r.status === 'open' || r.status === i18n.t('pages.qms_eight_d_page.k1')
        ).length,
        inProgress: reports.filter(
          (r) => r.status === 'in_progress' || r.status === i18n.t('pages.qms_eight_d_page.k2')
        ).length,
        completed: reports.filter(
          (r) => r.status === 'completed' || r.status === i18n.t('pages.qms_eight_d_page.k3')
        ).length,
        closed: reports.filter(
          (r) => r.status === 'closed' || r.status === i18n.t('pages.qms_eight_d_page.k4')
        ).length,
      };
    },
    staleTime: 5 * 60 * 1000,
  });

  const cards = [
    {
      label: i18n.t('pages.qms_eight_d_page.k5'),
      value: stats?.total ?? 0,
      icon: FileText,
      color: 'primary.main',
    },
    {
      label: i18n.t('pages.qms_eight_d_page.k6'),
      value: stats?.open ?? 0,
      icon: AlertCircle,
      color: 'error.main',
    },
    {
      label: i18n.t('pages.qms_eight_d_page.k7'),
      value: stats?.inProgress ?? 0,
      icon: Clock,
      color: 'warning.700',
    },
    {
      label: i18n.t('pages.qms_eight_d_page.k8'),
      value: stats?.completed ?? 0,
      icon: CheckCircle,
      color: 'success.700',
    },
  ];

  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
      }}
    >
      {cards.map((card) => (
        <Card
          key={card.label}
          variant='outlined'
        >
          <CardContent sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <Box sx={{ color: card.color }}>
              <card.icon size={24} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {card.label}
              </Typography>
              <Typography variant='h6'>{isPending ? '...' : card.value}</Typography>
            </Box>
          </CardContent>
        </Card>
      ))}
    </Box>
  );
}

// ============ D4 根因分析自定义渲染 ============

const rootCausesFields: SchemaField[] = [
  { name: 'cause', label: i18n.t('pages.qms_eight_d_page.k9'), type: 'text' },
  { name: 'category', label: i18n.t('pages.qms_eight_d_page.k10'), type: 'select' },
  { name: 'level', label: i18n.t('pages.qms_eight_d_page.k11'), type: 'select' },
  { name: 'is_root', label: i18n.t('pages.qms_eight_d_page.k12'), type: 'switch' },
  { name: 'analysis_method', label: i18n.t('pages.qms_eight_d_page.k13'), type: 'select' },
];

const rootCauseTreeConfig: TreeConfig = {
  keyField: 'id',
  labelField: 'label',
  childrenField: 'children',
  expandable: true,
  defaultExpandAll: true,
  showLine: true,
};

const RootCauseStepContent: React.FC<WizardStepRenderProps> = ({
  values,
  onChange,
  mode,
  disabled,
}) => {
  const nodes = (values.root_cause_tree as TreeNode[]) || [];

  const handleAddRoot = () => {
    const newNode: TreeNode = {
      id: `cause-${Date.now()}`,
      label: i18n.t('pages.qms_eight_d_page.k14'),
      children: [],
      data: { cause: '', category: 'man', level: 1, is_root: false, analysis_method: '5why' },
    };
    onChange('root_cause_tree', [...nodes, newNode]);
  };

  return (
    <Box>
      <Typography
        variant='body2'
        color='text.secondary'
        sx={{ mb: 2 }}
      >
        {i18n.t('pages.qms_eight_d_page.k0')}
      </Typography>
      <TreeBuilder
        config={rootCauseTreeConfig}
        data={nodes}
        fields={rootCausesFields}
        mode={mode === 'view' ? 'view' : 'edit'}
        loading={false}
        onChange={(tree) => onChange('root_cause_tree', tree)}
        onNodeAdd={async () => {}}
        onNodeUpdate={async () => {}}
        onNodeDelete={async () => {}}
      />
      <Box sx={{ mt: 2, display: 'flex', gap: 1 }}>
        <Button
          size='small'
          variant='outlined'
          startIcon={<Plus size={14} />}
          onClick={handleAddRoot}
          disabled={disabled}
        >
          {i18n.t('pages.qms_eight_d_page.k15')}
        </Button>
        <Button
          size='small'
          variant='text'
          onClick={() => onChange('root_cause_tree', [])}
          disabled={disabled || nodes.length === 0}
          color='error'
          startIcon={<Trash2 size={14} />}
        >
          {i18n.t('pages.qms_eight_d_page.k16')}
        </Button>
      </Box>
      {!disabled && nodes.length === 0 && (
        <Paper
          variant='outlined'
          sx={{
            p: 4,
            mt: 2,
            textAlign: 'center',
            color: 'text.secondary',
          }}
        >
          <Typography variant='body2'>
            {i18n.t('qms.eight_d_page.no_root_cause_data', {
              action: i18n.t('pages.qms_eight_d_page.k15'),
            })}
          </Typography>
        </Paper>
      )}
    </Box>
  );
};

// 注入 D4 自定义渲染
injectRootCauseRenderer((props) => <RootCauseStepContent {...props} />);

// ============ API 适配器（为 CrudPage 包装 eightDApi）============

const eightDAdapter: CrudApiAdapter = {
  list: async (params) => {
    const response = await eightDApi.listEightDReports();
    if (!response.success)
      throw new Error(response.message || i18n.t('pages.qms_eight_d_page.8d_16'));
    const items = response.data || [];

    const search = params?.search as string | undefined;
    let filtered = items;
    if (search) {
      const lower = search.toLowerCase();
      filtered = items.filter(
        (r) =>
          r.title?.toLowerCase().includes(lower) ||
          r.reportNo?.toLowerCase().includes(lower) ||
          r.productName?.toLowerCase().includes(lower)
      );
    }

    const filterParams = params as Record<string, string | undefined>;
    if (filterParams.status && filterParams.status !== 'all') {
      filtered = filtered.filter((r) => r.status === filterParams.status);
    }
    if (filterParams.severity && filterParams.severity !== 'all') {
      filtered = filtered.filter((r) => r.severity === filterParams.severity);
    }

    const page = Number(params?.page) || 1;
    const pageSize = Number(params?.pageSize) || 10;
    const total = filtered.length;
    const start = (page - 1) * pageSize;
    const paged = filtered.slice(start, start + pageSize);

    return { data: paged as unknown as Record<string, unknown>[], total };
  },

  create: async (data) => {
    const v = data as Record<string, unknown>;
    const str = (x: unknown) => (x == null ? '' : String(x).trim());
    const effective = v.d6_is_effective === true || v.d6_is_effective === 'true';

    // 1) 建基础记录（后端 CreateEightDRequest 只收基础字段，初始状态 initiated）
    const created = await eightDApi.createEightDReport({
      reportNo: '',
      title: str(v.title),
      severity: str(v.severity) || 'medium',
      problemDescription: str(v.problem_description),
      assignee: str(v.assignee) || undefined,
      dueDate: str(v.due_date) || undefined,
    } as CreateEightDReportRequest);
    if (!created.success)
      throw new Error(created.message || i18n.t('pages.qms_eight_d_page.8d_17'));
    const rec = created.data;
    if (!rec?.id) throw new Error(i18n.t('pages.qms_eight_d_page.8d_17'));
    const id = rec.id;

    // 2) 逐段落库：内容写进对应列，同时推进状态机
    //    initiated → in_progress → containment → root_cause → permanent_action → verified
    const steps: Array<[string, () => Promise<{ success?: boolean; message?: string }>]> = [
      [
        i18n.t('pages.qms_eight_d_page.step_d1'),
        () =>
          eightDApi.updateD1Team(id, {
            content: buildEightDSection(v.team_members, v.team_leader),
          }),
      ],
      [
        i18n.t('pages.qms_eight_d_page.step_d3'),
        () =>
          eightDApi.submitD3Containment(id, {
            content: buildEightDSection(v.containment_actions, v.d3_effectiveness_check),
          }),
      ],
      [
        i18n.t('pages.qms_eight_d_page.step_d4'),
        () =>
          eightDApi.submitD4RootCause(id, {
            content: buildEightDSection(v.root_causes, undefined, {
              tree: v.root_cause_tree ?? null,
            }),
          }),
      ],
      [
        i18n.t('pages.qms_eight_d_page.step_d5'),
        () =>
          eightDApi.submitD5PermanentAction(id, {
            content: buildEightDSection(v.permanent_actions, v.d5_validation_standard),
          }),
      ],
      [
        i18n.t('pages.qms_eight_d_page.step_d6'),
        () =>
          eightDApi.verifyD6Effectiveness(id, {
            content: buildEightDSection([], v.d6_verification_result, {
              data_comparison: str(v.d6_data_comparison),
              is_effective: effective,
            }),
            isEffective: effective,
          }),
      ],
      [
        i18n.t('pages.qms_eight_d_page.step_d7'),
        () =>
          eightDApi.submitD7Preventive(id, {
            content: buildEightDSection([], v.d7_preventive_action, {
              docs: str(v.d7_updated_documents),
              target_date: str(v.d7_target_date),
            }),
          }),
      ],
    ];
    for (const [label, run] of steps) {
      const res = await run();
      if (!res.success)
        throw new Error(
          i18n
            .t('pages.qms_eight_d_page.step_failed', {
              step: label,
              message: res.message ?? '',
            })
            .trim()
        );
    }

    // 3) 只有填了 D8 关闭信息才真正关闭，否则保留在已验证状态等待后续关闭
    const hasCloseInfo = [v.d8_approver, v.d8_sign_off_date, v.d8_closure_summary].some(
      (x) => str(x) !== ''
    );
    if (hasCloseInfo) {
      const closed = await eightDApi.closeEightDReport(id, {
        content: buildEightDSection([], undefined, {
          approver: str(v.d8_approver),
          sign_off_date: str(v.d8_sign_off_date),
          summary: str(v.d8_closure_summary),
        }),
      });
      if (!closed.success)
        throw new Error(
          i18n.t('pages.qms_eight_d_page.d8_close_failed', { message: closed.message ?? '' }).trim()
        );
    }

    return { ...rec, id } as unknown as Record<string, unknown>;
  },

  update: async (id, data) => {
    const v = data as Record<string, unknown>;
    const str = (x: unknown) => (x == null ? '' : String(x).trim());
    const section = (rows: unknown, note?: unknown, extra?: Record<string, unknown>) =>
      Array.isArray(rows) ? buildEightDSection(rows, note, extra) : undefined;

    // 编辑保存只改内容，不推进状态（状态流转走各阶段提交）
    const payload = {
      title: str(v.title) || undefined,
      severity: str(v.severity) || undefined,
      problemDescription: str(v.problem_description) || undefined,
      d1Leader: str(v.team_leader) || undefined,
      d1Team: section(v.team_members, v.team_leader),
      d3ContainmentAction: section(v.containment_actions, v.d3_effectiveness_check),
      d4RootCause: section(v.root_causes, undefined, { tree: v.root_cause_tree ?? null }),
      d5PermanentAction: section(v.permanent_actions, v.d5_validation_standard),
      d6VerificationResult: buildEightDSection([], v.d6_verification_result, {
        data_comparison: str(v.d6_data_comparison),
        is_effective: v.d6_is_effective === true || v.d6_is_effective === 'true',
      }),
      d7PreventiveAction: buildEightDSection([], v.d7_preventive_action, {
        docs: str(v.d7_updated_documents),
        target_date: str(v.d7_target_date),
      }),
      d8Congratulations: buildEightDSection([], undefined, {
        approver: str(v.d8_approver),
        sign_off_date: str(v.d8_sign_off_date),
        summary: str(v.d8_closure_summary),
      }),
    };
    const response = await eightDApi.updateEightDReport(
      id,
      payload as Parameters<typeof eightDApi.updateEightDReport>[1]
    );
    if (!response.success)
      throw new Error(response.message || i18n.t('pages.qms_eight_d_page.8d_18'));
    return (response.data ?? {}) as Record<string, unknown>;
  },

  delete: async (id) => {
    const response = await eightDApi.deleteEightDReport(id);
    if (!response.success)
      throw new Error(response.message || i18n.t('pages.qms_eight_d_page.8d_19'));
  },
};

// ============ 页面组件 ============

export default function QmsEightDPage() {
  const schema = eightDSchema as EntitySchema & SchemaExtensions;

  return (
    <CrudPage
      schema={schema}
      apiAdapter={eightDAdapter}
      breadcrumbs={[
        { label: i18n.t('pages.qms_eight_d_page.k20') },
        { label: i18n.t('pages.qms_eight_d_page.8d_5') },
      ]}
      headerContent={<EightDStats />}
      idField='id'
    />
  );
}
