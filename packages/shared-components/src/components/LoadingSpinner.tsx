import { designTokens } from '@topems/tokens';
import React from 'react';
import { Loader2 } from 'lucide-react';

interface LoadingSpinnerProps {
  size?: 'sm' | 'md' | 'lg';
  className?: string;
}

export const LoadingSpinner: React.FC<LoadingSpinnerProps> = ({ size = 'md' }) => {
  return (
    <div
      role='status'
      aria-label='Loading'
    >
      <Loader2
        style={{
          width: size === 'sm' ? 16 : size === 'md' ? 24 : 32,
          height: size === 'sm' ? 16 : size === 'md' ? 24 : 32,
          animation: 'spin var(--motion-spin) linear infinite',
        }}
      />
    </div>
  );
};

interface LoadingOverlayProps {
  isLoading: boolean;
  children: React.ReactNode;
  message?: string;
}

export const LoadingOverlay: React.FC<LoadingOverlayProps> = ({ isLoading, children, message }) => {
  if (!isLoading) return <>{children}</>;

  return (
    <div style={{ position: 'relative' }}>
      {children}
      <div
        style={{
          position: 'absolute',
          inset: 0,
          backgroundColor: 'var(--mui-palette-background-default)',
          opacity: 0.8,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          zIndex: 50,
        }}
      >
        <div style={{ textAlign: 'center' }}>
          <LoadingSpinner size='lg' />
          {message && (
            <p
              style={{
                marginTop: `${designTokens.spacing.md}px`,
                color: 'var(--mui-palette-text-secondary)',
              }}
            >
              {message}
            </p>
          )}
        </div>
      </div>
    </div>
  );
};

export const SkeletonLoader: React.FC = () => {
  return (
    <div
      style={{
        animation: 'pulse var(--motion-pulse) cubic-bezier(0.4, 0, 0.6, 1) infinite',
        backgroundColor: 'var(--mui-palette-action-hover)',
        borderRadius: '8px',
      }}
    />
  );
};

export default LoadingSpinner;
