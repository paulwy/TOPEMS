import React from 'react';
import { Box, MenuItem, Select, Typography } from '@mui/material';
import i18n from '@/i18n';

export interface PageSizeSelectProps {
  /** 当前每页条数 */
  value: number;
  /** 每页条数变化回调 */
  onChange: (pageSize: number) => void;
  /** 可选条数，默认 10/20/50/100 */
  options?: number[];
  /** 是否禁用 */
  disabled?: boolean;
  /** 左侧说明文案，默认「每页条数」 */
  label?: string;
  /** 自定义样式 */
  sx?: object;
}

/**
 * 统一的「每页条数」选择器。
 *
 * 列表模板只在传入 onPageSizeChange 时渲染，避免出现「下拉框能点但页码不变」的死控件。
 */
export const PageSizeSelect: React.FC<PageSizeSelectProps> = ({
  value,
  onChange,
  options = [10, 20, 50, 100],
  disabled = false,
  label = i18n.t('components.pagination.page_size'),
  sx,
}) => (
  <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, ...sx }}>
    <Typography
      variant='body2'
      color='text.secondary'
      sx={{ whiteSpace: 'nowrap' }}
    >
      {label}
    </Typography>
    <Select
      variant='standard'
      size='small'
      value={value}
      disabled={disabled}
      onChange={(event) => onChange(Number(event.target.value))}
      inputProps={{ 'aria-label': label }}
      sx={{ minWidth: 96, fontSize: 14 }}
    >
      {options.map((size) => (
        <MenuItem
          key={size}
          value={size}
        >
          {i18n.t('components.pagination.rows_per_page', { count: size })}
        </MenuItem>
      ))}
    </Select>
  </Box>
);

PageSizeSelect.displayName = 'PageSizeSelect';

export default PageSizeSelect;
