import React, { useState } from 'react';
import { useTheme } from '@mui/material';
import { Download, Loader2, CheckCircle } from 'lucide-react';
import type { ExportFormat } from '@/api/bi/report';
import { logger } from '@/utils/logger';
import { designTokens } from '@topems/tokens';
import i18n from '@/i18n';
import { exportRowsAsCsv, exportRowsAsXlsx } from '@/utils/exportFile';

interface ExportButtonProps {
  data: Record<string, unknown>[];
  columns: string[];
  filename: string;
  format?: ExportFormat;
  buttonText?: string;
  buttonClassName?: string;
  disabled?: boolean;
  onExportStart?: () => void;
  onExportComplete?: () => void;
  onExportError?: (error: Error) => void;
}

const ExportButton: React.FC<ExportButtonProps> = ({
  data,
  columns,
  filename,
  format = 'csv',
  buttonText = i18n.t('components.export_button.k0'),
  buttonClassName = '',
  disabled = false,
  onExportStart,
  onExportComplete,
  onExportError,
}) => {
  const theme = useTheme();
  const [exporting, setExporting] = useState(false);
  const [exportComplete, setExportComplete] = useState(false);

  /**
   * 导出：CSV 真 CSV；Excel 真 xlsx（`xlsx` 工作簿）；PDF 客户端生成不了，
   * 直接走 onExportError 明确报错，不再把 JSON 冒充 .pdf。
   */
  const handleExport = async () => {
    if (exporting || disabled) return;

    if (format === 'pdf') {
      const error = new Error(i18n.t('components.export_button.pdf_unsupported'));
      logger.error(i18n.t('components.export_button.k1'), error);
      onExportError?.(error);
      return;
    }

    try {
      setExporting(true);
      onExportStart?.();

      const timestamp = new Date().toISOString().slice(0, 10).replace(/-/g, '');
      const finalFilename = `${filename}_${timestamp}`;
      if (format === 'excel') {
        exportRowsAsXlsx(data, columns, finalFilename);
      } else {
        exportRowsAsCsv(data, columns, finalFilename);
      }

      setExportComplete(true);
      onExportComplete?.();

      setTimeout(() => {
        setExportComplete(false);
      }, 2000);
    } catch (error: unknown) {
      logger.error(i18n.t('components.export_button.k1'), error);
      onExportError?.(error as Error);
    } finally {
      setExporting(false);
    }
  };

  return (
    <button
      onClick={handleExport}
      disabled={disabled || exporting}
      style={{
        padding: `${designTokens.spacing.sm} ${designTokens.spacing.md}px`,
        borderRadius: 'var(--radius-md)',
        fontWeight: 500,
        transition: 'all var(--duration-normal)',
        display: 'flex',
        alignItems: 'center',
        gap: 2,
        backgroundColor: disabled
          ? theme.palette.grey[400]
          : exportComplete
            ? theme.palette.success.dark
            : theme.palette.primary.dark,
        color: disabled ? theme.palette.grey[600] : 'var(--color-primary-foreground)',
        cursor: disabled || exporting ? 'not-allowed' : 'pointer',
        border: 'none',
        ...(buttonClassName ? {} : {}),
      }}
    >
      {exporting ? (
        <>
          <Loader2
            sx={{ width: 16, height: 16, animation: 'spin var(--motion-spin) linear infinite' }}
          />
          <span>{i18n.t('components.export_button.k2')}</span>
        </>
      ) : exportComplete ? (
        <>
          <CheckCircle sx={{ width: 16, height: 16 }} />
          <span>{i18n.t('components.export_button.k3')}</span>
        </>
      ) : (
        <>
          <Download sx={{ width: 16, height: 16 }} />
          <span>{buttonText}</span>
        </>
      )}
    </button>
  );
};

export default ExportButton;
