import React, { useEffect, useRef } from 'react';
import styles from './Modal.module.css';
import { createPortal } from 'react-dom';
import { X } from 'lucide-react';
import { Button } from '../primitives';
import { useTranslation } from 'react-i18next';

export interface ModalProps {
  open: boolean;
  onClose: () => void;
  title?: string;
  description?: string;
  children: React.ReactNode;
  footer?: React.ReactNode;
  size?: 'sm' | 'md' | 'lg' | 'xl';
}

export const Modal: React.FC<ModalProps> = ({
  open,
  onClose,
  title,
  description,
  children,
  footer,
  size = 'md',
}) => {
  const { t } = useTranslation();
  const overlayRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);

  const widths: Record<string, string> = {
    sm: '400px',
    md: '560px',
    lg: '720px',
    xl: '960px',
  };

  useEffect(() => {
    if (!open) return;

    const previouslyFocused = document.activeElement as HTMLElement | null;
    contentRef.current?.focus();

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose();
      }
      if (e.key === 'Tab') {
        const focusable = contentRef.current?.querySelectorAll<HTMLElement>(
          'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])'
        );
        if (!focusable || focusable.length === 0) return;
        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };

    document.addEventListener('keydown', handleKeyDown);
    document.body.style.overflow = 'hidden';

    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      document.body.style.overflow = '';
      previouslyFocused?.focus();
    };
  }, [open, onClose]);

  if (!open) return null;

  return createPortal(
    <div
      ref={overlayRef}
      role='presentation'
      onClick={(e) => {
        if (e.target === overlayRef.current) onClose();
      }}
      style={{
        position: 'fixed',
        inset: 0,
        // F-30：用 --z-modal 压过 --z-modal-backdrop(600)，避免同层叠加后被其它浮层遮挡。
        // 兜底值给出是为了防止未加载 tokens 时 z-index 变成 auto（弹窗被页面内容盖住）——
        // 但兜底值必须等于真实值：原先写的 700 是懒加载层 redesign-tokens.css 的旧值，
        // 与 generated-tokens.css 的 1500 差一倍，读代码的人会以为弹窗比 --z-toast(800) 低。
        zIndex: 'var(--z-modal, 1500)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        padding: 'var(--space-4)',
        backgroundColor: 'color-mix(in srgb, var(--bg-primary) 80%, transparent)',
        backdropFilter: 'blur(4px)',
        animation: 'fadeIn var(--duration-base) var(--ease-out)',
      }}
    >
      <div
        ref={contentRef}
        role='dialog'
        aria-modal='true'
        aria-labelledby={title ? 'redesign-modal-title' : undefined}
        aria-describedby={description ? 'redesign-modal-desc' : undefined}
        tabIndex={-1}
        style={{
          width: '100%',
          maxWidth: widths[size],
          maxHeight: 'calc(100vh - var(--space-12))',
          display: 'flex',
          flexDirection: 'column',
          backgroundColor: 'var(--surface-1)',
          border: '1px solid var(--border-default)',
          borderRadius: 'var(--radius-md)',
          boxShadow: 'var(--elevation-dialog)',
          animation: 'fadeInScale var(--duration-base) var(--ease-out)',
          outline: 'none',
        }}
      >
        {(title || description) && (
          <div className={styles.il1}>
            <div className={styles.il2}>
              {title && (
                <h2
                  id='redesign-modal-title'
                  className={styles.il3}
                >
                  {title}
                </h2>
              )}
              {description && (
                <p
                  id='redesign-modal-desc'
                  className={styles.il4}
                >
                  {description}
                </p>
              )}
            </div>
            <Button
              variant='ghost'
              size='sm'
              onClick={onClose}
              aria-label={t('common.ui.close_modal')}
            >
              <X size={18} />
            </Button>
          </div>
        )}

        <div className={styles.il5}>{children}</div>

        {footer && <div className={styles.il6}>{footer}</div>}
      </div>
    </div>,
    document.body
  );
};
