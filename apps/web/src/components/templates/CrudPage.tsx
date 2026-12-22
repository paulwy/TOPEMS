/**
 * CrudPage — Schema 驱动的完整 CRUD 页面
 *
 * 一个 EntitySchema + API 适配器 = 列表 + 创建 + 编辑 + 详情 + 删除 + 批量操作 + 筛选
 *
 * @example
 * ```tsx
 * <CrudPage
 *   schema={inboundOrderSchema}
 *   apiAdapter={{
 *     list: (params) => wmsApi.inboundOrders.list(params).then(r => ({ data: r.data.items, total: r.data.total })),
 *     create: (data) => wmsApi.inboundOrders.create(data),
 *     update: (id, data) => wmsApi.inboundOrders.update(id, data),
 *     delete: (id) => wmsApi.inboundOrders.delete(id),
 *   }}
 * />
 * ```
 */

import React, { useCallback, useMemo, useState, useRef } from 'react';
import styles from './CrudPage.module.css';
import { useCrudPagination } from './useCrudPagination';
import { useCrudDialogs } from './useCrudDialogs';
import {
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Button,
  Box,
  FormControl,
  InputLabel,
  Select,
  MenuItem,
  Chip,
  Tabs,
  Tab,
} from '@mui/material';
import i18n from '@/i18n';
import { Eye, Pencil, Trash2, Plus, Upload, Download, List, GitBranch } from 'lucide-react';
import { useMutation, useQuery, useQueryClient, type QueryKey } from '@tanstack/react-query';

import { FormBuilder } from '@/components/common';
import type { FormFieldConfig } from '@/components/common/FormBuilder';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

import { ListPageTemplate } from './ListPageTemplate';
import { blockGapSx } from '../sharedSx';
import { hasRenderableTabContent, renderTabContent } from './crudTabContent';
import type { ColumnDef, RowAction } from './list/types';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { resolveCrudPermissionCodes } from './crudPermissions';

import type { EntitySchema, BatchActionConfig, SchemaField, DictionaryOptions } from '@/schema-dsl';
import type {
  SchemaExtensions,
  WizardConfig,
  NestedTableConfig,
  TreeConfig,
} from '@/schema-dsl/schemaExtensions';
import { applyDictionaryLabels, getColumns, getFormFields, getFilterParams } from '@/schema-dsl';
import { useDynamicOptions, mergeDynamicOptions } from '@/hooks/useDynamicOptions';
import { toApiPayload, coerceNumberFields } from '@/utils/apiPayload';
import { SubTableBuilder } from './SubTableBuilder';
import { WizardBuilder } from './WizardBuilder';
import { TreeBuilder, type TreeNode } from './TreeBuilder';

import { CACHE_DURATIONS } from '@/lib/reactQuery';

export type { RowAction };

// ============ API 适配器 ============

export interface CrudApiAdapter<T = Record<string, unknown>> {
  list: (params?: {
    page?: number;
    pageSize?: number;
    search?: string;
    [key: string]: unknown;
  }) => Promise<{ data: T[]; total: number }>;
  create: (data: Partial<T>) => Promise<T>;
  update: (id: string, data: Partial<T>) => Promise<T>;
  delete: (id: string) => Promise<void>;
  /** 可选：按 id 拉取完整记录（含子表）。嵌套子表编辑回填时使用，缺省则退回列表行数据 */
  get?: (id: string) => Promise<T>;
}

// ============ Props ============

interface TreeDataAdapter {
  /** 加载树形数据（返回扁平数据，CrudPage 会自动转换为树形） */
  loadAll: () => Promise<Record<string, unknown>[]>;
  /** 根据 Schema 配置构建树形结构的选项 */
  transformOptions?: {
    keyField?: string;
    parentField?: string;
    labelField?: string;
    childrenField?: string;
  };
  /** 新增子节点 */
  onAddChild?: (parentId: string | number | null, data: Record<string, unknown>) => Promise<void>;
  /** 更新节点 */
  onUpdate?: (id: string | number, data: Record<string, unknown>) => Promise<void>;
  /** 删除节点 */
  onDelete?: (id: string | number) => Promise<void>;
}

/** Tab 配置 */
export interface CrudTab {
  /** Tab 唯一标识 */
  id: string;
  /** Tab 标签 */
  label: string;
  /** Tab 图标 */
  icon?: React.ReactNode;
  /**
   * Tab 内容（自定义渲染）。可选：
   *
   * - **不传 / 传 `null` / 传空 Fragment `<></>`** → 该 Tab 由 CrudPage 主列表渲染
   *   （第一个 Tab 就是列表本身，这是推荐写法）；
   * - **传了可渲染内容** → 该 Tab 完全由 content 接管，CrudPage 主列表**不再渲染**
   *   （含第一个 Tab），避免「第一个 Tab 的自定义列表 + 主列表」同屏渲染两遍（A-02/A-03）。
   *
   * 该判定由 `hasRenderableTabContent` 统一做防御，页面无需再自行判断。
   */
  content?: React.ReactNode | ((active: boolean) => React.ReactNode);
  /** 是否禁用 */
  disabled?: boolean;
}

// headerContent 回调的 rows 由各页面以具体实体类型声明，受参数逆变限制只能保持 any
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type CrudHeaderRow = any;

export interface CrudPageProps<T = Record<string, unknown>> {
  schema: EntitySchema<T>;

  // apiAdapter 的 list/create/update 形参因逆变无法用 Record<string, unknown> 统一，各页面传入具体实体类型的适配器
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  apiAdapter: CrudApiAdapter<any>;
  /** 自定义列表列（覆盖 Schema 生成的列） */
  customColumns?: ColumnDef<T>[];
  /** 面包屑 */
  breadcrumbs?: Array<{ label: string; href?: string }>;
  /** 列表查询的额外参数 */
  extraQueryParams?: Record<string, unknown>;
  /**
   * 首屏搜索词。用于从别的页面带条件跳进来（`?keyword=PO-xxx`、`?supplier=某供应商`）：
   * 搜索框预填，列表直接筛到那一笔，而不是让人落地后自己再搜一次。
   */
  initialSearch?: string;
  /** 行数据的 ID 字段名，默认 'id' */
  idField?: string;
  /** 自定义头部内容（覆盖 Schema 中的 headerContent）。支持渲染函数接收数据、总数和当前搜索词 */
  headerContent?:
    React.ReactNode | ((rows: CrudHeaderRow[], total: number, search: string) => React.ReactNode);
  /**
   * 树形模式数据适配器
   *
   * 当 schema 中配置了 tree 扩展时，可提供此适配器启用树形视图。
   * 未提供时会使用 apiAdapter.list 加载全部数据并自动构建树形结构。
   */
  treeDataAdapter?: TreeDataAdapter;
  /** 自定义详情内容渲染函数
   *
   * 当需要在详情面板中展示自定义内容（如子表格、步骤列表、图表等）时，
   * 提供此函数来覆盖默认的 FormBuilder view 模式。
   *
   * 优先于 schema.renderDetail。
   */
  detailContent?: (row: T) => React.ReactNode;
  /** 详情 Dialog 的最大宽度，默认 'md' */
  detailMaxWidth?: 'xs' | 'sm' | 'md' | 'lg' | 'xl' | false;
  /** 自定义行操作（追加在标准 CRUD 操作之后） */
  customRowActions?: RowAction[];
  /**
   * 内置编辑/删除行操作的条件显示守卫。
   *
   * 用于"只有草稿可以改/删"这类业务状态约束：返回 false 时该行按钮不渲染，
   * 避免用户点了才收到后端 400。返回 undefined 等价于全部显示。
   */
  rowActionGuard?: (action: 'edit' | 'delete', row: T) => boolean;
  /**
   * Tab 配置
   *
   * 提供后页面渲染为多 Tab 布局。第一个 Tab 默认就是主列表（**不要给它传 content**），
   * 其他 Tab 传 content 作为自定义内容。
   *
   * 防御规则：任一 Tab（含第一个）传了可渲染的 content，就由该 content 接管整屏内容，
   * CrudPage 主列表不再渲染；`null` / 空 Fragment `<></>` 等占位值不算 content。
   *
   * @example
   * ```tsx
   * <CrudPage
   *   schema={orderSchema}
   *   apiAdapter={orderApi}
   *   tabs={[
   *     { id: 'list', label: '订单列表' },              // 第一个 Tab：主列表，不传 content
   *     { id: 'items', label: '物料明细', content: <ItemsTable /> },
   *     { id: 'suppliers', label: '供应商', content: <SupplierPanel /> },
   *   ]}
   * />
   * ```
   */
  tabs?: CrudTab[];
  /** 默认激活的 Tab ID */
  defaultTab?: string;
  /** 是否禁用分页（不分页模式） */
  disablePagination?: boolean;
  /** 自定义操作列表（覆盖 schema.actions） */
  actions?: Array<'create' | 'edit' | 'detail' | 'delete'>;
  /** 是否只读模式（隐藏新增、编辑、删除按钮） */
  readOnly?: boolean;
  /**
   * 写权限码（批 14）：传了则 create/edit/delete 三个入口统一按它收敛，
   * 无该权限时按钮与行操作隐藏。**不传则完全不过滤**，存量页面行为不变。
   */
  writePermission?: string;
  /** 细粒度覆盖 `writePermission`：新增按钮权限码 */
  createPermission?: string;
  /** 细粒度覆盖 `writePermission`：编辑入口权限码 */
  editPermission?: string;
  /** 细粒度覆盖 `writePermission`：删除入口权限码 */
  deletePermission?: string;
  /**
   * 写操作（新增/编辑/删除）成功后需一并失效的额外查询键。
   *
   * 用于刷新与主列表独立缓存的统计卡/汇总区等（其 queryKey 不以 `schema.entity` 为前缀，
   * 默认的 `[schema.entity]` 失效不会覆盖到）。不传则保持原有行为。
   */
  invalidateKeys?: QueryKey[];
  /**
   * 是否显示内部 ListPageTemplate 的标题区。
   * 默认 false：外层 PageContainer 已提供页面标题，内部标题隐藏避免双标题；
   * 仅当页面没有外层标题（如嵌入微前端场景）时置为 true。
   */
  showHeaderTitle?: boolean;
}

// ============ 组件 ============

function CrudPage<T extends Record<string, unknown> = Record<string, unknown>>({
  schema,
  apiAdapter,
  customColumns,
  breadcrumbs,
  extraQueryParams,
  initialSearch,
  idField = 'id',
  headerContent: headerContentProp,
  treeDataAdapter,
  detailContent: detailContentProp,
  detailMaxWidth = 'md',
  customRowActions: customRowActionsProp,
  rowActionGuard,
  tabs: tabsProp,
  defaultTab,
  disablePagination = false,
  actions: actionsProp,
  readOnly = false,
  showHeaderTitle = false,
  writePermission,
  createPermission,
  editPermission,
  deletePermission,
  invalidateKeys,
}: CrudPageProps<T>) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const fileInputRef = useRef<HTMLInputElement>(null);

  // 写操作成功后：先失效主列表（schema.entity 前缀），再失效页面挂入的额外缓存
  // （如独立 queryKey 的统计卡），避免新增/改单后汇总区停留旧值。
  const invalidateAfterWrite = useCallback(() => {
    queryClient.invalidateQueries({
      queryKey: [schema.entity],
      exact: false,
      refetchType: 'active',
    });
    invalidateKeys?.forEach((key) => {
      queryClient.invalidateQueries({ queryKey: key, exact: false, refetchType: 'active' });
    });
  }, [queryClient, schema.entity, invalidateKeys]);

  // ── Tab 状态 ──
  const hasTabs = !!tabsProp && tabsProp.length > 0;
  const [activeTab, setActiveTab] = useState<string>(defaultTab ?? tabsProp?.[0]?.id ?? '');
  // 激活态与实际渲染保持一致：defaultTab 指向不存在的 Tab 时回落到第一个
  const resolvedActiveTabId = hasTabs
    ? tabsProp!.some((t) => t.id === activeTab)
      ? activeTab
      : (tabsProp![0]?.id ?? '')
    : '';
  const activeTabDef = hasTabs ? tabsProp!.find((t) => t.id === resolvedActiveTabId) : undefined;
  // 当前 Tab 自带可渲染内容 → 该 Tab 的列表由 content 自行负责，主列表一律让位（A-02/A-03 防御）
  const activeTabHasOwnContent = hasTabs && hasRenderableTabContent(activeTabDef);

  // ── 扩展能力检测 ──
  const extensions = schema as SchemaExtensions;
  const hasWizard = !!extensions.wizard;
  const hasNestedTables = (extensions.nestedTables?.length ?? 0) > 0;
  // 子表若没有 parse 钩子，说明行数据只能从详情接口拿到（列表接口不返回）
  const needsRemoteDetail =
    hasNestedTables && (extensions.nestedTables ?? []).some((nt) => !nt.parse);

  // 子表回填：后端把子表存在单个文本列（JSON）时，用 parse 还原成行数组
  const hydrateNested = <R extends Record<string, unknown>>(row: R): R => {
    let next = row;
    for (const nt of extensions.nestedTables ?? []) {
      if (!nt.parse) continue;
      const source = nt.sourceField ?? nt.field;
      const raw = (row as Record<string, unknown>)[source];
      if (typeof raw === 'string') {
        if (next === row) next = { ...row };
        (next as Record<string, unknown>)[nt.field] = nt.parse(raw);
      }
    }
    return next;
  };

  // 子表提交：用 serialize 把行数组压成后端列值，并按 apiField 改名
  const collectNestedPayload = (values: Record<string, unknown>): Record<string, unknown> => {
    let out = values;
    for (const nt of extensions.nestedTables ?? []) {
      if (!nt.serialize) continue;
      const rows = values[nt.field];
      if (!Array.isArray(rows)) continue;
      if (out === values) out = { ...values };
      const target = nt.apiField ?? nt.field;
      out[target] = nt.serialize(rows as Record<string, unknown>[]);
      if (target !== nt.field) delete out[nt.field];
    }
    return out;
  };
  const treeConfig = extensions.tree;
  const hasTree = !!treeConfig;
  const effectiveTreeAdapter = hasTree ? treeDataAdapter : undefined;

  // ── 状态 ──
  const { page, setPage, pageSize, handlePageSizeChange, search, setSearch } = useCrudPagination({
    defaultPageSize: schema.list?.pageSize ?? 10,
    initialSearch,
  });
  const [viewMode, setViewMode] = useState<'list' | 'tree'>(hasTree ? 'tree' : 'list');
  const [filterValues, setFilterValues] = useState<Record<string, string>>(() => {
    const init: Record<string, string> = {};
    if (schema.list?.filters) {
      for (const f of schema.list.filters) {
        init[f.id] = f.defaultValue || 'all';
      }
    }
    return init;
  });
  const [selectedIds, setSelectedIds] = useState<string[]>([]);

  const {
    createOpen,
    setCreateOpen,
    createFormValues,
    setCreateFormValues,
    editTarget,
    setEditTarget,
    editFormValues,
    setEditFormValues,
    detailTarget,
    setDetailTarget,
    deleteTarget,
    setDeleteTarget,
    confirmConfig,
    setConfirmConfig,
  } = useCrudDialogs<T>();

  const dynamicDeps = useMemo(() => {
    const result: Record<string, unknown> = {};
    if (!schema.dynamicOptions) return result;
    for (const config of schema.dynamicOptions) {
      if (config.dependencies) {
        for (const dep of config.dependencies) {
          if (createOpen && createFormValues[dep] !== undefined) {
            result[dep] = createFormValues[dep];
          }
          if (editTarget && editFormValues[dep] !== undefined) {
            result[dep] = editFormValues[dep];
          }
        }
      }
    }
    return result;
  }, [schema.dynamicOptions, createOpen, createFormValues, editTarget, editFormValues]);

  // ── 动态选项 ──
  const dynamicOptions = useDynamicOptions(schema.dynamicOptions, dynamicDeps);

  // ── 列定义 ──
  // 动态选项（部门/岗位等外键）到手后把列渲染成业务名称，否则列表直接显示 UUID
  const dictionaryOptions = useMemo<DictionaryOptions>(() => {
    const map: DictionaryOptions = {};
    for (const [field, value] of Object.entries(dynamicOptions)) {
      map[field] = value?.options;
    }
    return map;
  }, [dynamicOptions]);

  const columns: ColumnDef<T>[] = useMemo(
    () => applyDictionaryLabels(customColumns || getColumns<T>(schema), schema, dictionaryOptions),
    [schema, customColumns, dictionaryOptions]
  );

  // ── 表单字段（合并动态选项） ──
  const baseCreateFields = useMemo(() => getFormFields<T>(schema, 'create'), [schema]);
  const baseEditFields = useMemo(() => getFormFields<T>(schema, 'edit'), [schema]);
  // 详情（view 模式）同样需要动态字典选项：之前只有 create/edit 合并 dynamicOptions，
  // 详情里 category_code 等字典字段没有 options，有值也渲染成空下拉（显示“请选择”）。
  const viewFields = useMemo(
    () =>
      mergeDynamicOptions(getFormFields<T>(schema, 'view'), dynamicOptions) as FormFieldConfig[],
    [schema, dynamicOptions]
  );

  const createFields = useMemo(
    () => mergeDynamicOptions(baseCreateFields, dynamicOptions) as FormFieldConfig[],
    [baseCreateFields, dynamicOptions]
  );
  const editFields = useMemo(
    () => mergeDynamicOptions(baseEditFields, dynamicOptions) as FormFieldConfig[],
    [baseEditFields, dynamicOptions]
  );

  // ── 行操作 ──
  const baseActions = actionsProp || schema.actions || ['create', 'edit', 'detail', 'delete'];
  // 批 14：写权限收敛。未传任何权限码时 effectiveActions === actions（零回归）；
  // 'detail' 属读操作，不受写权限影响。
  const canDo = useOptionalPermission();
  // 批 16：schema 声明 permissionResource 时，自动展开为三个真实细粒度码，
  // 页面无需逐个传 createPermission/editPermission/deletePermission。
  // 显式传入的 props 优先级更高。
  const {
    create: resolvedCreate,
    edit: resolvedEdit,
    delete: resolvedDelete,
  } = resolveCrudPermissionCodes({
    permissionResource: schema.permissionResource,
    writePermission,
    createPermission,
    editPermission,
    deletePermission,
  });
  const effectiveActions = useMemo(() => {
    const source = readOnly ? baseActions.filter((a) => a === 'detail') : baseActions;
    if (!resolvedCreate && !resolvedEdit && !resolvedDelete) {
      return source;
    }
    return source.filter((a) => {
      if (a === 'detail') return true;
      const code = a === 'create' ? resolvedCreate : a === 'edit' ? resolvedEdit : resolvedDelete;
      return canDo(code);
    });
  }, [
    baseActions,
    readOnly,
    resolvedCreate,
    resolvedEdit,
    resolvedDelete,
    canDo,
    actionsProp,
    schema.actions,
  ]);
  const actions = effectiveActions;

  const rowActions: RowAction<T>[] = useMemo(() => {
    const result: RowAction<T>[] = [];
    if (actions.includes('detail')) {
      result.push({
        key: 'view',
        label: t('common.view', i18n.t('components.crud_page.k0')),
        icon: <Eye size={16} />,
        onClick: (row: T) => setDetailTarget(row),
      });
    }
    if (actions.includes('edit')) {
      result.push({
        key: 'edit',
        label: t('common.edit', i18n.t('components.crud_page.k1')),
        icon: <Pencil size={16} />,
        show: rowActionGuard ? (row: T) => rowActionGuard('edit', row) : undefined,
        onClick: (row: T) => {
          setWizardValues({});
          const baseRow = hydrateNested(row as unknown as Record<string, unknown>) as unknown as T;
          // T37：嵌套子表（如采购合同物料明细）不在列表响应里，直接用列表行编辑会显示
          // 0 行明细、保存还会把原有明细整单替换成空。这里先按 id 拉一次详情回填。
          const getDetail = needsRemoteDetail ? apiAdapter.get : undefined;
          if (!getDetail) {
            setEditTarget(baseRow);
            return;
          }
          const rowId = String((row as unknown as Record<string, unknown>)[idField]);
          void getDetail(rowId)
            .then((full) => {
              setEditTarget(
                hydrateNested({
                  ...(baseRow as unknown as Record<string, unknown>),
                  ...(full as unknown as Record<string, unknown>),
                }) as unknown as T
              );
            })
            .catch(() => setEditTarget(baseRow));
        },
      });
    }
    if (actions.includes('delete')) {
      result.push({
        key: 'delete',
        label: t('common.delete', i18n.t('components.crud_page.k2')),
        icon: <Trash2 size={16} />,
        color: 'error',
        show: rowActionGuard ? (row: T) => rowActionGuard('delete', row) : undefined,
        onClick: (row: T) => setDeleteTarget(row),
      });
    }
    if (customRowActionsProp?.length) {
      result.push(...customRowActionsProp);
    }
    return result;
  }, [actions, t, customRowActionsProp, rowActionGuard]);

  // ── 批量操作 ──
  const batchActions = schema.batchActions || [];

  const handleBatchAction = useCallback(
    (action: BatchActionConfig) => {
      if (selectedIds.length === 0) {
        addNotification({
          type: 'info',
          title: t('common.tip', i18n.t('components.crud_page.k3')),
          message: t('common.select_first', i18n.t('components.crud_page.k4')),
        });
        return;
      }

      const execute = () => {
        action.onClick(selectedIds);
        setSelectedIds([]);
      };

      if (action.confirm) {
        setConfirmConfig({
          title: t('common.confirm_action', i18n.t('components.crud_page.k5')),
          message:
            action.confirmMessage ||
            `${t('common.confirm_message', i18n.t('components.crud_page.k7'))}(${selectedIds.length}${t('common.items', i18n.t('components.crud_page.k6'))})`,
          onConfirm: execute,
        });
      } else {
        execute();
      }
    },
    [selectedIds, addNotification, t]
  );

  // ── 筛选变更 ──
  const handleFilterChange = useCallback((filterId: string, value: string) => {
    setFilterValues((prev) => ({ ...prev, [filterId]: value }));
    setPage(1);
  }, []);

  // ── 导入导出 ──
  const importConfig = schema.importConfig;
  const exportConfig = schema.exportConfig;

  const handleImport = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const file = e.target.files?.[0];
      if (!file || !importConfig?.onImport) return;

      try {
        await importConfig.onImport(file);
        addNotification({
          type: 'success',
          title: t('common.import_success', i18n.t('components.crud_page.k8')),
          message: '',
        });
        queryClient.invalidateQueries({
          queryKey: [schema.entity],
          exact: false,
          refetchType: 'active',
        });
      } catch (error) {
        addNotification({
          type: 'error',
          title: t('common.import_failed', i18n.t('components.crud_page.k9')),
          message: error instanceof Error ? error.message : '',
        });
      }
      // 重置 input
      if (fileInputRef.current) {
        fileInputRef.current.value = '';
      }
    },
    [importConfig, addNotification, t, queryClient, schema.entity]
  );

  const handleExport = useCallback(async () => {
    if (!exportConfig?.onExport) return;

    try {
      await exportConfig.onExport();
      addNotification({
        type: 'success',
        title: t('common.export_success', i18n.t('components.crud_page.k10')),
        message: '',
      });
    } catch (error) {
      addNotification({
        type: 'error',
        title: t('common.export_failed', i18n.t('components.crud_page.k11')),
        message: error instanceof Error ? error.message : '',
      });
    }
  }, [exportConfig, addNotification, t]);

  // ── 数据查询 ──
  const filterParams = useMemo(
    () => getFilterParams<T>(schema, filterValues),
    [schema, filterValues]
  );

  const queryKey = [schema.entity, 'list', page, pageSize, search, filterParams, extraQueryParams];

  const { data, isPending, isError, error, refetch } = useQuery({
    queryKey,
    queryFn: async () => {
      return apiAdapter.list({
        page,
        pageSize,
        search: search || undefined,
        ...filterParams,
        ...extraQueryParams,
      });
    },

    staleTime: CACHE_DURATIONS.MEDIUM,
    // 错误态快速呈现：api-client 层已内建重试（500 等 ≥2 次+退避），
    // tanstack 不再叠加 retry，避免双层重试导致错误提示延迟 ~10s+（B3 实测）
    retry: false,
  });

  // ── Mutations ──
  const createMutation = useMutation({
    mutationFn: (data: Partial<T>) => apiAdapter.create(data),
    onSuccess: () => {
      invalidateAfterWrite();
      addNotification({
        type: 'success',
        title: t('common.create_success', i18n.t('components.crud_page.k12')),
        message: '',
      });
      setCreateOpen(false);
    },
    onError: (error: unknown) => {
      addNotification({
        type: 'error',
        title: t('common.create_failed', i18n.t('components.crud_page.k13')),
        message: error instanceof Error ? error.message : '',
      });
    },
  });

  const updateMutation = useMutation({
    mutationFn: ({ id, data }: { id: string; data: Partial<T> }) => apiAdapter.update(id, data),
    onSuccess: () => {
      invalidateAfterWrite();
      addNotification({
        type: 'success',
        title: t('common.update_success', i18n.t('components.crud_page.k14')),
        message: '',
      });
      setEditTarget(null);
    },
    onError: (error: unknown) => {
      addNotification({
        type: 'error',
        title: t('common.update_failed', i18n.t('components.crud_page.k15')),
        message: error instanceof Error ? error.message : '',
      });
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => apiAdapter.delete(id),
    onSuccess: () => {
      invalidateAfterWrite();
      addNotification({
        type: 'success',
        title: t('common.delete_success', i18n.t('components.crud_page.k16')),
        message: '',
      });
      setDeleteTarget(null);
    },
    onError: (error: unknown) => {
      addNotification({
        type: 'error',
        title: t('common.delete_failed', i18n.t('components.crud_page.k17')),
        message: error instanceof Error ? error.message : '',
      });
    },
  });

  // ── 向导表单状态 ──
  const [wizardValues, setWizardValues] = useState<Record<string, unknown>>({});

  // ── 树形数据查询 ──
  const treeQueryKey = useMemo(() => [schema.entity, 'tree'], [schema.entity]);

  const {
    data: treeRawData,
    isPending: treeLoading,
    isError: treeIsError,
    error: treeError,
    refetch: refetchTree,
  } = useQuery({
    queryKey: treeQueryKey,
    queryFn: async () => {
      if (!effectiveTreeAdapter) return [];
      return effectiveTreeAdapter.loadAll();
    },
    enabled: !!effectiveTreeAdapter && viewMode === 'tree',
    staleTime: 5 * 60 * 1000,
  });

  const treeData: TreeNode[] = useMemo(() => {
    if (!treeRawData || !treeConfig) return [];
    const keyField =
      effectiveTreeAdapter?.transformOptions?.keyField || treeConfig.keyField || 'id';
    const parentField =
      effectiveTreeAdapter?.transformOptions?.parentField || treeConfig.parentField || 'parentId';
    const labelField = treeConfig.labelField || 'label';

    const map = new Map<string | number, TreeNode>();
    const roots: TreeNode[] = [];

    for (const item of treeRawData) {
      const id = item[keyField] as string | number;
      map.set(id, {
        id,
        label: String(item[labelField] ?? item.name ?? id),
        data: item,
        children: [],
      });
    }

    for (const item of treeRawData) {
      const id = item[keyField] as string | number;
      const parentId = item[parentField] as string | number | undefined;
      const node = map.get(id)!;
      if (parentId !== undefined && parentId !== null && map.has(parentId)) {
        const parent = map.get(parentId)!;
        parent.children = parent.children || [];
        parent.children.push(node);
      } else {
        roots.push(node);
      }
    }

    const markHasChildren = (nodes: TreeNode[]) => {
      for (const node of nodes) {
        node.hasChildren = !!(node.children && node.children.length > 0);
        if (node.hasChildren) {
          markHasChildren(node.children!);
        }
      }
    };
    markHasChildren(roots);

    return roots;
  }, [treeRawData, treeConfig, effectiveTreeAdapter]);

  const handleTreeNodeAdd = useCallback(
    async (parentId: string | number | null, nodeData: Record<string, unknown>) => {
      if (effectiveTreeAdapter?.onAddChild) {
        await effectiveTreeAdapter.onAddChild(parentId, nodeData);
      } else {
        (await apiAdapter.create(nodeData as Partial<T>)) as unknown;
      }
      queryClient.invalidateQueries({
        queryKey: treeQueryKey,
        exact: false,
        refetchType: 'active',
      });
      addNotification({
        type: 'success',
        title: t('common.create_success', i18n.t('components.crud_page.k18')),
        message: '',
      });
    },
    [effectiveTreeAdapter, apiAdapter, queryClient, addNotification, t, treeQueryKey]
  );

  const handleTreeNodeUpdate = useCallback(
    async (id: string | number, nodeData: Record<string, unknown>) => {
      if (effectiveTreeAdapter?.onUpdate) {
        await effectiveTreeAdapter.onUpdate(id, nodeData);
      } else {
        await apiAdapter.update(String(id), nodeData as Partial<T>);
      }
      queryClient.invalidateQueries({
        queryKey: treeQueryKey,
        exact: false,
        refetchType: 'active',
      });
      addNotification({
        type: 'success',
        title: t('common.update_success', i18n.t('components.crud_page.k19')),
        message: '',
      });
    },
    [effectiveTreeAdapter, apiAdapter, queryClient, addNotification, t, treeQueryKey]
  );

  const handleTreeNodeDelete = useCallback(
    async (id: string | number) => {
      if (effectiveTreeAdapter?.onDelete) {
        await effectiveTreeAdapter.onDelete(id);
      } else {
        await apiAdapter.delete(String(id));
      }
      queryClient.invalidateQueries({
        queryKey: treeQueryKey,
        exact: false,
        refetchType: 'active',
      });
      addNotification({
        type: 'success',
        title: t('common.delete_success', i18n.t('components.crud_page.k20')),
        message: '',
      });
    },
    [effectiveTreeAdapter, apiAdapter, queryClient, addNotification, t, treeQueryKey]
  );

  // ── 事件处理 ──
  const handleSearch = useCallback((value: string) => {
    setSearch(value);
    setPage(1);
  }, []);

  const handleDelete = useCallback(() => {
    if (deleteTarget) {
      deleteMutation.mutate(String(deleteTarget[idField]));
    }
  }, [deleteTarget, deleteMutation, idField]);

  const handleSelectionChange = useCallback((ids: (string | number)[]) => {
    setSelectedIds(ids.map(String));
  }, []);

  const handleInlineEditSave = useCallback(
    async (row: Record<string, unknown>, changes: Partial<Record<string, unknown>>) => {
      const id = String(row[idField]);
      await updateMutation.mutateAsync({ id, data: changes as Partial<T> });
    },
    [idField, updateMutation]
  );

  // ── 渲染 ──
  const showCreate = actions.includes('create');
  // Create-button label: createTitle is usually the dialog title (e.g. "Capacity Management").
  // Use it verbatim only when it already starts with a create verb; otherwise build
  // "<Create> + entity" from title with a trailing "Management" removed.
  const createEntityTitle = useMemo(
    () => (schema.title || '').replace(/\u7ba1\u7406$/, ''),
    [schema.title]
  );
  const createButtonLabel = useMemo(() => {
    if (schema.createButtonLabel) return schema.createButtonLabel;
    const custom = schema.createTitle;
    if (custom && /\u65b0\u5efa|\u65b0\u589e/.test(custom)) return custom;
    return `${i18n.t('components.crud_page.k24')}${createEntityTitle}`;
  }, [schema.createButtonLabel, schema.createTitle, createEntityTitle]);
  const createDialogTitle = useMemo(() => {
    const custom = schema.createTitle;
    if (custom && /\u65b0\u5efa|\u65b0\u589e/.test(custom)) return custom;
    return `${i18n.t('components.crud_page.k24')}${createEntityTitle}`;
  }, [schema.createTitle, createEntityTitle]);
  const selectable = schema.list?.selectable || batchActions.length > 0;
  const rows = useMemo(() => data?.data || [], [data]);
  const total = data?.total || 0;
  const filters = schema.list?.filters || [];

  const resolvedHeaderContent = useMemo(() => {
    const hc = headerContentProp ?? schema.headerContent;
    if (typeof hc === 'function') {
      return hc(rows as T[], total, search);
    }
    return hc;
  }, [headerContentProp, schema.headerContent, rows, total, search]);

  // ── 顶部筛选栏 ──
  const filtersBar =
    filters.length > 0 ? (
      <Box
        sx={{
          display: 'flex',
          gap: 2,
          ...blockGapSx,
          flexWrap: 'wrap',
          alignItems: 'center',
        }}
      >
        {filters.map((filter) => {
          // 筛选下拉支持后台字典：schema.dynamicOptions 里同名字段的选项优先于静态 options
          const dynOptions = dynamicOptions[filter.id]?.options;
          const filterOptions =
            dynOptions && dynOptions.length > 0
              ? [
                  ...(filter.options || []).filter((opt) => opt.value === 'all'),
                  ...dynOptions.map((opt) => ({ label: opt.label, value: opt.value })),
                ]
              : filter.options || [];
          return (
            <FormControl
              key={filter.id}
              size='small'
              sx={{ minWidth: { xs: '100%', sm: 160 }, flex: { xs: '1 1 100%', sm: '0 0 auto' } }}
            >
              <InputLabel id={`${filter.id}-label`}>{filter.label}</InputLabel>
              <Select
                labelId={`${filter.id}-label`}
                id={`${filter.id}-select`}
                value={filterValues[filter.id] || 'all'}
                label={filter.label}
                onChange={(e) => handleFilterChange(filter.id, e.target.value)}
              >
                {filterOptions.map((opt) => (
                  <MenuItem
                    key={opt.value}
                    value={opt.value}
                  >
                    {opt.label}
                  </MenuItem>
                ))}
              </Select>
            </FormControl>
          );
        })}
      </Box>
    ) : null;

  // ── 批量操作栏 ──
  const batchActionsBar =
    selectable && selectedIds.length > 0 && batchActions.length > 0 ? (
      <Box
        sx={{
          display: 'flex',
          gap: 1,
          ...blockGapSx,
          alignItems: 'center',
          p: 1.5,
          bgcolor: 'action.selected',
          borderRadius: 'var(--radius-sm, 4px)',
        }}
      >
        <Chip
          label={`${t('common.selected', i18n.t('components.crud_page.k22'))} ${selectedIds.length} ${t('common.items', i18n.t('components.crud_page.k21'))}`}
          size='small'
          color='primary'
        />
        {batchActions.map((action) => (
          <Button
            key={action.key}
            size='small'
            variant='outlined'
            color={action.color || 'primary'}
            onClick={() => handleBatchAction(action)}
            startIcon={action.icon}
          >
            {action.label}
          </Button>
        ))}
      </Box>
    ) : null;

  return (
    <>
      {filtersBar}
      {batchActionsBar}

      {/* Tab 导航 */}
      {hasTabs && (
        <Tabs
          value={resolvedActiveTabId}
          onChange={(_, v: string) => setActiveTab(v)}
          sx={{
            ...blockGapSx,
            borderBottom: 1,
            borderColor: 'divider',
          }}
        >
          {tabsProp!.map((tab) => (
            <Tab
              key={tab.id}
              label={tab.label}
              icon={(tab.icon as React.ReactElement | string) || undefined}
              iconPosition='start'
              value={tab.id}
              disabled={tab.disabled}
            />
          ))}
        </Tabs>
      )}

      {/* Tab 内容（仅当当前 Tab 自带可渲染内容时渲染） */}
      {hasTabs && activeTabHasOwnContent ? (
        <Box sx={{ ...blockGapSx }}>{renderTabContent(activeTabDef)}</Box>
      ) : null}

      {/* 主内容区（没有 Tabs，或当前 Tab 未自带内容时渲染） */}
      {(() => {
        // 防御：当前 Tab（含第一个 Tab）只要自带可渲染 content，就认定列表由它自己渲染，
        // 主列表一律不渲染 —— 避免「第一个 Tab 的自定义列表 + 主列表」同屏两遍（A-02/A-03）。
        if (hasTabs && activeTabHasOwnContent) {
          return null;
        }

        return (
          <>
            {/* 视图切换（列表/树形） */}
            {hasTree && effectiveTreeAdapter && (
              <Box
                sx={{
                  display: 'flex',
                  gap: 0.5,
                  ...blockGapSx,
                  border: 1,
                  borderColor: 'divider',
                  borderRadius: 'var(--radius-sm, 4px)',
                  overflow: 'hidden',
                  width: 'fit-content',
                }}
              >
                <Button
                  data-testid='crud-view-list'
                  size='small'
                  startIcon={<List size={14} />}
                  variant={viewMode === 'list' ? 'contained' : 'text'}
                  onClick={() => setViewMode('list')}
                  sx={{ borderRadius: 0 }}
                >
                  {i18n.t('components.crud_page.k0')}
                </Button>
                <Button
                  data-testid='crud-view-tree'
                  size='small'
                  startIcon={<GitBranch size={14} />}
                  variant={viewMode === 'tree' ? 'contained' : 'text'}
                  onClick={() => setViewMode('tree')}
                  sx={{ borderRadius: 0 }}
                >
                  {i18n.t('components.crud_page.k1')}
                </Button>
              </Box>
            )}

            {viewMode === 'tree' && effectiveTreeAdapter ? (
              <>
                <TreeBuilder
                  config={treeConfig as TreeConfig}
                  data={treeData}
                  fields={createFields as unknown as SchemaField[]}
                  mode={actions.includes('edit') ? 'edit' : 'view'}
                  loading={treeLoading}
                  error={
                    treeIsError
                      ? treeError instanceof Error
                        ? treeError.message
                        : String(treeError ?? '')
                      : undefined
                  }
                  onRefresh={refetchTree}
                  onNodeAdd={handleTreeNodeAdd}
                  onNodeUpdate={handleTreeNodeUpdate}
                  onNodeDelete={handleTreeNodeDelete}
                />
              </>
            ) : (
              /* Empty-state rows also carry the create action: CrudPage does not pass a
                 crud config, so ListPageTemplate cannot derive the empty CTA itself. */
              <ListPageTemplate
                title={showHeaderTitle ? schema.title : ''}
                subtitle={showHeaderTitle ? schema.description : ''}
                breadcrumbs={breadcrumbs}
                columns={columns}
                data={rows}
                loading={isPending}
                error={
                  isError
                    ? error instanceof Error
                      ? error.message
                      : String(error ?? '')
                    : undefined
                }
                onRefresh={refetch}
                searchable
                searchPlaceholder={t('common.search', i18n.t('components.crud_page.k23'))}
                searchValue={search}
                onSearch={handleSearch}
                pagination={
                  disablePagination
                    ? undefined
                    : {
                        page,
                        pageSize,
                        total,
                        pageBase: 1 as const,
                        onPageChange: setPage,
                        onPageSizeChange: handlePageSizeChange,
                      }
                }
                rowActions={rowActions}
                selectable={selectable}
                selectedIds={selectedIds}
                onSelectionChange={handleSelectionChange}
                inlineEditable={schema.list?.inlineEditable}
                inlineEditMode={schema.list?.inlineEditMode}
                onInlineEditSave={handleInlineEditSave}
                headerContent={resolvedHeaderContent}
                emptyActionButton={
                  showCreate
                    ? {
                        label: createButtonLabel,
                        icon: <Plus size={16} />,
                        onClick: () => {
                          setWizardValues({});
                          setCreateFormValues({});
                          setCreateOpen(true);
                        },
                      }
                    : undefined
                }
                actions={
                  [
                    showCreate
                      ? {
                          label: createButtonLabel,
                          icon: <Plus size={16} />,
                          onClick: () => {
                            setWizardValues({});
                            setCreateFormValues({});
                            setCreateOpen(true);
                          },
                          variant: 'contained' as const,
                          testId: 'crud-create-btn',
                        }
                      : null,
                    importConfig?.enabled
                      ? {
                          label: t('common.import', i18n.t('components.crud_page.k25')),
                          icon: <Upload size={16} />,
                          onClick: () => fileInputRef.current?.click(),
                          variant: 'outlined' as const,
                          testId: 'crud-import-btn',
                        }
                      : null,
                    exportConfig?.enabled
                      ? {
                          label: t('common.export', i18n.t('components.crud_page.k26')),
                          icon: <Download size={16} />,
                          onClick: handleExport,
                          variant: 'outlined' as const,
                          testId: 'crud-export-btn',
                        }
                      : null,
                  ].filter(Boolean) as Array<{
                    label: string;
                    icon?: React.ReactNode;
                    onClick?: () => void;
                    variant?: 'contained' | 'outlined' | 'text';
                    testId?: string;
                  }>
                }
              />
            )}
          </>
        );
      })()}

      {/* 隐藏的文件输入（用于导入） */}
      {importConfig?.enabled && (
        <input
          ref={fileInputRef}
          type='file'
          accept={importConfig.accept || '.csv,.xlsx,.xls'}
          className={styles.il1}
          onChange={handleImport}
        />
      )}

      {/* 创建 Dialog */}
      {createOpen && (
        <Dialog
          open={createOpen}
          onClose={() => {
            setCreateOpen(false);
            setCreateFormValues({});
            setWizardValues({});
          }}
          maxWidth={hasWizard ? 'lg' : 'md'}
          fullWidth
        >
          <DialogTitle>{createDialogTitle}</DialogTitle>
          <DialogContent>
            {hasWizard && extensions.wizard ? (
              <WizardBuilder
                config={extensions.wizard as WizardConfig}
                // 之前传 schema.fields（原始字段）：向导里的 supplier_id 等外键
                // 拿不到 dynamicOptions，只剩裸文本框
                fields={createFields as unknown as SchemaField[]}
                values={wizardValues}
                onChange={setWizardValues}
                onComplete={async () => {
                  // A-09：await 真实结果，失败时不关弹窗、保留输入
                  try {
                    // T37 修复：向导只把「用户交互过」的字段写进 wizardValues，
                    // schema 字段上的 defaultValue（如合同类型 purchase、币种 CNY、
                    // 状态 draft）不会自动进入 values，后端会报 422 missing field。
                    // 这里按字段默认值补齐，并统一走 toApiPayload 转 snake_case。
                    const wizardDefaults: Record<string, unknown> = {};
                    for (const f of createFields as unknown as SchemaField[]) {
                      const name = f.name as string;
                      if (f.defaultValue !== undefined && wizardValues[name] === undefined) {
                        wizardDefaults[name] = f.defaultValue;
                      }
                    }
                    const wizardCoerced = coerceNumberFields(
                      { ...wizardDefaults, ...wizardValues },
                      createFields
                    );
                    const created = await createMutation.mutateAsync(
                      collectNestedPayload(toApiPayload(wizardCoerced)) as Partial<T>
                    );
                    // 向导里的子表（FMEA 失效模式等）不在主表请求里，
                    // 主表拿到 id 后由各子表自己的 submit 钩子逐表落库。
                    const parentId = String(
                      (created as unknown as { id?: string; data?: { id?: string } })?.data?.id ??
                        (created as unknown as { id?: string })?.id ??
                        ''
                    );
                    if (parentId) {
                      for (const nt of extensions.nestedTables ?? []) {
                        const rows = (wizardValues[nt.field] as Record<string, unknown>[]) || [];
                        if (nt.submit && rows.length > 0) {
                          await nt.submit(parentId, rows);
                        }
                      }
                    }
                    setCreateOpen(false);
                    setWizardValues({});
                  } catch {
                    // 错误提示由 createMutation.onError 统一 toast
                  }
                }}
                onCancel={() => {
                  setCreateOpen(false);
                  setWizardValues({});
                }}
                mode='create'
                nestedTables={extensions.nestedTables as NestedTableConfig[]}
              />
            ) : (
              <>
                <FormBuilder
                  fields={createFields}
                  mode='create'
                  colCount={schema.formColCount || 2}
                  formSections={schema.formSections}
                  submitLabel={t('common.create', i18n.t('components.crud_page.k28'))}
                  resetLabel={t('common.cancel', i18n.t('components.crud_page.k29'))}
                  showReset
                  isSubmitting={createMutation.isPending}
                  onSubmitSuccess={() => setCreateOpen(false)}
                  onReset={() => setCreateOpen(false)}
                  onFieldChange={(_name, _value, values) => {
                    setCreateFormValues(values);
                  }}
                  onSubmit={async (values) => {
                    // camelCase 表单键 → snake_case 请求键（Rust DTO 只认 snake_case）
                    // number 字段先收敛为数值、清空值跳过，避免 Option<i32> 收到空串/字符串数字 422
                    const coerced = coerceNumberFields(
                      { ...values, ...wizardValues },
                      createFields
                    );
                    const combinedValues = collectNestedPayload(toApiPayload(coerced));
                    // A-08/A-09：必须 await —— 失败时异常回抛给 FormBuilder，
                    // 弹窗保持打开、已填内容不丢；同时在请求期间禁用提交按钮。
                    await createMutation.mutateAsync(combinedValues as Partial<T>);
                  }}
                />
                {hasNestedTables &&
                  extensions.nestedTables?.map((nt) => (
                    <SubTableBuilder
                      key={nt.field}
                      config={nt}
                      value={(wizardValues[nt.field] as Record<string, unknown>[]) || []}
                      onChange={(rows) => {
                        setWizardValues((prev) => ({ ...prev, [nt.field]: rows }));
                      }}
                      mode='create'
                    />
                  ))}
              </>
            )}
          </DialogContent>
        </Dialog>
      )}

      {/* 编辑 Dialog */}
      {editTarget && (
        <Dialog
          open={!!editTarget}
          onClose={() => {
            setEditTarget(null);
            setEditFormValues({});
            setWizardValues({});
          }}
          maxWidth={hasWizard ? 'lg' : 'md'}
          fullWidth
        >
          <DialogTitle>
            {schema.editTitle || `${i18n.t('components.crud_page.k30')}${schema.title}`}
          </DialogTitle>
          <DialogContent>
            {hasWizard && extensions.wizard ? (
              <WizardBuilder
                config={extensions.wizard as WizardConfig}
                fields={editFields as unknown as SchemaField[]}
                values={{ ...(editTarget as Record<string, unknown>), ...wizardValues }}
                onChange={setWizardValues}
                onComplete={() => {
                  const id = String(editTarget[idField]);
                  // A-09：与新建一致，按真实结果决定是否关闭
                  // T24 修复：wizardValues 只含"用户交互过的字段"，直接提交会把
                  // 未触碰的已有内容写成空（编辑一次就丢数据）。必须与初始回填值合并。
                  const mergedCoerced = coerceNumberFields(
                    {
                      ...(editTarget as unknown as Record<string, unknown>),
                      ...wizardValues,
                    },
                    editFields
                  );
                  const mergedValues = collectNestedPayload(toApiPayload(mergedCoerced));
                  void updateMutation
                    .mutateAsync({ id, data: mergedValues as Partial<T> })
                    .then(() => {
                      setEditTarget(null);
                      setWizardValues({});
                    })
                    .catch(() => {
                      // 错误提示由 updateMutation.onError 统一 toast
                    });
                }}
                onCancel={() => {
                  setEditTarget(null);
                  setWizardValues({});
                }}
                mode='edit'
                nestedTables={extensions.nestedTables as NestedTableConfig[]}
              />
            ) : (
              <>
                <FormBuilder
                  fields={editFields}
                  mode='edit'
                  colCount={schema.formColCount || 2}
                  formSections={schema.formSections}
                  initialValues={editTarget as Record<string, unknown>}
                  submitLabel={t('common.save', i18n.t('components.crud_page.k31'))}
                  resetLabel={t('common.cancel', i18n.t('components.crud_page.k32'))}
                  showReset
                  isSubmitting={updateMutation.isPending}
                  onSubmitSuccess={() => setEditTarget(null)}
                  onReset={() => setEditTarget(null)}
                  onFieldChange={(_name, _value, values) => {
                    setEditFormValues(values);
                  }}
                  onSubmit={async (values) => {
                    const id = String(editTarget[idField]);
                    const coerced = coerceNumberFields({ ...values, ...wizardValues }, editFields);
                    const combinedValues = collectNestedPayload(toApiPayload(coerced));
                    await updateMutation.mutateAsync({ id, data: combinedValues as Partial<T> });
                  }}
                />
                {hasNestedTables &&
                  extensions.nestedTables?.map((nt) => (
                    <SubTableBuilder
                      key={nt.field}
                      config={nt}
                      value={
                        (wizardValues[nt.field] as Record<string, unknown>[]) ||
                        (editTarget?.[nt.field] as Record<string, unknown>[]) ||
                        []
                      }
                      onChange={(rows) => {
                        setWizardValues((prev) => ({ ...prev, [nt.field]: rows }));
                      }}
                      mode='edit'
                    />
                  ))}
              </>
            )}
          </DialogContent>
        </Dialog>
      )}

      {/* 详情 Dialog */}
      {detailTarget && (
        <Dialog
          open={!!detailTarget}
          onClose={() => setDetailTarget(null)}
          maxWidth={detailMaxWidth}
          fullWidth
        >
          <DialogTitle>
            {schema.detailTitle || `${schema.title}${i18n.t('components.crud_page.k33')}`}
          </DialogTitle>
          <DialogContent>
            {detailContentProp ? (
              detailContentProp(detailTarget)
            ) : schema.renderDetail ? (
              schema.renderDetail(detailTarget)
            ) : (
              <FormBuilder
                fields={viewFields}
                mode='view'
                colCount={schema.formColCount || 2}
                initialValues={detailTarget as unknown as Record<string, unknown>}
                showReset
                resetLabel={t('common.close', i18n.t('components.crud_page.k34'))}
                onReset={() => setDetailTarget(null)}
                onSubmit={async () => {
                  /* view 模式不提交 */
                }}
              />
            )}
          </DialogContent>
        </Dialog>
      )}

      {/* 删除确认 Dialog */}
      {deleteTarget && (
        <Dialog
          open={!!deleteTarget}
          onClose={() => setDeleteTarget(null)}
          maxWidth='xs'
          fullWidth
        >
          <DialogTitle>
            {t('common.confirm_delete', i18n.t('components.crud_page.k35'))}
          </DialogTitle>
          <DialogContent>
            <Box sx={{ py: 1 }}>
              {(() => {
                // 带上实体名与记录标识（W5/A-12）：能取到 id 就用带对象名的话术，
                // 否则退回通用文案，避免弹窗只剩“消息”这类跨模块默认词
                const raw = deleteTarget[idField];
                // 优先展示人能读懂的字段（名称/编号/姓名），再退回主键，避免只剩一串 UUID
                const readableKeys = [
                  'title',
                  'name',
                  'record_no',
                  'plan_no',
                  'code',
                  'employee_name',
                ];
                const readable = readableKeys
                  .map((key) => (deleteTarget as Record<string, unknown>)[key])
                  .find((value) => typeof value === 'string' && value.trim().length > 0) as
                  string | undefined;
                const name = readable
                  ? `${schema.title} ${readable}`
                  : raw
                    ? `${schema.title} ${String(raw)}`
                    : '';
                return name
                  ? t('common.confirm_delete_named', { name })
                  : t('common.confirm_delete_message', i18n.t('components.crud_page.k36'));
              })()}
            </Box>
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setDeleteTarget(null)}>
              {t('common.cancel', i18n.t('components.crud_page.k37'))}
            </Button>
            <Button
              color='error'
              variant='contained'
              onClick={handleDelete}
              disabled={deleteMutation.isPending}
            >
              {deleteMutation.isPending
                ? t('common.deleting', i18n.t('components.crud_page.k38'))
                : t('common.delete', i18n.t('components.crud_page.k39'))}
            </Button>
          </DialogActions>
        </Dialog>
      )}

      {/* 通用确认 Dialog（批量操作等） */}
      {confirmConfig && (
        <Dialog
          open={!!confirmConfig}
          onClose={() => setConfirmConfig(null)}
          maxWidth='xs'
          fullWidth
        >
          <DialogTitle>{confirmConfig.title}</DialogTitle>
          <DialogContent>
            <Box sx={{ py: 1 }}>{confirmConfig.message}</Box>
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setConfirmConfig(null)}>
              {t('common.cancel', i18n.t('components.crud_page.k40'))}
            </Button>
            <Button
              color='error'
              variant='contained'
              onClick={() => {
                confirmConfig.onConfirm();
                setConfirmConfig(null);
              }}
            >
              {t('common.confirm', i18n.t('components.crud_page.k41'))}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </>
  );
}

export default CrudPage;
export { CrudPage };
