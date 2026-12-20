import React, { useState } from 'react';
import { Box, Typography, TextField, Checkbox, LinearProgress, Button } from '@mui/material';
import {
  X,
  FileSpreadsheet,
  File,
  FileText,
  Download,
  CheckCircle,
  Loader2,
  Columns,
} from 'lucide-react';
import i18n from '@/i18n';
import type { ReportData, ExportFormat } from '@/api/bi/report';
import { logger } from '@/utils/logger';
import { designTokens } from '@topems/tokens';
import { exportRowsAsCsv, exportRowsAsXlsx } from '@/utils/exportFile';

interface ExportModalProps {
  report: ReportData;
  onClose: () => void;
}

const ExportModal: React.FC<ExportModalProps> = ({ report, onClose }) => {
  const [format, setFormat] = useState<ExportFormat>('excel');
  const [customFilename, setCustomFilename] = useState('');
  const [includeHeaders, setIncludeHeaders] = useState(true);
  const [exporting, setExporting] = useState(false);
  const [exportProgress, setExportProgress] = useState(0);
  const [exportComplete, setExportComplete] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);

  const formatOptions = [
    {
      value: 'excel' as ExportFormat,
      label: 'Excel (.xlsx)',
      icon: FileSpreadsheet,
      description: i18n.t('components.export_modal.k0'),
      color: 'success.700',
      bgColor: 'success.light',
      borderColor: 'success.light',
    },
    {
      value: 'pdf' as ExportFormat,
      label: 'PDF (.pdf)',
      icon: File,
      // 客户端没有 PDF 生成能力（未引入 pdf 库），选它只会产出打不开的文件
      description: i18n.t('components.export_modal.pdf_unsupported'),
      color: 'error.700',
      bgColor: 'error.light',
      borderColor: 'error.light',
      disabled: true,
    },
    {
      value: 'csv' as ExportFormat,
      label: 'CSV (.csv)',
      icon: FileText,
      description: i18n.t('components.export_modal.k2'),
      color: 'primary.700',
      bgColor: 'primary.light',
      borderColor: 'primary.light',
    },
  ];

  const generateFilename = () => {
    if (customFilename) return customFilename;
    const timestamp = new Date().toISOString().slice(0, 10).replace(/-/g, '');
    const reportName = report.config.title.replace(/[^a-zA-Z0-9\u4E00-\u9FA5]/g, '_');
    return `${reportName}_${timestamp}`;
  };

  /** 真正的本地导出：CSV 文本 / xlsx 工作簿；PDF 分支不可达（选项已禁用） */
  const handleExport = () => {
    setExportError(null);
    try {
      setExporting(true);
      setExportProgress(60);
      if (format === 'excel') {
        exportRowsAsXlsx(
          report.data,
          report.config.columns,
          generateFilename(),
          report.config.title
        );
      } else if (format === 'csv') {
        exportRowsAsCsv(report.data, report.config.columns, generateFilename(), { includeHeaders });
      } else {
        throw new Error(i18n.t('components.export_modal.pdf_unsupported'));
      }
      setExportProgress(100);
      setExportComplete(true);
      setTimeout(() => {
        onClose();
      }, 1500);
    } catch (err: unknown) {
      setExportError(i18n.t('components.export_modal.k3'));
      logger.error(i18n.t('components.export_modal.k4'), err);
    } finally {
      setExporting(false);
    }
  };

  return (
    <Box
      sx={{
        position: 'fixed',
        inset: 0,
        backgroundColor: 'action.active',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        zIndex: (theme) => theme.zIndex.overlay,
        padding: 2,
      }}
    >
      <Box
        sx={{
          backgroundColor: 'background.paper',
          borderRadius: '0.75rem',
          boxShadow: designTokens.shadows['2xl'],
          width: '100%',
          maxWidth: 768,
        }}
      >
        <Box
          sx={{
            padding: 3,
            borderBottom: '1px solid border.default',
            background: `linear-gradient(90deg, ${designTokens.colors.success.light}, ${designTokens.colors.success.light})`,
          }}
        >
          <Box
            sx={{
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
            }}
          >
            <Box>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize.scale['1.25rem'],
                  fontWeight: 'semibold',
                  color: 'grey.900',
                }}
              >
                {i18n.t('components.export_modal.k0')}
              </Typography>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  color: 'grey.600',
                  marginTop: 0.5,
                }}
              >
                {report.config.title}
              </Typography>
            </Box>
            <Button
              onClick={onClose}
              sx={{
                padding: 1,
                '&:hover': { backgroundColor: 'var(--surface-2)' },
                borderRadius: '0.5rem',
                color: 'grey.600',
              }}
            >
              <X sx={{ width: 20, height: 20 }} />
            </Button>
          </Box>
        </Box>

        <Box sx={{ padding: 4, display: 'flex', flexDirection: 'column', gap: 4 }}>
          {!exporting && !exportComplete && !exportError && (
            <>
              <Box>
                <Typography
                  sx={{
                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                    fontWeight: 'medium',
                    color: 'grey.700',
                    marginBottom: 2,
                  }}
                >
                  {i18n.t('components.export_modal.k1')}
                </Typography>
                <Box
                  sx={{
                    display: 'grid',
                    gridTemplateColumns: 'repeat(3, 1fr)',
                    gap: 2,
                  }}
                >
                  {formatOptions.map((option) => {
                    const Icon = option.icon;
                    const isSelected = format === option.value;
                    const isDisabled = 'disabled' in option && option.disabled === true;
                    return (
                      <Box
                        key={option.value}
                        onClick={() => {
                          if (!isDisabled) setFormat(option.value);
                        }}
                        aria-disabled={isDisabled}
                        sx={{
                          padding: 3,
                          borderRadius: '0.5rem',
                          border: isSelected
                            ? '2px solid primary.dark'
                            : `2px solid ${option.borderColor}`,
                          backgroundColor: isSelected ? 'primary.light' : option.bgColor,
                          cursor: isDisabled ? 'not-allowed' : 'pointer',
                          opacity: isDisabled ? 0.55 : 1,
                          transition: 'all 0.2s',
                          '&:hover': isDisabled ? {} : { transform: 'scale(1.02)' },
                        }}
                      >
                        <Box
                          sx={{
                            display: 'flex',
                            justifyContent: 'center',
                            marginBottom: 1,
                          }}
                        >
                          <Icon
                            sx={{
                              width: 32,
                              height: 32,
                              color: isSelected ? 'primary.dark' : option.color,
                            }}
                          />
                        </Box>
                        <Typography
                          sx={{
                            fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                            fontWeight: 'medium',
                            color: 'grey.900',
                            textAlign: 'center',
                          }}
                        >
                          {option.label}
                        </Typography>
                        <Typography
                          sx={{
                            fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                            color: 'grey.600',
                            textAlign: 'center',
                            marginTop: 0.5,
                          }}
                        >
                          {option.description}
                        </Typography>
                      </Box>
                    );
                  })}
                </Box>
              </Box>

              <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                <Box>
                  <Typography
                    sx={{
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      fontWeight: 'medium',
                      color: 'grey.700',
                      marginBottom: 1,
                    }}
                  >
                    {i18n.t('components.export_modal.k2')}
                  </Typography>
                  <TextField
                    type='text'
                    value={customFilename}
                    onChange={(e) => setCustomFilename(e.target.value)}
                    placeholder={generateFilename()}
                    fullWidth
                    size='small'
                    sx={{
                      '& .MuiOutlinedInput-root': { borderRadius: '0.5rem' },
                    }}
                  />
                  <Typography
                    sx={{
                      fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                      color: 'grey.600',
                      marginTop: 0.5,
                    }}
                  >
                    {i18n.t('components.export_modal.k3')}
                  </Typography>
                </Box>

                {format === 'csv' && (
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                    <Checkbox
                      checked={includeHeaders}
                      onChange={(e) => setIncludeHeaders(e.target.checked)}
                      sx={{
                        color: 'primary.700',
                        '&.Mui-checked': { color: 'primary.700' },
                      }}
                    />
                    <Typography
                      sx={{
                        fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                        color: 'grey.700',
                      }}
                    >
                      {i18n.t('components.export_modal.k4')}
                    </Typography>
                  </Box>
                )}
              </Box>

              <Box
                sx={{
                  backgroundColor: 'var(--surface-2)',
                  borderRadius: '0.5rem',
                  padding: 2,
                }}
              >
                <Box
                  sx={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 1,
                    marginBottom: 1,
                  }}
                >
                  <Columns sx={{ width: 16, height: 16, color: 'grey.600' }} />
                  <Typography
                    sx={{
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      fontWeight: 'medium',
                      color: 'grey.700',
                    }}
                  >
                    {i18n.t('components.export_modal.k5')}
                  </Typography>
                </Box>
                <Box sx={{ display: 'flex', flexDirection: 'column', gap: 0.5 }}>
                  <Typography
                    sx={{
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      color: 'grey.600',
                    }}
                  >
                    • {i18n.t('components.export_modal.k0')}
                    {report.config.title}
                  </Typography>
                  <Typography
                    sx={{
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      color: 'grey.600',
                    }}
                  >
                    • {i18n.t('components.export_modal.k1')}
                    {report.row_count} {i18n.t('components.export_modal.k2')}
                  </Typography>
                  <Typography
                    sx={{
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      color: 'grey.600',
                    }}
                  >
                    • {i18n.t('components.export_modal.k3')}
                    {report.config.columns.length} {i18n.t('components.export_modal.k4')}
                  </Typography>
                  <Typography
                    sx={{
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      color: 'grey.600',
                    }}
                  >
                    • {i18n.t('components.export_modal.k5')}
                    {format.toUpperCase()}
                  </Typography>
                  <Typography
                    sx={{
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                      color: 'grey.600',
                    }}
                  >
                    • {i18n.t('components.export_modal.k6')}
                    {generateFilename()}.{format === 'excel' ? 'xlsx' : format}
                  </Typography>
                </Box>
              </Box>
            </>
          )}

          {exporting && (
            <Box sx={{ textAlign: 'center', paddingY: 6 }}>
              <Loader2
                sx={{
                  width: 64,
                  height: 64,
                  color: 'primary.700',
                  margin: `0 auto ${designTokens.spacing.md}px`,
                  animation: 'spin 1s linear infinite',
                }}
              />
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize.scale['1.125rem'],
                  fontWeight: 'medium',
                  color: 'grey.900',
                }}
              >
                {i18n.t('components.export_modal.k6')}
              </Typography>
              <Box sx={{ width: '100%', marginTop: 2 }}>
                <LinearProgress
                  variant='determinate'
                  value={exportProgress}
                  sx={{
                    height: 10,
                    borderRadius: 'var(--radius-full, 9999px)',
                    backgroundColor: 'border.default',
                    '& .MuiLinearProgress-bar': {
                      borderRadius: 'var(--radius-full, 9999px)',
                      backgroundColor: 'primary.dark',
                    },
                  }}
                />
              </Box>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  color: 'grey.600',
                  marginTop: 1,
                }}
              >
                {exportProgress}%
              </Typography>
            </Box>
          )}

          {exportComplete && (
            <Box sx={{ textAlign: 'center', paddingY: 6 }}>
              <Box
                sx={{
                  width: 64,
                  height: 64,
                  backgroundColor: 'success.50',
                  borderRadius: '50%',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  margin: `0 auto ${designTokens.spacing.md}px`,
                }}
              >
                <CheckCircle sx={{ width: 32, height: 32, color: 'success.700' }} />
              </Box>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize.scale['1.125rem'],
                  fontWeight: 'medium',
                  color: 'grey.900',
                }}
              >
                {i18n.t('components.export_modal.k7')}
              </Typography>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  color: 'grey.600',
                  marginTop: 1,
                }}
              >
                {i18n.t('components.export_modal.k8')}
              </Typography>
            </Box>
          )}

          {exportError && (
            <Box sx={{ textAlign: 'center', paddingY: 6 }}>
              <Box
                sx={{
                  width: 64,
                  height: 64,
                  backgroundColor: 'error.50',
                  borderRadius: '50%',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  margin: `0 auto ${designTokens.spacing.md}px`,
                }}
              >
                <X sx={{ width: 32, height: 32, color: 'error.700' }} />
              </Box>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize.scale['1.125rem'],
                  fontWeight: 'medium',
                  color: 'error.700',
                }}
              >
                {exportError}
              </Typography>
              <Button
                onClick={() => setExportError(null)}
                sx={{
                  marginTop: 2,
                  paddingX: 2,
                  paddingY: 1,
                  backgroundColor: 'error.dark',
                  color: 'common.white',
                  borderRadius: '0.5rem',
                  '&:hover': { backgroundColor: 'error.700' },
                }}
              >
                {i18n.t('components.export_modal.k9')}
              </Button>
            </Box>
          )}
        </Box>

        {!exporting && !exportComplete && !exportError && (
          <Box
            sx={{
              padding: 3,
              borderTop: '1px solid border.default',
              display: 'flex',
              justifyContent: 'flex-end',
              gap: 2,
            }}
          >
            <Button
              onClick={onClose}
              sx={{
                paddingX: 2,
                paddingY: 1,
                color: 'grey.700',
                backgroundColor: 'var(--surface-2)',
                borderRadius: '0.5rem',
                '&:hover': { backgroundColor: 'border.default' },
              }}
            >
              {i18n.t('components.export_modal.k10')}
            </Button>
            <Button
              onClick={handleExport}
              variant='contained'
              startIcon={<Download sx={{ width: 16, height: 16 }} />}
              sx={{
                paddingX: 3,
                paddingY: 1,
                backgroundColor: 'success.dark',
                color: 'common.white',
                borderRadius: '0.5rem',
                '&:hover': { backgroundColor: 'success.700' },
              }}
            >
              {i18n.t('components.export_modal.k11')}
            </Button>
          </Box>
        )}
      </Box>
    </Box>
  );
};

export default ExportModal;
