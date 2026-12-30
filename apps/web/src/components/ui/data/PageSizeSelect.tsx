import { designTokens } from '@topems/tokens';
import React from 'react';
import { Box, MenuItem, Select, Typography } from '@mui/material';
import type { SxProps, Theme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

/** 每页条数的统一取值集合：所有列表/分页控件共用，避免各处写死不同的数组。 */
export const PAGE_SIZE_OPTIONS = [10, 20, 50, 100];

export interface PageSizeSelectProps {
  /** 当前每页条数 */
  value: number;
  /** 每页条数变化回调 */
  onChange: (pageSize: number) => void;
  /** 可选条数，默认 10/20/50/100；当前 value 不在其中时自动并入，避免下拉显示空值 */
  options?: number[];
  /** 是否禁用 */
  disabled?: boolean;
  /** 左侧说明文案，默认「每页条数」 */
  label?: string;
  /** 是否隐藏左侧说明文案 */
  hideLabel?: boolean;
  /** 自定义样式 */
  sx?: SxProps<Theme>;
  /** 透传给底层 select 的 data-testid，便于 e2e/单测定位 */
  testId?: string;
}

/**
 * 统一的「每页条数」选择器。
 *
 * 列表模板只在传入 onPageSizeChange 时渲染，避免出现「下拉框能点但页码不变」的死控件。
 */
export const PageSizeSelect: React.FC<PageSizeSelectProps> = ({
  value,
  onChange,
  options = PAGE_SIZE_OPTIONS,
  disabled = false,
  label,
  hideLabel = false,
  sx,
  testId,
}) => {
  const { t } = useTranslation();
  const resolvedLabel = label ?? t('components.pagination.page_size');
  // 当前值可能来自持久化设置（例如 30），不在 options 里时补进去，否则 Select 显示空白。
  const resolvedOptions = options.includes(value) ? options : [...options, value];

  return (
    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, ...sx }}>
      {!hideLabel && (
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ whiteSpace: 'nowrap' }}
        >
          {resolvedLabel}
        </Typography>
      )}
      <Select
        variant='standard'
        size='small'
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(Number(event.target.value))}
        inputProps={{ 'aria-label': resolvedLabel, ...(testId ? { 'data-testid': testId } : {}) }}
        sx={{ minWidth: 96, fontSize: designTokens.typography.fontSize.sm }}
      >
        {resolvedOptions.map((size) => (
          <MenuItem
            key={size}
            value={size}
          >
            {t('components.pagination.rows_per_page', { count: size })}
          </MenuItem>
        ))}
      </Select>
    </Box>
  );
};

PageSizeSelect.displayName = 'PageSizeSelect';

export default PageSizeSelect;
