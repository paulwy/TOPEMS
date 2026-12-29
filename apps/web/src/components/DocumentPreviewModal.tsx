import React, { useEffect, useRef, useState } from 'react';
import styles from './DocumentPreviewModal.module.css';
import { useTheme } from '@mui/material';
import { X, FileText, AlertCircle, Loader2 } from 'lucide-react';
import { docApi } from '../api/doc';
import { logger } from '@/utils/logger';
import { designTokens } from '@topems/tokens';
import i18n from '@/i18n';

interface DocumentPreviewModalProps {
  isOpen: boolean;
  onClose: () => void;
  fileId: string;
  fileName: string;
  contentType: string;
}

export const DocumentPreviewModal: React.FC<DocumentPreviewModalProps> = ({
  isOpen,
  onClose,
  fileId,
  fileName,
  contentType,
}) => {
  const theme = useTheme();
  const containerRef = useRef<HTMLDivElement>(null);
  const blobUrlRef = useRef<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!isOpen) return;

    const loadAndPreview = async () => {
      logger.info(i18n.t('components.document_preview_modal.k0'), {
        fileName,
        contentType,
        fileId,
      });

      if (!containerRef.current) {
        logger.error(i18n.t('components.document_preview_modal.null_0'));
        return;
      }

      setLoading(true);
      setError(null);

      try {
        const container = containerRef.current;
        container.innerHTML = '';
        logger.info(i18n.t('components.document_preview_modal.k1'));

        if (contentType.includes('image/')) {
          logger.info(i18n.t('components.document_preview_modal.k2'));
          const imgUrl = await docApi.preview(fileId);
          const img = document.createElement('img');
          img.src = imgUrl;
          img.style.maxWidth = '100%';
          img.style.maxHeight = '80vh';
          img.style.margin = 'auto';
          img.alt = fileName;
          container.appendChild(img);
        } else if (contentType.includes('application/pdf')) {
          logger.info(i18n.t('components.document_preview_modal.pdf_3'));
          const blob = await docApi.download(fileId);
          logger.info(i18n.t('components.document_preview_modal.k1'), blob.size);
          const blobUrl = URL.createObjectURL(blob);
          blobUrlRef.current = blobUrl;
          const iframe = document.createElement('iframe');
          iframe.src = blobUrl;
          iframe.style.width = '100%';
          iframe.style.height = '80vh';
          iframe.style.border = '0';
          iframe.onload = () => {
            logger.info('PDF iframe loaded');
          };
          iframe.onerror = (e) => {
            logger.error('PDF iframe error:', e);
            if (blobUrlRef.current) {
              URL.revokeObjectURL(blobUrlRef.current);
              blobUrlRef.current = null;
            }
          };
          container.appendChild(iframe);
        } else if (fileName.endsWith('.docx')) {
          logger.info(i18n.t('components.document_preview_modal.docx_4'));
          const blob = await docApi.download(fileId);
          logger.info(
            i18n.t('components.document_preview_modal.blob_2'),
            blob.size,
            i18n.t('components.document_preview_modal.k3'),
            blob.type
          );

          // 检查 blob 内容
          const text = await blob.text();
          logger.info(i18n.t('components.document_preview_modal.k4'), text.substring(0, 100));

          // 如果内容不是以 PK (ZIP 头) 开头，说明返回了错误
          const bytes = await blob.arrayBuffer();
          const view = new DataView(bytes);
          const header =
            String.fromCharCode(view.getUint8(0)) + String.fromCharCode(view.getUint8(1));
          logger.info(i18n.t('components.document_preview_modal.k5'), header, "(应该是 'PK')");

          if (header !== 'PK') {
            throw new Error(
              `${i18n.t('components.document_preview_modal.format_error')}: ${blob.type || 'unknown'}`
            );
          }

          // 动态导入 docx-preview (这是一个较大的库，仅在需要预览 docx 时加载)
          if (containerRef.current) {
            logger.info(i18n.t('components.document_preview_modal.docxpreview_5'));
            const { renderAsync } = await import('docx-preview');
            logger.info(i18n.t('components.document_preview_modal.k6'));
            await renderAsync(blob, containerRef.current);
            logger.info(i18n.t('components.document_preview_modal.docx_7'));
          }
        } else if (
          contentType.includes('text/') ||
          fileName.endsWith('.md') ||
          fileName.endsWith('.txt')
        ) {
          logger.info(i18n.t('components.document_preview_modal.markdown_7'));
          const blob = await docApi.download(fileId);
          const text = await blob.text();
          logger.info(i18n.t('components.document_preview_modal.k8'), text.length);
          const pre = document.createElement('pre');
          pre.textContent = text;
          pre.style.whiteSpace = 'pre-wrap';
          pre.style.padding = '16px';
          pre.style.backgroundColor = 'grey.50';
          pre.style.borderRadius = '8px';
          pre.style.overflow = 'auto';
          pre.style.maxHeight = '80vh';
          pre.style.fontFamily = 'monospace';
          pre.style.fontSize = '14px';
          container.appendChild(pre);
        } else {
          logger.info(i18n.t('components.document_preview_modal.k8'));
          setError(`${i18n.t('components.document_preview_modal.unsupported')}: ${fileName}`);
        }
      } catch (err: unknown) {
        logger.error('Preview error:', err);
        setError(
          `${i18n.t('components.document_preview_modal.preview_failed')}: ${err instanceof Error ? (err as { message?: string }).message : i18n.t('components.document_preview_modal.k9')}`
        );
      } finally {
        setLoading(false);
      }
    };

    // 延迟一点确保 DOM 已渲染
    const timer = setTimeout(loadAndPreview, 200);

    return () => {
      clearTimeout(timer);
      // 清理 blob URL
      if (blobUrlRef.current) {
        URL.revokeObjectURL(blobUrlRef.current);
        blobUrlRef.current = null;
      }
    };
  }, [isOpen, fileId, fileName, contentType]);

  useEffect(() => {
    return () => {
      // 组件卸载时清理 blob URL
      if (blobUrlRef.current) {
        URL.revokeObjectURL(blobUrlRef.current);
        blobUrlRef.current = null;
      }
    };
  }, []);

  if (!isOpen) return null;

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        backgroundColor: 'var(--text-secondary)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        zIndex: designTokens.zIndex.overlay,
        padding: 4,
      }}
    >
      <div
        style={{
          backgroundColor: 'var(--bg-elevated)',
          borderRadius: 'var(--radius-lg)',
          boxShadow: 'var(--elevation-dialog)',
          width: '100%',
          maxWidth: '1024px',
          maxHeight: '90vh',
          display: 'flex',
          flexDirection: 'column',
        }}
      >
        {/* 头部 */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: 4,
            borderBottom: '1px solid var(--divider)',
          }}
        >
          <div className={styles.il1}>
            <FileText sx={{ width: 24, height: 24, color: 'primary.700' }} />
            <h2
              style={{
                fontSize: '18px',
                fontWeight: 600,
                color: theme.palette.text.primary,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {fileName}
            </h2>
          </div>
          <button
            onClick={onClose}
            style={{
              padding: 2,
              borderRadius: 'var(--radius-md)',
              border: 'none',
              background: 'transparent',
              cursor: 'pointer',
              transition: 'background-color var(--duration-normal)',
            }}
          >
            <X sx={{ width: 20, height: 20, color: 'text.secondary' }} />
          </button>
        </div>

        {/* 内容区域 */}
        <div
          style={{
            flex: 1,
            overflow: 'auto',
            backgroundColor: 'var(--surface-2)',
            position: 'relative',
          }}
        >
          {/* 加载和错误状态使用绝对定位 */}
          {loading && (
            <div
              style={{
                position: 'absolute',
                inset: 0,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                backgroundColor: 'var(--bg-elevated)',
                zIndex: designTokens.zIndex.contentLayer,
              }}
            >
              <Loader2
                sx={{
                  width: 40,
                  height: 40,
                  color: 'primary.700',
                  animation: 'spin var(--motion-spin) linear infinite',
                  marginBottom: 1.5,
                }}
              />
              <p style={{ color: theme.palette.text.secondary }}>
                {i18n.t('components.document_preview_modal.loading')}
              </p>
            </div>
          )}

          {error && (
            <div
              style={{
                position: 'absolute',
                inset: 0,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                backgroundColor: 'var(--bg-elevated)',
                zIndex: designTokens.zIndex.contentLayer,
              }}
            >
              <AlertCircle
                sx={{
                  width: 40,
                  height: 40,
                  color: 'error.main',
                  marginBottom: 1.5,
                }}
              />
              <p style={{ color: theme.palette.error.dark, marginBottom: 'var(--space-1)' }}>
                {error}
              </p>
              <button
                onClick={onClose}
                style={{
                  padding: `${designTokens.spacing.sm}px ${designTokens.spacing.md}px`,
                  backgroundColor: 'var(--surface-3)',
                  color: theme.palette.grey[700],
                  borderRadius: 'var(--radius-md)',
                  border: 'none',
                  cursor: 'pointer',
                  transition: 'background-color var(--duration-normal)',
                }}
              >
                {i18n.t('components.document_preview_modal.close')}
              </button>
            </div>
          )}

          {/* 容器始终渲染和显示 */}
          <div
            ref={containerRef}
            className={styles.il2}
          />
        </div>

        {/* 底部操作栏 */}
        <div
          style={{
            padding: 4,
            borderTop: '1px solid var(--divider)',
            backgroundColor: 'var(--surface-2)',
          }}
        >
          <button
            onClick={onClose}
            style={{
              width: '100%',
              padding: `${designTokens.spacing.sm}px ${designTokens.spacing.md}px`,
              backgroundColor: 'var(--surface-3)',
              color: theme.palette.grey[700],
              borderRadius: 'var(--radius-md)',
              border: 'none',
              cursor: 'pointer',
              transition: 'background-color var(--duration-normal)',
            }}
          >
            {i18n.t('components.document_preview_modal.k14')}
          </button>
        </div>
      </div>
    </div>
  );
};
