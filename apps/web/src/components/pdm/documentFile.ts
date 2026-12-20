/**
 * PDM 文档文件操作的前端纯逻辑：版本解析、可预览判定、浏览器侧打开/下载。
 *
 * 后端契约（svc/pdm/src/modules/document_version.rs）：
 * - `GET /documents/{documentId}/versions/{versionId}/download` → `data` 是可直接用的地址：
 *   优先 `file_url`，否则 `data:<mime>;base64,...`（文件内容存在 `file_content` 列里）。
 * - 文档列表行只有 `current_version`（版本号字符串），没有版本 id，所以要先把版本号换成 id。
 */
import type { DocumentVersion } from '@/api/pdm/document';

/** 从版本列表里挑出「当前版本」：按 version_number 精确匹配，回退第一条，空列表返回 null */
export const pickCurrentVersion = (
  versions: DocumentVersion[] | undefined,
  currentVersion?: string
): DocumentVersion | null => {
  if (!versions || versions.length === 0) return null;
  if (currentVersion) {
    const matched = versions.find((v) => v.version_number === currentVersion);
    if (matched) return matched;
  }
  return versions[0];
};

const PREVIEWABLE_MIME_PREFIXES = ['image/', 'text/'];
const PREVIEWABLE_MIME_EXACT = new Set(['application/pdf']);

const PREVIEWABLE_EXTENSIONS = new Set([
  'pdf',
  'png',
  'jpg',
  'jpeg',
  'gif',
  'webp',
  'bmp',
  'svg',
  'txt',
  'csv',
  'md',
  'json',
  'xml',
  'log',
]);

const extensionOf = (value?: string): string => {
  if (!value) return '';
  const clean = value.split('?')[0].split('#')[0];
  const dot = clean.lastIndexOf('.');
  return dot >= 0 ? clean.slice(dot + 1).toLowerCase() : '';
};

/** 浏览器能否直接内联预览：看 MIME，其次看扩展名（后端 file_type 常为空或只有扩展名） */
export const isPreviewable = (fileType?: string, url?: string): boolean => {
  const value = (fileType ?? '').toLowerCase();
  if (value.includes('/')) {
    if (PREVIEWABLE_MIME_EXACT.has(value)) return true;
    if (PREVIEWABLE_MIME_PREFIXES.some((prefix) => value.startsWith(prefix))) return true;
  }
  // file_type 可能是 'pdf' / '.pdf' / 'application/pdf' 三种写法，统一归一成扩展名
  const rawExt = value && !value.includes('/') ? value : extensionOf(value);
  const ext = (rawExt.replace(/^\./, '') || extensionOf(url)).toLowerCase();
  return PREVIEWABLE_EXTENSIONS.has(ext);
};

/** data: URI 用 <a download>；普通 http(s) 地址交给浏览器新开标签（避免跨源 a[download] 静默失效） */
export const openDocumentUrl = (url: string, filename: string, preview: boolean): void => {
  if (!url) return;
  if (preview && !url.startsWith('data:')) {
    window.open(url, '_blank', 'noopener,noreferrer');
    return;
  }
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.rel = 'noopener';
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
};
