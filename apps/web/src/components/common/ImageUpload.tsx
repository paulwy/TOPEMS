/**
 * 图片上传组件
 * 支持拖拽上传、预览、删除、多图上传和裁剪功能
 *
 * 2026-12-18（第198批）：此前「上传」不发请求，直接把 `URL.createObjectURL(file)`
 * 塞进表单，业务表里存的是 `blob:http://...`——换台机器就看不到图；「确认裁剪」
 * 也只是给预览地址追加 `?crop=时间戳`，像素一个没动。现在改为：选中即上传到
 * unified-core 文件服务（`POST /api/core/file/upload`），裁剪走 canvas 真裁，
 * 裁完重新上传，表单里只出现服务端地址。
 */
import React, { useState, useCallback, useEffect, useRef } from 'react';
import styles from './ImageUpload.module.css';
import {
  Box,
  Typography,
  IconButton,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Slider,
  TextField,
  Button,
  Alert,
  Chip,
  useTheme,
} from '@mui/material';
import i18n from '@/i18n';
import { styled } from '@mui/material/styles';
import {
  Image,
  X,
  Upload,
  Crop,
  Trash2,
  ZoomIn,
  ZoomOut,
  RotateCw,
  Check,
  Loader2,
  AlertCircle,
} from 'lucide-react';
import { logger } from '@/utils/logger';
import { fileApi, type UploadOptions } from '@/api/file';

// ============ 类型定义 ============

/**
 * 图片上传组件属性
 */
interface ImageUploadProps {
  /** 当前图片URL列表，支持受控模式 */
  value?: string[];
  /** 值改变回调，返回更新后的图片URL列表 */
  onChange?: (files: string[]) => void;
  /** 最大上传数量，默认为 9 */
  maxCount?: number;
  /** 允许的文件类型，默认为 'image/*' */
  accept?: string;
  /** 单张图片最大大小（MB），默认为 5 */
  maxSize?: number;
  /** 是否支持裁剪功能，默认为 true */
  cropEnabled?: boolean;
  /** 裁剪比例，如 16/9，默认为 1（正方形） */
  cropAspect?: number;
  /** 上传区域高度，支持数字（px）或字符串 */
  height?: number | string;
  /** 是否禁用上传功能，默认为 false */
  disabled?: boolean;
  /** 自定义类名 */
  className?: string;
  /** 归属业务对象：上传后附件挂在哪个实体上（透传给文件服务） */
  uploadOptions?: UploadOptions;
  /**
   * 自定义上传实现，返回可直接回填表单的 URL。
   * 默认走 unified-core 文件服务（`POST /api/core/file/upload`）。
   */
  uploadFile?: (file: File) => Promise<string>;
}

type ImageStatus = 'uploading' | 'completed' | 'error';

interface ImageFile {
  id: string;
  /** 展示用地址：本地 blob 预览，或服务端地址 */
  preview: string;
  /** 已上传的服务端地址；只有 completed 才有值 */
  url?: string;
  status: ImageStatus;
  error?: string;
  /** preview 是本地 blob，组件卸载/替换时需要 revoke */
  revocable?: boolean;
}

/** 文件服务 `POST /api/core/file/upload` 的 data 形状（见 svc/unified-core/src/modules/file/upload.rs） */
interface UploadedFilesPayload {
  files?: Array<{ id?: string; name?: string; path?: string; url?: string }>;
  failed?: string[];
}

/** 裁剪结果的最大边长，避免超大原图把画布撑爆 */
const CROP_MAX_EDGE = 2048;

/** 从 axios 错误里取出服务端说明，取不到才退回通用文案 */
const describeError = (error: unknown, fallback: string): string => {
  const maybe = error as { response?: { data?: { message?: string } }; message?: string };
  return maybe?.response?.data?.message || maybe?.message || fallback;
};

/** 加载图片，供 canvas 绘制使用 */
const loadImage = (src: string): Promise<HTMLImageElement> =>
  new Promise((resolve, reject) => {
    // 注意：文件顶部从 lucide-react 引入了 Image 图标，这里不能用 `new Image()`（会拿到图标组件）
    const img = document.createElement('img');
    // 同源地址无副作用；跨域地址必须带 CORS 头，否则画布被污染、toBlob 抛 SecurityError
    img.crossOrigin = 'anonymous';
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error(i18n.t('shared.image_upload.crop_failed')));
    img.src = src;
  });

/**
 * 按「旋转 + 缩放 + 目标比例」把图片真正裁出来。
 * zoom 表示取居中的 1/zoom 区域（1 = 全图），aspect 为输出宽高比。
 */
const cropToBlob = async (
  src: string,
  options: { rotation: number; zoom: number; aspect: number; backgroundColor: string }
): Promise<Blob> => {
  const img = await loadImage(src);
  const naturalW = img.naturalWidth || img.width;
  const naturalH = img.naturalHeight || img.height;
  if (!naturalW || !naturalH) throw new Error(i18n.t('shared.image_upload.crop_failed'));

  const rad = (options.rotation * Math.PI) / 180;
  const cos = Math.abs(Math.cos(rad));
  const sin = Math.abs(Math.sin(rad));
  // 旋转 θ 后图片的外接矩形尺寸
  const rotatedW = naturalW * cos + naturalH * sin;
  const rotatedH = naturalW * sin + naturalH * cos;

  const zoom = Math.min(Math.max(options.zoom, 1), 3);
  const aspect = options.aspect > 0 ? options.aspect : 1;

  // 可见窗口（以旋转后坐标系计）：zoom 越大取得越小
  let windowW = rotatedW / zoom;
  let windowH = windowW / aspect;
  if (windowH > rotatedH / zoom) {
    windowH = rotatedH / zoom;
    windowW = windowH * aspect;
  }

  const downscale = Math.min(1, CROP_MAX_EDGE / Math.max(windowW, windowH));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(windowW * downscale));
  canvas.height = Math.max(1, Math.round(windowH * downscale));

  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error(i18n.t('shared.image_upload.crop_failed'));

  const isPng = /^image\/png/i.test(src) || src.startsWith('blob:');
  if (!isPng) {
    // JPEG 无透明通道，先铺不透明底色，否则透明区域会变黑。
    // 底色由调用方按主题传入（theme.palette.common.white），不走硬编码色值。
    ctx.fillStyle = options.backgroundColor;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
  }

  ctx.translate(canvas.width / 2, canvas.height / 2);
  ctx.scale(downscale, downscale);
  ctx.rotate(rad);
  ctx.drawImage(img, -naturalW / 2, -naturalH / 2, naturalW, naturalH);

  return new Promise<Blob>((resolve, reject) => {
    try {
      canvas.toBlob(
        (blob) => {
          if (blob) resolve(blob);
          else reject(new Error(i18n.t('shared.image_upload.crop_failed')));
        },
        isPng ? 'image/png' : 'image/jpeg',
        0.92
      );
    } catch (error) {
      // 跨域图片未授权 CORS 时画布被污染，toBlob 会抛 SecurityError
      logger.error(`cropToBlob failed: ${String(error)}`);
      reject(new Error(i18n.t('shared.image_upload.crop_blocked')));
    }
  });
};

// styled() retained: dynamic custom props (isDragging, isDisabled, isFull) require shouldForwardProp
const UploadArea = styled(Box, {
  shouldForwardProp: (prop) => !['isDragging', 'isDisabled', 'isFull'].includes(prop as string),
})<{
  isDragging?: boolean;
  isDisabled?: boolean;
  isFull?: boolean;
}>(({ theme, isDragging, isDisabled, isFull }) => ({
  display: 'flex',
  flexDirection: 'column',
  alignItems: 'center',
  justifyContent: 'center',
  border: `2px dashed ${
    isDragging
      ? theme.palette.primary.main
      : isDisabled
        ? theme.palette.grey[300]
        : theme.palette.divider
  }`,
  borderRadius: theme.shape.borderRadius,
  backgroundColor: isDragging
    ? `${theme.palette.primary.light}20`
    : isDisabled
      ? theme.palette.grey[50]
      : 'transparent',
  cursor: isDisabled || isFull ? 'not-allowed' : 'pointer',
  transition: 'all 0.2s',
  color: isDisabled ? theme.palette.grey[400] : theme.palette.text.secondary,
  '&:hover': {
    borderColor: isDisabled ? theme.palette.grey[300] : theme.palette.primary.main,
    backgroundColor: isDisabled || isFull ? 'transparent' : `${theme.palette.primary.light}10`,
  },
}));

/**
 * 图片上传组件
 * 支持拖拽上传、预览、删除、多图上传和裁剪功能
 *
 * @example
 * ```tsx
 * // 基础用法
 * <ImageUpload
 *   value={images}
 *   onChange={(newImages) => setImages(newImages)}
 * />
 *
 * // 限制上传数量和大小
 * <ImageUpload
 *   value={avatarImages}
 *   onChange={(newImages) => setAvatarImages(newImages)}
 *   maxCount={1}
 *   maxSize={2}
 * />
 *
 * // 禁用裁剪功能
 * <ImageUpload
 *   value={galleryImages}
 *   onChange={(newImages) => setGalleryImages(newImages)}
 *   cropEnabled={false}
 * />
 *
 * // 禁用上传
 * <ImageUpload
 *   value={readOnlyImages}
 *   disabled
 * />
 * ```
 */
const ImageUpload: React.FC<ImageUploadProps> = ({
  value = [],
  onChange,
  maxCount = 9,
  accept = 'image/*',
  maxSize = 5,
  cropEnabled = true,
  cropAspect = 1,
  height = 200,
  disabled = false,
  className,
  uploadOptions,
  uploadFile,
}) => {
  const theme = useTheme();
  const [images, setImages] = useState<ImageFile[]>(() =>
    value.map((url, index) => ({
      id: `existing-${index}`,
      preview: url,
      url,
      status: 'completed' as const,
    }))
  );
  const [dragging, setDragging] = useState(false);
  const [previewImage, setPreviewImage] = useState<string | null>(null);
  const [cropTargetId, setCropTargetId] = useState<string | null>(null);
  const [cropZoom, setCropZoom] = useState(1);
  const [cropRotation, setCropRotation] = useState(0);
  const [cropping, setCropping] = useState(false);
  const [cropError, setCropError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  /** 正在上传的数量：期间不按外部 value 重排列表，避免把半成品冲掉 */
  const uploadingRef = useRef(0);
  /** 已经回抛给表单的地址集合，用于判断 onChange 是否真的需要触发 */
  const emittedRef = useRef<string>(value.join('|'));
  /** 本地 blob 预览地址，卸载时统一释放 */
  const objectUrlsRef = useRef<Set<string>>(new Set());

  const entityType = uploadOptions?.entity_type;
  const entityId = uploadOptions?.entity_id;
  const folderId = uploadOptions?.folder_id;

  const createObjectUrl = useCallback((blob: Blob) => {
    const url = URL.createObjectURL(blob);
    objectUrlsRef.current.add(url);
    return url;
  }, []);

  const revokeObjectUrl = useCallback((url?: string) => {
    if (!url || !objectUrlsRef.current.has(url)) return;
    URL.revokeObjectURL(url);
    objectUrlsRef.current.delete(url);
  }, []);

  useEffect(() => {
    const urls = objectUrlsRef.current;
    return () => {
      urls.forEach((url) => URL.revokeObjectURL(url));
      urls.clear();
    };
  }, []);

  /**
   * 生成唯一ID
   */
  const generateId = () => `img-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;

  /**
   * 把 File 换成可回填的 URL：优先用调用方注入的上传实现，
   * 否则走 unified-core 文件服务的 `POST /api/core/file/upload`。
   */
  const resolveUploadUrl = useCallback(
    async (file: File): Promise<string> => {
      if (uploadFile) {
        const url = await uploadFile(file);
        if (!url) throw new Error(i18n.t('shared.image_upload.no_url'));
        return url;
      }

      const response = await fileApi.upload<UploadedFilesPayload>(file, {
        entity_type: entityType,
        entity_id: entityId,
        folder_id: folderId,
      });
      if (!response.success) {
        throw new Error(response.message || i18n.t('shared.image_upload.upload_failed'));
      }
      const uploaded = response.data?.files?.[0];
      const url = uploaded?.url || uploaded?.path;
      if (!url) throw new Error(i18n.t('shared.image_upload.no_url'));
      return url;
    },
    [entityId, entityType, folderId, uploadFile]
  );

  /**
   * 上传单张图片：成功才落 URL，失败保留错误原因（不写表单）
   */
  const uploadOne = useCallback(
    async (id: string, file: File) => {
      uploadingRef.current += 1;
      try {
        const url = await resolveUploadUrl(file);
        setImages((prev) =>
          prev.map((item) =>
            item.id === id ? { ...item, status: 'completed', url, error: undefined } : item
          )
        );
      } catch (error) {
        const message = describeError(error, i18n.t('shared.image_upload.upload_failed'));
        logger.error(`${i18n.t('shared.image_upload.upload_failed')}: ${file.name} - ${message}`);
        setImages((prev) =>
          prev.map((item) => (item.id === id ? { ...item, status: 'error', error: message } : item))
        );
      } finally {
        uploadingRef.current -= 1;
      }
    },
    [resolveUploadUrl]
  );

  /**
   * 只在「已完成图片集合」真的变化时回抛 onChange：
   * 上传中的中间态不写表单，避免把本地 blob 地址交给业务表。
   */
  useEffect(() => {
    if (!onChange) return;
    const urls = images
      .filter((item) => item.status === 'completed' && item.url)
      .map((item) => item.url as string);
    const signature = urls.join('|');
    if (signature === emittedRef.current) return;
    emittedRef.current = signature;
    onChange(urls);
  }, [images, onChange]);

  /**
   * 外部 value 变化（编辑页异步回填、表单 reset）时同步列表。
   * 只认「父组件真的改了 value」这一种变化：自己刚回抛的地址不算，
   * 否则未受控调用方会把刚上传成功的图冲掉。
   */
  const valueRef = useRef(value);
  valueRef.current = value;
  const incomingSignature = value.join('|');
  const lastIncomingRef = useRef(incomingSignature);
  useEffect(() => {
    if (incomingSignature === lastIncomingRef.current) return;
    lastIncomingRef.current = incomingSignature;
    if (uploadingRef.current > 0) return;
    emittedRef.current = incomingSignature;
    setImages((prev) => {
      prev.forEach((item) => {
        if (item.revocable) revokeObjectUrl(item.preview);
      });
      return valueRef.current.map((url, index) => ({
        id: `existing-${index}`,
        preview: url,
        url,
        status: 'completed' as const,
      }));
    });
  }, [incomingSignature, revokeObjectUrl]);

  /**
   * 处理文件选择
   */
  const handleFileSelect = useCallback(
    (files: FileList | null) => {
      if (!files || files.length === 0) return;

      const validFiles: File[] = [];
      const remainingSlots = maxCount - images.length;

      Array.from(files).forEach((file) => {
        if (validFiles.length >= remainingSlots) return;

        if (!file.type.startsWith('image/')) {
          logger.warn(i18n.t('shared.image_upload.type_error', { name: file.name }));
          return;
        }

        if (file.size > maxSize * 1024 * 1024) {
          logger.warn(i18n.t('shared.image_upload.size_error', { name: file.name, maxSize }));
          return;
        }

        validFiles.push(file);
      });

      const newImages: ImageFile[] = validFiles.map((file) => ({
        id: generateId(),
        preview: createObjectUrl(file),
        status: 'uploading' as const,
        revocable: true,
      }));

      setImages((prev) => [...prev, ...newImages]);
      newImages.forEach((image, index) => {
        void uploadOne(image.id, validFiles[index]!);
      });
    },
    [createObjectUrl, images.length, maxCount, maxSize, uploadOne]
  );

  /**
   * 处理拖拽开始
   */
  const handleDragEnter = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (!disabled) setDragging(true);
  };

  /**
   * 处理拖拽结束
   */
  const handleDragLeave = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setDragging(false);
  };

  /**
   * 处理拖拽悬停
   */
  const handleDragOver = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
  };

  /**
   * 处理拖拽放下
   */
  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setDragging(false);
    if (disabled) return;
    handleFileSelect(e.dataTransfer.files);
  };

  /**
   * 处理删除图片
   */
  const handleDelete = (id: string) => {
    setImages((prev) => {
      const target = prev.find((item) => item.id === id);
      if (target?.revocable) revokeObjectUrl(target.preview);
      return prev.filter((item) => item.id !== id);
    });
  };

  /**
   * 打开裁剪：记录被裁的是哪一张（同一张图可能重复出现，不能按地址匹配）
   */
  const handleCrop = (image: ImageFile) => {
    setCropTargetId(image.id);
    setCropZoom(1);
    setCropRotation(0);
    setCropError(null);
  };

  /**
   * 确认裁剪：canvas 真裁 → 重新上传 → 用裁好的图替换原图
   */
  const handleCropConfirm = async () => {
    const target = images.find((item) => item.id === cropTargetId);
    if (!target) return;

    setCropping(true);
    setCropError(null);
    try {
      const blob = await cropToBlob(target.preview, {
        rotation: cropRotation,
        zoom: cropZoom,
        aspect: cropAspect,
        backgroundColor: theme.palette.common.white,
      });
      const extension = blob.type === 'image/png' ? 'png' : 'jpg';
      const file = new File([blob], `cropped-${Date.now()}.${extension}`, { type: blob.type });
      const previewUrl = createObjectUrl(blob);

      // 先换本地预览，上传成功后再落服务端地址；期间这张图不参与 onChange
      setImages((prev) =>
        prev.map((item) =>
          item.id === target.id
            ? {
                ...item,
                preview: previewUrl,
                url: undefined,
                status: 'uploading' as const,
                error: undefined,
                revocable: true,
              }
            : item
        )
      );
      if (target.revocable) revokeObjectUrl(target.preview);
      setCropTargetId(null);
      await uploadOne(target.id, file);
    } catch (error) {
      setCropError(describeError(error, i18n.t('shared.image_upload.crop_failed')));
    } finally {
      setCropping(false);
    }
  };

  /**
   * 渲染上传区域
   */
  const renderUploadArea = () => (
    <UploadArea
      onDragEnter={handleDragEnter}
      onDragLeave={handleDragLeave}
      onDragOver={handleDragOver}
      onDrop={handleDrop}
      onClick={() => !disabled && fileInputRef.current?.click()}
      isDragging={dragging}
      isDisabled={disabled}
      isFull={images.length >= maxCount}
      sx={{ height }}
      className={className}
    >
      <Upload size={40} />
      <Typography
        variant='body1'
        sx={{ mt: 1 }}
      >
        {dragging ? i18n.t('shared.image_upload.k1') : i18n.t('shared.image_upload.k0')}
      </Typography>
      <Typography
        variant='body2'
        color='text.secondary'
        sx={{ mt: 0.5 }}
      >
        {i18n.t('shared.image_upload.limit_hint', { maxCount, maxSize })}
      </Typography>
      <input
        ref={fileInputRef}
        type='file'
        accept={accept}
        multiple
        onChange={(e) => handleFileSelect(e.target.files)}
        className={styles.il1}
      />
    </UploadArea>
  );

  /**
   * 渲染单张图的状态角标：上传中 / 失败（失败带服务端原因）
   */
  const renderStatusBadge = (image: ImageFile) => {
    if (image.status === 'completed') return null;
    if (image.status === 'uploading') {
      return (
        <Box sx={{ position: 'absolute', left: 4, bottom: 4 }}>
          <Chip
            size='small'
            icon={<Loader2 size={12} />}
            label={i18n.t('shared.image_upload.uploading')}
          />
        </Box>
      );
    }
    // Chip 不透传任意 DOM 属性，失败原因挂在包裹层 title 上，悬停可见
    return (
      <Box
        title={image.error || i18n.t('shared.image_upload.upload_failed')}
        sx={{ position: 'absolute', left: 4, bottom: 4, maxWidth: 92 }}
      >
        <Chip
          size='small'
          color='error'
          icon={<AlertCircle size={12} />}
          label={i18n.t('shared.image_upload.failed')}
        />
      </Box>
    );
  };

  /**
   * 渲染图片网格
   */
  const renderImageGrid = () => (
    <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1, mt: 2 }}>
      {images.map((image) => (
        <Box
          key={image.id}
          sx={{
            position: 'relative',
            width: 100,
            height: 100,
            borderRadius: 2,
            overflow: 'hidden',
            '& img': {
              width: '100%',
              height: '100%',
              objectFit: 'cover',
              cursor: 'pointer',
            },
            '&:hover .overlay': {
              opacity: 1,
            },
          }}
        >
          {/* 预览图点击打开大图：加 role/tabIndex/onKeyDown 提供键盘可达（WCAG 2.1.1） */}
          <img
            src={image.preview}
            alt=''
            role='button'
            tabIndex={0}
            onClick={() => setPreviewImage(image.preview)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                setPreviewImage(image.preview);
              }
            }}
          />
          {renderStatusBadge(image)}
          <Box
            className='overlay'
            sx={{
              position: 'absolute',
              top: 0,
              left: 0,
              right: 0,
              bottom: 0,
              backgroundColor: 'action.active',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              gap: 0.5,
              opacity: 0,
              transition: 'opacity 0.2s',
              '& .MuiIconButton-root': {
                color: 'common.white',
                '&:hover': {
                  backgroundColor: 'action.disabledBackground',
                },
              },
            }}
          >
            <IconButton
              size='small'
              onClick={(e) => {
                e.stopPropagation();
                setPreviewImage(image.preview);
              }}
              aria-label={i18n.t('shared.image_upload.preview')}
            >
              <Image size={16} />
            </IconButton>
            {cropEnabled && (
              <IconButton
                size='small'
                onClick={(e) => {
                  e.stopPropagation();
                  handleCrop(image);
                }}
                aria-label={i18n.t('shared.image_upload.crop')}
              >
                <Crop size={16} />
              </IconButton>
            )}
            <IconButton
              size='small'
              onClick={(e) => {
                e.stopPropagation();
                handleDelete(image.id);
              }}
              aria-label={i18n.t('shared.image_upload.k4')}
            >
              <Trash2 size={16} />
            </IconButton>
          </Box>
        </Box>
      ))}
      {images.length < maxCount && renderUploadArea()}
    </Box>
  );

  const cropTarget = images.find((item) => item.id === cropTargetId) || null;

  return (
    <Box>
      {images.length === 0 ? (
        renderUploadArea()
      ) : (
        <>
          {renderUploadArea()}
          {renderImageGrid()}
        </>
      )}

      {/* 预览弹窗 */}
      <Dialog
        open={!!previewImage}
        onClose={() => setPreviewImage(null)}
        maxWidth='xl'
      >
        <DialogTitle>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            {i18n.t('shared.image_upload.preview')}
            <IconButton
              onClick={() => setPreviewImage(null)}
              sx={{ ml: 'auto' }}
              aria-label={i18n.t('shared.image_upload.k5')}
            >
              <X size={20} />
            </IconButton>
          </Box>
        </DialogTitle>
        <DialogContent>
          {previewImage && (
            <img
              src={previewImage}
              alt=''
              className={styles.il2}
            />
          )}
        </DialogContent>
      </Dialog>

      {/* 裁剪弹窗 */}
      <Dialog
        open={!!cropTarget}
        onClose={() => !cropping && setCropTargetId(null)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            {i18n.t('shared.image_upload.crop')}
            <IconButton
              onClick={() => setCropTargetId(null)}
              disabled={cropping}
              sx={{ ml: 'auto' }}
              aria-label={i18n.t('shared.image_upload.k5')}
            >
              <X size={20} />
            </IconButton>
          </Box>
        </DialogTitle>
        <DialogContent>
          <Box
            sx={{
              display: 'flex',
              justifyContent: 'center',
              alignItems: 'center',
              minHeight: 300,
              bgcolor: 'grey.100',
              borderRadius: 2,
              overflow: 'hidden',
            }}
          >
            {cropTarget && (
              <img
                src={cropTarget.preview}
                alt=''
                style={{
                  transform: `scale(${cropZoom}) rotate(${cropRotation}deg)`,
                  maxWidth: '100%',
                  maxHeight: '50vh',
                  transition: 'transform 0.2s',
                }}
              />
            )}
          </Box>
          {cropError && (
            <Alert
              severity='error'
              sx={{ mt: 2 }}
            >
              {cropError}
            </Alert>
          )}
          <Box sx={{ mt: 2 }}>
            <Typography
              variant='body2'
              gutterBottom
            >
              {i18n.t('shared.image_upload.zoom')}
            </Typography>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
              <ZoomOut size={20} />
              <Slider
                value={cropZoom}
                onChange={(_, value) => setCropZoom(value as number)}
                min={1}
                max={3}
                step={0.1}
              />
              <ZoomIn size={20} />
            </Box>
            <Typography
              variant='body2'
              gutterBottom
              sx={{ mt: 1 }}
            >
              {i18n.t('shared.image_upload.rotate')}
            </Typography>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
              <IconButton
                onClick={() => setCropRotation((r) => r - 90)}
                aria-label={i18n.t('shared.image_upload.k7')}
              >
                <RotateCw
                  size={20}
                  className={styles.il3}
                />
              </IconButton>
              <TextField
                value={cropRotation}
                onChange={(e) => setCropRotation(parseInt(e.target.value) || 0)}
                type='number'
                size='small'
                slotProps={{
                  input: {
                    endAdornment: <Typography variant='body2'>°</Typography>,
                  },
                }}
              />
              <IconButton
                onClick={() => setCropRotation((r) => r + 90)}
                aria-label={i18n.t('shared.image_upload.k7')}
              >
                <RotateCw size={20} />
              </IconButton>
            </Box>
          </Box>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => setCropTargetId(null)}
            disabled={cropping}
          >
            {i18n.t('shared.image_upload.k9')}
          </Button>
          <Button
            onClick={handleCropConfirm}
            variant='contained'
            disabled={cropping}
            startIcon={cropping ? <Loader2 size={16} /> : <Check size={16} />}
          >
            {i18n.t('shared.image_upload.confirm_crop')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
};

export default ImageUpload;
