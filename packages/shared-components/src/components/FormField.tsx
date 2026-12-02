import React from 'react';
import type { TextFieldProps } from '@mui/material';
import { TextField, useMediaQuery, useTheme } from '@mui/material';

export interface FormFieldProps extends Omit<TextFieldProps, 'size'> {
  name: string;
  compact?: boolean;
  size?: 'small' | 'medium';
  /**
   * F-22：透传给原生 input 的属性（如 `step: 'any'`）。
   * number 型输入若不定 step，浏览器按默认 step=1 校验，填 1.5 会命中 stepMismatch。
   */
  htmlInputProps?: React.InputHTMLAttributes<HTMLInputElement>;
}

export const FormField: React.FC<FormFieldProps> = ({
  name,
  label,
  compact = true,
  size = 'small',
  sx,
  htmlInputProps,
  ...props
}) => {
  const theme = useTheme();
  const isMobile = useMediaQuery(theme.breakpoints.down('sm'));

  return (
    <TextField
      name={name}
      label={label}
      size={isMobile ? 'medium' : (compact ? 'small' : size)}
      slotProps={{
        input: {
          sx: {
            fontSize: isMobile ? '0.9375rem' : undefined,
          },
        },
        htmlInput: htmlInputProps,
      }}
      sx={{
        '& .MuiFormHelperText-root': {
          marginTop: 0.5,
          fontSize: isMobile ? '0.75rem' : undefined,
        },
        '& .MuiInputLabel-root': {
          fontSize: isMobile ? '0.875rem' : undefined,
        },
        ...sx,
      }}
      {...props}
    />
  );
};

export default FormField;
