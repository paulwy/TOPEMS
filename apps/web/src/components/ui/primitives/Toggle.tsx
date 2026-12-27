import React from 'react';
import styles from './Toggle.module.css';

export interface ToggleProps extends Omit<React.HTMLAttributes<HTMLButtonElement>, 'onChange'> {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: string;
  disabled?: boolean;
}

export const Toggle = React.forwardRef<HTMLButtonElement, ToggleProps>(
  ({ checked, onChange, label, disabled = false, className, style, ...rest }, ref) => {
    return (
      <button
        ref={ref}
        type='button'
        role='switch'
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={className}
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 'var(--space-2)',
          background: 'none',
          border: 'none',
          padding: 0,
          cursor: disabled ? 'not-allowed' : 'pointer',
          opacity: disabled ? 0.5 : 1,
          ...style,
        }}
        {...rest}
      >
        <span
          aria-hidden='true'
          style={{
            position: 'relative',
            width: 36,
            height: 20,
            borderRadius: 'var(--radius-full, 9999px)',
            backgroundColor: checked ? 'var(--success-500)' : 'var(--color-grey-400)',
            transition: 'background-color var(--duration-fast) var(--ease-out)',
            flexShrink: 0,
          }}
        >
          <span
            style={{
              position: 'absolute',
              top: 2,
              left: checked ? 18 : 2,
              width: 16,
              height: 16,
              borderRadius: '50%',
              backgroundColor: 'var(--bg-elevated)',
              boxShadow: 'var(--shadow-sm)',
              transition: 'left var(--duration-fast) var(--ease-out)',
            }}
          />
        </span>
        {label && <span className={styles.il1}>{label}</span>}
      </button>
    );
  }
);

Toggle.displayName = 'RedesignToggle';
