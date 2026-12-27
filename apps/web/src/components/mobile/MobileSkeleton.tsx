import React from 'react';
import { Box } from '@mui/material';

import {
  SkeletonAvatar,
  SkeletonBlock,
  SkeletonLine,
  SkeletonTitle,
} from '../common/SkeletonPrimitives';

interface MobileSkeletonProps {
  type?: 'list' | 'card' | 'detail' | 'dashboard';
  count?: number;
  avatar?: boolean;
}

/**
 * 移动端整页骨架。
 *
 * 2026-12-27：这一版之前的骨架是「第三套自成体系」的实现 —— 自己在文件里拿
 * `@mui/material` 的 `Skeleton` 手搓 17 处占位，高度写 14 / 16 / 18 / 20 / 24 / 28
 * 六种、圆角一半走令牌一半靠 MUI 默认，和 `SkeletonPrimitives` 的桌面端骨架
 * 对不齐。现在改成只用基础件组合：
 *
 * - 正文行 → `SkeletonLine`（16px，对齐 `body2`）
 * - 标题行 → `SkeletonTitle`（24px，对齐 `h6`）
 * - 头像位 → `SkeletonAvatar`
 * - 图片 / 图表 / 输入框块 → `SkeletonBlock`（圆角按令牌档位）
 *
 * 对外 API（`type` / `count` / `avatar`）与 7 个移动端页面的调用方式保持原样，
 * 只收敛视觉口径，不改调用方。
 */
export const MobileSkeleton: React.FC<MobileSkeletonProps> = ({
  type = 'list',
  count = 5,
  avatar = true,
}) => {
  const renderListSkeleton = () => (
    <>
      {Array.from({ length: count }).map((_, index) => (
        <Box
          key={index}
          sx={{
            display: 'flex',
            gap: 2,
            p: 2,
            borderBottom: 1,
            borderColor: 'divider',
            backgroundColor: 'background.paper',
          }}
        >
          {avatar && <SkeletonAvatar size={44} />}
          <Box sx={{ flex: 1 }}>
            <SkeletonLine
              width='60%'
              sx={{ mb: 1 }}
            />
            <SkeletonLine
              width='100%'
              sx={{ mb: 0.5 }}
            />
            <SkeletonLine width='40%' />
          </Box>
        </Box>
      ))}
    </>
  );

  const renderCardSkeleton = () => (
    <Box sx={{ p: 2, display: 'flex', flexDirection: 'column', gap: 2 }}>
      {Array.from({ length: Math.ceil(count / 2) }).map((_, rowIndex) => (
        <Box
          key={rowIndex}
          sx={{ display: 'flex', gap: 2 }}
        >
          {[0, 1].map((colIndex) => (
            <Box
              key={colIndex}
              sx={{
                flex: 1,
                borderRadius: 'var(--radius-md)',
                overflow: 'hidden',
                backgroundColor: 'background.paper',
              }}
            >
              <SkeletonBlock
                height={100}
                radius='none'
              />
              <Box sx={{ p: 1.5 }}>
                <SkeletonLine
                  width='80%'
                  sx={{ mb: 0.5 }}
                />
                <SkeletonLine width='50%' />
              </Box>
            </Box>
          ))}
        </Box>
      ))}
    </Box>
  );

  const renderDetailSkeleton = () => (
    <Box sx={{ p: 2 }}>
      <SkeletonTitle
        width='80%'
        sx={{ mb: 2 }}
      />
      <SkeletonBlock
        height={200}
        radius='md'
        sx={{ mb: 2 }}
      />
      {Array.from({ length: count }).map((_, index) => (
        <Box
          key={index}
          sx={{ mb: 2 }}
        >
          <SkeletonLine
            width='30%'
            sx={{ mb: 0.5 }}
          />
          <SkeletonBlock
            height={44}
            radius='sm'
          />
        </Box>
      ))}
    </Box>
  );

  const renderDashboardSkeleton = () => (
    <Box sx={{ p: 2 }}>
      <Box sx={{ display: 'flex', gap: 2, mb: 2 }}>
        {[0, 1].map((i) => (
          <Box
            key={i}
            sx={{
              flex: 1,
              p: 2,
              borderRadius: 'var(--radius-md)',
              backgroundColor: 'background.paper',
            }}
          >
            <SkeletonLine
              width='60%'
              sx={{ mb: 1 }}
            />
            <SkeletonTitle width='80%' />
          </Box>
        ))}
      </Box>
      <Box sx={{ display: 'flex', gap: 2, mb: 2 }}>
        {[0, 1, 2].map((i) => (
          <Box
            key={i}
            sx={{
              flex: 1,
              p: 2,
              borderRadius: 'var(--radius-md)',
              backgroundColor: 'background.paper',
            }}
          >
            <SkeletonLine
              width='70%'
              sx={{ mb: 1 }}
            />
            <SkeletonLine width='50%' />
          </Box>
        ))}
      </Box>
      <SkeletonBlock
        height={180}
        radius='md'
        sx={{ mb: 2 }}
      />
      <SkeletonBlock
        height={150}
        radius='md'
      />
    </Box>
  );

  switch (type) {
    case 'card':
      return renderCardSkeleton();
    case 'detail':
      return renderDetailSkeleton();
    case 'dashboard':
      return renderDashboardSkeleton();
    case 'list':
    default:
      return renderListSkeleton();
  }
};

export default MobileSkeleton;
