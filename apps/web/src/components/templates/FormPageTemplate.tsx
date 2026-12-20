import React, { useCallback, useEffect, useMemo, useRef } from 'react';
import { useFormSections } from './useFormSections';
import { useFormDynamicFields } from './useFormDynamicFields';
import { useFormMisc } from './useFormMisc';
import { iconSm, iconMd, iconLg } from '../sharedStyles';
import type { BoxProps } from '@mui/material';
import {
  Box,
  Paper,
  Typography,
  TextField,
  IconButton,
  Tooltip,
  Skeleton,
  Alert,
  Collapse,
  FormControl,
  FormLabel,
  FormHelperText,
  Snackbar,
  Alert as MuiAlert,
  Chip,
  LinearProgress,
  Tab,
  Tabs,
  Button,
  Switch,
  Checkbox,
} from '@mui/material';
import i18n from '@/i18n';
import { Grid } from '@/components';
import {
  Save,
  X,
  ChevronDown,
  ChevronUp,
  Info,
  AlertCircle,
  CheckCircle,
  AlertTriangle,
  RotateCcw,
  FileText,
  Unlock,
} from 'lucide-react';
import {
  useForm,
  Controller,
  FormProvider,
  type UseFormReturn,
  type Resolver,
} from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import type { z } from 'zod';
import type { BreadcrumbItem } from './PageHeader';
import { PageHeader } from './PageHeader';
import FileUpload from '../common/FileUpload';
import ImageUpload from '../common/ImageUpload';
import { logger } from '@/utils/logger';

// ============ 类型定义 ============

/**
 * 表单字段接口
 */
export interface FormField {
  /** 字段名称（用于表单数据键名） */
  name: string;
  /** 字段标签 */
  label: string;
  /** 字段类型 */
  type:
    | 'text'
    | 'number'
    | 'email'
    | 'password'
    | 'textarea'
    | 'select'
    | 'date'
    | 'checkbox'
    | 'switch'
    | 'autocomplete'
    | 'file'
    | 'image'
    | 'group';
  /** 占位符文本 */
  placeholder?: string;
  /** 是否必填 */
  required?: boolean;
  /** 是否禁用 */
  disabled?: boolean;
  /** 默认值 */
  defaultValue?: unknown;
  /** 选项列表（用于select和autocomplete类型） */
  options?: Array<{ label: string; value: unknown }>;
  /** 字段宽度（跨越的列数） */
  span?: number;
  /** 文本域行数 */
  rows?: number;
  /** 帮助文本 */
  helperText?: string;
  /** 验证规则（Zod schema） */
  validation?: z.ZodTypeAny;
  /** 文件上传配置（用于file类型） */
  uploadConfig?: {
    /** 最大文件数量 */
    maxCount?: number;
    /** 允许的文件类型 */
    accept?: string[];
    /** 单个文件最大大小（MB） */
    maxSize?: number;
  };
  /** 图像上传配置（用于image类型） */
  imageConfig?: {
    /** 最大图片数量 */
    maxCount?: number;
    /** 允许的图片类型 */
    accept?: string[];
    /** 单个文件最大大小（MB） */
    maxSize?: number;
  };
  /** 字段分组（用于字段分组功能） */
  group?: string;
  /** 字段顺序（用于字段排序） */
  order?: number;
  /** 字段提示信息 */
  tooltip?: string;
  /** 是否可编辑（用于权限控制） */
  editable?: boolean;
  /** 字段依赖（用于字段联动） */
  dependsOn?: string[];
}

/**
 * 表单区块接口
 */
export interface FormSection {
  /** 区块唯一标识 */
  id: string;
  /** 区块标题 */
  title: string;
  /** 区块描述 */
  description?: string;
  /** 字段列表 */
  fields: FormField[];
  /** 是否可折叠 */
  collapsible?: boolean;
  /** 默认是否展开 */
  defaultExpanded?: boolean;
  /** 区块顺序 */
  order?: number;
  /** 区块图标 */
  icon?: React.ReactNode;
  /** 区块标签颜色 */
  color?: 'primary' | 'secondary' | 'error' | 'warning' | 'success' | 'info';
  /**
   * 自定义区块内容（ReactNode）。
   * 存在时优先渲染 content（忽略 fields），用于自定义表单/详情区块
   * （如凭证录入页的动态分录行、复杂联动表单）。
   */
  content?: React.ReactNode;
}

/**
 * 字段联动配置
 */
export interface FieldDependency {
  /** 触发字段名称 */
  sourceField: string;
  /** 目标字段名称 */
  targetField: string;
  /** 联动类型 */
  type: 'visibility' | 'options' | 'value' | 'required' | 'disabled' | 'editable';
  /** 触发条件 */
  condition: {
    /** 条件类型 */
    type: 'equals' | 'notEquals' | 'contains' | 'notEmpty' | 'empty' | 'greaterThan' | 'lessThan';
    /** 条件值 */
    value?: unknown;
  };
  /** 联动效果 */
  effect: {
    /** 可见性（用于visibility类型） */
    visible?: boolean;
    /** 更新选项（用于options类型） */
    options?:
      | Array<{ label: string; value: unknown }>
      | ((value: unknown) => Array<{ label: string; value: unknown }>);
    /** 设置值（用于value类型） */
    value?: unknown | ((value: unknown) => unknown);
    /** 是否必填（用于required类型） */
    required?: boolean;
    /** 是否禁用（用于disabled类型） */
    disabled?: boolean;
    /** 是否可编辑（用于editable类型） */
    editable?: boolean;
  };
}

/**
 * 验证提示配置
 */
export interface ValidationToast {
  /** 提示消息 */
  message: string;
  /** 提示类型 */
  type: 'success' | 'warning' | 'error' | 'info';
  /** 关联的字段名称 */
  field?: string;
}

/**
 * 表单草稿配置
 */
interface DraftConfig {
  /** 是否启用草稿保存 */
  enabled?: boolean;
  /** 草稿存储key */
  storageKey?: string;
  /** 自动保存间隔（毫秒） */
  autoSaveInterval?: number;
  /** 最大草稿数量 */
  maxDrafts?: number;
  /** 草稿过期时间（毫秒） */
  expirationTime?: number;
}

/**
 * 表单版本配置
 */
interface VersionConfig {
  /** 是否启用版本对比 */
  enabled?: boolean;
  /** 当前版本 */
  currentVersion?: string;
  /** 历史版本列表 */
  history?: Array<{
    version: string;
    data: Record<string, unknown>;
    timestamp: number;
    user?: string;
  }>;
}

/**
 * 表单页模板属性
 */
export interface FormPageTemplateProps extends Omit<BoxProps, 'onSubmit'> {
  // 页面信息
  title: string;
  subtitle?: string;
  breadcrumbs?: BreadcrumbItem[];
  /** 是否启用自动面包屑（默认启用） */
  autoBreadcrumbs?: boolean;

  // 表单配置
  sections: FormSection[];
  schema?: z.ZodType;
  defaultValues?: Record<string, unknown>;

  // 状态
  loading?: boolean;
  submitting?: boolean;
  error?: string;
  success?: string;

  // 操作
  onSubmit: (data: unknown) => Promise<void> | void;
  onCancel?: () => void;
  onReset?: () => void;
  submitText?: string;
  cancelText?: string;
  resetText?: string;

  // 布局
  columns?: number;
  stickyFooter?: boolean;

  // 子组件
  headerContent?: React.ReactNode;
  footerContent?: React.ReactNode;

  // ============ 新增功能 ============

  /** 字段联动配置 */
  dependencies?: FieldDependency[];
  /** 字段联动变化回调 */
  onDependencyChange?: (field: string, value: unknown, form: UseFormReturn) => void;
  /** 验证提示配置 */
  validationToasts?: ValidationToast[];
  /** 是否显示实时验证提示 */
  showValidationHints?: boolean;
  /** 自定义验证消息映射 */
  customValidationMessages?: Record<string, string>;
  /** 表单草稿配置 */
  draftConfig?: DraftConfig;
  /** 表单版本配置 */
  versionConfig?: VersionConfig;
  /** 是否显示字段分组标签 */
  showGroupTabs?: boolean;
  /** 是否显示表单进度条 */
  showProgress?: boolean;
  /** 表单模式 */
  mode?: 'create' | 'edit' | 'view';
  /** 权限配置 */
  permissions?: {
    canEdit?: boolean;
    canDelete?: boolean;
    canViewHistory?: boolean;
  };
  /**
   * 查看态点击「编辑」的回调。
   * 不传则不渲染编辑按钮——mode 是受控 prop，模板自己无法切态，
   * 之前这里挂的是空 onClick，点了没有任何反应。
   */
  onEdit?: () => void;
  /**
   * 关闭错误/成功提示的回调。
   * 不传则不渲染关闭按钮（提示状态由使用方持有，模板无法自行清空）。
   */
  onDismissAlert?: () => void;

  /** 返回兜底路由 */
  backHref?: string;
  /** 返回回调 */
  onBack?: () => void;
  /** 详情对象名，用于面包屑末端（表单页一般不需要，但可兼容） */
  detailItemName?: string;
}

// ============ 工具函数 ============

/**
 * 从localStorage读取草稿
 */
const loadDrafts = (key: string): Array<{ data: Record<string, unknown>; timestamp: number }> => {
  try {
    const stored = localStorage.getItem(`form:draft:${key}`);
    if (stored) {
      return JSON.parse(stored);
    }
  } catch {
    // ignore
  }
  return [];
};

/**
 * 清除草稿
 */
const clearDrafts = (key: string): void => {
  try {
    localStorage.removeItem(`form:draft:${key}`);
  } catch {
    // ignore
  }
};

// ============ 表单页模板组件 ============

/**
 * 表单页模板组件
 * 提供完整的表单页面布局，包括字段联动、文件上传、实时验证、草稿保存、版本对比等功能
 *
 * @example
 * ```tsx
 * <FormPageTemplate
 *   title="创建用户"
 *   sections={[
 *     {
 *       id: 'basic',
 *       title: '基本信息',
 *       fields: [
 *         { name: 'name', label: '姓名', type: 'text', required: true },
 *         { name: 'avatar', label: '头像', type: 'image' },
 *       ],
 *     },
 *   ]}
 *   dependencies={[
 *     {
 *       sourceField: 'type',
 *       targetField: 'category',
 *       type: 'options',
 *       condition: { type: 'equals', value: 'business' },
 *       effect: { options: businessCategories },
 *     },
 *   ]}
 *   draftConfig={{ enabled: true, storageKey: 'user-form' }}
 *   showProgress
 *   onSubmit={handleSubmit}
 * />
 * ```
 */
export const FormPageTemplate: React.FC<FormPageTemplateProps> = ({
  title,
  subtitle,
  breadcrumbs,
  autoBreadcrumbs = true,
  sections,
  schema,
  defaultValues,
  loading,
  submitting,
  error,
  success,
  onSubmit,
  onCancel,
  onReset,
  submitText = i18n.t('templates.form_page_template.k0'),
  cancelText = i18n.t('templates.form_page_template.k1'),
  resetText = i18n.t('templates.form_page_template.k2'),
  columns = 3,
  stickyFooter = true,
  headerContent,
  footerContent,
  // 新增属性
  dependencies = [],
  onDependencyChange,
  validationToasts = [],
  showValidationHints = true,
  customValidationMessages = {},
  draftConfig,
  showGroupTabs = false,
  showProgress = false,
  mode = 'edit',
  permissions = { canEdit: true, canDelete: false, canViewHistory: false },
  onEdit,
  onDismissAlert,
  backHref,
  onBack,
  detailItemName,
  ...props
}) => {
  const { expandedSections, toggleSection } = useFormSections({ sections });

  const {
    fieldVisibility,
    setFieldVisibility,
    dynamicOptions,
    setDynamicOptions,
    dynamicRequired,
    setDynamicRequired,
    dynamicDisabled,
    setDynamicDisabled,
    dynamicEditable,
    setDynamicEditable,
  } = useFormDynamicFields({ sections });

  const {
    validationHint,
    setValidationHint,
    showHint,
    setShowHint,
    drafts,
    setDrafts,
    showDraftDialog,
    setShowDraftDialog,
    saveDraft,
    currentGroup,
    setCurrentGroup,
  } = useFormMisc();

  // 表单初始化
  const resolver: Resolver | undefined = schema
    ? (zodResolver(schema as never) as unknown as Resolver)
    : undefined;
  const methods = useForm({
    resolver,
    defaultValues: defaultValues || {},
    mode: 'onBlur',
  });

  const {
    control,
    handleSubmit,
    reset,
    watch,
    setValue,
    getValues,
    formState: { errors, isDirty, dirtyFields },
  } = methods;

  // 异步详情页：数据到达前 defaultValues 为空，useForm 只在首次挂载时读取默认值。
  // 这里按「数据签名」补一次 reset，避免详情已返回但表单仍为空白；用户已输入后不再覆盖。
  const defaultValuesSignature = useMemo(
    () => (defaultValues ? JSON.stringify(defaultValues) : ''),
    [defaultValues]
  );
  const appliedDefaultValues = useRef(false);
  const lastDefaultValuesSignature = useRef('');
  useEffect(() => {
    if (loading || !defaultValues) return;
    if (
      appliedDefaultValues.current &&
      defaultValuesSignature === lastDefaultValuesSignature.current
    ) {
      return;
    }
    if (appliedDefaultValues.current && isDirty) return;
    reset(defaultValues);
    appliedDefaultValues.current = true;
    lastDefaultValuesSignature.current = defaultValuesSignature;
  }, [defaultValues, defaultValuesSignature, isDirty, loading, reset]);

  // 监听表单值变化，处理字段联动
  const formValues = watch();

  // 计算表单进度
  const formProgress = useMemo(() => {
    if (!showProgress) return 0;

    const allFields = sections.flatMap((s) => s.fields);
    const requiredFields = allFields.filter((f) => f.required || dynamicRequired[f.name]);
    if (requiredFields.length === 0) return 100;

    const filledRequiredFields = requiredFields.filter((f) => {
      const value = formValues[f.name];
      return value !== undefined && value !== null && value !== '';
    });

    return Math.round((filledRequiredFields.length / requiredFields.length) * 100);
  }, [sections, formValues, dynamicRequired, showProgress]);

  // 获取所有分组
  const groups = useMemo(() => {
    const groupSet = new Set<string>();
    sections.forEach((section) => {
      section.fields.forEach((field) => {
        if (field.group) {
          groupSet.add(field.group);
        }
      });
    });
    return Array.from(groupSet);
  }, [sections]);

  // 加载草稿
  useEffect(() => {
    if (draftConfig?.enabled && draftConfig.storageKey) {
      const savedDrafts = loadDrafts(draftConfig.storageKey);
      setDrafts(savedDrafts);

      // 如果有草稿且表单为空，自动加载最新草稿
      if (savedDrafts.length > 0 && !defaultValues) {
        const latestDraft = savedDrafts[0];
        reset(latestDraft.data);
      }
    }
  }, [draftConfig, defaultValues, reset]);

  // 自动保存草稿
  useEffect(() => {
    if (!draftConfig?.enabled || !draftConfig.storageKey || !draftConfig.autoSaveInterval) {
      return;
    }

    const storageKey = draftConfig.storageKey as string;
    const maxDrafts = draftConfig.maxDrafts || 5;

    const interval = setInterval(() => {
      if (isDirty) {
        const currentValues = getValues();
        saveDraft(storageKey, currentValues, maxDrafts);
      }
    }, draftConfig.autoSaveInterval);

    return () => clearInterval(interval);
  }, [draftConfig, isDirty, getValues]);

  // 处理字段联动
  useEffect(() => {
    if (dependencies.length === 0) return;

    dependencies.forEach((dep) => {
      const sourceValue = formValues[dep.sourceField];
      let conditionMet = false;

      switch (dep.condition.type) {
        case 'equals':
          conditionMet = sourceValue === dep.condition.value;
          break;
        case 'notEquals':
          conditionMet = sourceValue !== dep.condition.value;
          break;
        case 'contains':
          conditionMet = Array.isArray(sourceValue)
            ? sourceValue.includes(dep.condition.value)
            : String(sourceValue).includes(String(dep.condition.value));
          break;
        case 'notEmpty':
          conditionMet = sourceValue !== undefined && sourceValue !== null && sourceValue !== '';
          break;
        case 'empty':
          conditionMet = sourceValue === undefined || sourceValue === null || sourceValue === '';
          break;
        case 'greaterThan':
          conditionMet = Number(sourceValue) > Number(dep.condition.value);
          break;
        case 'lessThan':
          conditionMet = Number(sourceValue) < Number(dep.condition.value);
          break;
      }

      if (conditionMet) {
        switch (dep.type) {
          case 'visibility':
            setFieldVisibility((prev) => ({
              ...prev,
              [dep.targetField]: dep.effect.visible ?? true,
            }));
            break;
          case 'options':
            if (dep.effect.options) {
              const newOptions =
                typeof dep.effect.options === 'function'
                  ? dep.effect.options(sourceValue)
                  : dep.effect.options;
              setDynamicOptions((prev) => ({
                ...prev,
                [dep.targetField]: newOptions!,
              }));
            }
            break;
          case 'value':
            if (dep.effect.value) {
              const newValue =
                typeof dep.effect.value === 'function'
                  ? dep.effect.value(sourceValue)
                  : dep.effect.value;
              setValue(dep.targetField, newValue);
            }
            break;
          case 'required':
            setDynamicRequired((prev) => ({
              ...prev,
              [dep.targetField]: dep.effect.required ?? false,
            }));
            break;
          case 'disabled':
            setDynamicDisabled((prev) => ({
              ...prev,
              [dep.targetField]: dep.effect.disabled ?? false,
            }));
            break;
          case 'editable':
            setDynamicEditable((prev) => ({
              ...prev,
              [dep.targetField]: dep.effect.editable ?? true,
            }));
            break;
        }
      } else if (dep.type === 'visibility' && dep.effect.visible === false) {
        setFieldVisibility((prev) => ({
          ...prev,
          [dep.targetField]: true,
        }));
      }
    });

    // 触发外部联动变化回调
    Object.keys(formValues).forEach((field) => {
      onDependencyChange?.(field, formValues[field], methods);
    });
  }, [formValues, dependencies, setValue, onDependencyChange, methods]);

  // 显示验证提示
  const displayValidationHint = useCallback((toast: ValidationToast) => {
    setValidationHint(toast);
    setShowHint(true);
    if (toast.type === 'success' || toast.type === 'info') {
      setTimeout(() => setShowHint(false), 3000);
    }
  }, []);

  // 处理提交
  const handleFormSubmit = useCallback(
    async (data: unknown) => {
      try {
        // 过滤掉不可见字段的数据
        const visibleData: Record<string, unknown> = {};
        Object.keys(data as object).forEach((key) => {
          if (fieldVisibility[key] !== false) {
            visibleData[key] = (data as unknown as Record<string, unknown>)[key];
          }
        });

        // 显示成功提示
        if (validationToasts.length > 0) {
          const successToast = validationToasts.find((t) => t.type === 'success');
          if (successToast) {
            displayValidationHint(successToast);
          }
        }

        await onSubmit(visibleData);

        // 清除草稿
        if (draftConfig?.enabled && draftConfig.storageKey) {
          clearDrafts(draftConfig.storageKey);
          setDrafts([]);
        }
      } catch (err: unknown) {
        const errorToast = validationToasts.find((t) => t.type === 'error');
        if (errorToast) {
          displayValidationHint(errorToast);
        } else {
          // 页面未显式提示时给一次兜底反馈，避免“点保存没反应”。
          displayValidationHint({
            message:
              err instanceof Error && err.message.trim()
                ? err.message
                : i18n.t('templates.form_page_template.k3'),
            type: 'error',
          });
        }
        logger.error('Form submit error:', err);
      }
    },
    [onSubmit, fieldVisibility, validationToasts, displayValidationHint, draftConfig]
  );

  // 处理重置
  const handleReset = useCallback(() => {
    reset();
    onReset?.();

    // 清除草稿
    if (draftConfig?.enabled && draftConfig.storageKey) {
      clearDrafts(draftConfig.storageKey);
      setDrafts([]);
    }
  }, [reset, onReset, draftConfig]);

  // 加载草稿
  const handleLoadDraft = useCallback(
    (draft: { data: Record<string, unknown>; timestamp: number }) => {
      reset(draft.data);
      setShowDraftDialog(false);
      displayValidationHint({
        message: `${i18n.t('components.form_page_template.k0')}${new Date(draft.timestamp).toLocaleString()}）`,
        type: 'info',
      });
    },
    [reset, displayValidationHint]
  );

  // 切换区块展开已移至 useFormSections hook

  // 获取字段验证错误消息
  const getErrorMessage = (fieldName: string, _field: FormField): string => {
    const fieldError = errors[fieldName];
    if (!fieldError) return '';

    const error = fieldError as { message?: string };
    let message = error?.message || i18n.t('templates.form_page_template.k3');

    // 使用自定义验证消息
    if (customValidationMessages[fieldName]) {
      message = customValidationMessages[fieldName];
    }

    return message;
  };

  // 渲染字段
  const renderField = (field: FormField) => {
    // 检查字段可见性
    if (fieldVisibility[field.name] === false) {
      return null;
    }

    // 检查分组过滤
    if (showGroupTabs && currentGroup !== 'all' && field.group !== currentGroup) {
      return null;
    }

    const fieldError = errors[field.name];
    const errorMessage = getErrorMessage(field.name, field);
    const isRequired = dynamicRequired[field.name] || field.required;
    const options = dynamicOptions[field.name] || field.options;
    const isDisabled =
      dynamicDisabled[field.name] || field.disabled || submitting || mode === 'view';
    const isEditable = dynamicEditable[field.name] && permissions.canEdit && mode !== 'view';

    const commonProps = {
      label: field.label,
      placeholder: field.placeholder,
      disabled: isDisabled || !isEditable,
      error: !!fieldError,
      helperText: errorMessage || field.helperText,
      size: 'small' as const,
      fullWidth: true,
    };

    return (
      <Box
        key={field.name}
        sx={{ position: 'relative' }}
      >
        {field.tooltip && (
          <Tooltip
            title={field.tooltip}
            placement='top'
          >
            <IconButton
              size='small'
              sx={{ position: 'absolute', top: 0, right: 0 }}
              aria-label={i18n.t('templates.form_page_template.k4')}
            >
              <Info style={iconSm} />
            </IconButton>
          </Tooltip>
        )}

        {dirtyFields[field.name] && (
          <Chip
            label={i18n.t('templates.form_page_template.k5')}
            size='small'
            color='primary'
            sx={{
              position: 'absolute',
              top: -8,
              right: field.tooltip ? 32 : 0,
            }}
          />
        )}

        <Controller
          name={field.name}
          control={control}
          defaultValue={(defaultValues?.[field.name] as unknown) ?? field.defaultValue ?? ''}
          rules={{
            required: isRequired
              ? `${field.label}${i18n.t('components.form_page_template.k1')}`
              : false,
          }}
          render={({ field: controllerField }) => {
            switch (field.type) {
              case 'textarea':
                return (
                  <TextField
                    {...commonProps}
                    {...controllerField}
                    multiline
                    rows={field.rows || 4}
                    required={isRequired}
                  />
                );

              case 'select':
                return (
                  <TextField
                    {...commonProps}
                    {...controllerField}
                    select
                    required={isRequired}
                  >
                    <option value=''>{i18n.t('templates.form_page_template.k6')}</option>
                    {options?.map((option) => (
                      <option
                        key={String(option.value)}
                        value={option.value as string}
                      >
                        {option.label}
                      </option>
                    ))}
                  </TextField>
                );

              case 'number':
                return (
                  // 保持字符串值：各页面 schema 均为 z.string()（提交前自行 parseFloat），
                  // 若强转 Number 会导致 zod 校验报 "expected string, received number"
                  <TextField
                    {...commonProps}
                    {...controllerField}
                    type='number'
                    required={isRequired}
                  />
                );

              case 'date':
                return (
                  <TextField
                    {...commonProps}
                    {...controllerField}
                    type='date'
                    required={isRequired}
                    slotProps={{
                      inputLabel: { shrink: true },
                    }}
                  />
                );

              case 'email':
                return (
                  <TextField
                    {...commonProps}
                    {...controllerField}
                    type='email'
                    autoComplete='email'
                    required={isRequired}
                  />
                );

              case 'password':
                return (
                  <TextField
                    {...commonProps}
                    {...controllerField}
                    type='password'
                    autoComplete='new-password'
                    required={isRequired}
                  />
                );

              case 'switch':
                return (
                  <FormControl error={!!fieldError}>
                    <FormLabel>
                      {field.label}
                      {isRequired && (
                        <Typography
                          component='span'
                          color='error'
                        >
                          *
                        </Typography>
                      )}
                    </FormLabel>
                    <Box sx={{ mt: 1 }}>
                      <Controller
                        name={field.name}
                        control={control}
                        defaultValue={field.defaultValue ?? false}
                        render={({ field: switchField }) => (
                          <Switch
                            checked={Boolean(switchField.value)}
                            onChange={(e) => switchField.onChange(e.target.checked)}
                            disabled={isDisabled}
                          />
                        )}
                      />
                    </Box>
                    {(errorMessage || field.helperText) && (
                      <FormHelperText>{errorMessage || field.helperText}</FormHelperText>
                    )}
                  </FormControl>
                );

              case 'checkbox':
                return (
                  <FormControl error={!!fieldError}>
                    <FormLabel>
                      {field.label}
                      {isRequired && (
                        <Typography
                          component='span'
                          color='error'
                        >
                          *
                        </Typography>
                      )}
                    </FormLabel>
                    <Box sx={{ mt: 1 }}>
                      <Controller
                        name={field.name}
                        control={control}
                        defaultValue={field.defaultValue ?? false}
                        render={({ field: checkboxField }) => (
                          <Checkbox
                            checked={Boolean(checkboxField.value)}
                            onChange={(e) => checkboxField.onChange(e.target.checked)}
                            disabled={isDisabled}
                          />
                        )}
                      />
                    </Box>
                    {(errorMessage || field.helperText) && (
                      <FormHelperText>{errorMessage || field.helperText}</FormHelperText>
                    )}
                  </FormControl>
                );

              case 'file':
                return (
                  <Box>
                    <FormLabel sx={{ mb: 1, display: 'block' }}>
                      {field.label}
                      {isRequired && (
                        <Typography
                          component='span'
                          color='error'
                        >
                          *
                        </Typography>
                      )}
                    </FormLabel>
                    <Controller
                      name={field.name}
                      control={control}
                      defaultValue={(field.defaultValue as string[]) ?? []}
                      render={({ field: fileField }) => (
                        <FileUpload
                          value={(fileField.value as string[]) ?? []}
                          onChange={fileField.onChange}
                          maxCount={field.uploadConfig?.maxCount}
                          accept={field.uploadConfig?.accept}
                          maxSize={field.uploadConfig?.maxSize}
                          disabled={isDisabled}
                        />
                      )}
                    />
                    {(errorMessage || field.helperText) && (
                      <FormHelperText error={!!fieldError}>
                        {errorMessage || field.helperText}
                      </FormHelperText>
                    )}
                  </Box>
                );

              case 'image':
                return (
                  <Box>
                    <FormLabel sx={{ mb: 1, display: 'block' }}>
                      {field.label}
                      {isRequired && (
                        <Typography
                          component='span'
                          color='error'
                        >
                          *
                        </Typography>
                      )}
                    </FormLabel>
                    <Controller
                      name={field.name}
                      control={control}
                      defaultValue={(field.defaultValue as string[]) ?? []}
                      render={({ field: imageField }) => (
                        <ImageUpload
                          value={(imageField.value as string[]) ?? []}
                          onChange={imageField.onChange}
                          maxCount={field.imageConfig?.maxCount}
                          disabled={isDisabled}
                        />
                      )}
                    />
                    {(errorMessage || field.helperText) && (
                      <FormHelperText error={!!fieldError}>
                        {errorMessage || field.helperText}
                      </FormHelperText>
                    )}
                  </Box>
                );

              case 'autocomplete':
                return (
                  <TextField
                    {...commonProps}
                    {...controllerField}
                    select
                    required={isRequired}
                  >
                    <option value=''>{i18n.t('templates.form_page_template.k7')}</option>
                    {options?.map((option) => (
                      <option
                        key={String(option.value)}
                        value={option.value as string}
                      >
                        {option.label}
                      </option>
                    ))}
                  </TextField>
                );

              default:
                return (
                  <TextField
                    {...commonProps}
                    {...controllerField}
                    required={isRequired}
                  />
                );
            }
          }}
        />
      </Box>
    );
  };

  // 渲染区块
  const renderSection = (section: FormSection) => {
    const isExpanded = expandedSections.has(section.id);

    return (
      <Paper
        key={section.id}
        sx={{ borderRadius: 'var(--radius-lg, 12px)', mb: 3, overflow: 'hidden' }}
      >
        {/* 区块标题 */}
        <Box
          sx={{
            p: 2,
            borderBottom: 1,
            borderColor: 'divider',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            cursor: section.collapsible ? 'pointer' : 'default',
            bgcolor: section.color ? `${section.color}.50` : 'inherit',
          }}
          onClick={() => section.collapsible && toggleSection(section.id)}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            {section.icon && (
              <Box
                sx={{
                  color: section.color ? `${section.color}.main` : 'inherit',
                }}
              >
                {section.icon}
              </Box>
            )}
            <Box>
              <Typography
                variant='subtitle1'
                sx={{ fontWeight: 600 }}
              >
                {section.title}
                {section.fields.some((f) => dynamicRequired[f.name] || f.required) && (
                  <Typography
                    component='span'
                    color='error'
                    sx={{ ml: 0.5 }}
                  >
                    *
                  </Typography>
                )}
              </Typography>
              {section.description && (
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {section.description}
                </Typography>
              )}
            </Box>
          </Box>
          {section.collapsible && (
            <IconButton
              size='small'
              aria-label={i18n.t('templates.form_page_template.k8')}
            >
              {isExpanded ? <ChevronUp style={iconMd} /> : <ChevronDown style={iconMd} />}
            </IconButton>
          )}
        </Box>

        {/* 区块内容 */}
        <Collapse in={isExpanded}>
          <Box sx={{ p: 3 }}>
            {section.content ? (
              section.content
            ) : loading ? (
              <Grid
                container
                spacing={2}
              >
                {section.fields.map((field) => (
                  <Grid
                    key={field.name}
                    md={Math.floor(12 / columns) * (field.span || 1)}
                    size={{ xs: 12, sm: 6 }}
                  >
                    <Skeleton
                      variant='rectangular'
                      height={56}
                      sx={{ borderRadius: 'var(--radius-md, 8px)' }}
                    />
                  </Grid>
                ))}
              </Grid>
            ) : (
              <Grid
                container
                spacing={2}
              >
                {section.fields.map((field) => (
                  <Grid
                    key={field.name}
                    md={Math.floor(12 / columns) * (field.span || 1)}
                    size={{ xs: 12, sm: 6 }}
                  >
                    {renderField(field)}
                  </Grid>
                ))}
              </Grid>
            )}
          </Box>
        </Collapse>
      </Paper>
    );
  };

  // 渲染分组标签
  const renderGroupTabs = () => {
    if (!showGroupTabs || groups.length === 0) return null;

    return (
      <Tabs
        value={currentGroup}
        onChange={(_e, newValue) => setCurrentGroup(newValue)}
        sx={{ mb: 2 }}
      >
        <Tab
          label={i18n.t('templates.form_page_template.k9')}
          value='all'
        />
        {groups.map((group) => (
          <Tab
            key={group}
            label={group}
            value={group}
          />
        ))}
      </Tabs>
    );
  };

  // 渲染进度条
  const renderProgress = () => {
    if (!showProgress) return null;

    return (
      <Box sx={{ mb: 3 }}>
        <Box
          sx={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            mb: 1,
          }}
        >
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('components.form_page_template.progress')}
          </Typography>
          <Typography
            variant='body2'
            sx={{
              fontWeight: 'bold',
              color: formProgress === 100 ? 'success.main' : 'primary.main',
            }}
          >
            {formProgress}%
          </Typography>
        </Box>
        <LinearProgress
          variant='determinate'
          value={formProgress}
          color={formProgress === 100 ? 'success' : 'primary'}
          sx={{ borderRadius: 'var(--radius-sm, 4px)', height: 8 }}
        />
      </Box>
    );
  };

  // 渲染草稿按钮
  const renderDraftButton = () => {
    if (!draftConfig?.enabled || drafts.length === 0) return null;

    return (
      <Tooltip
        title={i18n.t('components.form_page_template.draft_count', { count: drafts.length })}
      >
        <Button
          variant='outlined'
          size='small'
          onClick={() => setShowDraftDialog(true)}
          startIcon={<FileText style={iconSm} />}
        >
          {i18n.t('components.form_page_template.draft_button', { count: drafts.length })}
        </Button>
      </Tooltip>
    );
  };

  // 渲染底部操作栏
  const renderFooter = () => (
    <Paper
      sx={{
        p: 2,
        borderRadius: 'var(--radius-lg, 12px)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 2,
        position: stickyFooter ? 'sticky' : 'static',
        bottom: stickyFooter ? 0 : 'auto',
        zIndex: (theme) => theme.zIndex.contentLayer,
        mt: 3,
      }}
    >
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
        {isDirty && (
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {i18n.t('components.form_page_template.k1')}
          </Typography>
        )}
        {showValidationHints && Object.keys(errors).length > 0 && (
          <Tooltip title={i18n.t('templates.form_page_template.k10')}>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                color: 'error.main',
              }}
            >
              <AlertCircle style={iconSm} />
              <Typography
                variant='caption'
                sx={{ ml: 0.5 }}
              >
                {Object.keys(errors).length}
                {i18n.t('components.form_page_template.k1')}
              </Typography>
            </Box>
          </Tooltip>
        )}
        {renderDraftButton()}
      </Box>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        {mode === 'view' && permissions.canEdit && onEdit && (
          <Button
            variant='outlined'
            onClick={onEdit}
            startIcon={<Unlock style={iconSm} />}
          >
            {i18n.t('components.form_page_template.k2')}
          </Button>
        )}
        {mode !== 'view' && onCancel && (
          <Button
            variant='outlined'
            onClick={onCancel}
            disabled={submitting}
            startIcon={<X style={iconSm} />}
          >
            {cancelText}
          </Button>
        )}
        {mode !== 'view' && onReset && (
          <Button
            variant='text'
            onClick={handleReset}
            disabled={submitting || !isDirty}
            startIcon={<RotateCcw style={iconSm} />}
          >
            {resetText}
          </Button>
        )}
        {mode !== 'view' && (
          <Button
            type='submit'
            variant='contained'
            disabled={submitting || loading}
            startIcon={
              submitting ? (
                <Skeleton
                  variant='circular'
                  width={16}
                  height={16}
                />
              ) : (
                <Save style={iconSm} />
              )
            }
          >
            {submitting ? i18n.t('components.form_page_template.k4') : submitText}
          </Button>
        )}
      </Box>
    </Paper>
  );

  return (
    <FormProvider {...methods}>
      <Box {...props}>
        {/* 页面头部 */}
        <PageHeader
          title={title}
          subtitle={subtitle}
          breadcrumbs={breadcrumbs}
          autoBreadcrumbs={autoBreadcrumbs}
          loading={loading}
          backButton={
            backHref || onBack
              ? {
                  href: backHref,
                  onClick: onBack,
                }
              : undefined
          }
          detailItemName={detailItemName}
        >
          {headerContent}
        </PageHeader>

        {/* 进度条 */}
        {renderProgress()}

        {/* 分组标签 */}
        {renderGroupTabs()}

        {/* 错误提示 */}
        {error && (
          <Alert
            severity='error'
            sx={{ mb: 3 }}
            icon={<AlertCircle style={iconLg} />}
            action={
              onDismissAlert ? (
                <IconButton
                  size='small'
                  onClick={onDismissAlert}
                  aria-label={i18n.t('templates.form_page_template.k11')}
                >
                  <X style={iconSm} />
                </IconButton>
              ) : undefined
            }
          >
            {error}
          </Alert>
        )}

        {/* 成功提示 */}
        {success && (
          <Alert
            severity='success'
            sx={{ mb: 3 }}
            icon={<CheckCircle style={iconLg} />}
            action={
              onDismissAlert ? (
                <IconButton
                  size='small'
                  onClick={onDismissAlert}
                  aria-label={i18n.t('templates.form_page_template.k12')}
                >
                  <X style={iconSm} />
                </IconButton>
              ) : undefined
            }
          >
            {success}
          </Alert>
        )}

        {/* 表单（noValidate：禁用浏览器原生校验气泡，统一走 RHF/zod 内联错误） */}
        <form
          noValidate
          onSubmit={handleSubmit(handleFormSubmit)}
        >
          {sections.map(renderSection)}
          {renderFooter()}
        </form>

        {/* 自定义底部内容 */}
        {footerContent}

        {/* 验证提示 Snackbar */}
        <Snackbar
          open={showHint}
          autoHideDuration={3000}
          onClose={() => setShowHint(false)}
          anchorOrigin={{
            vertical: 'top' as const,
            horizontal: 'center' as const,
          }}
        >
          <MuiAlert
            severity={validationHint?.type || 'info'}
            onClose={() => setShowHint(false)}
            icon={
              validationHint?.type === 'success' ? (
                <CheckCircle style={iconLg} />
              ) : validationHint?.type === 'warning' ? (
                <AlertTriangle style={iconLg} />
              ) : validationHint?.type === 'error' ? (
                <AlertCircle style={iconLg} />
              ) : (
                <Info style={iconLg} />
              )
            }
          >
            {validationHint?.message}
          </MuiAlert>
        </Snackbar>

        {/* 草稿选择对话框 */}
        {showDraftDialog && (
          <Paper sx={{ p: 3, maxWidth: 400, mx: 'auto', mt: 2 }}>
            <Typography
              variant='subtitle1'
              sx={{ mb: 2, fontWeight: 600 }}
            >
              {i18n.t('components.form_page_template.k3')}
            </Typography>
            {drafts.map((draft, index) => (
              <Box
                key={index}
                sx={{
                  p: 2,
                  mb: 1,
                  borderRadius: 'var(--radius-sm, 4px)',
                  border: '1px solid',
                  borderColor: 'divider',
                  cursor: 'pointer',
                  '&:hover': {
                    bgcolor: 'action.hover',
                  },
                }}
                onClick={() => handleLoadDraft(draft)}
              >
                <Typography variant='body2'>
                  {i18n.t('components.form_page_template.index1_0')}
                </Typography>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {new Date(draft.timestamp).toLocaleString()}
                </Typography>
              </Box>
            ))}
            <Button
              fullWidth
              variant='outlined'
              onClick={() => setShowDraftDialog(false)}
            >
              {i18n.t('components.form_page_template.k4')}
            </Button>
          </Paper>
        )}
      </Box>
    </FormProvider>
  );
};

export default FormPageTemplate;
