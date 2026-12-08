import React, { useCallback } from 'react';
import {
  TextField,
  Select,
  MenuItem,
  FormControl,
  FormControlLabel,
  FormLabel,
  Checkbox,
  Card,
  CardContent,
  CardHeader,
  InputLabel,
  Box,
  Button,
  Autocomplete,
  Typography,
  Chip,
} from '@mui/material';
import i18n from '@/i18n';
import FormField from './FormField';
import { DatePicker } from '@mui/x-date-pickers/DatePicker';
import { TimePicker } from '@mui/x-date-pickers/TimePicker';
import { LocalizationProvider } from '@mui/x-date-pickers/LocalizationProvider';
import { AdapterDayjs } from '@mui/x-date-pickers/AdapterDayjs';
import { enUS, zhCN } from '@mui/x-date-pickers/locales';
import dayjs from 'dayjs';

export type ValidationRule<T extends Record<string, unknown> = Record<string, unknown>> =
  | {
      type: 'required';
      message?: string;
    }
  | {
      type: 'minLength';
      value: number;
      message?: string;
    }
  | {
      type: 'maxLength';
      value: number;
      message?: string;
    }
  | {
      type: 'min';
      value: number;
      message?: string;
    }
  | {
      type: 'max';
      value: number;
      message?: string;
    }
  | {
      type: 'pattern';
      value: RegExp;
      message?: string;
    }
  | {
      type: 'email';
      message?: string;
    }
  | {
      type: 'url';
      message?: string;
    }
  | {
      type: 'phone';
      message?: string;
    }
  | {
      type: 'custom';
      validate: (value: unknown, formValues: T) => string | null;
      message?: string;
    };

type FieldVisibility<T extends Record<string, unknown> = Record<string, unknown>> =
  boolean | ((values: T) => boolean);

type FieldDisabled<T extends Record<string, unknown> = Record<string, unknown>> =
  boolean | ((values: T) => boolean);

export interface FormFieldConfig<T extends Record<string, unknown> = Record<string, unknown>> {
  name: string;
  label: string;
  type:
    | 'text'
    | 'tags'
    | 'email'
    | 'password'
    | 'number'
    | 'textarea'
    | 'select'
    | 'autocomplete'
    | 'checkbox'
    | 'checkbox-group'
    | 'radio'
    | 'date'
    | 'datetime'
    | 'time'
    | 'file'
    | 'switch';
  placeholder?: string;
  required?: boolean | ((values: T) => boolean);
  disabled?: FieldDisabled<T>;
  /** date 字段提交格式：默认 YYYY-MM-DD；iso-datetime 用于 chrono DateTime<Utc> */
  valueFormat?: 'date' | 'iso-datetime';
  visible?: FieldVisibility<T>;
  defaultValue?: unknown;
  options?: { value: string | number; label: string }[];
  optionsAsync?: (search: string) => Promise<{ value: string | number; label: string }[]>;
  validation?: ValidationRule<T>[];
  colSpan?: number;
  dependsOn?: string[];
  onChange?: (name: string, value: unknown, values: T) => void;
  render?: (props: {
    name: string;
    value: unknown;
    onChange: (value: unknown) => void;
    isRequired: boolean;
    isDisabled: boolean;
    errors: Record<string, string>;
    formValues: T;
  }) => React.ReactNode;
}

type FormBuilderMode = 'create' | 'edit' | 'view';

/** 表单分组配置 */
export interface FormSectionConfig {
  title: string;
  fields: string[];
}

interface FormBuilderConfig<T extends Record<string, unknown> = Record<string, unknown>> {
  fields: FormFieldConfig<T>[];
  onSubmit: (values: T) => Promise<void> | void;
  submitLabel?: string;
  resetLabel?: string;
  showReset?: boolean;
  title?: string;
  initialValues?: Partial<T>;
  colCount?: number;
  onFieldChange?: (name: string, value: unknown, values: T) => void;
  /** 提交成功后回调（onSubmit 不抛异常即视为成功） */
  onSubmitSuccess?: () => void;
  /** 重置/取消按钮回调，默认只清空表单 */
  onReset?: () => void;
  /** 表单模式：create=新建（默认）, edit=编辑（字段级 disabled 生效）, view=只读（全部禁用，隐藏提交按钮） */
  mode?: FormBuilderMode;
  /** 表单分组配置 */
  formSections?: FormSectionConfig[];
  /** 父级 mutation 是否提交中：提交/重置按钮禁用，避免重复提交（A-09） */
  isSubmitting?: boolean;
  /** 提交中文案，缺省取 common.submitting */
  submittingLabel?: string;
}

export default function FormBuilder<T extends Record<string, unknown> = Record<string, unknown>>({
  fields,
  onSubmit,
  submitLabel = i18n.t('shared.form_builder.k0'),
  resetLabel = i18n.t('shared.form_builder.k1'),
  showReset = true,
  title,
  initialValues = {},
  colCount = 2,
  onFieldChange,
  onSubmitSuccess,
  onReset,
  mode = 'create',
  formSections,
  isSubmitting = false,
  submittingLabel = i18n.t('common.submitting'),
}: FormBuilderConfig<T>) {
  const [values, setValues] = React.useState<T>(() => {
    const initial: Record<string, unknown> = {};
    fields.forEach((field) => {
      initial[field.name] =
        (initialValues as Record<string, unknown>)[field.name] ?? field.defaultValue ?? '';
    });
    return initial as T;
  });

  // 与 values 同步的最新值（供同步回调使用，避免异步闭包读到旧快照）
  const valuesRef = React.useRef<T>(values);
  valuesRef.current = values;

  const [errors, setErrors] = React.useState<Record<string, string>>({});
  // tags 字段的待确认输入草稿（回车/点击添加后才进 values）
  const [tagDrafts, setTagDrafts] = React.useState<Record<string, string>>({});
  // A-09：内部再兜一层提交锁。父级未传 isSubmitting 时（老调用方），
  // 也能防止连点两次把同一条数据提交两次。
  const [submitting, setSubmitting] = React.useState(false);
  const busy = isSubmitting || submitting;
  const [asyncOptions, setAsyncOptions] = React.useState<
    Record<string, { value: string | number; label: string }[]>
  >({});

  // ── 将字段默认值同步到父级（受控父级 values 缺失时） ──
  // 解决 WizardBuilder 等受控场景：FormBuilder 内部 state 已用 defaultValue 初始化，
  // 但父级 values 未同步，父级 required 校验读 values 会误报"必填项未填写"。
  React.useEffect(() => {
    fields.forEach((field) => {
      const parentValue = (initialValues as Record<string, unknown>)[field.name];
      if (parentValue === undefined || parentValue === null || parentValue === '') {
        const dv = field.defaultValue;
        if (dv !== undefined && dv !== null && dv !== '') {
          onFieldChange?.(field.name, dv, values);
        }
      }
    });
  }, []);

  const validateField = useCallback(
    (field: FormFieldConfig<T>, value: unknown, formValues: T): string => {
      const isRequired =
        typeof field.required === 'function'
          ? field.required(formValues)
          : (field.required ?? false);

      const isEmptyValue = Array.isArray(value) ? value.length === 0 : !value;
      if (isRequired && isEmptyValue) {
        return `${field.label}${i18n.t('components.form_builder.k0')}`;
      }

      if (field.validation) {
        const stringValue = String(value ?? '');

        for (const rule of field.validation) {
          switch (rule.type) {
            case 'required':
              if (!value) {
                return rule.message || `${field.label}${i18n.t('components.form_builder.k1')}`;
              }
              break;
            case 'minLength':
              if (stringValue.length < rule.value) {
                return (
                  rule.message ||
                  `${field.label}${i18n.t('components.form_builder.k2')}${rule.value}${i18n.t('components.form_builder.k3')}`
                );
              }
              break;
            case 'maxLength':
              if (stringValue.length > rule.value) {
                return (
                  rule.message ||
                  `${field.label}${i18n.t('components.form_builder.k4')}${rule.value}${i18n.t('components.form_builder.k5')}`
                );
              }
              break;
            case 'min':
              if (Number(value) < rule.value) {
                return (
                  rule.message ||
                  `${field.label}${i18n.t('components.form_builder.k6')}${rule.value}`
                );
              }
              break;
            case 'max':
              if (Number(value) > rule.value) {
                return (
                  rule.message ||
                  `${field.label}${i18n.t('components.form_builder.k7')}${rule.value}`
                );
              }
              break;
            case 'pattern':
              if (!rule.value.test(stringValue)) {
                return rule.message || `${field.label}${i18n.t('components.form_builder.k8')}`;
              }
              break;
            case 'email':
              const emailRegex = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
              if (!emailRegex.test(stringValue)) {
                return rule.message || `${field.label}${i18n.t('components.form_builder.k9')}`;
              }
              break;
            case 'url':
              try {
                new URL(stringValue);
              } catch {
                return rule.message || `${field.label}${i18n.t('components.form_builder.url_10')}`;
              }
              break;
            case 'phone':
              const phoneRegex = /^1[3-9]\d{9}$/;
              if (!phoneRegex.test(stringValue)) {
                return rule.message || `${field.label}${i18n.t('components.form_builder.k11')}`;
              }
              break;
            case 'custom':
              const customError = rule.validate(value, formValues);
              if (customError) {
                return customError;
              }
              break;
          }
        }
      }
      return '';
    },
    []
  );

  const handleChange = useCallback(
    (name: string, value: unknown) => {
      // 用 ref 取当前值，避免 setTimeout 里闭包拿到过期 values：
      // 向导/受控父级下连续改两个字段（如输入文本后立即勾选）时，
      // 异步回调会互相覆盖，导致父级 values 丢字段、下一步校验误报"请填写"。
      const currentValues = { ...valuesRef.current, [name]: value } as T;
      valuesRef.current = currentValues;

      setValues(currentValues);

      fields.forEach((field) => {
        if (field.dependsOn?.includes(name)) {
          const fieldErrors = validateField(
            field,
            currentValues[field.name as keyof T] as unknown,
            currentValues
          );
          setErrors((e) => ({ ...e, [field.name]: fieldErrors }));
        }
      });

      setErrors((prev) => ({ ...prev, [name]: '' }));

      const field = fields.find((f) => f.name === name);
      field?.onChange?.(name, value, currentValues);
      onFieldChange?.(name, value, currentValues);
    },
    [fields, validateField, onFieldChange]
  );

  const handleAsyncOptionsSearch = useCallback(
    async (fieldName: string, search: string) => {
      const field = fields.find((f) => f.name === fieldName);
      if (field?.optionsAsync) {
        const results = await field.optionsAsync(search);
        setAsyncOptions((prev) => ({ ...prev, [fieldName]: results }));
      }
    },
    [fields]
  );

  // T47：编辑已有数据时，autocomplete + optionsAsync 此前只在用户输入后才拉选项，
  // 而 Autocomplete 的 value 需要 options 里能匹配到同一个 value 才会显示名称，
  // 结果编辑表单里已选中的供应商显示为空。这里在挂载时对「已有值但选项未加载」
  // 的异步字段补拉一次空搜索，保证回显既有名称。
  React.useEffect(() => {
    fields.forEach((field) => {
      if (!field.optionsAsync) return;
      const current = (initialValues as Record<string, unknown>)[field.name];
      if (current === undefined || current === null || current === '') return;
      void handleAsyncOptionsSearch(field.name, '');
    });
    // 仅需要在首次挂载时预载一次
  }, []);

  const handleSubmit = useCallback(
    async (e: React.FormEvent) => {
      e.preventDefault();
      // A-09：提交中直接忽略重复提交（连点/回车重入）
      if (busy) return;
      const newErrors: Record<string, string> = {};

      fields.forEach((field) => {
        const isVisible =
          typeof field.visible === 'function' ? field.visible(values) : (field.visible ?? true);
        if (!isVisible) return;

        const error = validateField(field, values[field.name as keyof T] as unknown, values);
        if (error) newErrors[field.name] = error;
      });

      if (Object.keys(newErrors).length > 0) {
        setErrors(newErrors);
        return;
      }

      setSubmitting(true);
      try {
        // 空值清洗：未填写的字段（''/null/undefined）不随请求提交，
        // 避免后端强类型（DateTime/数值）反序列化空字符串失败返回 422
        const payload = Object.fromEntries(
          Object.entries(values).filter(([, v]) => v !== '' && v !== null && v !== undefined)
        );
        // 父级 onSubmit 应 await 真实请求：这样失败时弹窗不会被关掉，
        // 成功回调 onSubmitSuccess 也只在真正成功后才触发（A-08/A-09）
        await onSubmit(payload as T);
        onSubmitSuccess?.();
      } catch {
        // onSubmit 负责自己的错误处理
      } finally {
        setSubmitting(false);
      }
    },
    [busy, fields, values, validateField, onSubmit, onSubmitSuccess]
  );

  const handleReset = useCallback(() => {
    const initial: Record<string, unknown> = {};
    fields.forEach((field) => {
      initial[field.name] =
        (initialValues as Record<string, unknown>)[field.name] ?? field.defaultValue ?? '';
    });
    setValues(initial as T);
    setErrors({});
    setAsyncOptions({});
    onReset?.();
  }, [fields, initialValues, onReset]);

  /** view 模式取显示值：日期统一 yyyy-MM-dd HH:mm，选择项回显选项名，空值显示“—”。 */
  const formatViewValue = useCallback((field: FormFieldConfig<T>, raw: unknown): string => {
    if (raw === null || raw === undefined || raw === '') return '—';
    if (field.type === 'checkbox' || field.type === 'switch' || typeof raw === 'boolean') {
      return raw ? i18n.t('common.yes') : i18n.t('common.no');
    }
    if (field.type === 'date' || field.type === 'datetime') {
      // 后端 RFC3339 带 6 位微秒，先裁到毫秒再交给 dayjs，避免个别环境解析失败
      const text = String(raw).replace(/(\.\d{3})\d+(Z|[+-]\d{2}:?\d{2})$/, '$1$2');
      const parsed = dayjs(text);
      if (!parsed.isValid()) return text;
      return field.type === 'date'
        ? parsed.format('YYYY-MM-DD')
        : parsed.format('YYYY-MM-DD HH:mm');
    }
    if (field.type === 'select' || field.type === 'radio') {
      const hit = field.options?.find((option) => String(option.value) === String(raw));
      return hit ? hit.label : String(raw);
    }
    if (Array.isArray(raw))
      return raw.length > 0 ? raw.map((item) => String(item)).join('、') : '—';
    return String(raw);
  }, []);

  const renderField = useCallback(
    (field: FormFieldConfig<T>) => {
      const isRequired =
        typeof field.required === 'function' ? field.required(values) : (field.required ?? false);
      const isDisabled =
        typeof field.disabled === 'function' ? field.disabled(values) : (field.disabled ?? false);
      const isVisible =
        typeof field.visible === 'function' ? field.visible(values) : (field.visible ?? true);
      const value = values[field.name as keyof T] as unknown;
      const error = errors[field.name];

      if (!isVisible) return null;

      // A-11（W4 详情侧）+ W6：view 模式不再渲染禁用控件。
      // 禁用 DatePicker 会把日期拆成三行且受 locale 影响，Select 有值也仍显示“请选择”；
      // 改为 label/值 的只读排版，日期统一 yyyy-MM-dd HH:mm。
      if (mode === 'view') {
        return (
          <Box key={field.name}>
            <Typography
              variant='caption'
              data-testid='form-view-label'
              data-field-name={field.name}
              sx={{ display: 'block', color: 'text.secondary', mb: 0.25 }}
            >
              {field.label}
            </Typography>
            <Typography
              variant='body2'
              data-testid='form-view-value'
              sx={{ wordBreak: 'break-word', minHeight: 24 }}
            >
              {formatViewValue(field, value)}
            </Typography>
          </Box>
        );
      }

      switch (field.type) {
        case 'text':
        case 'email':
        case 'password':
          return (
            <FormField
              key={field.name}
              name={field.name}
              label={field.label}
              type={field.type}
              placeholder={field.placeholder}
              required={isRequired}
              disabled={isDisabled}
              value={value}
              onChange={(e) => {
                // F-36：中文输入法拼写阶段（isComposing）不要联动校验/联动重置，
                // 否则拼音中间态会触发受控重渲染，导致输入框失焦丢字。
                if ((e.nativeEvent as unknown as { isComposing?: boolean }).isComposing) return;
                handleChange(field.name, e.target.value);
              }}
              error={!!error}
              helperText={error}
              fullWidth
              size='small'
            />
          );
        case 'tags':
          return (
            <FormControl
              key={field.name}
              fullWidth
              error={!!error}
            >
              <FormLabel>{field.label}</FormLabel>
              <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1, mb: 1 }}>
                {((value as string[]) || []).map((tag, idx) => (
                  <Chip
                    key={`${tag}-${idx}`}
                    label={tag}
                    size='small'
                    onDelete={
                      isDisabled
                        ? undefined
                        : () => {
                            const current = ((value as string[]) || []).filter((_, i) => i !== idx);
                            handleChange(field.name, current);
                          }
                    }
                  />
                ))}
              </Box>
              <Box sx={{ display: 'flex', gap: 1 }}>
                <TextField
                  size='small'
                  fullWidth
                  disabled={isDisabled}
                  placeholder={field.placeholder}
                  value={tagDrafts[field.name] ?? ''}
                  onChange={(e) => {
                    if ((e.nativeEvent as unknown as { isComposing?: boolean }).isComposing) return;
                    setTagDrafts((prev) => ({ ...prev, [field.name]: e.target.value }));
                  }}
                  onKeyDown={(e) => {
                    // 中文输入法选词时的回车不能当成"确认添加"
                    if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
                    e.preventDefault();
                    const draft = (tagDrafts[field.name] ?? '').trim();
                    if (!draft) return;
                    const current = (value as string[]) || [];
                    if (!current.includes(draft)) handleChange(field.name, [...current, draft]);
                    setTagDrafts((prev) => ({ ...prev, [field.name]: '' }));
                  }}
                />
                <Button
                  size='small'
                  disabled={isDisabled || !(tagDrafts[field.name] ?? '').trim()}
                  onClick={() => {
                    const draft = (tagDrafts[field.name] ?? '').trim();
                    if (!draft) return;
                    const current = (value as string[]) || [];
                    if (!current.includes(draft)) handleChange(field.name, [...current, draft]);
                    setTagDrafts((prev) => ({ ...prev, [field.name]: '' }));
                  }}
                >
                  {i18n.t('common.add')}
                </Button>
              </Box>
              {error && <FormLabel error>{error}</FormLabel>}
            </FormControl>
          );
        case 'number':
          return (
            <FormField
              key={field.name}
              name={field.name}
              label={field.label}
              type='number'
              // F-22：不指定 step 时浏览器按 step=1 校验，填 1.5 会命中 stepMismatch
              htmlInputProps={{ step: 'any' }}
              placeholder={field.placeholder}
              required={isRequired}
              disabled={isDisabled}
              value={value}
              onChange={(e) => {
                const raw = e.target.value;
                // number 字段提交给后端时应为数值类型而非字符串
                // （后端 serde 对 f64/i64 不接受 string，会 422）
                handleChange(field.name, raw === '' ? '' : Number(raw));
              }}
              error={!!error}
              helperText={error}
              fullWidth
              size='small'
            />
          );
        case 'textarea':
          return (
            <FormField
              key={field.name}
              name={field.name}
              label={field.label}
              placeholder={field.placeholder}
              required={isRequired}
              disabled={isDisabled}
              value={value}
              onChange={(e) => {
                if ((e.nativeEvent as unknown as { isComposing?: boolean }).isComposing) return;
                handleChange(field.name, e.target.value);
              }}
              error={!!error}
              helperText={error}
              fullWidth
              multiline
              rows={4}
              size='small'
            />
          );
        case 'select': {
          return (
            <FormControl
              key={field.name}
              fullWidth
              size='small'
              required={isRequired}
              disabled={isDisabled}
              error={!!error}
            >
              <InputLabel>{field.label}</InputLabel>
              <Select
                name={field.name}
                value={value}
                label={field.label}
                onChange={(e) => handleChange(field.name, e.target.value)}
                displayEmpty
                // F-36：下拉菜单统一走 Portal 并抬到 Modal 之上，
                // 避免在 Dialog/Drawer 里被遮罩压住（此前常见“点不开/看不见选项”）。
                MenuProps={{
                  sx: { zIndex: (theme) => theme.zIndex.modal + 2 },
                }}
              >
                {!isRequired && <MenuItem value=''>{i18n.t('shared.form_builder.k2')}</MenuItem>}
                {(field.options || []).map((opt) => (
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
        }
        case 'autocomplete': {
          const selectedOption = (asyncOptions[field.name] || field.options || []).find(
            (opt) => opt.value === value
          );
          // MUI 9 的 Autocomplete 在 options 后到时不会重算已有 value 的输入框文本；
          // 编辑态首次回显用一个一次性 key 触发重挂载，后续搜索不再重挂载。
          const optionKey = `${field.name}-${value && !asyncOptions[field.name] ? 'pending' : 'ready'}`;
          return (
            <Autocomplete
              key={optionKey}
              options={asyncOptions[field.name] || field.options || []}
              getOptionLabel={(opt) => opt.label}
              value={selectedOption}
              onChange={(_, newValue) => handleChange(field.name, newValue?.value ?? '')}
              onInputChange={(_, inputValue) => handleAsyncOptionsSearch(field.name, inputValue)}
              disabled={isDisabled}
              renderInput={(params) => (
                <TextField
                  {...params}
                  label={field.label}
                  placeholder={field.placeholder}
                  required={isRequired}
                  error={!!error}
                  helperText={error}
                  size='small'
                />
              )}
            />
          );
        }
        case 'checkbox':
          return (
            <FormControlLabel
              key={field.name}
              control={
                <Checkbox
                  checked={!!value}
                  disabled={isDisabled}
                  onChange={(e) => handleChange(field.name, e.target.checked)}
                />
              }
              label={field.label}
            />
          );
        case 'checkbox-group':
          return (
            <FormControl
              key={field.name}
              fullWidth
              error={!!error}
            >
              <FormLabel>{field.label}</FormLabel>
              <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 2 }}>
                {(field.options || []).map((opt) => (
                  <FormControlLabel
                    key={opt.value}
                    control={
                      <Checkbox
                        checked={(value as string[])?.includes(String(opt.value)) ?? false}
                        disabled={isDisabled}
                        onChange={(e) => {
                          const current = (value as string[]) || [];
                          const newValue = e.target.checked
                            ? [...current, String(opt.value)]
                            : current.filter((v) => v !== String(opt.value));
                          handleChange(field.name, newValue);
                        }}
                      />
                    }
                    label={opt.label}
                  />
                ))}
              </Box>
              {error && <FormLabel error>{error}</FormLabel>}
            </FormControl>
          );
        case 'radio':
          return (
            <FormControl
              key={field.name}
              fullWidth
              error={!!error}
            >
              <FormLabel>{field.label}</FormLabel>
              <Box sx={{ display: 'flex', gap: 2 }}>
                {(field.options || []).map((opt) => (
                  <FormControlLabel
                    key={opt.value}
                    control={
                      <Checkbox
                        checked={value === opt.value}
                        disabled={isDisabled}
                        onChange={() => handleChange(field.name, opt.value)}
                      />
                    }
                    label={opt.label}
                  />
                ))}
              </Box>
              {error && <FormLabel error>{error}</FormLabel>}
            </FormControl>
          );
        case 'switch':
          return (
            <FormControlLabel
              key={field.name}
              control={
                <Checkbox
                  checked={!!value}
                  disabled={isDisabled}
                  onChange={(e) => handleChange(field.name, e.target.checked)}
                />
              }
              label={field.label}
            />
          );
        case 'date':
          return (
            <LocalizationProvider
              key={field.name}
              dateAdapter={AdapterDayjs}
              localeText={
                (i18n.language === 'en' ? enUS : zhCN).components.MuiLocalizationProvider
                  .defaultProps.localeText
              }
            >
              <DatePicker
                label={field.label}
                value={value ? dayjs(value as string) : null}
                onChange={(newValue: dayjs.Dayjs | null) =>
                  handleChange(
                    field.name,
                    newValue?.format(
                      field.valueFormat === 'iso-datetime' ? 'YYYY-MM-DDTHH:mm:ssZ' : 'YYYY-MM-DD'
                    )
                  )
                }
                disabled={isDisabled}
                slotProps={{
                  textField: {
                    size: 'small',
                    fullWidth: true,
                    required: isRequired,
                    error: !!error,
                    helperText: error,
                  },
                }}
              />
            </LocalizationProvider>
          );
        case 'time':
          return (
            <LocalizationProvider
              key={field.name}
              dateAdapter={AdapterDayjs}
              localeText={
                (i18n.language === 'en' ? enUS : zhCN).components.MuiLocalizationProvider
                  .defaultProps.localeText
              }
            >
              <TimePicker
                label={field.label}
                // 后端是 NaiveTime，只接受 HH:mm:ss，不能带日期
                value={value ? dayjs(`2000-01-01T${String(value)}`) : null}
                onChange={(newValue: dayjs.Dayjs | null) =>
                  handleChange(field.name, newValue ? newValue.format('HH:mm:ss') : undefined)
                }
                disabled={isDisabled}
                slotProps={{
                  textField: {
                    size: 'small',
                    fullWidth: true,
                    required: isRequired,
                    error: !!error,
                    helperText: error,
                  },
                }}
              />
            </LocalizationProvider>
          );
        case 'datetime':
          return (
            <LocalizationProvider
              key={field.name}
              dateAdapter={AdapterDayjs}
              localeText={
                (i18n.language === 'en' ? enUS : zhCN).components.MuiLocalizationProvider
                  .defaultProps.localeText
              }
            >
              <DatePicker
                label={field.label}
                value={value ? dayjs(value as string) : null}
                onChange={(newValue: dayjs.Dayjs | null) =>
                  handleChange(
                    field.name,
                    newValue?.format(
                      field.valueFormat === 'iso-datetime' ? 'YYYY-MM-DDTHH:mm:ssZ' : 'YYYY-MM-DD'
                    )
                  )
                }
                disabled={isDisabled}
                slotProps={{
                  textField: {
                    size: 'small',
                    fullWidth: true,
                    required: isRequired,
                    error: !!error,
                    helperText: error,
                  },
                }}
              />
            </LocalizationProvider>
          );
        case 'file':
          return (
            <Button
              key={field.name}
              variant='outlined'
              component='label'
              disabled={isDisabled}
            >
              {field.label}
              <input
                type='file'
                hidden
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  handleChange(field.name, file);
                }}
              />
            </Button>
          );
        default:
          if (field.render) {
            return field.render({
              name: field.name,
              value,
              onChange: (v: unknown) => handleChange(field.name, v),
              isRequired,
              isDisabled,
              errors,
              formValues: values,
            });
          }
          return null;
      }
    },
    [
      values,
      errors,
      asyncOptions,
      handleChange,
      handleAsyncOptionsSearch,
      formatViewValue,
      mode,
      tagDrafts,
    ]
  );

  const renderForm = () => {
    // 如果有表单分组配置，使用分组渲染
    if (formSections && formSections.length > 0) {
      const fieldMap = new Map(fields.map((f) => [f.name, f]));

      return (
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
          {formSections.map((section) => {
            const sectionFields = section.fields
              .map((name) => fieldMap.get(name))
              .filter((f): f is FormFieldConfig<T> => !!f);

            if (sectionFields.length === 0) return null;

            return (
              <Box key={section.title}>
                <Typography
                  variant='subtitle2'
                  sx={{ mb: 1, fontWeight: 600, color: 'text.secondary' }}
                >
                  {section.title}
                </Typography>
                <Box
                  sx={{
                    display: 'grid',
                    gap: 2,
                    gridTemplateColumns: `repeat(${colCount}, 1fr)`,
                  }}
                >
                  {sectionFields.map((field) => (
                    <Box
                      key={field.name}
                      sx={{ gridColumn: `span ${field.colSpan || 1}` }}
                    >
                      {renderField(field)}
                    </Box>
                  ))}
                </Box>
              </Box>
            );
          })}
          {/* 渲染未分组的字段 */}
          {(() => {
            const groupedFieldNames = new Set(formSections.flatMap((s) => s.fields));
            const ungroupedFields = fields.filter((f) => !groupedFieldNames.has(f.name));
            if (ungroupedFields.length === 0) return null;

            return (
              <Box>
                <Box
                  sx={{
                    display: 'grid',
                    gap: 2,
                    gridTemplateColumns: `repeat(${colCount}, 1fr)`,
                  }}
                >
                  {ungroupedFields.map((field) => (
                    <Box
                      key={field.name}
                      sx={{ gridColumn: `span ${field.colSpan || 1}` }}
                    >
                      {renderField(field)}
                    </Box>
                  ))}
                </Box>
              </Box>
            );
          })()}
        </Box>
      );
    }

    if (fields.length === 1 || colCount === 1) {
      return (
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          {fields.map((field) => (
            <Box key={field.name}>{renderField(field)}</Box>
          ))}
        </Box>
      );
    }

    return (
      <Box
        sx={{
          display: 'grid',
          gap: 2,
          gridTemplateColumns: `repeat(${colCount}, 1fr)`,
        }}
      >
        {fields.map((field) => (
          <Box
            key={field.name}
            sx={{ gridColumn: `span ${field.colSpan || 1}` }}
          >
            {renderField(field)}
          </Box>
        ))}
      </Box>
    );
  };

  return (
    <Card>
      {title && <CardHeader title={title} />}
      <CardContent>
        <form
          onSubmit={handleSubmit}
          onReset={handleReset}
        >
          {renderForm()}
          <Box sx={{ display: 'flex', gap: 2, justifyContent: 'flex-end', mt: 3 }}>
            {showReset && (
              <Button
                type='reset'
                variant='outlined'
                data-testid='form-reset-btn'
                disabled={busy}
              >
                {mode === 'view' ? i18n.t('shared.form_builder.k3') : resetLabel}
              </Button>
            )}
            {mode !== 'view' && (
              <Button
                type='submit'
                variant='contained'
                data-testid='form-submit-btn'
                disabled={busy}
                aria-busy={busy}
              >
                {busy ? submittingLabel : submitLabel}
              </Button>
            )}
          </Box>
        </form>
      </CardContent>
    </Card>
  );
}
