/**
 * 「提交插件」向导表单 → 后端 `POST /api/plugin/dev/plugins` 入参的纯映射。
 *
 * 后端结构见 `svc/plugin-registry/src/modules/plugin/models.rs::UploadPluginRequest`：
 * 只插 `core.core_plugins` 元数据、`is_published=false`（草稿），
 * 插件包/截图的文件与版本记录走版本发布流程，不在本页提交范围。
 *
 * 抽成纯函数是为了单测「必填口径、价格元→分、标签分隔符、代码格式」，
 * 不必整页挂载（向导有 4 步 + MUI Wizard 模板）。
 */

/** 向导里可见、可编辑的字段（与后端请求体的子集一一对应） */
export interface PluginUploadForm {
  name: string;
  code: string;
  version: string;
  description: string;
  category: string;
  pluginType: string;
  /** 价格，单位「元」的字符串（受控 number 输入清空时不能变 0） */
  price: string;
  isFree: boolean;
  /** 标签：逗号/中文逗号/空白分隔 */
  tags: string;
  author: string;
  website: string;
}

export interface UploadPluginPayload {
  code: string;
  name: string;
  description?: string;
  version: string;
  plugin_type?: string;
  is_free?: boolean;
  price_cents?: number;
  author_name?: string;
  homepage_url?: string;
  tags?: string[];
  category?: string;
}

export type PluginUploadField =
  'name' | 'code' | 'version' | 'description' | 'category' | 'author' | 'price';

/** 插件代码：小写字母开头，只允许小写字母/数字/连字符（与后端 code 唯一键同口径） */
export const PLUGIN_CODE_PATTERN = /^[a-z][a-z0-9-]*$/;

/** 第 0 步（基本信息）需要先拦的字段，提交前的全量校验失败要跳回对应步 */
export const STEP0_FIELDS: PluginUploadField[] = [
  'name',
  'code',
  'version',
  'description',
  'category',
];
export const STEP1_FIELDS: PluginUploadField[] = ['author'];

export const FIELD_ERROR_KEY: Record<PluginUploadField, string> = {
  name: 'plugin.upload_page.validation.name_required',
  code: 'plugin.upload_page.validation.code_required',
  version: 'plugin.upload_page.validation.version_required',
  description: 'plugin.upload_page.validation.description_required',
  category: 'plugin.upload_page.validation.category_required',
  author: 'plugin.upload_page.validation.author_required',
  price: 'plugin.upload_page.validation.price_invalid',
};

export const emptyPluginUploadForm = (): PluginUploadForm => ({
  name: '',
  code: '',
  version: '1.0.0',
  description: '',
  category: 'finance',
  pluginType: 'business',
  price: '0',
  isFree: true,
  tags: '',
  author: '',
  website: '',
});

/** 标签解析：去空、去重、保序 */
export const parsePluginTags = (raw: string): string[] => {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of raw.split(/[,，\s]+/)) {
    const tag = item.trim();
    if (!tag || seen.has(tag)) continue;
    seen.add(tag);
    out.push(tag);
  }
  return out;
};

/**
 * 「元」→「分」。非法/负数/超过两位小数返回 null（由调用方判为校验失败），
 * 避免 `Math.round(NaN*100)` 静默变成 0 元。
 */
export const yuanToCents = (price: string): number | null => {
  const trimmed = price.trim();
  // 只接受非负、最多两位小数的十进制金额；「0.005」「-1」「1e3」一律判非法，
  // 避免 Math.round 把它们静默折成另一个价格
  if (!/^\d+(\.\d{1,2})?$/.test(trimmed)) return null;
  return Math.round(Number(trimmed) * 100);
};

export interface PluginUploadIssue {
  field: PluginUploadField;
  /** i18n key：空值走 `*_required`，格式/金额错走 `code_format` / `price_invalid` */
  key: string;
}

export type BuildUploadPluginPayloadResult =
  { ok: true; payload: UploadPluginPayload } | { ok: false; issues: PluginUploadIssue[] };

export const buildUploadPluginPayload = (
  form: PluginUploadForm
): BuildUploadPluginPayloadResult => {
  const name = form.name.trim();
  const code = form.code.trim();
  const version = form.version.trim();
  const description = form.description.trim();
  const author = form.author.trim();
  const website = form.website.trim();
  const category = form.category.trim();
  const priceCents = form.isFree ? 0 : yuanToCents(form.price);

  const issues: PluginUploadIssue[] = [];
  const push = (field: PluginUploadField, key = FIELD_ERROR_KEY[field]) =>
    issues.push({ field, key });
  if (!name) push('name');
  if (!code) push('code');
  else if (!PLUGIN_CODE_PATTERN.test(code))
    push('code', 'plugin.upload_page.validation.code_format');
  if (!version) push('version');
  if (!description) push('description');
  if (!category) push('category');
  if (!author) push('author');
  if (priceCents === null) push('price');
  if (issues.length > 0) return { ok: false, issues };

  const tags = parsePluginTags(form.tags);
  return {
    ok: true,
    payload: {
      code,
      name,
      version,
      description,
      category,
      plugin_type: form.pluginType || 'business',
      is_free: form.isFree,
      price_cents: priceCents as number,
      author_name: author,
      ...(website ? { homepage_url: website } : {}),
      ...(tags.length > 0 ? { tags } : {}),
    },
  };
};
