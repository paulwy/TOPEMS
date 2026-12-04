/**
 * 文件下载工具（2026-12-04 导出契约配套）。
 *
 * 导出接口改为直接返回 CSV 流（`text/csv` + `Content-Disposition`），
 * 前端拿到 Blob 后在这里统一触发保存，并优先采用后端给的文件名。
 */

/** 从 Content-Disposition 中取 filename（支持 filename*=UTF-8'' 形式）。 */
export function filenameFromDisposition(header: string | undefined | null): string | null {
  if (!header) return null;
  const star = /filename\*=UTF-8''([^;]+)/i.exec(header);
  if (star?.[1]) {
    try {
      return decodeURIComponent(star[1]);
    } catch {
      return star[1];
    }
  }
  const plain = /filename="?([^";]+)"?/i.exec(header);
  return plain?.[1] ?? null;
}

/** 触发浏览器保存 Blob。 */
export function saveBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  try {
    const link = document.createElement('a');
    link.href = url;
    link.download = filename;
    document.body.appendChild(link);
    link.click();
    link.remove();
  } finally {
    // 交给下一轮事件循环，避免部分浏览器在 click 同步阶段取消下载
    setTimeout(() => URL.revokeObjectURL(url), 0);
  }
}
