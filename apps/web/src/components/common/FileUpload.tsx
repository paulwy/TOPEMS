import React, { useState, useCallback, useEffect, useRef } from 'react';
import styles from './FileUpload.module.css';
import { logger } from '@/utils/logger';
import {
  Box,
  Typography,
  IconButton,
  LinearProgress,
  List,
  ListItem,
  ListItemIcon,
  ListItemText,
  Chip,
} from '@mui/material';
import i18n from '@/i18n';
import { styled } from '@mui/material/styles';
import {
  File as FileIcon,
  FileText,
  FileImage,
  FileSpreadsheet,
  Upload,
  X,
  Download,
  Check,
  AlertCircle,
} from 'lucide-react';
import { designTokens } from '@topems/tokens';
import { fileApi, type UploadOptions } from '@/api/file';

/**
 * 文件上传组件属性
 */
interface FileUploadProps {
  /** 当前文件URL列表 */
  value?: string[];
  /** 值改变回调 */
  onChange?: (files: string[]) => void;
  /** 最大上传数量 */
  maxCount?: number;
  /** 允许的文件类型，如 ['.pdf', '.doc', '.docx'] */
  accept?: string[];
  /** 单个文件最大大小（MB） */
  maxSize?: number;
  /** 总文件最大大小（MB） */
  maxTotalSize?: number;
  /** 上传区域高度 */
  height?: number | string;
  /** 是否禁用 */
  disabled?: boolean;
  /** 自定义类名 */
  className?: string;
  /** 上传按钮文本 */
  uploadText?: string;
  /** 归属业务对象：上传后附件挂在哪个实体上（透传给文件服务） */
  uploadOptions?: UploadOptions;
  /**
   * 自定义上传实现，返回可直接回填表单的 URL。
   * 默认走 unified-core 文件服务（`POST /api/core/file/upload`）。
   */
  uploadFile?: (file: File) => Promise<string>;
}

interface UploadFile {
  id: string;
  name: string;
  size: number;
  type: string;
  url?: string;
  progress: number;
  status: 'pending' | 'uploading' | 'completed' | 'error';
  error?: string;
}

/** 文件服务 `POST /api/core/file/upload` 的 data 形状（见 svc/unified-core/src/modules/file/upload.rs） */
interface UploadedFilesPayload {
  files?: Array<{ id?: string; name?: string; path?: string; url?: string }>;
  failed?: string[];
}

/** 从 axios 错误里取出服务端说明，取不到才退回通用文案 */
const describeUploadError = (error: unknown): string => {
  const maybe = error as {
    response?: { data?: { message?: string } };
    message?: string;
  };
  return maybe?.response?.data?.message || maybe?.message || i18n.t('shared.file_upload.k6');
};

// styled() retained: dynamic custom props (isDragging, isDisabled) require shouldForwardProp
const UploadArea = styled(Box, {
  shouldForwardProp: (prop) => !['isDragging', 'isDisabled'].includes(prop as string),
})<{
  isDragging?: boolean;
  isDisabled?: boolean;
}>(({ theme, isDragging, isDisabled }) => ({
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
  cursor: isDisabled ? 'not-allowed' : 'pointer',
  transition: 'all 0.2s',
  color: isDisabled ? theme.palette.grey[400] : theme.palette.text.secondary,
  '&:hover': {
    borderColor: isDisabled ? theme.palette.grey[300] : theme.palette.primary.main,
    backgroundColor: isDisabled ? 'transparent' : `${theme.palette.primary.light}10`,
  },
}));

/**
 * 文件上传组件
 * 支持多文件上传、显示上传进度、删除和文件类型限制
 */
const FileUpload: React.FC<FileUploadProps> = ({
  value = [],
  onChange,
  maxCount = 10,
  accept = [],
  maxSize = 10,
  maxTotalSize = 100,
  height = 150,
  disabled = false,
  className,
  uploadText: _uploadText = i18n.t('shared.file_upload.k0'),
  uploadOptions,
  uploadFile,
}) => {
  const [files, setFiles] = useState<UploadFile[]>(
    value.map((url, index) => {
      const name = url.split('/').pop() || `file-${index}`;
      return {
        id: `existing-${index}`,
        name,
        size: 0,
        type: '',
        url,
        progress: 100,
        status: 'completed' as const,
      };
    })
  );
  const [dragging, setDragging] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);

  /**
   * 生成唯一ID
   */
  const generateId = () => `file-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;

  /**
   * 获取文件图标
   */
  const getFileIcon = (type: string) => {
    if (type.startsWith('image/')) return <FileImage size={24} />;
    if (type.includes('spreadsheet') || type.includes('excel'))
      return <FileSpreadsheet size={24} />;
    if (type.includes('pdf')) return <FileText size={24} />;
    return <FileIcon size={24} />;
  };

  /**
   * 格式化文件大小
   */
  const formatSize = (bytes: number) => {
    if (bytes === 0) return i18n.t('shared.file_upload.k1');
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return `${parseFloat((bytes / Math.pow(k, i)).toFixed(2))} ${sizes[i]}`;
  };

  /**
   * 验证文件类型
   */
  const validateFileType = useCallback(
    (file: File): boolean => {
      if (accept.length === 0) return true;
      const ext = `.${file.name.split('.').pop()?.toLowerCase()}`;
      const mimeType = file.type;
      return accept.some((type) => type.toLowerCase() === ext || type.toLowerCase() === mimeType);
    },
    [accept]
  );

  const entityType = uploadOptions?.entity_type;
  const entityId = uploadOptions?.entity_id;
  const folderId = uploadOptions?.folder_id;

  /**
   * 把 File 换成可回填的 URL：优先用调用方注入的上传实现，
   * 否则走 unified-core 文件服务的 `POST /api/core/file/upload`。
   */
  const resolveUploadUrl = useCallback(
    async (file: File): Promise<string> => {
      if (uploadFile) {
        const url = await uploadFile(file);
        if (!url) throw new Error(i18n.t('shared.file_upload.no_url'));
        return url;
      }

      const response = await fileApi.upload<UploadedFilesPayload>(file, {
        entity_type: entityType,
        entity_id: entityId,
        folder_id: folderId,
      });
      if (!response.success) {
        throw new Error(response.message || i18n.t('shared.file_upload.k6'));
      }
      const uploaded = response.data?.files?.[0];
      const url = uploaded?.url || uploaded?.path;
      if (!url) throw new Error(i18n.t('shared.file_upload.no_url'));
      return url;
    },
    [entityId, entityType, folderId, uploadFile]
  );

  /**
   * 只在「已完成文件集合」真的变化时回抛 onChange：
   * 上传中的中间态不写表单，避免把半成品 URL 或空值交给调用方。
   */
  const emittedRef = useRef<string>(value.join('|'));
  useEffect(() => {
    if (!onChange) return;
    const urls = files.filter((f) => f.status === 'completed' && f.url).map((f) => f.url as string);
    const signature = urls.join('|');
    if (signature === emittedRef.current) return;
    emittedRef.current = signature;
    onChange(urls);
  }, [files, onChange]);

  /**
   * 上传单个文件。此前这里是 `setTimeout(800)` 后把 URL 写成
   * `URL.createObjectURL(new Blob([]))`——即一个空 Blob 的死链，
   * 表单拿到的是不可访问的地址，文件从未离开浏览器。
   */
  const uploadOne = useCallback(
    async (fileId: string, file: File) => {
      setFiles((prev) =>
        prev.map((f) => (f.id === fileId ? { ...f, status: 'uploading' as const } : f))
      );

      try {
        const url = await resolveUploadUrl(file);
        setFiles((prev) =>
          prev.map((f) =>
            f.id === fileId
              ? { ...f, progress: 100, status: 'completed' as const, url, error: undefined }
              : f
          )
        );
      } catch (error) {
        const message = describeUploadError(error);
        logger.error(`${i18n.t('shared.file_upload.k6')}: ${file.name} - ${message}`);
        setFiles((prev) =>
          prev.map((f) =>
            f.id === fileId ? { ...f, status: 'error' as const, error: message } : f
          )
        );
      }
    },
    [resolveUploadUrl]
  );

  /**
   * 处理文件选择
   */
  const handleFileSelect = useCallback(
    (selectedFiles: FileList | null) => {
      if (!selectedFiles || selectedFiles.length === 0) return;

      const validFiles: File[] = [];
      const remainingSlots = maxCount - files.length;
      let totalSize = files.reduce((acc, f) => acc + f.size, 0);

      Array.from(selectedFiles).forEach((file) => {
        if (validFiles.length >= remainingSlots) {
          logger.warn(i18n.t('shared.file_upload.k2'));
          return;
        }

        if (!validateFileType(file)) {
          logger.warn(
            `${i18n.t('components.file_upload.k0')}${file.name}${i18n.t('components.file_upload.k1')}`
          );
          return;
        }

        if (file.size > maxSize * 1024 * 1024) {
          logger.warn(
            `${i18n.t('components.file_upload.k2')}${file.name}${i18n.t('components.file_upload.k3')}${maxSize}MB`
          );
          return;
        }

        if (totalSize + file.size > maxTotalSize * 1024 * 1024) {
          logger.warn(i18n.t('shared.file_upload.k3'));
          return;
        }

        totalSize += file.size;
        validFiles.push(file);
      });

      const newFiles: UploadFile[] = validFiles.map((file) => ({
        id: generateId(),
        name: file.name,
        size: file.size,
        type: file.type,
        progress: 0,
        status: 'pending' as const,
      }));

      setFiles((prev) => [...prev, ...newFiles]);

      // 真实上传：逐个送到文件服务，成功的才回填 URL，失败的标红并给出服务端原因
      newFiles.forEach((newFile, index) => {
        void uploadOne(newFile.id, validFiles[index]!);
      });
    },

    [files, maxCount, maxSize, maxTotalSize, validateFileType, uploadOne]
  );

  /**
   * 处理删除文件
   */
  const handleDelete = (id: string) => {
    setFiles((prev) => prev.filter((f) => f.id !== id));
  };

  /**
   * 处理拖拽
   */
  const handleDragEnter = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (!disabled) setDragging(true);
  };

  const handleDragLeave = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setDragging(false);
  };

  const handleDragOver = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setDragging(false);
    if (disabled) return;
    handleFileSelect(e.dataTransfer.files);
  };

  /**
   * 获取状态颜色
   */
  const getStatusColor = (status: UploadFile['status']) => {
    switch (status) {
      case 'completed':
        return 'success';
      case 'error':
        return 'error';
      default:
        return 'primary';
    }
  };

  /**
   * 获取状态图标
   */
  const getStatusIcon = (status: UploadFile['status']) => {
    switch (status) {
      case 'completed':
        return <Check size={16} />;
      case 'error':
        return <AlertCircle size={16} />;
      default:
        return null;
    }
  };

  return (
    <Box className={className}>
      {/* 上传区域 */}
      <UploadArea
        onDragEnter={handleDragEnter}
        onDragLeave={handleDragLeave}
        onDragOver={handleDragOver}
        onDrop={handleDrop}
        onClick={() => !disabled && fileInputRef.current?.click()}
        isDragging={dragging}
        isDisabled={disabled}
        sx={{ height }}
      >
        <Upload size={32} />
        <Typography
          variant='body1'
          sx={{ mt: 1 }}
        >
          {dragging ? i18n.t('shared.file_upload.k5') : i18n.t('shared.file_upload.k4')}
        </Typography>
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mt: 0.5 }}
        >
          {i18n.t('components.file_upload.k0')} {maxCount} {i18n.t('components.file_upload.k1')}{' '}
          {maxSize}
          {i18n.t('components.file_upload.mb_2')} {maxTotalSize}MB
        </Typography>
        {accept.length > 0 && (
          <Box
            sx={{
              mt: 1,
              display: 'flex',
              gap: 0.5,
              flexWrap: 'wrap',
              justifyContent: 'center',
            }}
          >
            {accept.map((type) => (
              <Chip
                key={type}
                label={type}
                size='small'
                variant='outlined'
                sx={{ fontSize: designTokens.typography.fontSize.scale['0.7rem'] }}
              />
            ))}
          </Box>
        )}
        <input
          ref={fileInputRef}
          type='file'
          multiple
          accept={accept.join(',')}
          onChange={(e) => handleFileSelect(e.target.files)}
          className={styles.il1}
        />
      </UploadArea>

      {/* 文件列表 */}
      {files.length > 0 && (
        <List
          sx={{
            mt: 1,
            p: 0,
            '& .MuiListItem-root': {
              border: '1px solid',
              borderColor: 'divider',
              borderRadius: 8,
              mb: 1,
              p: `${designTokens.spacing.sm} 12px`,
            },
          }}
        >
          {files.map((file) => (
            <ListItem
              key={file.id}
              sx={{
                display: 'flex',
                alignItems: 'center',
                p: 1,
                border: '1px solid',
                borderColor: 'divider',
                borderRadius: 2,
                mt: 1,
              }}
            >
              <ListItemIcon sx={{ minWidth: 40 }}>{getFileIcon(file.type)}</ListItemIcon>
              <ListItemText
                primary={file.name}
                secondary={
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                    <Typography variant='caption'>{formatSize(file.size)}</Typography>
                    {file.status === 'uploading' && (
                      <LinearProgress
                        variant='indeterminate'
                        sx={{ flex: 1, maxWidth: 100 }}
                      />
                    )}
                    {file.status === 'completed' && (
                      <Typography
                        variant='caption'
                        color='success.700'
                      >
                        {i18n.t('components.file_upload.k0')}
                      </Typography>
                    )}
                    {file.status === 'error' && (
                      <Typography
                        variant='caption'
                        color='error.main'
                      >
                        {file.error || i18n.t('shared.file_upload.k6')}
                      </Typography>
                    )}
                  </Box>
                }
              />
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}>
                <Chip
                  size='small'
                  icon={getStatusIcon(file.status) || undefined}
                  label={
                    file.status === 'completed'
                      ? i18n.t('shared.file_upload.done')
                      : file.status === 'error'
                        ? i18n.t('shared.file_upload.k6')
                        : i18n.t('shared.file_upload.uploading')
                  }
                  color={getStatusColor(file.status)}
                  variant={file.status === 'uploading' ? 'outlined' : 'filled'}
                />
                {file.url && (
                  <IconButton
                    size='small'
                    onClick={() => window.open(file.url)}
                    aria-label={i18n.t('shared.file_upload.k7')}
                  >
                    <Download size={16} />
                  </IconButton>
                )}
                <IconButton
                  size='small'
                  onClick={() => handleDelete(file.id)}
                  aria-label={i18n.t('shared.file_upload.k9')}
                >
                  <X size={16} />
                </IconButton>
              </Box>
            </ListItem>
          ))}
        </List>
      )}
    </Box>
  );
};

export default FileUpload;
